//! Ride/activity ingestion, idempotent storage in D1 + R2, deletions, laps, and biometrics upserts.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::runtime::{
    R2PutMeta, Runtime, SqlRow, SqlVal, is_valid_day, now_iso_utc, parse_json_or, row_bool,
    row_f64, row_i64, row_opt_f64, row_opt_i64, row_opt_str, row_str,
};
use crate::services::ServiceError;
use crate::services::pmc_store::recompute_pmc_from_day;
use paincave_core::protocol::RideUploadSummary;

const D1_MAX_STATEMENTS_PER_BATCH: usize = 100;

/// Options controlling `ingest_ride`.
#[derive(Debug, Clone, Default)]
pub struct IngestRideOptions {
    pub user_id: String,
    pub fit_bytes: Option<Vec<u8>>,
    pub skip_pmc_recompute: bool,
    pub has_strava_override: Option<bool>,
    pub sport: Option<String>,
    pub sub_sport: Option<String>,
    pub external_provider: Option<String>,
    pub external_id: Option<String>,
    pub distance_m: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub gap_s_per_km: Option<f64>,
    pub pa_hr_decoupling: Option<f64>,
    pub running_dynamics_json: Option<String>,
    pub threshold_pace_snapshot: Option<f64>,
    pub laps: Vec<ActivityLapInput>,
}

/// Optional lap split input stored into `activity_laps`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActivityLapInput {
    pub lap_index: usize,
    pub duration_s: u32,
    pub distance_m: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub gap_s_per_km: Option<f64>,
    pub avg_power: Option<u16>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub avg_cadence: Option<u16>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
}

/// Output returned from `ingest_ride`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestRideResult {
    pub ride_uuid: String,
    pub idempotent: bool,
    pub r2_fit_key: String,
    pub fit_bytes: usize,
    pub strava_upload_status: String,
}

/// Daily wellness/biometrics row input for `upsert_daily_biometrics_batch`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BiometricsUpsertRow {
    pub day: String,
    pub hrv_rmssd_ms: Option<f64>,
    pub hrv_status: Option<String>,
    pub resting_hr_bpm: Option<i64>,
    pub sleep_duration_s: Option<i64>,
    pub sleep_deep_s: Option<i64>,
    pub sleep_rem_s: Option<i64>,
    pub sleep_light_s: Option<i64>,
    pub sleep_awake_s: Option<i64>,
    pub sleep_score: Option<i64>,
    pub body_battery_high: Option<i64>,
    pub body_battery_low: Option<i64>,
    pub body_battery_charged: Option<i64>,
    pub stress_avg: Option<i64>,
    pub steps: Option<i64>,
    pub spo2_avg: Option<f64>,
    pub weight_kg: Option<f64>,
    pub cycle_phase: Option<String>,
    pub raw_json: Option<String>,
    pub source: Option<String>,
}

/// Convert a DB `rides` row into its structured API/MCP JSON object.
pub fn format_ride_row(r: &SqlRow) -> Value {
    let power_zones: Value =
        parse_json_or(row_opt_str(r, "power_zones_json").as_deref(), json!({}));
    let hr_zones: Value = parse_json_or(row_opt_str(r, "hr_zones_json").as_deref(), json!({}));
    let quality_flags: Value =
        parse_json_or(row_opt_str(r, "quality_flags_json").as_deref(), json!({}));
    let running_dynamics: Value = parse_json_or(
        row_opt_str(r, "running_dynamics_json").as_deref(),
        json!({}),
    );

    let mut m = serde_json::Map::with_capacity(52);
    m.insert("ride_uuid".to_owned(), json!(row_str(r, "ride_uuid")));
    m.insert("user_id".to_owned(), json!(row_str(r, "user_id")));
    m.insert(
        "sport".to_owned(),
        json!(row_opt_str(r, "sport").unwrap_or_else(|| "cycling".to_owned())),
    );
    m.insert("sub_sport".to_owned(), json!(row_opt_str(r, "sub_sport")));
    m.insert(
        "external_provider".to_owned(),
        json!(row_opt_str(r, "external_provider")),
    );
    m.insert(
        "external_id".to_owned(),
        json!(row_opt_str(r, "external_id")),
    );
    m.insert("name".to_owned(), json!(row_str(r, "name")));
    m.insert("source".to_owned(), json!(row_str(r, "source")));
    m.insert("workout_id".to_owned(), json!(row_opt_str(r, "workout_id")));
    m.insert("started_at".to_owned(), json!(row_str(r, "started_at")));
    m.insert("ride_day".to_owned(), json!(row_str(r, "ride_day")));
    m.insert("r2_fit_key".to_owned(), json!(row_str(r, "r2_fit_key")));
    m.insert("fit_bytes".to_owned(), json!(row_i64(r, "fit_bytes")));
    m.insert("duration_s".to_owned(), json!(row_i64(r, "duration_s")));
    m.insert("elapsed_s".to_owned(), json!(row_i64(r, "elapsed_s")));
    m.insert("work_kj".to_owned(), json!(row_f64(r, "work_kj")));
    m.insert("distance_m".to_owned(), json!(row_opt_f64(r, "distance_m")));
    m.insert(
        "elevation_gain_m".to_owned(),
        json!(row_opt_f64(r, "elevation_gain_m")),
    );
    m.insert(
        "elevation_loss_m".to_owned(),
        json!(row_opt_f64(r, "elevation_loss_m")),
    );
    m.insert(
        "avg_pace_s_per_km".to_owned(),
        json!(row_opt_f64(r, "avg_pace_s_per_km")),
    );
    m.insert(
        "gap_s_per_km".to_owned(),
        json!(row_opt_f64(r, "gap_s_per_km")),
    );
    m.insert(
        "pa_hr_decoupling".to_owned(),
        json!(row_opt_f64(r, "pa_hr_decoupling")),
    );
    m.insert("running_dynamics".to_owned(), running_dynamics);
    m.insert("avg_power".to_owned(), json!(row_opt_i64(r, "avg_power")));
    m.insert("np_watts".to_owned(), json!(row_opt_i64(r, "np_watts")));
    m.insert(
        "intensity_factor".to_owned(),
        json!(row_opt_f64(r, "intensity_factor")),
    );
    m.insert("tss".to_owned(), json!(row_f64(r, "tss")));
    m.insert(
        "tss_source".to_owned(),
        json!(row_opt_str(r, "tss_source").unwrap_or_else(|| "duration_fallback".to_owned())),
    );
    m.insert(
        "variability_index".to_owned(),
        json!(row_opt_f64(r, "variability_index")),
    );
    m.insert("avg_hr".to_owned(), json!(row_opt_i64(r, "avg_hr")));
    m.insert("max_hr".to_owned(), json!(row_opt_i64(r, "max_hr")));
    m.insert(
        "efficiency_factor".to_owned(),
        json!(row_opt_f64(r, "efficiency_factor")),
    );
    m.insert(
        "pw_hr_decoupling".to_owned(),
        json!(row_opt_f64(r, "pw_hr_decoupling")),
    );
    m.insert("hrr_60s".to_owned(), json!(row_opt_i64(r, "hrr_60s")));
    m.insert(
        "time_gt_90_hrmax_s".to_owned(),
        json!(row_i64(r, "time_gt_90_hrmax_s")),
    );
    m.insert(
        "avg_cadence".to_owned(),
        json!(row_opt_i64(r, "avg_cadence")),
    );
    m.insert(
        "compliance_pct".to_owned(),
        json!(row_opt_f64(r, "compliance_pct")),
    );
    m.insert("power_zones".to_owned(), power_zones);
    m.insert("hr_zones".to_owned(), hr_zones);
    m.insert("quality_flags".to_owned(), quality_flags);
    m.insert("ftp_snapshot".to_owned(), json!(row_i64(r, "ftp_snapshot")));
    m.insert(
        "threshold_pace_snapshot".to_owned(),
        json!(row_opt_f64(r, "threshold_pace_snapshot")),
    );
    m.insert(
        "lthr_snapshot".to_owned(),
        json!(row_opt_i64(r, "lthr_snapshot")),
    );
    m.insert(
        "hrmax_snapshot".to_owned(),
        json!(row_opt_i64(r, "hrmax_snapshot")),
    );
    m.insert(
        "weight_kg_snapshot".to_owned(),
        json!(row_opt_f64(r, "weight_kg_snapshot")),
    );
    m.insert("rpe".to_owned(), json!(row_opt_i64(r, "rpe")));
    m.insert("feel".to_owned(), json!(row_opt_i64(r, "feel")));
    m.insert("notes".to_owned(), json!(row_str(r, "notes")));
    m.insert(
        "strava_upload_status".to_owned(),
        json!(row_str(r, "strava_upload_status")),
    );
    m.insert(
        "strava_upload_id".to_owned(),
        json!(row_opt_str(r, "strava_upload_id")),
    );
    m.insert(
        "strava_activity_id".to_owned(),
        json!(row_opt_str(r, "strava_activity_id")),
    );
    m.insert(
        "strava_error".to_owned(),
        json!(row_opt_str(r, "strava_error")),
    );
    m.insert("created_at".to_owned(), json!(row_str(r, "created_at")));
    m.insert("updated_at".to_owned(), json!(row_str(r, "updated_at")));
    Value::Object(m)
}

/// Compact activity projection for list tools.
pub fn format_ride_summary_row(r: &SqlRow) -> Value {
    json!({
        "ride_uuid": row_str(r, "ride_uuid"),
        "name": row_str(r, "name"),
        "sport": row_opt_str(r, "sport").unwrap_or_else(|| "cycling".to_owned()),
        "sub_sport": row_opt_str(r, "sub_sport"),
        "source": row_str(r, "source"),
        "workout_id": row_opt_str(r, "workout_id"),
        "started_at": row_str(r, "started_at"),
        "ride_day": row_str(r, "ride_day"),
        "duration_s": row_i64(r, "duration_s"),
        "elapsed_s": row_i64(r, "elapsed_s"),
        "distance_m": row_opt_f64(r, "distance_m"),
        "elevation_gain_m": row_opt_f64(r, "elevation_gain_m"),
        "elevation_loss_m": row_opt_f64(r, "elevation_loss_m"),
        "avg_pace_s_per_km": row_opt_f64(r, "avg_pace_s_per_km"),
        "gap_s_per_km": row_opt_f64(r, "gap_s_per_km"),
        "avg_power": row_opt_i64(r, "avg_power"),
        "np_watts": row_opt_i64(r, "np_watts"),
        "tss": row_f64(r, "tss"),
        "tss_source": row_opt_str(r, "tss_source").unwrap_or_else(|| "duration_fallback".to_owned()),
        "avg_hr": row_opt_i64(r, "avg_hr"),
        "max_hr": row_opt_i64(r, "max_hr"),
        "rpe": row_opt_i64(r, "rpe"),
        "feel": row_opt_i64(r, "feel"),
    })
}

/// Build the user-scoped R2 key `users/{user_id}/fits/{YYYY}/{MM}/{ride_uuid}.fit`.
pub fn build_r2_fit_key(user_id: &str, ride_day: &str, ride_uuid: &str) -> String {
    let yyyy = ride_day.get(0..4).unwrap_or("1970");
    let mm = ride_day.get(5..7).unwrap_or("01");
    format!("users/{user_id}/fits/{yyyy}/{mm}/{ride_uuid}.fit")
}

fn infer_tss_source(
    summary: &RideUploadSummary,
    sport: &str,
    opts: &IngestRideOptions,
) -> &'static str {
    // Power-based TSS needs NP and an FTP-derived IF; NP alone falls through to HR/duration.
    if matches!(sport, "cycling")
        && summary.np_watts.is_some()
        && summary.avg_power.is_some()
        && summary.intensity_factor.is_some()
    {
        return "power";
    }
    if matches!(sport, "running")
        && opts.threshold_pace_snapshot.is_some()
        && opts.gap_s_per_km.or(opts.avg_pace_s_per_km).is_some()
    {
        return "pace";
    }
    let hr_coverage = if summary.duration_s > 0 {
        1.0 - (f64::from(summary.quality_flags.hr_dropouts_s)
            / f64::from(summary.duration_s).max(1.0))
    } else {
        0.0
    };
    if hr_coverage >= 0.70
        && summary.avg_hr.is_some()
        && (summary.lthr_snapshot.is_some() || summary.hrmax_snapshot.is_some())
    {
        return "hr";
    }
    "duration_fallback"
}

const TSS_SOURCES: [&str; 5] = ["power", "pace", "hr", "duration_fallback", "manual"];

fn ride_result_from_row(row: &SqlRow) -> IngestRideResult {
    IngestRideResult {
        ride_uuid: row_str(row, "ride_uuid"),
        idempotent: true,
        r2_fit_key: row_str(row, "r2_fit_key"),
        fit_bytes: row_i64(row, "fit_bytes").max(0) as usize,
        strava_upload_status: row_str(row, "strava_upload_status"),
    }
}

/// Look up an already-ingested ride by `ride_uuid` (owner-checked) or by external identity.
async fn find_existing_ride(
    rt: &dyn Runtime,
    user_id: &str,
    summary: &RideUploadSummary,
    opts: &IngestRideOptions,
) -> Result<Option<IngestRideResult>, ServiceError> {
    if let Some(existing) = rt
        .db_first(
            "SELECT ride_uuid, user_id, r2_fit_key, fit_bytes, strava_upload_status
             FROM rides WHERE ride_uuid = ?",
            &[SqlVal::from(summary.ride_uuid.as_str())],
        )
        .await
        .map_err(ServiceError::Internal)?
    {
        if row_str(&existing, "user_id") != user_id {
            return Err(ServiceError::Conflict(
                "Ride UUID belongs to another account".to_owned(),
            ));
        }
        return Ok(Some(ride_result_from_row(&existing)));
    }

    if let (Some(ext_prov), Some(ext_id)) = (
        opts.external_provider.as_deref().filter(|s| !s.is_empty()),
        opts.external_id.as_deref().filter(|s| !s.is_empty()),
    ) && let Some(dup) = rt
        .db_first(
            "SELECT ride_uuid, r2_fit_key, fit_bytes, strava_upload_status
             FROM rides
             WHERE user_id = ? AND external_provider = ? AND external_id = ?",
            &[
                SqlVal::from(user_id),
                SqlVal::from(ext_prov),
                SqlVal::from(ext_id),
            ],
        )
        .await
        .map_err(ServiceError::Internal)?
    {
        return Ok(Some(ride_result_from_row(&dup)));
    }
    Ok(None)
}

/// Child-row inserts (`ride_intervals`, `ride_peaks`, `activity_laps`) that are safe to replay:
/// `INSERT OR IGNORE` plus an ownership guard on the parent ride.
fn child_row_statements(
    user_id: &str,
    summary: &RideUploadSummary,
    laps: &[ActivityLapInput],
) -> Vec<(String, Vec<SqlVal>)> {
    const OWNED: &str = "WHERE EXISTS (SELECT 1 FROM rides WHERE ride_uuid = ? AND user_id = ?)";
    let owner = || {
        [
            SqlVal::from(summary.ride_uuid.as_str()),
            SqlVal::from(user_id),
        ]
    };
    let mut stmts: Vec<(String, Vec<SqlVal>)> = Vec::new();

    for iv in &summary.intervals {
        let mode_str = serde_json::to_value(iv.mode)
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "erg".to_owned());
        let status_str = serde_json::to_value(iv.status)
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "completed".to_owned());
        let mut params = vec![
            SqlVal::from(summary.ride_uuid.as_str()),
            SqlVal::from(iv.step_index),
            SqlVal::from(iv.label.as_str()),
            SqlVal::from(mode_str),
            SqlVal::from(iv.is_work_interval),
            SqlVal::from(i64::from(iv.planned_duration_s)),
            SqlVal::from(i64::from(iv.actual_duration_s)),
            SqlVal::from(iv.target_watts.map(i64::from)),
            SqlVal::from(iv.actual_avg_watts.map(i64::from)),
            SqlVal::from(iv.pct_of_target),
            SqlVal::from(iv.avg_hr.map(i64::from)),
            SqlVal::from(iv.max_hr.map(i64::from)),
            SqlVal::from(iv.hr_drift_bpm.map(i64::from)),
            SqlVal::from(iv.avg_cadence.map(i64::from)),
            SqlVal::from(i64::from(iv.erg_bias_pct)),
            SqlVal::from(status_str),
        ];
        params.extend(owner());
        stmts.push((
            format!(
                "INSERT OR IGNORE INTO ride_intervals (
                   ride_uuid, step_index, label, mode, is_work_interval,
                   planned_duration_s, actual_duration_s, target_watts, actual_avg_watts,
                   pct_of_target, avg_hr, max_hr, hr_drift_bpm, avg_cadence, erg_bias_pct, status
                 ) SELECT ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ? {OWNED}"
            ),
            params,
        ));
    }

    for pk in &summary.peaks {
        let mut params = vec![
            SqlVal::from(summary.ride_uuid.as_str()),
            SqlVal::from(i64::from(pk.duration_s)),
            SqlVal::from(i64::from(pk.watts)),
            SqlVal::from(pk.w_per_kg),
        ];
        params.extend(owner());
        stmts.push((
            format!(
                "INSERT OR IGNORE INTO ride_peaks (ride_uuid, duration_s, watts, w_per_kg)
                 SELECT ?, ?, ?, ? {OWNED}"
            ),
            params,
        ));
    }

    for lap in laps {
        let mut params = vec![
            SqlVal::from(user_id),
            SqlVal::from(summary.ride_uuid.as_str()),
            SqlVal::from(lap.lap_index),
            SqlVal::from(i64::from(lap.duration_s)),
            SqlVal::from(lap.distance_m),
            SqlVal::from(lap.avg_pace_s_per_km),
            SqlVal::from(lap.gap_s_per_km),
            SqlVal::from(lap.avg_power.map(i64::from)),
            SqlVal::from(lap.avg_hr.map(i64::from)),
            SqlVal::from(lap.max_hr.map(i64::from)),
            SqlVal::from(lap.avg_cadence.map(i64::from)),
            SqlVal::from(lap.elevation_gain_m),
            SqlVal::from(lap.elevation_loss_m),
        ];
        params.extend(owner());
        stmts.push((
            format!(
                "INSERT OR IGNORE INTO activity_laps (
                   user_id, ride_uuid, lap_index, duration_s, distance_m,
                   avg_pace_s_per_km, gap_s_per_km, avg_power, avg_hr, max_hr,
                   avg_cadence, elevation_gain_m, elevation_loss_m
                 ) SELECT ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ? {OWNED}"
            ),
            params,
        ));
    }
    stmts
}

/// Re-insert missing child rows for a previously ingested ride whose first attempt was interrupted.
/// Returns `true` if any repair statements were executed.
async fn repair_child_rows(
    rt: &dyn Runtime,
    user_id: &str,
    summary: &RideUploadSummary,
    laps: &[ActivityLapInput],
) -> Result<bool, ServiceError> {
    let Some(counts) = rt
        .db_first(
            "SELECT
               (SELECT COUNT(*) FROM ride_intervals WHERE ride_uuid = r.ride_uuid) AS n_intervals,
               (SELECT COUNT(*) FROM ride_peaks WHERE ride_uuid = r.ride_uuid) AS n_peaks,
               (SELECT COUNT(*) FROM activity_laps WHERE ride_uuid = r.ride_uuid AND user_id = r.user_id) AS n_laps
             FROM rides r WHERE r.ride_uuid = ? AND r.user_id = ?",
            &[
                SqlVal::from(summary.ride_uuid.as_str()),
                SqlVal::from(user_id),
            ],
        )
        .await
        .map_err(ServiceError::Internal)?
    else {
        return Ok(false);
    };
    let complete = row_i64(&counts, "n_intervals") >= summary.intervals.len() as i64
        && row_i64(&counts, "n_peaks") >= summary.peaks.len() as i64
        && row_i64(&counts, "n_laps") >= laps.len() as i64;
    if complete {
        return Ok(false);
    }
    for chunk in child_row_statements(user_id, summary, laps).chunks(D1_MAX_STATEMENTS_PER_BATCH) {
        rt.db_batch(chunk.to_vec())
            .await
            .map_err(ServiceError::Internal)?;
    }
    Ok(true)
}

/// Idempotently ingest a completed cycling/running/multi-sport activity into D1 + R2 and recompute PMC.
pub async fn ingest_ride(
    rt: &dyn Runtime,
    summary: &RideUploadSummary,
    opts: IngestRideOptions,
) -> Result<IngestRideResult, ServiceError> {
    ingest_ride_with_tss_source(rt, summary, opts, None).await
}

/// Like `ingest_ride`, but records an explicit TSS provenance (`power`/`pace`/`hr`/`duration_fallback`/`manual`)
/// computed by the caller instead of inferring it from the summary.
///
/// The parent ride row and its child rows are written in one D1 batch (atomic for up to 100
/// statements); child rows use `INSERT OR IGNORE` so a retry of an interrupted ingest repairs them.
pub async fn ingest_ride_with_tss_source(
    rt: &dyn Runtime,
    summary: &RideUploadSummary,
    opts: IngestRideOptions,
    explicit_tss_source: Option<&str>,
) -> Result<IngestRideResult, ServiceError> {
    summary.validate().map_err(ServiceError::Validation)?;
    let user_id = opts.user_id.as_str();

    // 1/2. Idempotency by ride_uuid (with cross-user guard) and by external identity
    if let Some(existing) = find_existing_ride(rt, user_id, summary, &opts).await? {
        if existing.ride_uuid == summary.ride_uuid {
            let repaired = repair_child_rows(rt, user_id, summary, &opts.laps).await?;
            if repaired {
                if let Some(ps_id) = summary
                    .planned_session_id
                    .as_deref()
                    .filter(|s| !s.is_empty())
                {
                    let now = now_iso_utc(rt);
                    let _ = rt
                        .db_run(
                            "UPDATE planned_sessions
                             SET status = 'completed', completed_ride_uuid = ?, updated_at = ?
                             WHERE id = ? AND user_id = ?",
                            &[
                                SqlVal::from(summary.ride_uuid.as_str()),
                                SqlVal::from(now),
                                SqlVal::from(ps_id),
                                SqlVal::from(user_id),
                            ],
                        )
                        .await;
                }
                if !opts.skip_pmc_recompute {
                    recompute_pmc_from_day(rt, user_id, &summary.ride_day)
                        .await
                        .map_err(ServiceError::Internal)?;
                }
            }
        }
        return Ok(existing);
    }

    // 3. Sanitize optional foreign keys and check Strava connection BEFORE touching R2
    let valid_workout_id = match summary.workout_id.as_deref() {
        Some(wid) if !wid.is_empty() => rt
            .db_first(
                "SELECT id FROM workouts WHERE id = ? AND user_id = ?",
                &[SqlVal::from(wid), SqlVal::from(user_id)],
            )
            .await
            .map_err(ServiceError::Internal)?
            .map(|_| wid.to_owned()),
        _ => None,
    };

    let valid_planned_session_id = match summary.planned_session_id.as_deref() {
        Some(psid) if !psid.is_empty() => rt
            .db_first(
                "SELECT id FROM planned_sessions WHERE id = ? AND user_id = ?",
                &[SqlVal::from(psid), SqlVal::from(user_id)],
            )
            .await
            .map_err(ServiceError::Internal)?
            .map(|_| psid.to_owned()),
        _ => None,
    };

    let has_strava = match opts.has_strava_override {
        Some(val) => val,
        None => rt
            .db_first(
                "SELECT user_id FROM provider_connections WHERE user_id = ? AND provider = 'strava'",
                &[SqlVal::from(user_id)],
            )
            .await
            .map_err(ServiceError::Internal)?
            .is_some(),
    };

    // 4. Upload FIT bytes to R2 if supplied
    let fit_vec = opts.fit_bytes.as_ref().cloned().unwrap_or_default();
    let fit_len = fit_vec.len();
    let r2_fit_key = if fit_len > 0 {
        build_r2_fit_key(user_id, &summary.ride_day, &summary.ride_uuid)
    } else {
        String::new()
    };
    let sport = opts.sport.as_deref().unwrap_or("cycling").to_owned();

    if fit_len > 0 {
        rt.r2_put(
            &r2_fit_key,
            fit_vec,
            R2PutMeta {
                content_type: Some("application/vnd.ant.fit".to_owned()),
                custom: vec![
                    ("user_id".to_owned(), user_id.to_owned()),
                    ("ride_uuid".to_owned(), summary.ride_uuid.clone()),
                    ("ride_day".to_owned(), summary.ride_day.clone()),
                    ("source".to_owned(), summary.source.as_str().to_owned()),
                    ("sport".to_owned(), sport.clone()),
                ],
            },
        )
        .await
        .map_err(ServiceError::Internal)?;
    }

    // 5. Determine initial Strava outbound upload status
    let strava_status = if !has_strava {
        "not_connected"
    } else if fit_len > 0 && summary.source.as_str() == "indoor_bridge" {
        "pending"
    } else {
        "skipped"
    };

    let now = now_iso_utc(rt);
    let pz_json = serde_json::to_string(&summary.power_zones).unwrap_or_else(|_| "{}".to_owned());
    let hrz_json = serde_json::to_string(&summary.hr_zones).unwrap_or_else(|_| "{}".to_owned());
    let qf_json = serde_json::to_string(&summary.quality_flags).unwrap_or_else(|_| "{}".to_owned());
    let tss_source = explicit_tss_source
        .and_then(|t| TSS_SOURCES.iter().copied().find(|k| *k == t))
        .unwrap_or_else(|| infer_tss_source(summary, sport.as_str(), &opts));
    let dyn_json = opts
        .running_dynamics_json
        .clone()
        .unwrap_or_else(|| "{}".to_owned());

    let mut stmts: Vec<(String, Vec<SqlVal>)> = Vec::new();
    stmts.push((
        "INSERT INTO rides (
           ride_uuid, user_id, sport, sub_sport, external_provider, external_id,
           name, source, workout_id, started_at, ride_day, r2_fit_key, fit_bytes,
           duration_s, elapsed_s, work_kj, distance_m, elevation_gain_m, elevation_loss_m,
           avg_pace_s_per_km, gap_s_per_km, pa_hr_decoupling, running_dynamics_json,
           avg_power, np_watts, intensity_factor, tss, tss_source, variability_index,
           avg_hr, max_hr, efficiency_factor, pw_hr_decoupling, hrr_60s,
           time_gt_90_hrmax_s, avg_cadence, compliance_pct,
           power_zones_json, hr_zones_json, quality_flags_json,
           ftp_snapshot, threshold_pace_snapshot, lthr_snapshot, hrmax_snapshot, weight_kg_snapshot,
           rpe, feel, notes, strava_upload_status, created_at, updated_at
         ) VALUES (
           ?, ?, ?, ?, ?, ?,
           ?, ?, ?, ?, ?, ?, ?,
           ?, ?, ?, ?, ?, ?,
           ?, ?, ?, ?,
           ?, ?, ?, ?, ?, ?,
           ?, ?, ?, ?, ?,
           ?, ?, ?,
           ?, ?, ?,
           ?, ?, ?, ?, ?,
           ?, ?, ?, ?, ?, ?
         )"
        .to_owned(),
        vec![
            SqlVal::from(summary.ride_uuid.as_str()),
            SqlVal::from(user_id),
            SqlVal::from(sport.as_str()),
            SqlVal::from(opts.sub_sport.as_deref()),
            SqlVal::from(opts.external_provider.as_deref()),
            SqlVal::from(opts.external_id.as_deref()),
            SqlVal::from(summary.name.as_str()),
            SqlVal::from(summary.source.as_str()),
            SqlVal::from(valid_workout_id.as_deref()),
            SqlVal::from(summary.started_at.as_str()),
            SqlVal::from(summary.ride_day.as_str()),
            SqlVal::from(r2_fit_key.as_str()),
            SqlVal::from(fit_len),
            SqlVal::from(i64::from(summary.duration_s)),
            SqlVal::from(i64::from(summary.elapsed_s)),
            SqlVal::from(summary.work_kj),
            SqlVal::from(opts.distance_m),
            SqlVal::from(opts.elevation_gain_m),
            SqlVal::from(opts.elevation_loss_m),
            SqlVal::from(opts.avg_pace_s_per_km),
            SqlVal::from(opts.gap_s_per_km),
            SqlVal::from(opts.pa_hr_decoupling),
            SqlVal::from(dyn_json),
            SqlVal::from(summary.avg_power.map(i64::from)),
            SqlVal::from(summary.np_watts.map(i64::from)),
            SqlVal::from(summary.intensity_factor),
            SqlVal::from(summary.tss),
            SqlVal::from(tss_source),
            SqlVal::from(summary.variability_index),
            SqlVal::from(summary.avg_hr.map(i64::from)),
            SqlVal::from(summary.max_hr.map(i64::from)),
            SqlVal::from(summary.efficiency_factor),
            SqlVal::from(summary.pw_hr_decoupling),
            SqlVal::from(summary.hrr_60s.map(i64::from)),
            SqlVal::from(i64::from(summary.time_gt_90_hrmax_s)),
            SqlVal::from(summary.avg_cadence.map(i64::from)),
            SqlVal::from(summary.compliance_pct),
            SqlVal::from(pz_json),
            SqlVal::from(hrz_json),
            SqlVal::from(qf_json),
            SqlVal::from(i64::from(summary.ftp_snapshot)),
            SqlVal::from(opts.threshold_pace_snapshot),
            SqlVal::from(summary.lthr_snapshot.map(i64::from)),
            SqlVal::from(summary.hrmax_snapshot.map(i64::from)),
            SqlVal::from(summary.weight_kg_snapshot),
            SqlVal::from(summary.rpe.map(i64::from)),
            SqlVal::from(summary.feel.map(i64::from)),
            SqlVal::from(summary.notes.as_str()),
            SqlVal::from(strava_status),
            SqlVal::from(now.as_str()),
            SqlVal::from(now.as_str()),
        ],
    ));

    stmts.extend(child_row_statements(user_id, summary, &opts.laps));

    if let Some(ref ps_id) = valid_planned_session_id {
        stmts.push((
            "UPDATE planned_sessions
             SET status = 'completed', completed_ride_uuid = ?, updated_at = ?
             WHERE id = ? AND user_id = ?"
                .to_owned(),
            vec![
                SqlVal::from(summary.ride_uuid.as_str()),
                SqlVal::from(now.as_str()),
                SqlVal::from(ps_id.as_str()),
                SqlVal::from(user_id),
            ],
        ));
    }

    let mut parent_written = false;
    let mut write_result: Result<(), String> = Ok(());
    for chunk in stmts.chunks(D1_MAX_STATEMENTS_PER_BATCH) {
        if let Err(e) = rt.db_batch(chunk.to_vec()).await {
            write_result = Err(e);
            break;
        }
        parent_written = true;
    }

    if let Err(err) = write_result {
        // A later chunk failed after the parent landed: remove it (children cascade) so a retry starts clean.
        if parent_written {
            let _ = rt
                .db_batch(vec![(
                    "DELETE FROM rides WHERE ride_uuid = ? AND user_id = ?".to_owned(),
                    vec![
                        SqlVal::from(summary.ride_uuid.as_str()),
                        SqlVal::from(user_id),
                    ],
                )])
                .await;
        }
        // A concurrent request may have won a unique-constraint race; treat same-user as idempotent,
        // but propagate cross-account conflicts as 409.
        let winner = find_existing_ride(rt, user_id, summary, &opts).await;
        let keep_r2 = matches!(&winner, Ok(Some(w)) if w.r2_fit_key == r2_fit_key);
        if fit_len > 0
            && !keep_r2
            && let Err(del_err) = rt.r2_delete(&r2_fit_key).await
        {
            rt.log_json(
                "warn",
                "Failed to clean up orphaned R2 FIT object after ingest error",
                json!({ "r2_fit_key": r2_fit_key, "error": del_err }),
            );
        }
        return match winner {
            Ok(Some(existing)) => Ok(existing),
            Err(ServiceError::Conflict(msg)) => Err(ServiceError::Conflict(msg)),
            _ => Err(ServiceError::Internal(err)),
        };
    }

    if !opts.skip_pmc_recompute {
        recompute_pmc_from_day(rt, user_id, &summary.ride_day)
            .await
            .map_err(ServiceError::Internal)?;
    }

    Ok(IngestRideResult {
        ride_uuid: summary.ride_uuid.clone(),
        idempotent: false,
        r2_fit_key,
        fit_bytes: fit_len,
        strava_upload_status: strava_status.to_owned(),
    })
}

/// Delete a ride owned by `user_id` from D1 and R2, reset linked planned sessions, and recompute PMC.
pub async fn delete_ride(rt: &dyn Runtime, user_id: &str, ride_uuid: &str) -> Result<bool, String> {
    let Some(row) = rt
        .db_first(
            "SELECT ride_day, r2_fit_key, fit_bytes FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(user_id)],
        )
        .await?
    else {
        return Ok(false);
    };

    let ride_day = row_str(&row, "ride_day");
    let r2_fit_key = row_str(&row, "r2_fit_key");
    let fit_bytes = row_i64(&row, "fit_bytes");
    let now = now_iso_utc(rt);

    rt.db_batch(vec![
        (
            "UPDATE planned_sessions
             SET status = 'planned', completed_ride_uuid = NULL, updated_at = ?
             WHERE completed_ride_uuid = ? AND user_id = ?"
                .to_owned(),
            vec![
                SqlVal::from(now),
                SqlVal::from(ride_uuid),
                SqlVal::from(user_id),
            ],
        ),
        (
            "DELETE FROM rides WHERE ride_uuid = ? AND user_id = ?".to_owned(),
            vec![SqlVal::from(ride_uuid), SqlVal::from(user_id)],
        ),
    ])
    .await?;

    if fit_bytes > 0
        && !r2_fit_key.is_empty()
        && let Err(err) = rt.r2_delete(&r2_fit_key).await
    {
        rt.log_json(
            "warn",
            "Failed to delete R2 FIT object during ride removal",
            json!({ "ride_uuid": ride_uuid, "r2_fit_key": r2_fit_key, "error": err }),
        );
    }

    recompute_pmc_from_day(rt, user_id, &ride_day).await?;
    Ok(true)
}

/// Format a DB `ride_intervals` row.
pub fn format_interval_row(r: &SqlRow) -> Value {
    json!({
        "id": row_i64(r, "id"),
        "ride_uuid": row_str(r, "ride_uuid"),
        "step_index": row_i64(r, "step_index"),
        "label": row_str(r, "label"),
        "mode": row_str(r, "mode"),
        "is_work_interval": row_bool(r, "is_work_interval"),
        "planned_duration_s": row_i64(r, "planned_duration_s"),
        "actual_duration_s": row_i64(r, "actual_duration_s"),
        "target_watts": row_opt_i64(r, "target_watts"),
        "actual_avg_watts": row_opt_i64(r, "actual_avg_watts"),
        "pct_of_target": row_opt_f64(r, "pct_of_target"),
        "avg_hr": row_opt_i64(r, "avg_hr"),
        "max_hr": row_opt_i64(r, "max_hr"),
        "hr_drift_bpm": row_opt_i64(r, "hr_drift_bpm"),
        "avg_cadence": row_opt_i64(r, "avg_cadence"),
        "erg_bias_pct": row_i64(r, "erg_bias_pct"),
        "status": row_str(r, "status"),
    })
}

/// Maximum stored size of a biometrics `raw_json` payload.
pub const MAX_BIOMETRICS_RAW_JSON_BYTES: usize = 32 * 1024;

/// Reject rows whose `day` is not a valid `YYYY-MM-DD` calendar date.
pub fn validate_biometrics_rows(rows: &[BiometricsUpsertRow]) -> Result<(), String> {
    for (idx, row) in rows.iter().enumerate() {
        if !is_valid_day(&row.day) {
            return Err(format!(
                "Invalid biometrics day at index {idx}: {:?}",
                row.day.chars().take(32).collect::<String>()
            ));
        }
    }
    Ok(())
}

/// Upsert daily biometrics rows (`COALESCE(excluded.col, daily_biometrics.col)`) in safe D1 batches.
///
/// Rows with invalid days are rejected before any write; physiologically impossible values are
/// dropped to NULL, oversized `raw_json` is discarded, and `source` only changes when the row
/// carries at least one biometric metric.
pub async fn upsert_daily_biometrics_batch(
    rt: &dyn Runtime,
    user_id: &str,
    rows: &[BiometricsUpsertRow],
) -> Result<usize, String> {
    if rows.is_empty() {
        return Ok(0);
    }
    validate_biometrics_rows(rows)?;
    let now = now_iso_utc(rt);
    let mut upserted = 0usize;

    for chunk in rows.chunks(D1_MAX_STATEMENTS_PER_BATCH) {
        let mut stmts = Vec::with_capacity(chunk.len());
        for row in chunk {
            let source = row.source.as_deref().unwrap_or("garmin_personal");
            let raw_json = row
                .raw_json
                .as_deref()
                .filter(|j| j.len() <= MAX_BIOMETRICS_RAW_JSON_BYTES)
                .unwrap_or("{}");
            let resting_hr_bpm = row.resting_hr_bpm.filter(|&hr| (35..=110).contains(&hr));
            let hrv_rmssd_ms = row.hrv_rmssd_ms.filter(|v| (1.0..=300.0).contains(v));
            let sleep_score = row.sleep_score.filter(|v| (0..=100).contains(v));
            let spo2_avg = row.spo2_avg.filter(|v| (70.0..=100.0).contains(v));
            let weight_kg = row.weight_kg.filter(|v| (25.0..=300.0).contains(v));
            let has_metrics = hrv_rmssd_ms.is_some()
                || row.hrv_status.is_some()
                || resting_hr_bpm.is_some()
                || sleep_score.is_some()
                || spo2_avg.is_some()
                || weight_kg.is_some()
                || row.cycle_phase.is_some()
                || [
                    row.sleep_duration_s,
                    row.sleep_deep_s,
                    row.sleep_rem_s,
                    row.sleep_light_s,
                    row.sleep_awake_s,
                    row.body_battery_high,
                    row.body_battery_low,
                    row.body_battery_charged,
                    row.stress_avg,
                    row.steps,
                ]
                .iter()
                .any(Option::is_some);
            stmts.push((
                "INSERT INTO daily_biometrics (
                   user_id, day, hrv_rmssd_ms, hrv_status, resting_hr_bpm,
                   sleep_duration_s, sleep_deep_s, sleep_rem_s, sleep_light_s, sleep_awake_s,
                   sleep_score, body_battery_high, body_battery_low, body_battery_charged,
                   stress_avg, steps, spo2_avg, weight_kg, cycle_phase, raw_json, source, updated_at
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(user_id, day) DO UPDATE SET
                   hrv_rmssd_ms = CASE
                     WHEN daily_biometrics.source = 'polar_h10'
                          AND excluded.source = 'garmin_personal'
                          AND daily_biometrics.hrv_rmssd_ms IS NOT NULL
                     THEN daily_biometrics.hrv_rmssd_ms
                     ELSE COALESCE(excluded.hrv_rmssd_ms, daily_biometrics.hrv_rmssd_ms)
                   END,
                   hrv_status = CASE
                     WHEN daily_biometrics.source = 'polar_h10'
                          AND excluded.source = 'garmin_personal'
                          AND daily_biometrics.hrv_rmssd_ms IS NOT NULL
                     THEN daily_biometrics.hrv_status
                     ELSE COALESCE(excluded.hrv_status, daily_biometrics.hrv_status)
                   END,
                   resting_hr_bpm = CASE
                     WHEN daily_biometrics.source = 'polar_h10'
                          AND excluded.source = 'garmin_personal'
                          AND daily_biometrics.resting_hr_bpm IS NOT NULL
                     THEN daily_biometrics.resting_hr_bpm
                     ELSE COALESCE(excluded.resting_hr_bpm, daily_biometrics.resting_hr_bpm)
                   END,
                   sleep_duration_s = COALESCE(excluded.sleep_duration_s, daily_biometrics.sleep_duration_s),
                   sleep_deep_s = COALESCE(excluded.sleep_deep_s, daily_biometrics.sleep_deep_s),
                   sleep_rem_s = COALESCE(excluded.sleep_rem_s, daily_biometrics.sleep_rem_s),
                   sleep_light_s = COALESCE(excluded.sleep_light_s, daily_biometrics.sleep_light_s),
                   sleep_awake_s = COALESCE(excluded.sleep_awake_s, daily_biometrics.sleep_awake_s),
                   sleep_score = COALESCE(excluded.sleep_score, daily_biometrics.sleep_score),
                   body_battery_high = COALESCE(excluded.body_battery_high, daily_biometrics.body_battery_high),
                   body_battery_low = COALESCE(excluded.body_battery_low, daily_biometrics.body_battery_low),
                   body_battery_charged = COALESCE(excluded.body_battery_charged, daily_biometrics.body_battery_charged),
                   stress_avg = COALESCE(excluded.stress_avg, daily_biometrics.stress_avg),
                   steps = COALESCE(excluded.steps, daily_biometrics.steps),
                   spo2_avg = COALESCE(excluded.spo2_avg, daily_biometrics.spo2_avg),
                   weight_kg = COALESCE(excluded.weight_kg, daily_biometrics.weight_kg),
                   cycle_phase = COALESCE(excluded.cycle_phase, daily_biometrics.cycle_phase),
                   raw_json = CASE WHEN excluded.raw_json != '{}' THEN excluded.raw_json ELSE daily_biometrics.raw_json END,
                   source = CASE
                     WHEN daily_biometrics.source = 'polar_h10'
                          AND excluded.source = 'garmin_personal'
                     THEN daily_biometrics.source
                     WHEN ? = 1 THEN excluded.source
                     ELSE daily_biometrics.source
                   END,
                   updated_at = excluded.updated_at"
                    .to_owned(),
                vec![
                    SqlVal::from(user_id),
                    SqlVal::from(row.day.as_str()),
                    SqlVal::from(hrv_rmssd_ms),
                    SqlVal::from(row.hrv_status.as_deref()),
                    SqlVal::from(resting_hr_bpm),
                    SqlVal::from(row.sleep_duration_s),
                    SqlVal::from(row.sleep_deep_s),
                    SqlVal::from(row.sleep_rem_s),
                    SqlVal::from(row.sleep_light_s),
                    SqlVal::from(row.sleep_awake_s),
                    SqlVal::from(sleep_score),
                    SqlVal::from(row.body_battery_high),
                    SqlVal::from(row.body_battery_low),
                    SqlVal::from(row.body_battery_charged),
                    SqlVal::from(row.stress_avg),
                    SqlVal::from(row.steps),
                    SqlVal::from(spo2_avg),
                    SqlVal::from(weight_kg),
                    SqlVal::from(row.cycle_phase.as_deref()),
                    SqlVal::from(raw_json),
                    SqlVal::from(source),
                    SqlVal::from(now.as_str()),
                    SqlVal::from(i64::from(has_metrics)),
                ],
            ));
            upserted += 1;
        }
        rt.db_batch(stmts).await?;
    }

    Ok(upserted)
}
