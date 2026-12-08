//! Workout validation, multi-sport physiological prediction, guardrails, and calendar conflict checks.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::runtime::{
    Runtime, SqlRow, SqlVal, now_iso_utc, parse_json_or, row_bool, row_i64, row_opt_f64,
    row_opt_i64, row_opt_str, row_str, shift_day, weekday_short_key,
};
use crate::services::ServiceError;
use crate::services::pmc_store::{
    DEFAULT_FTP_WATTS, DEFAULT_THRESHOLD_PACE_S_PER_KM, get_effective_thresholds,
    list_active_training_blocks, week_bounds,
};
use paincave_core::workout::{
    AnyWorkoutSpec, MultiSportGuardrailContext, WorkoutSport, is_heavy_lower_body_strength,
    predict_run_workout_load_with_lthr, validate_any_workout_guardrails,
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

/// Compact workout projection for list tools.
pub fn format_workout_summary_row(r: &SqlRow) -> Value {
    json!({
        "id": row_str(r, "id"),
        "sport": row_str(r, "sport"),
        "name": row_str(r, "name"),
        "description": row_str(r, "description"),
        "category": row_str(r, "category"),
        "duration_s": row_i64(r, "duration_s"),
        "predicted_np": row_opt_i64(r, "predicted_np"),
        "predicted_if": row_opt_f64(r, "predicted_if"),
        "predicted_tss": row_opt_f64(r, "predicted_tss"),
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
) -> Result<PreparedWorkout, ServiceError> {
    let mut spec: AnyWorkoutSpec = serde_json::from_value(raw_spec)
        .map_err(|e| ServiceError::Validation(format!("Invalid workout spec: {e}")))?;
    spec.validate().map_err(ServiceError::Validation)?;

    let thresholds = get_effective_thresholds(rt, user_id, None)
        .await
        .map_err(ServiceError::Internal)?
        .unwrap_or_default();
    let ftp_watts = thresholds
        .ftp_watts
        .unwrap_or(DEFAULT_FTP_WATTS)
        .clamp(50, 600) as u16;
    let threshold_pace = thresholds
        .threshold_pace_s_per_km
        .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);
    let lthr_bpm = thresholds
        .lthr_bpm
        .and_then(|lthr| u16::try_from(lthr.clamp(60, 230)).ok());
    let hrmax_bpm = thresholds
        .hrmax_bpm
        .and_then(|hrmax| u16::try_from(hrmax.clamp(60, 240)).ok());
    let effective_lthr = lthr_bpm.or_else(|| {
        hrmax_bpm.map(|hrmax| paincave_core::physiology::js_round(f64::from(hrmax) * 0.88) as u16)
    });

    let guardrail = validate_any_workout_guardrails(
        &spec,
        &MultiSportGuardrailContext {
            ftp_watts,
            threshold_pace_s_per_km: Some(threshold_pace),
            lthr_bpm: effective_lthr,
            hrmax_bpm,
            recent_weekly_km: None,
            planned_week_km_before_this: None,
            adjacent_quality_run: false,
            adjacent_key_endurance_session: None,
        },
    );
    if !guardrail.valid {
        return Err(ServiceError::Validation(format!(
            "Workout violates physiological guardrails: {}",
            guardrail.errors.join("; ")
        )));
    }

    let pred = &guardrail.predicted;
    let (sport_key, is_quality_session) = match &spec {
        AnyWorkoutSpec::Cycling(_) => ("cycling", pred.intensity_factor >= 0.85),
        AnyWorkoutSpec::Running(_) => ("running", pred.is_quality_session.unwrap_or(false)),
        AnyWorkoutSpec::Strength(_) => ("strength", false),
    };
    let prediction = WorkoutPrediction {
        sport: sport_key.to_owned(),
        duration_s: pred.duration_s,
        np_watts: pred.np_watts,
        intensity_factor: Some(pred.intensity_factor),
        tss: pred.tss,
        zone_distribution: serde_json::to_value(&pred.zone_seconds).unwrap_or(json!({})),
        is_quality_session,
        is_heavy_lower_body: pred.is_heavy_lower_body.unwrap_or(false),
        predicted_distance_m: pred.distance_m.unwrap_or(0),
    };

    let spec_json = serde_json::to_string(&spec)
        .map_err(|e| ServiceError::Internal(format!("Serialize error: {e}")))?;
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
    prepared: PreparedWorkout,
    created_by: &str,
) -> Result<(Value, WorkoutPrediction, Vec<String>), ServiceError> {
    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    let zones_json = serde_json::to_string(&prepared.prediction.zone_distribution)
        .unwrap_or_else(|_| "{}".to_owned());

    let row = rt
        .db_first(
            "INSERT INTO workouts (
           id, user_id, sport, name, description, category, spec_json,
           duration_s, predicted_np, predicted_if, predicted_tss,
           zone_distribution_json, version, archived, created_by, created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, 0, ?, ?, ?)
         RETURNING *",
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
        .await
        .map_err(ServiceError::Internal)?
        .ok_or_else(|| ServiceError::Internal("Workout missing after insert".to_owned()))?;

    Ok((
        format_workout_row(&row),
        prepared.prediction,
        prepared.warnings,
    ))
}

/// Atomically update an existing non-archived workout spec in D1 (incrementing `version`),
/// or return `Ok(None)` if not owned, missing, or archived.
pub async fn update_workout_record(
    rt: &dyn Runtime,
    user_id: &str,
    workout_id: &str,
    prepared: PreparedWorkout,
) -> Result<Option<(Value, WorkoutPrediction, Vec<String>)>, ServiceError> {
    let now = now_iso_utc(rt);
    let zones_json = serde_json::to_string(&prepared.prediction.zone_distribution)
        .unwrap_or_else(|_| "{}".to_owned());

    let Some(row) = rt
        .db_first(
            "UPDATE workouts SET
           sport = ?, name = ?, description = ?, category = ?, spec_json = ?,
           duration_s = ?, predicted_np = ?, predicted_if = ?, predicted_tss = ?,
           zone_distribution_json = ?, version = version + 1, updated_at = ?
         WHERE id = ? AND user_id = ? AND archived = 0
         RETURNING *",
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
        .await
        .map_err(ServiceError::Internal)?
    else {
        return Ok(None);
    };

    Ok(Some((
        format_workout_row(&row),
        prepared.prediction,
        prepared.warnings,
    )))
}

/// Planned session(s) to ignore while checking a schedule change, so a moved or
/// replaced session neither double-counts its own km nor interferes with itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleExclusion<'a> {
    None,
    /// Ignore this planned session (and the ride it completed) — e.g. when moving it.
    Session(&'a str),
    /// Ignore all `planned` sessions on this date — e.g. `replace_existing`.
    PlannedOnDate(&'a str),
}

impl ScheduleExclusion<'_> {
    /// SQL fragment (aliased `ps`) excluding the ignored sessions, with its bind params.
    fn planned_clause(&self) -> (&'static str, Vec<SqlVal>) {
        match self {
            Self::None => ("", Vec::new()),
            Self::Session(id) => (" AND ps.id != ?", vec![SqlVal::from(*id)]),
            Self::PlannedOnDate(d) => (
                " AND NOT (ps.scheduled_date = ? AND ps.status = 'planned')",
                vec![SqlVal::from(*d)],
            ),
        }
    }
}

/// Evaluate active training block constraints (rest day, `<day>_max_min`) plus
/// multi-sport interference & running volume ramp warnings for scheduling `workout_row` on `scheduled_date`.
pub async fn check_schedule_warnings(
    rt: &dyn Runtime,
    user_id: &str,
    scheduled_date: &str,
    workout_row: &SqlRow,
) -> Result<Vec<String>, String> {
    check_schedule_warnings_excluding(
        rt,
        user_id,
        scheduled_date,
        workout_row,
        ScheduleExclusion::None,
    )
    .await
}

/// Like [`check_schedule_warnings`], ignoring the sessions named by `exclusion`.
pub async fn check_schedule_warnings_excluding(
    rt: &dyn Runtime,
    user_id: &str,
    scheduled_date: &str,
    workout_row: &SqlRow,
    exclusion: ScheduleExclusion<'_>,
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
    let lthr_bpm = thresholds
        .lthr_bpm
        .and_then(|lthr| u16::try_from(lthr.clamp(60, 230)).ok());
    let hrmax_bpm = thresholds
        .hrmax_bpm
        .and_then(|hrmax| u16::try_from(hrmax.clamp(60, 240)).ok());
    let effective_lthr = lthr_bpm.or_else(|| {
        hrmax_bpm.map(|hrmax| paincave_core::physiology::js_round(f64::from(hrmax) * 0.88) as u16)
    });

    let day_prev = shift_day(scheduled_date, -1).unwrap_or_else(|| scheduled_date.to_owned());
    let day_next = shift_day(scheduled_date, 1).unwrap_or_else(|| scheduled_date.to_owned());

    let (excl_sql, excl_params) = exclusion.planned_clause();
    let mut adjacent_params = vec![
        SqlVal::from(user_id),
        SqlVal::from(day_prev.as_str()),
        SqlVal::from(day_next.as_str()),
    ];
    adjacent_params.extend(excl_params.iter().cloned());
    let adjacent_planned = rt
        .db_all(
            &format!(
                "SELECT ps.scheduled_date, w.sport, w.name, w.spec_json, w.predicted_if
                 FROM planned_sessions ps
                 INNER JOIN workouts w ON w.id = ps.workout_id AND w.user_id = ps.user_id
                 WHERE ps.user_id = ?
                   AND ps.status != 'skipped'
                   AND ps.scheduled_date IN (?, ?){excl_sql}"
            ),
            &adjacent_params,
        )
        .await?;

    // Completed rides not already represented by a planned session (dedupe via completed_ride_uuid).
    let ride_params = vec![
        SqlVal::from(user_id),
        SqlVal::from(user_id),
        SqlVal::from(day_prev.as_str()),
        SqlVal::from(day_next.as_str()),
    ];
    let adjacent_rides = rt
        .db_all(
            "SELECT r.ride_day AS scheduled_date, r.sport, r.name,
                        w.spec_json, COALESCE(w.predicted_if, r.intensity_factor) AS predicted_if
                 FROM rides r
                 LEFT JOIN workouts w ON w.id = r.workout_id AND w.user_id = r.user_id
                 WHERE r.user_id = ?
                   AND r.ride_uuid NOT IN (
                     SELECT completed_ride_uuid FROM planned_sessions
                     WHERE user_id = ? AND completed_ride_uuid IS NOT NULL AND status = 'completed'
                   )
                   AND r.ride_day IN (?, ?)",
            &ride_params,
        )
        .await?;

    let mut adjacent_quality_run = false;
    let mut adjacent_key_endurance: Option<String> = None;
    let mut adjacent_heavy_strength: Option<String> = None;

    for row in adjacent_planned.iter().chain(adjacent_rides.iter()) {
        let adj_day = row_str(row, "scheduled_date");
        let adj_sport = row_str(row, "sport");
        let adj_name = row_str(row, "name");
        let adj_spec = row_opt_str(row, "spec_json")
            .and_then(|j| serde_json::from_str::<AnyWorkoutSpec>(&j).ok());
        if adj_sport == "running" {
            let is_qual = match adj_spec {
                Some(AnyWorkoutSpec::Running(ref rs)) => {
                    predict_run_workout_load_with_lthr(rs, threshold_pace, effective_lthr)
                        .is_quality_session
                }
                _ => row_opt_f64(row, "predicted_if").unwrap_or(0.0) >= 0.85,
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

            // Completed sessions count by actual ride distance; only unfinished (or ride-less)
            // planned sessions count by predicted distance, so nothing is double-counted.
            let mut week_params = vec![
                SqlVal::from(user_id),
                SqlVal::from(week_start.as_str()),
                SqlVal::from(week_end.as_str()),
            ];
            week_params.extend(excl_params.iter().cloned());
            let planned_week_rows = rt
                .db_all(
                    &format!(
                        "SELECT w.spec_json
                         FROM planned_sessions ps
                         INNER JOIN workouts w ON w.id = ps.workout_id AND w.user_id = ps.user_id
                         LEFT JOIN rides r ON r.ride_uuid = ps.completed_ride_uuid AND r.user_id = ps.user_id
                         WHERE ps.user_id = ? AND w.sport = 'running'
                           AND ps.scheduled_date >= ? AND ps.scheduled_date <= ?
                           AND (ps.status = 'planned'
                                OR (ps.status = 'completed' AND COALESCE(r.distance_m, 0) <= 0)){excl_sql}"
                    ),
                    &week_params,
                )
                .await?;
            let mut planned_week_km = 0.0_f64;
            for pr in &planned_week_rows {
                if let Ok(AnyWorkoutSpec::Running(run_s)) =
                    serde_json::from_str::<AnyWorkoutSpec>(&row_str(pr, "spec_json"))
                {
                    planned_week_km += f64::from(
                        predict_run_workout_load_with_lthr(&run_s, threshold_pace, effective_lthr)
                            .distance_m,
                    ) / 1000.0;
                }
            }

            let mut done_params = vec![
                SqlVal::from(user_id),
                SqlVal::from(week_start.as_str()),
                SqlVal::from(week_end.as_str()),
            ];
            let done_excl = if let ScheduleExclusion::Session(id) = exclusion {
                done_params.push(SqlVal::from(id));
                done_params.push(SqlVal::from(user_id));
                " AND ride_uuid NOT IN (SELECT completed_ride_uuid FROM planned_sessions WHERE id = ? AND user_id = ? AND completed_ride_uuid IS NOT NULL)"
            } else {
                ""
            };
            let done_row = rt
                .db_first(
                    &format!(
                        "SELECT COALESCE(SUM(distance_m), 0) AS dist_m
                         FROM rides
                         WHERE user_id = ? AND sport = 'running' AND ride_day >= ? AND ride_day <= ?{done_excl}"
                    ),
                    &done_params,
                )
                .await?;
            planned_week_km += done_row
                .and_then(|r| row_opt_f64(&r, "dist_m"))
                .map_or(0.0, |m| m / 1000.0);

            let rg = paincave_core::workout::validate_run_workout_guardrails(
                rs,
                &paincave_core::workout::RunGuardrailContext {
                    threshold_pace_s_per_km: Some(threshold_pace),
                    lthr_bpm: effective_lthr,
                    hrmax_bpm,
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
                && predict_run_workout_load_with_lthr(rs, threshold_pace, effective_lthr)
                    .is_quality_session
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
