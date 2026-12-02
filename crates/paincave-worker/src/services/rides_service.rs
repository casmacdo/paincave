//! Ride/activity ingestion, idempotent storage in D1 + R2, deletions, laps, and biometrics upserts.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::runtime::{
    R2PutMeta, Runtime, SqlRow, SqlVal, now_iso_utc, parse_json_or, row_bool, row_f64, row_i64,
    row_opt_f64, row_opt_i64, row_opt_str, row_str,
};
use crate::services::pmc_store::recompute_pmc_from_day;
use paincave_core::protocol::RideUploadSummary;

/// Options controlling `ingest_ride`.
#[derive(Debug, Clone, Default)]
pub struct IngestRideOptions {
    pub user_id: String,
    pub fit_bytes: Option<Vec<u8>>,
    pub skip_pmc_recompute: bool,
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

/// Build the user-scoped R2 key `users/{user_id}/fits/{YYYY}/{MM}/{ride_uuid}.fit`.
pub fn build_r2_fit_key(user_id: &str, ride_day: &str, ride_uuid: &str) -> String {
    let yyyy = ride_day.get(0..4).unwrap_or("1970");
    let mm = ride_day.get(5..7).unwrap_or("01");
    format!("users/{user_id}/fits/{yyyy}/{mm}/{ride_uuid}.fit")
}

/// Idempotently ingest a completed cycling/running/multi-sport activity into D1 + R2 and recompute PMC.
pub async fn ingest_ride(
    rt: &dyn Runtime,
    summary: &RideUploadSummary,
    opts: IngestRideOptions,
) -> Result<IngestRideResult, String> {
    summary.validate()?;
    let user_id = opts.user_id.as_str();

    // 1. Check existing ride by ride_uuid (idempotency & cross-user collision guard)
    if let Some(existing) = rt
        .db_first(
            "SELECT ride_uuid, user_id, r2_fit_key, fit_bytes, strava_upload_status
             FROM rides WHERE ride_uuid = ?",
            &[SqlVal::from(summary.ride_uuid.as_str())],
        )
        .await?
    {
        let owner = row_str(&existing, "user_id");
        if owner != user_id {
            return Err("Ride UUID belongs to another account".to_owned());
        }
        return Ok(IngestRideResult {
            ride_uuid: row_str(&existing, "ride_uuid"),
            idempotent: true,
            r2_fit_key: row_str(&existing, "r2_fit_key"),
            fit_bytes: row_i64(&existing, "fit_bytes").max(0) as usize,
            strava_upload_status: row_str(&existing, "strava_upload_status"),
        });
    }

    // 2. Check external deduplication by (user_id, external_provider, external_id)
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
        .await?
    {
        return Ok(IngestRideResult {
            ride_uuid: row_str(&dup, "ride_uuid"),
            idempotent: true,
            r2_fit_key: row_str(&dup, "r2_fit_key"),
            fit_bytes: row_i64(&dup, "fit_bytes").max(0) as usize,
            strava_upload_status: row_str(&dup, "strava_upload_status"),
        });
    }

    // 3. Sanitize optional foreign keys so deleted/missing workouts or sessions do not fail FK constraints
    let valid_workout_id = match summary.workout_id.as_deref() {
        Some(wid) if !wid.is_empty() => rt
            .db_first(
                "SELECT id FROM workouts WHERE id = ? AND user_id = ?",
                &[SqlVal::from(wid), SqlVal::from(user_id)],
            )
            .await?
            .map(|_| wid.to_owned()),
        _ => None,
    };

    let valid_planned_session_id = match summary.planned_session_id.as_deref() {
        Some(psid) if !psid.is_empty() => rt
            .db_first(
                "SELECT id FROM planned_sessions WHERE id = ? AND user_id = ?",
                &[SqlVal::from(psid), SqlVal::from(user_id)],
            )
            .await?
            .map(|_| psid.to_owned()),
        _ => None,
    };

    // 4. Upload FIT bytes to R2 if supplied
    let fit_vec = opts.fit_bytes.unwrap_or_default();
    let fit_len = fit_vec.len();
    let r2_fit_key = build_r2_fit_key(user_id, &summary.ride_day, &summary.ride_uuid);
    let sport = opts.sport.unwrap_or_else(|| "cycling".to_owned());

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
        .await?;
    }

    // 5. Determine initial Strava outbound upload status
    let has_strava = rt
        .db_first(
            "SELECT user_id FROM provider_connections WHERE user_id = ? AND provider = 'strava'",
            &[SqlVal::from(user_id)],
        )
        .await?
        .is_some();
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
    let dyn_json = opts
        .running_dynamics_json
        .unwrap_or_else(|| "{}".to_owned());

    let mut stmts: Vec<(String, Vec<SqlVal>)> = Vec::new();
    stmts.push((
        "INSERT INTO rides (
           ride_uuid, user_id, sport, sub_sport, external_provider, external_id,
           name, source, workout_id, started_at, ride_day, r2_fit_key, fit_bytes,
           duration_s, elapsed_s, work_kj, distance_m, elevation_gain_m, elevation_loss_m,
           avg_pace_s_per_km, gap_s_per_km, pa_hr_decoupling, running_dynamics_json,
           avg_power, np_watts, intensity_factor, tss, variability_index,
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
           ?, ?, ?, ?, ?,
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

    for iv in &summary.intervals {
        let mode_str = serde_json::to_value(iv.mode)
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "erg".to_owned());
        let status_str = serde_json::to_value(iv.status)
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "completed".to_owned());
        stmts.push((
            "INSERT INTO ride_intervals (
               ride_uuid, step_index, label, mode, is_work_interval,
               planned_duration_s, actual_duration_s, target_watts, actual_avg_watts,
               pct_of_target, avg_hr, max_hr, hr_drift_bpm, avg_cadence, erg_bias_pct, status
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
                .to_owned(),
            vec![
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
            ],
        ));
    }

    for pk in &summary.peaks {
        stmts.push((
            "INSERT INTO ride_peaks (ride_uuid, duration_s, watts, w_per_kg)
             VALUES (?, ?, ?, ?)"
                .to_owned(),
            vec![
                SqlVal::from(summary.ride_uuid.as_str()),
                SqlVal::from(i64::from(pk.duration_s)),
                SqlVal::from(i64::from(pk.watts)),
                SqlVal::from(pk.w_per_kg),
            ],
        ));
    }

    for lap in &opts.laps {
        stmts.push((
            "INSERT INTO activity_laps (
               user_id, ride_uuid, lap_index, duration_s, distance_m,
               avg_pace_s_per_km, gap_s_per_km, avg_power, avg_hr, max_hr,
               avg_cadence, elevation_gain_m, elevation_loss_m
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
                .to_owned(),
            vec![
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
            ],
        ));
    }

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

    for chunk in stmts.chunks(100) {
        rt.db_batch(chunk.to_vec()).await?;
    }

    if !opts.skip_pmc_recompute {
        recompute_pmc_from_day(rt, user_id, &summary.ride_day).await?;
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

    if fit_bytes > 0 && !r2_fit_key.is_empty() {
        let _ = rt.r2_delete(&r2_fit_key).await;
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

/// Upsert daily biometrics rows (`COALESCE(excluded.col, daily_biometrics.col)`) in safe D1 batches.
pub async fn upsert_daily_biometrics_batch(
    rt: &dyn Runtime,
    user_id: &str,
    rows: &[BiometricsUpsertRow],
) -> Result<usize, String> {
    if rows.is_empty() {
        return Ok(0);
    }
    let now = now_iso_utc(rt);
    let mut upserted = 0usize;

    for chunk in rows.chunks(100) {
        let mut stmts = Vec::with_capacity(chunk.len());
        for row in chunk {
            let source = row.source.as_deref().unwrap_or("garmin_personal");
            let raw_json = row.raw_json.as_deref().unwrap_or("{}");
            stmts.push((
                "INSERT INTO daily_biometrics (
                   user_id, day, hrv_rmssd_ms, hrv_status, resting_hr_bpm,
                   sleep_duration_s, sleep_deep_s, sleep_rem_s, sleep_light_s, sleep_awake_s,
                   sleep_score, body_battery_high, body_battery_low, body_battery_charged,
                   stress_avg, steps, spo2_avg, weight_kg, cycle_phase, raw_json, source, updated_at
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(user_id, day) DO UPDATE SET
                   hrv_rmssd_ms = COALESCE(excluded.hrv_rmssd_ms, daily_biometrics.hrv_rmssd_ms),
                   hrv_status = COALESCE(excluded.hrv_status, daily_biometrics.hrv_status),
                   resting_hr_bpm = COALESCE(excluded.resting_hr_bpm, daily_biometrics.resting_hr_bpm),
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
                   source = excluded.source,
                   updated_at = excluded.updated_at"
                    .to_owned(),
                vec![
                    SqlVal::from(user_id),
                    SqlVal::from(row.day.as_str()),
                    SqlVal::from(row.hrv_rmssd_ms),
                    SqlVal::from(row.hrv_status.as_deref()),
                    SqlVal::from(row.resting_hr_bpm),
                    SqlVal::from(row.sleep_duration_s),
                    SqlVal::from(row.sleep_deep_s),
                    SqlVal::from(row.sleep_rem_s),
                    SqlVal::from(row.sleep_light_s),
                    SqlVal::from(row.sleep_awake_s),
                    SqlVal::from(row.sleep_score),
                    SqlVal::from(row.body_battery_high),
                    SqlVal::from(row.body_battery_low),
                    SqlVal::from(row.body_battery_charged),
                    SqlVal::from(row.stress_avg),
                    SqlVal::from(row.steps),
                    SqlVal::from(row.spo2_avg),
                    SqlVal::from(row.weight_kg),
                    SqlVal::from(row.cycle_phase.as_deref()),
                    SqlVal::from(raw_json),
                    SqlVal::from(source),
                    SqlVal::from(now.as_str()),
                ],
            ));
            upserted += 1;
        }
        rt.db_batch(stmts).await?;
    }

    Ok(upserted)
}
