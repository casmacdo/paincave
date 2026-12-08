//! Orchestrated Garmin Personal API multi-sport activity & wellness sync.

use std::collections::HashSet;
use std::future::Future;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::runtime::{
    Runtime, SqlVal, is_valid_day, local_day, normalize_timezone_name, now_iso_utc, row_opt_str,
    row_str, shift_day,
};
use crate::services::ServiceError;
use crate::services::garmin_client::{
    GarminClientError, download_garmin_activity_fit, fetch_garmin_activities,
    fetch_garmin_daily_biometrics, get_valid_garmin_access_token,
    invalidate_and_refresh_garmin_access_token, sanitize_garmin_activity_name,
};
use crate::services::pmc_store::{
    DEFAULT_FTP_WATTS, get_effective_thresholds, recompute_pmc_from_day,
};
use crate::services::rides_service::{
    ActivityLapInput, IngestRideOptions, ingest_ride_with_tss_source, upsert_daily_biometrics_batch,
};
use paincave_core::fit::{NormalizedFitSport, parse_fit_records};
use paincave_core::import::archive::map_archive_sport_name;
use paincave_core::physiology::{
    RunningMetricsOptions, RunningThresholds, RunningTssMethod, compute_ride_metrics,
    compute_running_metrics, js_round, to_fixed_dp,
};
use paincave_core::protocol::{PowerZoneSeconds, QualityFlags, RideUploadSummary, TelemetrySample};

/// Stay safely under Cloudflare Workers Free Tier's 50-subrequest limit per invocation.
const MAX_OUTBOUND_FETCHES_PER_SYNC: usize = 44;
/// Reserved outbound fetches for initial token exchange + one 401 refresh retry.
const RESERVED_AUTH_FETCHES: usize = 2;
/// Maximum outbound fetches per biometrics date-range chunk (5 wellness endpoints).
const BIOMETRICS_FETCHES_PER_CHUNK: usize = 5;
/// Hourly cron caps to stay well within Workers Free Tier CPU & subrequest budgets.
const CRON_MAX_USERS: usize = 2;
const CRON_MAX_ACTIVITIES_PER_USER: usize = 3;

/// Options passed to `sync_garmin_user`.
#[derive(Debug, Clone, Default)]
pub struct GarminSyncOptions {
    pub days: Option<i64>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub skip_pmc_recompute: bool,
    pub max_activities: Option<usize>,
    pub include_biometrics: Option<bool>,
}

/// Summary outcome returned by `sync_garmin_user` and `POST /api/garmin/sync`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GarminSyncResult {
    pub ok: bool,
    pub start_date: String,
    pub end_date: String,
    pub activities_found: usize,
    pub activities_imported: usize,
    pub activities_skipped: usize,
    pub has_more: bool,
    pub remaining_activities: usize,
    pub biometrics_upserted: usize,
    pub pmc_recomputed_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub rate_limited: bool,
}

/// Split `[start_day .. end_day]` into inclusive chunks of at most `chunk_days` days.
pub fn split_date_range_chunks(
    start_day: &str,
    end_day: &str,
    chunk_days: i64,
) -> Vec<(String, String)> {
    let span = chunk_days.max(1);
    let mut chunks = Vec::new();
    let mut cursor = start_day.to_owned();
    while cursor.as_str() <= end_day {
        let candidate_end = shift_day(&cursor, span - 1).unwrap_or_else(|| end_day.to_owned());
        let chunk_end = if candidate_end.as_str() > end_day {
            end_day.to_owned()
        } else {
            candidate_end
        };
        chunks.push((cursor.clone(), chunk_end.clone()));
        let Some(next) = shift_day(&chunk_end, 1) else {
            break;
        };
        cursor = next;
    }
    chunks
}

struct SyncProgress<'a> {
    start_day: &'a str,
    end_day: &'a str,
    activities_found: usize,
    activities_imported: usize,
    activities_skipped: usize,
    has_more: bool,
    remaining_activities: usize,
    biometrics_upserted: usize,
    earliest_imported_day: Option<&'a str>,
    skip_pmc_recompute: bool,
}

async fn run_with_garmin_auth_retry<T, F, Fut>(
    rt: &dyn Runtime,
    user_id: &str,
    access_token: &mut String,
    auth_refreshed: &mut bool,
    mut op: F,
) -> Result<T, GarminClientError>
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = Result<T, GarminClientError>>,
{
    let res = op(access_token.clone()).await;
    if let Err(ref err) = res
        && err.is_auth_failed()
        && !*auth_refreshed
    {
        let fresh = invalidate_and_refresh_garmin_access_token(rt, user_id).await?;
        *auth_refreshed = true;
        *access_token = fresh;
        return op(access_token.clone()).await;
    }
    res
}

async fn finalize_sync_error(
    rt: &dyn Runtime,
    user_id: &str,
    progress: SyncProgress<'_>,
    err: GarminClientError,
) -> Result<GarminSyncResult, ServiceError> {
    if err.is_internal() {
        return Err(ServiceError::Internal(err.message().to_owned()));
    }
    let mut pmc_recomputed_from = None;
    if !progress.skip_pmc_recompute
        && let Some(earliest) = progress.earliest_imported_day
        && recompute_pmc_from_day(rt, user_id, earliest).await.is_ok()
    {
        pmc_recomputed_from = Some(earliest.to_owned());
    }
    let mut result =
        build_error_result(rt, user_id, progress.start_day, progress.end_day, err).await;
    result.activities_found = progress.activities_found;
    result.activities_imported = progress.activities_imported;
    result.activities_skipped = progress.activities_skipped;
    result.has_more = progress.has_more;
    result.remaining_activities = progress.remaining_activities;
    result.biometrics_upserted = progress.biometrics_upserted;
    result.pmc_recomputed_from = pmc_recomputed_from;
    Ok(result)
}

async fn load_existing_garmin_external_ids(
    rt: &dyn Runtime,
    user_id: &str,
    candidate_ids: &[String],
) -> Result<HashSet<String>, ServiceError> {
    let mut existing = HashSet::new();
    for chunk in candidate_ids.chunks(90) {
        let placeholders = std::iter::repeat_n("?", chunk.len())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT external_id FROM rides
             WHERE user_id = ? AND external_provider = 'garmin_personal'
               AND external_id IN ({placeholders})"
        );
        let mut params = Vec::with_capacity(chunk.len() + 1);
        params.push(SqlVal::from(user_id));
        for id in chunk {
            params.push(SqlVal::from(id.as_str()));
        }
        let rows = rt
            .db_all(&sql, &params)
            .await
            .map_err(ServiceError::Internal)?;
        for r in rows {
            existing.insert(row_str(&r, "external_id"));
        }
    }
    Ok(existing)
}

/// Execute an idempotent incremental or range sync for `user_id`'s Garmin Personal connection.
pub async fn sync_garmin_user(
    rt: &dyn Runtime,
    user_id: &str,
    opts: GarminSyncOptions,
) -> Result<GarminSyncResult, ServiceError> {
    let conn_row = rt
        .db_first(
            "SELECT last_sync_at FROM provider_connections WHERE user_id = ? AND provider = 'garmin_personal'",
            &[SqlVal::from(user_id)],
        )
        .await
        .map_err(ServiceError::Internal)?;
    let Some(conn) = conn_row else {
        return Err(ServiceError::Validation(
            "Garmin Personal API is not connected".to_owned(),
        ));
    };
    let had_prior_sync = row_opt_str(&conn, "last_sync_at").is_some();

    let timezone = match rt
        .db_first(
            "SELECT timezone FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => normalize_timezone_name(row_str(&row, "timezone").as_str())
            .unwrap_or_else(|| "UTC".to_owned()),
        _ => "UTC".to_owned(),
    };
    let today = local_day(rt, &timezone);
    let (start_day, end_day, default_cap) = match (&opts.start_date, &opts.end_date) {
        (Some(s), Some(e)) if is_valid_day(s) && is_valid_day(e) && s.as_str() <= e.as_str() => {
            let start_date = NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map_err(|_| ServiceError::Validation("Invalid start_date".to_owned()))?;
            let end_date = NaiveDate::parse_from_str(e, "%Y-%m-%d")
                .map_err(|_| ServiceError::Validation("Invalid end_date".to_owned()))?;
            if (end_date - start_date).num_days() + 1 > 90 {
                return Err(ServiceError::Validation(
                    "Explicit Garmin sync date range exceeds maximum of 90 days".to_owned(),
                ));
            }
            (s.clone(), e.clone(), 8usize)
        }
        (Some(_), _) | (_, Some(_)) => {
            return Err(ServiceError::Validation(
                "Invalid start_date or end_date (expected YYYY-MM-DD with start_date <= end_date)"
                    .to_owned(),
            ));
        }
        (None, None) => {
            let lookback = opts
                .days
                .map(|d| d.clamp(1, 31))
                .unwrap_or(if had_prior_sync { 3 } else { 14 });
            let start = shift_day(&today, -(lookback - 1)).unwrap_or_else(|| today.clone());
            (start, today.clone(), 20usize)
        }
    };

    let include_biometrics = opts.include_biometrics.unwrap_or(true);
    let chunks = split_date_range_chunks(&start_day, &end_day, 28);
    let reserved_fetches = RESERVED_AUTH_FETCHES
        + chunks.len()
        + if include_biometrics {
            chunks.len() * BIOMETRICS_FETCHES_PER_CHUNK
        } else {
            0
        };
    let max_fit_downloads = MAX_OUTBOUND_FETCHES_PER_SYNC.saturating_sub(reserved_fetches);
    let requested_cap = opts.max_activities.unwrap_or(default_cap).clamp(1, 50);
    let cap = requested_cap.min(max_fit_downloads);

    let mut access_token = match get_valid_garmin_access_token(rt, user_id).await {
        Ok(tok) => tok,
        Err(err) => {
            return finalize_sync_error(
                rt,
                user_id,
                SyncProgress {
                    start_day: &start_day,
                    end_day: &end_day,
                    activities_found: 0,
                    activities_imported: 0,
                    activities_skipped: 0,
                    has_more: false,
                    remaining_activities: 0,
                    biometrics_upserted: 0,
                    earliest_imported_day: None,
                    skip_pmc_recompute: opts.skip_pmc_recompute,
                },
                err,
            )
            .await;
        }
    };
    let mut auth_refreshed = false;

    let mut all_activities = Vec::new();
    let mut seen_activity_ids = HashSet::new();
    for (c_start, c_end) in &chunks {
        let chunk_result = run_with_garmin_auth_retry(
            rt,
            user_id,
            &mut access_token,
            &mut auth_refreshed,
            |tok| async move { fetch_garmin_activities(rt, &tok, c_start, c_end).await },
        )
        .await;
        match chunk_result {
            Ok(list) => {
                for act in list {
                    if seen_activity_ids.insert(act.activity_id.clone()) {
                        all_activities.push(act);
                    }
                }
            }
            Err(err) => {
                return finalize_sync_error(
                    rt,
                    user_id,
                    SyncProgress {
                        start_day: &start_day,
                        end_day: &end_day,
                        activities_found: 0,
                        activities_imported: 0,
                        activities_skipped: 0,
                        has_more: false,
                        remaining_activities: 0,
                        biometrics_upserted: 0,
                        earliest_imported_day: None,
                        skip_pmc_recompute: opts.skip_pmc_recompute,
                    },
                    err,
                )
                .await;
            }
        }
    }

    let candidate_ids: Vec<String> = all_activities
        .iter()
        .map(|a| a.activity_id.clone())
        .collect();
    let existing_ids = load_existing_garmin_external_ids(rt, user_id, &candidate_ids).await?;

    let mut activities_skipped = 0usize;
    let mut new_candidates = Vec::new();
    for act in all_activities {
        if existing_ids.contains(&act.activity_id) {
            activities_skipped += 1;
        } else {
            new_candidates.push(act);
        }
    }

    let activities_found = activities_skipped + new_candidates.len();
    let total_new = new_candidates.len();
    let has_more = total_new > cap;
    let remaining_activities = total_new.saturating_sub(cap);
    let to_import: Vec<_> = new_candidates.into_iter().take(cap).collect();

    let mut imported_count = 0usize;
    let mut earliest_imported_day: Option<String> = None;

    for act in to_import {
        let act_id = act.activity_id.clone();
        let fit_result = run_with_garmin_auth_retry(
            rt,
            user_id,
            &mut access_token,
            &mut auth_refreshed,
            |tok| {
                let id = act_id.clone();
                async move { download_garmin_activity_fit(rt, &tok, &id).await }
            },
        )
        .await;
        let fit_bytes = match fit_result {
            Ok(b) => b,
            Err(err) => {
                return finalize_sync_error(
                    rt,
                    user_id,
                    SyncProgress {
                        start_day: &start_day,
                        end_day: &end_day,
                        activities_found,
                        activities_imported: imported_count,
                        activities_skipped,
                        has_more,
                        remaining_activities,
                        biometrics_upserted: 0,
                        earliest_imported_day: earliest_imported_day.as_deref(),
                        skip_pmc_recompute: opts.skip_pmc_recompute,
                    },
                    err,
                )
                .await;
            }
        };

        let parsed = parse_fit_records(&fit_bytes).ok();
        let sport = match parsed.as_ref().map(|p| p.sport) {
            Some(NormalizedFitSport::Running) => "running",
            Some(NormalizedFitSport::Cycling) => "cycling",
            Some(NormalizedFitSport::Strength) => "strength",
            Some(NormalizedFitSport::Mobility) => "mobility",
            _ => {
                let (mapped, _) = map_archive_sport_name(&act.type_key);
                mapped.as_str()
            }
        };

        let (started_at, ride_day) = normalize_garmin_start_iso(
            parsed.as_ref().and_then(|p| p.start_time_iso.as_deref()),
            &act.start_time_gmt,
            &timezone,
            &today,
        );
        let thresholds = get_effective_thresholds(rt, user_id, Some(&ride_day))
            .await
            .map_err(ServiceError::Internal)?
            .unwrap_or_default();
        let ftp = thresholds
            .ftp_watts
            .unwrap_or(DEFAULT_FTP_WATTS)
            .clamp(50, 600) as u16;
        let threshold_pace = thresholds.threshold_pace_s_per_km;
        let lthr = thresholds.lthr_bpm.map(|v| v.clamp(100, 230) as u16);
        let hrmax = thresholds.hrmax_bpm.map(|v| v.clamp(120, 240) as u16);
        let hrrest = thresholds.hrrest_bpm.map(|v| v.clamp(30, 120) as u16);
        let weight_kg = thresholds.weight_kg;

        let telemetry: &[TelemetrySample] =
            parsed.as_ref().map(|p| p.samples.as_slice()).unwrap_or(&[]);

        let (summary, ingest_opts, tss_source) = build_garmin_ingest_payload(
            user_id,
            &act,
            sport,
            &started_at,
            &ride_day,
            ftp,
            threshold_pace,
            lthr,
            hrmax,
            hrrest,
            weight_kg,
            fit_bytes,
            parsed.as_ref(),
            telemetry,
        );

        let res = ingest_ride_with_tss_source(rt, &summary, ingest_opts, Some(tss_source)).await?;
        if !res.idempotent {
            imported_count += 1;
            let update_earliest = earliest_imported_day
                .as_ref()
                .map(|cur| ride_day.as_str() < cur.as_str())
                .unwrap_or(true);
            if update_earliest {
                earliest_imported_day = Some(ride_day);
            }
        }
    }

    let mut bio_count = 0usize;
    if include_biometrics {
        let mut all_bio = Vec::new();
        for (c_start, c_end) in &chunks {
            let chunk_result = run_with_garmin_auth_retry(
                rt,
                user_id,
                &mut access_token,
                &mut auth_refreshed,
                |tok| async move { fetch_garmin_daily_biometrics(rt, &tok, c_start, c_end).await },
            )
            .await;
            match chunk_result {
                Ok(mut rows) => all_bio.append(&mut rows),
                Err(err) => {
                    return finalize_sync_error(
                        rt,
                        user_id,
                        SyncProgress {
                            start_day: &start_day,
                            end_day: &end_day,
                            activities_found,
                            activities_imported: imported_count,
                            activities_skipped,
                            has_more,
                            remaining_activities,
                            biometrics_upserted: bio_count,
                            earliest_imported_day: earliest_imported_day.as_deref(),
                            skip_pmc_recompute: opts.skip_pmc_recompute,
                        },
                        err,
                    )
                    .await;
                }
            }
        }
        bio_count = upsert_daily_biometrics_batch(rt, user_id, &all_bio)
            .await
            .map_err(ServiceError::Internal)?;
    }

    let mut pmc_recomputed_from = None;
    if !opts.skip_pmc_recompute
        && let Some(ref earliest) = earliest_imported_day
    {
        recompute_pmc_from_day(rt, user_id, earliest)
            .await
            .map_err(ServiceError::Internal)?;
        pmc_recomputed_from = Some(earliest.clone());
    }

    let now = now_iso_utc(rt);
    rt.db_run(
        "UPDATE provider_connections
         SET last_sync_at = ?, last_error = NULL, updated_at = ?
         WHERE user_id = ? AND provider = 'garmin_personal'",
        &[
            SqlVal::from(now.as_str()),
            SqlVal::from(now),
            SqlVal::from(user_id),
        ],
    )
    .await
    .map_err(ServiceError::Internal)?;

    Ok(GarminSyncResult {
        ok: true,
        start_date: start_day,
        end_date: end_day,
        activities_found,
        activities_imported: imported_count,
        activities_skipped,
        has_more,
        remaining_activities,
        biometrics_upserted: bio_count,
        pmc_recomputed_from,
        error: None,
        rate_limited: false,
    })
}

async fn build_error_result(
    rt: &dyn Runtime,
    user_id: &str,
    start_day: &str,
    end_day: &str,
    err: GarminClientError,
) -> GarminSyncResult {
    let msg = err.message().to_owned();
    let now = now_iso_utc(rt);
    let _ = rt
        .db_run(
            "UPDATE provider_connections
             SET last_error = ?, updated_at = ?
             WHERE user_id = ? AND provider = 'garmin_personal'",
            &[
                SqlVal::from(msg.as_str()),
                SqlVal::from(now),
                SqlVal::from(user_id),
            ],
        )
        .await;
    GarminSyncResult {
        ok: false,
        start_date: start_day.to_owned(),
        end_date: end_day.to_owned(),
        activities_found: 0,
        activities_imported: 0,
        activities_skipped: 0,
        has_more: false,
        remaining_activities: 0,
        biometrics_upserted: 0,
        pmc_recomputed_from: None,
        error: Some(msg),
        rate_limited: err.is_rate_limited(),
    }
}

fn normalize_garmin_start_iso(
    fit_iso: Option<&str>,
    gmt_str: &str,
    timezone: &str,
    fallback_day: &str,
) -> (String, String) {
    let from_fit = fit_iso.and_then(parse_garmin_utc_timestamp);
    let from_gmt = {
        let s = gmt_str.trim();
        let candidate = if s.is_empty() {
            String::new()
        } else if s.contains('T') {
            if DateTime::parse_from_rfc3339(s).is_ok() {
                s.to_owned()
            } else {
                format!("{s}Z")
            }
        } else if s.len() >= 19 {
            format!("{}T{}Z", &s[0..10], &s[11..19])
        } else if is_valid_day(s) {
            format!("{s}T12:00:00Z")
        } else {
            String::new()
        };
        parse_garmin_utc_timestamp(&candidate)
    };

    let Some(utc_dt) = from_gmt.or(from_fit) else {
        return (format!("{fallback_day}T12:00:00Z"), fallback_day.to_owned());
    };
    let normalized_timezone = normalize_timezone_name(timezone).unwrap_or_else(|| "UTC".to_owned());
    let ride_day = normalized_timezone
        .parse::<Tz>()
        .map(|tz| utc_dt.with_timezone(&tz).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|_| utc_dt.format("%Y-%m-%d").to_string());
    let started_at = utc_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    (started_at, ride_day)
}

fn parse_garmin_utc_timestamp(value: &str) -> Option<DateTime<Utc>> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(value) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S") {
        return Some(DateTime::from_naive_utc_and_offset(dt, Utc));
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S") {
        return Some(DateTime::from_naive_utc_and_offset(dt, Utc));
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.fZ") {
        return Some(DateTime::from_naive_utc_and_offset(dt, Utc));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn build_garmin_ingest_payload(
    user_id: &str,
    act: &crate::services::garmin_client::GarminActivitySummary,
    sport: &str,
    started_at: &str,
    ride_day: &str,
    ftp: u16,
    threshold_pace: Option<f64>,
    lthr: Option<u16>,
    hrmax: Option<u16>,
    hrrest: Option<u16>,
    weight_kg: Option<f64>,
    fit_bytes: Vec<u8>,
    parsed: Option<&paincave_core::fit::ParsedFitRide>,
    telemetry: &[TelemetrySample],
) -> (RideUploadSummary, IngestRideOptions, &'static str) {
    let ride_uuid = paincave_core::crypto::generate_uuid_v4();
    let activity_name = sanitize_garmin_activity_name(&act.activity_name);
    let mut laps: Vec<ActivityLapInput> = parsed
        .map(|p| {
            p.laps
                .iter()
                .map(|l| ActivityLapInput {
                    lap_index: l.lap_index,
                    duration_s: l.duration_s,
                    distance_m: l.distance_m,
                    avg_pace_s_per_km: l.avg_pace_s_per_km,
                    gap_s_per_km: None,
                    avg_power: l.avg_power,
                    avg_hr: l.avg_hr,
                    max_hr: l.max_hr,
                    avg_cadence: l.avg_cadence,
                    elevation_gain_m: l.elevation_gain_m,
                    elevation_loss_m: l.elevation_loss_m,
                })
                .collect()
        })
        .unwrap_or_default();

    let duration_s = parsed
        .and_then(|p| p.total_timer_time_s)
        .filter(|&d| d > 0)
        .unwrap_or_else(|| js_round(act.duration_s.max(1.0)) as u32);
    let elapsed_s = parsed
        .and_then(|p| p.total_elapsed_time_s)
        .filter(|&e| e >= duration_s)
        .unwrap_or(duration_s);
    let distance_m = parsed.and_then(|p| p.total_distance_m).or(act.distance_m);
    let elevation_gain_m = parsed
        .and_then(|p| p.total_ascent_m)
        .or(act.elevation_gain_m);
    let elevation_loss_m = parsed.and_then(|p| p.total_descent_m);

    if sport == "running" {
        let rm = compute_running_metrics(
            telemetry,
            &RunningThresholds {
                threshold_pace_s_per_km: threshold_pace,
                lthr_bpm: lthr,
                hrmax_bpm: hrmax,
                hrrest_bpm: hrrest,
            },
            &RunningMetricsOptions {
                session_distance_m: distance_m,
                session_duration_s: Some(duration_s),
                session_elapsed_s: Some(elapsed_s),
                session_ascent_m: elevation_gain_m,
                session_descent_m: elevation_loss_m,
                fit_laps: parsed.map(|p| p.laps.as_slice()),
            },
        );

        for lap in &mut laps {
            if let Some(computed) = rm
                .laps
                .iter()
                .find(|candidate| candidate.lap_index == lap.lap_index)
            {
                lap.gap_s_per_km = computed.gap_s_per_km;
                lap.avg_cadence = computed.avg_cadence;
            }
        }
        if laps.is_empty() {
            laps = rm
                .laps
                .iter()
                .map(|lap| ActivityLapInput {
                    lap_index: lap.lap_index,
                    duration_s: lap.duration_s,
                    distance_m: lap.distance_m,
                    avg_pace_s_per_km: lap.avg_pace_s_per_km,
                    gap_s_per_km: lap.gap_s_per_km,
                    avg_power: lap.avg_power,
                    avg_hr: lap.avg_hr,
                    max_hr: lap.max_hr,
                    avg_cadence: lap.avg_cadence,
                    elevation_gain_m: lap.elevation_gain_m,
                    elevation_loss_m: lap.elevation_loss_m,
                })
                .collect();
        }

        let avg_pace = rm.avg_pace_s_per_km.or_else(|| {
            distance_m
                .filter(|&d| d > 50.0)
                .map(|d| to_fixed_dp(f64::from(duration_s) / (d / 1000.0), 1))
        });
        let gap = rm.gap_s_per_km.or(avg_pace);
        let tss = rm.tss;
        let tss_source = match rm.tss_method {
            RunningTssMethod::Rtss => "pace",
            RunningTssMethod::Hrtss => "hr",
            RunningTssMethod::Duration => "duration_fallback",
        };
        let intensity_factor = threshold_pace.filter(|&tp| tp > 0.0).and_then(|tp| {
            gap.filter(|&p| p > 0.0)
                .map(|p| to_fixed_dp((tp / p).min(1.5), 3))
        });
        let time_gt_90_hrmax_s = hrmax.map_or(0, |hm| {
            let thresh = f64::from(hm) * 0.90;
            telemetry
                .iter()
                .enumerate()
                .filter_map(|(i, sample)| {
                    let hr = sample.hr_bpm?;
                    if f64::from(hr) <= thresh {
                        return None;
                    }
                    let gap = match (
                        telemetry.get(i + 1),
                        i.checked_sub(1).map(|p| &telemetry[p]),
                    ) {
                        (Some(next), _) => next.t_s.saturating_sub(sample.t_s),
                        (None, Some(prev)) => sample.t_s.saturating_sub(prev.t_s),
                        (None, None) => 1,
                    };
                    Some(gap.clamp(1, 10))
                })
                .sum()
        });

        let summary = RideUploadSummary {
            ride_uuid,
            name: activity_name,
            source: "external_sync".to_owned(),
            workout_id: None,
            planned_session_id: None,
            started_at: started_at.to_owned(),
            ride_day: ride_day.to_owned(),
            duration_s,
            elapsed_s,
            work_kj: 0.0,
            distance_m: None,
            elevation_gain_m: None,
            elevation_loss_m: None,
            avg_power: None,
            np_watts: None,
            intensity_factor,
            tss,
            variability_index: None,
            avg_hr: rm.avg_hr.or(act.avg_hr),
            max_hr: rm.max_hr.or(act.max_hr),
            efficiency_factor: None,
            pw_hr_decoupling: None,
            hrr_60s: None,
            time_gt_90_hrmax_s,
            avg_cadence: rm.avg_cadence_spm.or(act.avg_cadence),
            compliance_pct: None,
            power_zones: PowerZoneSeconds::default(),
            hr_zones: rm.hr_zones,
            quality_flags: QualityFlags::default(),
            ftp_snapshot: ftp,
            lthr_snapshot: lthr,
            hrmax_snapshot: hrmax,
            weight_kg_snapshot: weight_kg,
            rpe: None,
            feel: None,
            notes: String::new(),
            upload_strava: None,
            intervals: Vec::new(),
            peaks: Vec::new(),
        };
        let opts = IngestRideOptions {
            user_id: user_id.to_owned(),
            fit_bytes: Some(fit_bytes),
            skip_pmc_recompute: true,
            has_strava_override: None,
            sport: Some("running".to_owned()),
            sub_sport: parsed.and_then(|p| {
                p.sub_sport_name
                    .clone()
                    .or_else(|| p.sub_sport.map(|s| s.to_string()))
            }),
            external_provider: Some("garmin_personal".to_owned()),
            external_id: Some(act.activity_id.clone()),
            distance_m: Some(rm.distance_m).filter(|&d| d > 0.0).or(distance_m),
            elevation_gain_m: Some(rm.elevation_gain_m)
                .filter(|&e| e > 0.0)
                .or(elevation_gain_m),
            elevation_loss_m: Some(rm.elevation_loss_m)
                .filter(|&e| e > 0.0)
                .or(elevation_loss_m),
            avg_pace_s_per_km: avg_pace,
            gap_s_per_km: gap,
            pa_hr_decoupling: rm.pa_hr_decoupling,
            running_dynamics_json: None,
            threshold_pace_snapshot: threshold_pace,
            laps,
        };
        return (summary, opts, tss_source);
    }

    // Cycling / strength / other
    let cm = if !telemetry.is_empty() {
        Some(compute_ride_metrics(
            telemetry, ftp, lthr, hrmax, weight_kg, None,
        ))
    } else {
        None
    };

    let tss = cm
        .as_ref()
        .map(|m| m.tss)
        .filter(|&t| t > 0.0)
        .unwrap_or_else(|| to_fixed_dp((f64::from(duration_s) / 3600.0) * 40.0, 1));
    let tss_source = if sport == "cycling" && cm.as_ref().and_then(|m| m.intensity_factor).is_some()
    {
        "power"
    } else if cm.as_ref().is_some_and(|m| {
        let hr_cov = if m.duration_s > 0 {
            1.0 - (f64::from(m.quality_flags.hr_dropouts_s) / f64::from(m.duration_s).max(1.0))
        } else {
            0.0
        };
        hr_cov >= 0.70 && m.avg_hr.is_some() && (lthr.is_some() || hrmax.is_some())
    }) {
        "hr"
    } else {
        "duration_fallback"
    };

    let summary = RideUploadSummary {
        ride_uuid,
        name: activity_name,
        source: "external_sync".to_owned(),
        workout_id: None,
        planned_session_id: None,
        started_at: started_at.to_owned(),
        ride_day: ride_day.to_owned(),
        duration_s,
        elapsed_s,
        work_kj: cm.as_ref().map_or(0.0, |m| m.work_kj),
        distance_m: None,
        elevation_gain_m: None,
        elevation_loss_m: None,
        avg_power: cm.as_ref().and_then(|m| m.avg_power),
        np_watts: cm.as_ref().and_then(|m| m.np_watts),
        intensity_factor: cm.as_ref().and_then(|m| m.intensity_factor),
        tss,
        variability_index: cm.as_ref().and_then(|m| m.variability_index),
        avg_hr: cm.as_ref().and_then(|m| m.avg_hr).or(act.avg_hr),
        max_hr: cm.as_ref().and_then(|m| m.max_hr).or(act.max_hr),
        efficiency_factor: cm.as_ref().and_then(|m| m.efficiency_factor),
        pw_hr_decoupling: cm.as_ref().and_then(|m| m.pw_hr_decoupling),
        hrr_60s: cm.as_ref().and_then(|m| m.hrr_60s),
        time_gt_90_hrmax_s: cm.as_ref().map_or(0, |m| m.time_gt_90_hrmax_s),
        avg_cadence: cm.as_ref().and_then(|m| m.avg_cadence).or(act.avg_cadence),
        compliance_pct: None,
        power_zones: cm
            .as_ref()
            .map(|m| m.power_zones.clone())
            .unwrap_or_default(),
        hr_zones: cm.as_ref().map(|m| m.hr_zones.clone()).unwrap_or_default(),
        quality_flags: cm
            .as_ref()
            .map(|m| m.quality_flags.clone())
            .unwrap_or_default(),
        ftp_snapshot: ftp,
        lthr_snapshot: lthr,
        hrmax_snapshot: hrmax,
        weight_kg_snapshot: weight_kg,
        rpe: None,
        feel: None,
        notes: String::new(),
        upload_strava: None,
        intervals: Vec::new(),
        peaks: cm.map(|m| m.peaks).unwrap_or_default(),
    };
    let opts = IngestRideOptions {
        user_id: user_id.to_owned(),
        fit_bytes: Some(fit_bytes),
        skip_pmc_recompute: true,
        has_strava_override: None,
        sport: Some(sport.to_owned()),
        sub_sport: parsed.and_then(|p| {
            p.sub_sport_name
                .clone()
                .or_else(|| p.sub_sport.map(|s| s.to_string()))
        }),
        external_provider: Some("garmin_personal".to_owned()),
        external_id: Some(act.activity_id.clone()),
        distance_m,
        elevation_gain_m,
        elevation_loss_m,
        avg_pace_s_per_km: None,
        gap_s_per_km: None,
        pa_hr_decoupling: None,
        running_dynamics_json: None,
        threshold_pace_snapshot: None,
        laps,
    };
    (summary, opts, tss_source)
}

/// Hourly cron sweep iterating connected Garmin Personal accounts (capped for Workers Free Tier).
pub async fn sync_all_connected_garmin_users(rt: &dyn Runtime) -> Result<(), String> {
    let rows = rt
        .db_all(
            "SELECT user_id FROM provider_connections
             WHERE provider = 'garmin_personal'
             ORDER BY COALESCE(last_sync_at, '') ASC
             LIMIT ?",
            &[SqlVal::from(CRON_MAX_USERS)],
        )
        .await?;
    for r in &rows {
        let uid = row_str(r, "user_id");
        match sync_garmin_user(
            rt,
            &uid,
            GarminSyncOptions {
                days: Some(3),
                max_activities: Some(CRON_MAX_ACTIVITIES_PER_USER),
                ..Default::default()
            },
        )
        .await
        {
            Ok(result) if !result.ok => rt.log_json(
                "warn",
                "garmin cron user sync returned an error",
                json!({
                    "user_id": uid,
                    "start_date": result.start_date,
                    "end_date": result.end_date,
                    "error": result.error,
                    "rate_limited": result.rate_limited,
                }),
            ),
            Ok(_) => {}
            Err(err) => rt.log_json(
                "warn",
                "garmin cron user sync failed",
                json!({
                    "user_id": uid,
                    "error": err.detail(),
                }),
            ),
        }
    }
    Ok(())
}
