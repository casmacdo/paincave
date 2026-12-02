//! Workout validation, multi-sport physiological prediction, guardrails, and calendar conflict checks.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::runtime::{
    Runtime, SqlRow, SqlVal, now_iso_utc, parse_json_or, row_bool, row_i64, row_opt_f64,
    row_opt_i64, row_opt_str, row_str, shift_day, weekday_short_key,
};
use crate::services::pmc_store::{
    DEFAULT_FTP_WATTS, DEFAULT_THRESHOLD_PACE_S_PER_KM, get_effective_thresholds,
    list_active_training_blocks, week_bounds,
};
use paincave_core::workout::{
    AnyWorkoutSpec, MultiSportGuardrailContext, WorkoutSport, is_heavy_lower_body_strength,
    predict_run_workout_load, predict_strength_workout_load, predict_workout_load,
    validate_any_workout_guardrails,
};

/// Predicted physiological metrics stored alongside a saved workout.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkoutPrediction {
    pub sport: String,
    pub duration_s: u32,
    pub np_watts: Option<u16>,
    pub intensity_factor: Option<f64>,
    pub tss: f64,
    pub zone_distribution: Value,
    pub is_quality_session: bool,
    pub is_heavy_lower_body: bool,
    pub predicted_distance_m: u32,
}

/// Validated & normalized workout ready for persistence or dry-run response.
#[derive(Debug, Clone)]
pub struct PreparedWorkout {
    pub spec: AnyWorkoutSpec,
    pub spec_json: String,
    pub sport: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub prediction: WorkoutPrediction,
    pub warnings: Vec<String>,
}

/// Format a DB `workouts` row into its API / MCP JSON shape with parsed `spec` & `zone_distribution`.
pub fn format_workout_row(r: &SqlRow) -> Value {
    let spec: Value = parse_json_or(row_opt_str(r, "spec_json").as_deref(), json!({}));
    let zones: Value = parse_json_or(
        row_opt_str(r, "zone_distribution_json").as_deref(),
        json!({}),
    );
    json!({
        "id": row_str(r, "id"),
        "user_id": row_str(r, "user_id"),
        "sport": row_str(r, "sport"),
        "name": row_str(r, "name"),
        "description": row_str(r, "description"),
        "category": row_str(r, "category"),
        "spec": spec,
        "duration_s": row_i64(r, "duration_s"),
        "predicted_np": row_opt_i64(r, "predicted_np"),
        "predicted_if": row_opt_f64(r, "predicted_if"),
        "predicted_tss": row_opt_f64(r, "predicted_tss"),
        "zone_distribution": zones,
        "version": row_i64(r, "version"),
        "archived": row_bool(r, "archived"),
        "created_by": row_str(r, "created_by"),
        "created_at": row_str(r, "created_at"),
        "updated_at": row_str(r, "updated_at"),
    })
}

/// Validate a raw JSON workout spec against `paincave-core` schema & guardrails, returning predicted load.
pub async fn prepare_and_validate_workout(
    rt: &dyn Runtime,
    user_id: &str,
    raw_spec: Value,
) -> Result<PreparedWorkout, String> {
    let mut spec: AnyWorkoutSpec =
        serde_json::from_value(raw_spec).map_err(|e| format!("Invalid workout spec: {e}"))?;
    spec.validate()?;

    let thresholds = get_effective_thresholds(rt, user_id, None)
        .await?
        .unwrap_or_default();
    let ftp_watts = thresholds
        .ftp_watts
        .unwrap_or(DEFAULT_FTP_WATTS)
        .clamp(50, 600) as u16;
    let threshold_pace = thresholds
        .threshold_pace_s_per_km
        .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);

    let guardrail = validate_any_workout_guardrails(
        &spec,
        &MultiSportGuardrailContext {
            ftp_watts,
            threshold_pace_s_per_km: Some(threshold_pace),
            recent_weekly_km: None,
            planned_week_km_before_this: None,
            adjacent_quality_run: false,
            adjacent_key_endurance_session: None,
        },
    );
    if !guardrail.valid {
        return Err(format!(
            "Workout violates physiological guardrails: {}",
            guardrail.errors.join("; ")
        ));
    }

    let prediction = match &spec {
        AnyWorkoutSpec::Cycling(bike) => {
            let load = predict_workout_load(bike, ftp_watts)?;
            WorkoutPrediction {
                sport: "cycling".to_owned(),
                duration_s: load.duration_s,
                np_watts: Some(load.np_watts),
                intensity_factor: Some(load.intensity_factor),
                tss: load.tss,
                zone_distribution: serde_json::to_value(&load.zone_seconds).unwrap_or(json!({})),
                is_quality_session: load.intensity_factor >= 0.85,
                is_heavy_lower_body: false,
                predicted_distance_m: 0,
            }
        }
        AnyWorkoutSpec::Running(run) => {
            let load = predict_run_workout_load(run, threshold_pace);
            WorkoutPrediction {
                sport: "running".to_owned(),
                duration_s: load.duration_s,
                np_watts: None,
                intensity_factor: Some(load.intensity_factor),
                tss: load.tss,
                zone_distribution: serde_json::to_value(&load.zone_seconds).unwrap_or(json!({})),
                is_quality_session: load.is_quality_session,
                is_heavy_lower_body: false,
                predicted_distance_m: load.distance_m,
            }
        }
        AnyWorkoutSpec::Strength(strength) => {
            let load = predict_strength_workout_load(strength);
            WorkoutPrediction {
                sport: "strength".to_owned(),
                duration_s: load.duration_s,
                np_watts: None,
                intensity_factor: Some(load.intensity_factor),
                tss: load.tss,
                zone_distribution: serde_json::to_value(&load.zone_seconds).unwrap_or(json!({})),
                is_quality_session: false,
                is_heavy_lower_body: load.is_heavy_lower_body,
                predicted_distance_m: 0,
            }
        }
    };

    let spec_json = serde_json::to_string(&spec).map_err(|e| format!("Serialize error: {e}"))?;
    let sport = match spec.sport() {
        WorkoutSport::Cycling => "cycling",
        WorkoutSport::Running => "running",
        WorkoutSport::Strength => "strength",
    }
    .to_owned();

    Ok(PreparedWorkout {
        name: spec.name().to_owned(),
        description: spec.description().to_owned(),
        category: spec.category_str().to_owned(),
        spec,
        spec_json,
        sport,
        prediction,
        warnings: guardrail.warnings,
    })
}

/// Insert a validated workout row into D1 and return `(workout_row_json, prediction, warnings)`.
pub async fn create_workout_record(
    rt: &dyn Runtime,
    user_id: &str,
    raw_spec: Value,
    created_by: &str,
) -> Result<(Value, WorkoutPrediction, Vec<String>), String> {
    let prepared = prepare_and_validate_workout(rt, user_id, raw_spec).await?;
    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    let zones_json = serde_json::to_string(&prepared.prediction.zone_distribution)
        .unwrap_or_else(|_| "{}".to_owned());

    rt.db_run(
        "INSERT INTO workouts (
           id, user_id, sport, name, description, category, spec_json,
           duration_s, predicted_np, predicted_if, predicted_tss,
           zone_distribution_json, version, archived, created_by, created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, 0, ?, ?, ?)",
        &[
            SqlVal::from(id.as_str()),
            SqlVal::from(user_id),
            SqlVal::from(prepared.sport.as_str()),
            SqlVal::from(prepared.name.as_str()),
            SqlVal::from(prepared.description.as_str()),
            SqlVal::from(prepared.category.as_str()),
            SqlVal::from(prepared.spec_json.as_str()),
            SqlVal::from(i64::from(prepared.prediction.duration_s)),
            SqlVal::from(prepared.prediction.np_watts.map(i64::from)),
            SqlVal::from(prepared.prediction.intensity_factor),
            SqlVal::from(prepared.prediction.tss),
            SqlVal::from(zones_json),
            SqlVal::from(created_by),
            SqlVal::from(now.as_str()),
            SqlVal::from(now),
        ],
    )
    .await?;

    let row = rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Workout missing after insert".to_owned())?;

    Ok((
        format_workout_row(&row),
        prepared.prediction,
        prepared.warnings,
    ))
}

/// Update an existing workout spec in D1 (incrementing `version`), or `None` if not owned/missing.
pub async fn update_workout_record(
    rt: &dyn Runtime,
    user_id: &str,
    workout_id: &str,
    raw_spec: Value,
) -> Result<Option<(Value, WorkoutPrediction, Vec<String>)>, String> {
    let existing = rt
        .db_first(
            "SELECT id FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(workout_id), SqlVal::from(user_id)],
        )
        .await?;
    if existing.is_none() {
        return Ok(None);
    }

    let prepared = prepare_and_validate_workout(rt, user_id, raw_spec).await?;
    let now = now_iso_utc(rt);
    let zones_json = serde_json::to_string(&prepared.prediction.zone_distribution)
        .unwrap_or_else(|_| "{}".to_owned());

    rt.db_run(
        "UPDATE workouts SET
           sport = ?, name = ?, description = ?, category = ?, spec_json = ?,
           duration_s = ?, predicted_np = ?, predicted_if = ?, predicted_tss = ?,
           zone_distribution_json = ?, version = version + 1, updated_at = ?
         WHERE id = ? AND user_id = ?",
        &[
            SqlVal::from(prepared.sport.as_str()),
            SqlVal::from(prepared.name.as_str()),
            SqlVal::from(prepared.description.as_str()),
            SqlVal::from(prepared.category.as_str()),
            SqlVal::from(prepared.spec_json.as_str()),
            SqlVal::from(i64::from(prepared.prediction.duration_s)),
            SqlVal::from(prepared.prediction.np_watts.map(i64::from)),
            SqlVal::from(prepared.prediction.intensity_factor),
            SqlVal::from(prepared.prediction.tss),
            SqlVal::from(zones_json),
            SqlVal::from(now),
            SqlVal::from(workout_id),
            SqlVal::from(user_id),
        ],
    )
    .await?;

    let row = rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(workout_id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Workout missing after update".to_owned())?;

    Ok(Some((
        format_workout_row(&row),
        prepared.prediction,
        prepared.warnings,
    )))
}

/// Evaluate active training block constraints (rest day, `<day>_max_min`) plus
/// multi-sport interference & running volume ramp warnings for scheduling `workout_row` on `scheduled_date`.
pub async fn check_schedule_warnings(
    rt: &dyn Runtime,
    user_id: &str,
    scheduled_date: &str,
    workout_row: &SqlRow,
) -> Result<Vec<String>, String> {
    let mut warnings = Vec::new();
    let duration_s = row_i64(workout_row, "duration_s");
    let duration_min = (duration_s as f64 / 60.0).round() as i64;
    let sport = row_str(workout_row, "sport");

    // 1. Training block day constraints (rest day / max minutes on weekday)
    let blocks = list_active_training_blocks(rt, user_id).await?;
    if let Some(day_key) = weekday_short_key(scheduled_date) {
        let max_key = format!("{day_key}_max_min");
        for blk in &blocks {
            let start = blk["start_date"].as_str().unwrap_or("");
            let end = blk["end_date"].as_str();
            if scheduled_date < start {
                continue;
            }
            if let Some(e) = end
                && !e.is_empty()
                && scheduled_date > e
            {
                continue;
            }
            let block_name = blk["name"].as_str().unwrap_or("Training Block");
            let constraints = &blk["constraints"];
            if constraints.get(day_key).and_then(|v| v.as_str()) == Some("rest") {
                warnings.push(format!(
                    "{scheduled_date} ({day_key}) is configured as a rest day in training block \"{block_name}\"."
                ));
            }
            if let Some(max_min) = constraints.get(&max_key).and_then(|v| v.as_i64())
                && duration_min > max_min
            {
                warnings.push(format!(
                    "Duration ({duration_min}m) exceeds constraint {max_key}={max_min}m on {scheduled_date} in block \"{block_name}\"."
                ));
            }
        }
    }

    // 2. Multi-sport interference & running volume guardrails across nearby days
    let raw_spec = row_str(workout_row, "spec_json");
    let parsed_spec = serde_json::from_str::<AnyWorkoutSpec>(&raw_spec).ok();
    let thresholds = get_effective_thresholds(rt, user_id, Some(scheduled_date))
        .await?
        .unwrap_or_default();
    let threshold_pace = thresholds
        .threshold_pace_s_per_km
        .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);

    let day_prev = shift_day(scheduled_date, -1).unwrap_or_else(|| scheduled_date.to_owned());
    let day_next = shift_day(scheduled_date, 1).unwrap_or_else(|| scheduled_date.to_owned());

    let adjacent_planned = rt
        .db_all(
            "SELECT ps.scheduled_date, w.sport, w.name, w.spec_json, w.predicted_if
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id
             WHERE ps.user_id = ?
               AND ps.status != 'skipped'
               AND ps.scheduled_date IN (?, ?)",
            &[
                SqlVal::from(user_id),
                SqlVal::from(day_prev.as_str()),
                SqlVal::from(day_next.as_str()),
            ],
        )
        .await?;

    let mut adjacent_quality_run = false;
    let mut adjacent_key_endurance: Option<String> = None;
    let mut adjacent_heavy_strength: Option<String> = None;

    for row in &adjacent_planned {
        let adj_day = row_str(row, "scheduled_date");
        let adj_sport = row_str(row, "sport");
        let adj_name = row_str(row, "name");
        let adj_spec = serde_json::from_str::<AnyWorkoutSpec>(&row_str(row, "spec_json")).ok();
        if adj_sport == "running" {
            let is_qual = match adj_spec {
                Some(AnyWorkoutSpec::Running(ref rs)) => {
                    predict_run_workout_load(rs, threshold_pace).is_quality_session
                }
                _ => false,
            };
            if is_qual {
                adjacent_quality_run = true;
                if adjacent_key_endurance.is_none() {
                    adjacent_key_endurance = Some(format!("{adj_name} ({adj_day})"));
                }
            }
        } else if adj_sport == "cycling" {
            let adj_if = row_opt_f64(row, "predicted_if").unwrap_or(0.0);
            if adj_if >= 0.85 && adjacent_key_endurance.is_none() {
                adjacent_key_endurance = Some(format!("{adj_name} ({adj_day})"));
            }
        } else if adj_sport == "strength"
            && let Some(AnyWorkoutSpec::Strength(ref ss)) = adj_spec
            && is_heavy_lower_body_strength(ss)
            && adjacent_heavy_strength.is_none()
        {
            adjacent_heavy_strength = Some(format!("{adj_name} ({adj_day})"));
        }
    }

    match (&parsed_spec, sport.as_str()) {
        (Some(AnyWorkoutSpec::Strength(ss)), "strength") => {
            let g = paincave_core::workout::validate_strength_workout_guardrails(
                ss,
                &paincave_core::workout::StrengthGuardrailContext {
                    adjacent_key_endurance_session: adjacent_key_endurance.clone(),
                },
            );
            warnings.extend(g.warnings);
            if let Some(key_sess) = adjacent_key_endurance
                && is_heavy_lower_body_strength(ss)
                && !warnings
                    .iter()
                    .any(|w| w.contains("Heavy lower-body strength"))
            {
                warnings.push(format!(
                    "Heavy lower-body strength on {scheduled_date} falls within 24h of key endurance session {key_sess}."
                ));
            }
        }
        (Some(AnyWorkoutSpec::Running(rs)), "running") => {
            let (week_start, week_end) = week_bounds(scheduled_date)
                .unwrap_or_else(|| (scheduled_date.to_owned(), scheduled_date.to_owned()));
            let trailing_start = shift_day(&week_start, -28).unwrap_or_else(|| week_start.clone());
            let trailing_end = shift_day(&week_start, -1).unwrap_or_else(|| week_start.clone());
            let trail_row = rt
                .db_first(
                    "SELECT COALESCE(SUM(distance_m), 0) AS dist_m
                     FROM rides
                     WHERE user_id = ? AND sport = 'running' AND ride_day >= ? AND ride_day <= ?",
                    &[
                        SqlVal::from(user_id),
                        SqlVal::from(trailing_start),
                        SqlVal::from(trailing_end),
                    ],
                )
                .await?;
            let recent_weekly_km = trail_row
                .and_then(|r| row_opt_f64(&r, "dist_m"))
                .map(|m| m / 4000.0)
                .filter(|km| *km > 0.0);

            let planned_week_rows = rt
                .db_all(
                    "SELECT w.spec_json
                     FROM planned_sessions ps
                     INNER JOIN workouts w ON w.id = ps.workout_id
                     WHERE ps.user_id = ? AND w.sport = 'running' AND ps.status != 'skipped'
                       AND ps.scheduled_date >= ? AND ps.scheduled_date <= ?",
                    &[
                        SqlVal::from(user_id),
                        SqlVal::from(week_start),
                        SqlVal::from(week_end),
                    ],
                )
                .await?;
            let mut planned_week_km = 0.0_f64;
            for pr in &planned_week_rows {
                if let Ok(AnyWorkoutSpec::Running(run_s)) =
                    serde_json::from_str::<AnyWorkoutSpec>(&row_str(pr, "spec_json"))
                {
                    planned_week_km +=
                        f64::from(predict_run_workout_load(&run_s, threshold_pace).distance_m)
                            / 1000.0;
                }
            }

            let rg = paincave_core::workout::validate_run_workout_guardrails(
                rs,
                &paincave_core::workout::RunGuardrailContext {
                    threshold_pace_s_per_km: Some(threshold_pace),
                    recent_weekly_km,
                    planned_week_km_before_this: if planned_week_km > 0.0 {
                        Some(planned_week_km)
                    } else {
                        None
                    },
                    adjacent_quality_run,
                },
            );
            warnings.extend(rg.warnings);
            if let Some(heavy_str) = adjacent_heavy_strength
                && predict_run_workout_load(rs, threshold_pace).is_quality_session
            {
                warnings.push(format!(
                    "Key run on {scheduled_date} is within 24h of heavy lower-body strength session {heavy_str}."
                ));
            }
        }
        (Some(AnyWorkoutSpec::Cycling(_)), "cycling") => {
            let pred_if = row_opt_f64(workout_row, "predicted_if").unwrap_or(0.0);
            if let Some(heavy_str) = adjacent_heavy_strength
                && pred_if >= 0.85
            {
                warnings.push(format!(
                    "High-intensity ride on {scheduled_date} is within 24h of heavy lower-body strength session {heavy_str}."
                ));
            }
        }
        _ => {}
    }

    Ok(warnings)
}
