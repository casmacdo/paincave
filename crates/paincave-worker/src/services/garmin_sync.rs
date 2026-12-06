//! Orchestrated Garmin Personal API multi-sport activity & wellness sync.

use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::runtime::{
    Runtime, SqlVal, is_valid_day, local_day, normalize_timezone_name, now_iso_utc, row_opt_str,
    row_str, shift_day,
};
use crate::services::garmin_client::{
    GarminClientError, download_garmin_activity_fit, fetch_garmin_activities,
    fetch_garmin_daily_biometrics, get_valid_garmin_access_token,
    invalidate_and_refresh_garmin_access_token,
};
use crate::services::pmc_store::{
    DEFAULT_FTP_WATTS, DEFAULT_THRESHOLD_PACE_S_PER_KM, get_effective_thresholds,
    recompute_pmc_from_day,
};
use crate::services::rides_service::{
    ActivityLapInput, IngestRideOptions, ingest_ride, upsert_daily_biometrics_batch,
};
use paincave_core::fit::{NormalizedFitSport, parse_fit_records};
use paincave_core::import::archive::map_archive_sport_name;
use paincave_core::physiology::{
    RunningMetricsOptions, RunningThresholds, compute_ride_metrics, compute_running_metrics,
    js_round, to_fixed_dp,
};
use paincave_core::protocol::{PowerZoneSeconds, QualityFlags, RideUploadSummary, TelemetrySample};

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
    #[serde(skip)]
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

/// Execute an idempotent incremental or range sync for `user_id`'s Garmin Personal connection.
pub async fn sync_garmin_user(
    rt: &dyn Runtime,
    user_id: &str,
    opts: GarminSyncOptions,
) -> Result<GarminSyncResult, String> {
    let conn_row = rt
        .db_first(
            "SELECT last_sync_at FROM provider_connections WHERE user_id = ? AND provider = 'garmin_personal'",
            &[SqlVal::from(user_id)],
        )
        .await?;
    let Some(conn) = conn_row else {
        return Err("Garmin Personal API is not connected".to_owned());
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
                .map_err(|_| "Invalid start_date".to_owned())?;
            let end_date = NaiveDate::parse_from_str(e, "%Y-%m-%d")
                .map_err(|_| "Invalid end_date".to_owned())?;
            if (end_date - start_date).num_days() + 1 > 90 {
                return Err("Explicit Garmin sync date range exceeds maximum of 90 days".to_owned());
            }
            (s.clone(), e.clone(), 8usize)
        }
        (Some(_), _) | (_, Some(_)) => {
            return Err(
                "Invalid start_date or end_date (expected YYYY-MM-DD with start_date <= end_date)"
                    .to_owned(),
            );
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

    let cap = opts.max_activities.unwrap_or(default_cap).clamp(1, 50);
    let include_biometrics = opts.include_biometrics.unwrap_or(true);

    let mut access_token = match get_valid_garmin_access_token(rt, user_id).await {
        Ok(tok) => tok,
        Err(err) => {
            return Ok(build_error_result(rt, user_id, &start_day, &end_day, err).await);
        }
    };
    let mut auth_refreshed = false;

    let chunks = split_date_range_chunks(&start_day, &end_day, 28);
    let mut all_activities = Vec::new();
    for (c_start, c_end) in &chunks {
        let mut chunk_result = fetch_garmin_activities(rt, &access_token, c_start, c_end).await;
        if let Err(ref err) = chunk_result
            && err.is_auth_failed()
            && !auth_refreshed
        {
            match invalidate_and_refresh_garmin_access_token(rt, user_id).await {
                Ok(fresh_token) => {
                    auth_refreshed = true;
                    access_token = fresh_token;
                    chunk_result = fetch_garmin_activities(rt, &access_token, c_start, c_end).await;
                }
                Err(refresh_err) => {
                    return Ok(
                        build_error_result(rt, user_id, &start_day, &end_day, refresh_err).await,
                    );
                }
            }
        }
        match chunk_result {
            Ok(mut list) => all_activities.append(&mut list),
            Err(err) => {
                return Ok(build_error_result(rt, user_id, &start_day, &end_day, err).await);
            }
        }
    }

    let existing_rows = rt
        .db_all(
            "SELECT external_id FROM rides
             WHERE user_id = ? AND external_provider = 'garmin_personal' AND external_id IS NOT NULL",
            &[SqlVal::from(user_id)],
        )
        .await?;
    let existing_ids: HashSet<String> = existing_rows
        .iter()
        .map(|r| row_str(r, "external_id"))
        .collect();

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
        let mut fit_result =
            download_garmin_activity_fit(rt, &access_token, &act.activity_id).await;
        if let Err(ref err) = fit_result
            && err.is_auth_failed()
            && !auth_refreshed
        {
            match invalidate_and_refresh_garmin_access_token(rt, user_id).await {
                Ok(fresh_token) => {
                    auth_refreshed = true;
                    access_token = fresh_token;
                    fit_result =
                        download_garmin_activity_fit(rt, &access_token, &act.activity_id).await;
                }
                Err(refresh_err) => {
                    let mut err_result =
                        build_error_result(rt, user_id, &start_day, &end_day, refresh_err).await;
                    err_result.activities_found = activities_found;
                    err_result.activities_imported = imported_count;
                    err_result.activities_skipped = activities_skipped;
                    err_result.has_more = has_more;
                    err_result.remaining_activities = remaining_activities;
                    return Ok(err_result);
                }
            }
        }
        let fit_bytes = match fit_result {
            Ok(b) => b,
            Err(err) => {
                let mut pmc_recomputed_from = None;
                if let Some(ref earliest) = earliest_imported_day
                    && !opts.skip_pmc_recompute
                    && recompute_pmc_from_day(rt, user_id, earliest).await.is_ok()
                {
                    pmc_recomputed_from = Some(earliest.clone());
                }
                let mut err_result =
                    build_error_result(rt, user_id, &start_day, &end_day, err).await;
                err_result.activities_found = activities_found;
                err_result.activities_imported = imported_count;
                err_result.activities_skipped = activities_skipped;
                err_result.has_more = has_more;
                err_result.remaining_activities = remaining_activities;
                err_result.pmc_recomputed_from = pmc_recomputed_from;
                return Ok(err_result);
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
            .await?
            .unwrap_or_default();
        let ftp = thresholds
            .ftp_watts
            .unwrap_or(DEFAULT_FTP_WATTS)
            .clamp(50, 600) as u16;
        let threshold_pace = thresholds
            .threshold_pace_s_per_km
            .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);
        let lthr = thresholds.lthr_bpm.map(|v| v.clamp(100, 230) as u16);
        let hrmax = thresholds.hrmax_bpm.map(|v| v.clamp(120, 240) as u16);
        let weight_kg = thresholds.weight_kg;

        let telemetry: &[TelemetrySample] =
            parsed.as_ref().map(|p| p.samples.as_slice()).unwrap_or(&[]);

        let (summary, ingest_opts) = build_garmin_ingest_payload(
            user_id,
            &act,
            sport,
            &started_at,
            &ride_day,
            ftp,
            threshold_pace,
            lthr,
            hrmax,
            weight_kg,
            fit_bytes,
            parsed.as_ref(),
            telemetry,
        );

        let res = ingest_ride(rt, &summary, ingest_opts).await?;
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
            let mut chunk_result =
                fetch_garmin_daily_biometrics(rt, &access_token, c_start, c_end).await;
            if let Err(ref err) = chunk_result
                && err.is_auth_failed()
                && !auth_refreshed
            {
                match invalidate_and_refresh_garmin_access_token(rt, user_id).await {
                    Ok(fresh_token) => {
                        auth_refreshed = true;
                        access_token = fresh_token;
                        chunk_result =
                            fetch_garmin_daily_biometrics(rt, &access_token, c_start, c_end).await;
                    }
                    Err(refresh_err) => {
                        let mut pmc_recomputed_from = None;
                        if let Some(ref earliest) = earliest_imported_day
                            && recompute_pmc_from_day(rt, user_id, earliest).await.is_ok()
                        {
                            pmc_recomputed_from = Some(earliest.clone());
                        }
                        let mut err_result =
                            build_error_result(rt, user_id, &start_day, &end_day, refresh_err)
                                .await;
                        err_result.activities_found = activities_found;
                        err_result.activities_imported = imported_count;
                        err_result.activities_skipped = activities_skipped;
                        err_result.has_more = has_more;
                        err_result.remaining_activities = remaining_activities;
                        err_result.biometrics_upserted = bio_count;
                        err_result.pmc_recomputed_from = pmc_recomputed_from;
                        return Ok(err_result);
                    }
                }
            }
            match chunk_result {
                Ok(mut rows) => all_bio.append(&mut rows),
                Err(err) => {
                    let mut pmc_recomputed_from = None;
                    if let Some(ref earliest) = earliest_imported_day
                        && recompute_pmc_from_day(rt, user_id, earliest).await.is_ok()
                    {
                        pmc_recomputed_from = Some(earliest.clone());
                    }
                    let mut err_result =
                        build_error_result(rt, user_id, &start_day, &end_day, err).await;
                    err_result.activities_found = activities_found;
                    err_result.activities_imported = imported_count;
                    err_result.activities_skipped = activities_skipped;
                    err_result.has_more = has_more;
                    err_result.remaining_activities = remaining_activities;
                    err_result.biometrics_upserted = bio_count;
                    err_result.pmc_recomputed_from = pmc_recomputed_from;
                    return Ok(err_result);
                }
            }
        }
        bio_count = upsert_daily_biometrics_batch(rt, user_id, &all_bio).await?;
    }

    let mut pmc_recomputed_from = None;
    if !opts.skip_pmc_recompute
        && let Some(ref earliest) = earliest_imported_day
    {
        recompute_pmc_from_day(rt, user_id, earliest).await?;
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
    .await?;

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
    let candidate = if !gmt_str.trim().is_empty() {
        let s = gmt_str.trim();
        if s.contains('T') {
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
            fit_iso.unwrap_or("").to_owned()
        }
    } else {
        fit_iso.unwrap_or("").to_owned()
    };

    let utc_dt = parse_garmin_utc_timestamp(&candidate);
    let Some(utc_dt) = utc_dt else {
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
    threshold_pace: f64,
    lthr: Option<u16>,
    hrmax: Option<u16>,
    weight_kg: Option<f64>,
    fit_bytes: Vec<u8>,
    parsed: Option<&paincave_core::fit::ParsedFitRide>,
    telemetry: &[TelemetrySample],
) -> (RideUploadSummary, IngestRideOptions) {
    let ride_uuid = paincave_core::crypto::generate_uuid_v4();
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
        let rm = Some(compute_running_metrics(
            telemetry,
            &RunningThresholds {
                threshold_pace_s_per_km: Some(threshold_pace),
                lthr_bpm: lthr,
                hrmax_bpm: hrmax,
                hrrest_bpm: None,
            },
            &RunningMetricsOptions {
                session_distance_m: distance_m,
                session_duration_s: Some(duration_s),
                session_elapsed_s: Some(elapsed_s),
                session_ascent_m: elevation_gain_m,
                session_descent_m: elevation_loss_m,
                fit_laps: parsed.map(|p| p.laps.as_slice()),
            },
        ));

        if let Some(rm) = rm.as_ref() {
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
        }

        let avg_pace = rm.as_ref().and_then(|m| m.avg_pace_s_per_km).or_else(|| {
            distance_m
                .filter(|&d| d > 50.0)
                .map(|d| to_fixed_dp(f64::from(duration_s) / (d / 1000.0), 1))
        });
        let gap = rm.as_ref().and_then(|m| m.gap_s_per_km).or(avg_pace);
        let tss = rm.as_ref().map(|m| m.tss).unwrap_or_else(|| {
            let ratio = avg_pace
                .filter(|&p| p > 0.0)
                .map(|p| (threshold_pace / p).clamp(0.4, 1.35))
                .unwrap_or(0.75);
            to_fixed_dp((f64::from(duration_s) / 3600.0) * ratio * ratio * 100.0, 1)
        });
        let intensity_factor = gap
            .filter(|&p| p > 0.0 && threshold_pace > 0.0)
            .map(|p| to_fixed_dp((threshold_pace / p).min(1.5), 3));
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
            name: act.activity_name.clone(),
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
            avg_hr: rm.as_ref().and_then(|m| m.avg_hr).or(act.avg_hr),
            max_hr: rm.as_ref().and_then(|m| m.max_hr).or(act.max_hr),
            efficiency_factor: None,
            pw_hr_decoupling: None,
            hrr_60s: None,
            time_gt_90_hrmax_s,
            avg_cadence: rm
                .as_ref()
                .and_then(|m| m.avg_cadence_spm)
                .or(act.avg_cadence),
            compliance_pct: None,
            power_zones: PowerZoneSeconds::default(),
            hr_zones: rm.as_ref().map(|m| m.hr_zones.clone()).unwrap_or_default(),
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
            sport: Some("running".to_owned()),
            sub_sport: parsed.and_then(|p| {
                p.sub_sport_name
                    .clone()
                    .or_else(|| p.sub_sport.map(|s| s.to_string()))
            }),
            external_provider: Some("garmin_personal".to_owned()),
            external_id: Some(act.activity_id.clone()),
            distance_m: rm.as_ref().map(|m| m.distance_m).or(distance_m),
            elevation_gain_m: rm.as_ref().map(|m| m.elevation_gain_m).or(elevation_gain_m),
            elevation_loss_m: rm.as_ref().map(|m| m.elevation_loss_m).or(elevation_loss_m),
            avg_pace_s_per_km: avg_pace,
            gap_s_per_km: gap,
            pa_hr_decoupling: rm.as_ref().and_then(|m| m.pa_hr_decoupling),
            running_dynamics_json: None,
            threshold_pace_snapshot: Some(threshold_pace),
            laps,
        };
        return (summary, opts);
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

    let summary = RideUploadSummary {
        ride_uuid,
        name: act.activity_name.clone(),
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
    (summary, opts)
}

/// Hourly cron sweep iterating all connected Garmin Personal accounts.
pub async fn sync_all_connected_garmin_users(rt: &dyn Runtime) -> Result<(), String> {
    let rows = rt
        .db_all(
            "SELECT user_id FROM provider_connections WHERE provider = 'garmin_personal'",
            &[],
        )
        .await?;
    for r in &rows {
        let uid = row_str(r, "user_id");
        match sync_garmin_user(
            rt,
            &uid,
            GarminSyncOptions {
                days: Some(3),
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
                    "error": err,
                }),
            ),
        }
    }
    Ok(())
}
