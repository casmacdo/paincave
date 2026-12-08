//! Athlete profile, dated thresholds, coaching notes, training blocks, and PMC persistence.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::ensure_athlete_profile;
use crate::runtime::{
    Runtime, SqlRow, SqlVal, is_valid_day, iso_week_bounds, local_day, now_iso_utc, parse_json_or,
    row_bool, row_f64, row_i64, row_opt_f64, row_opt_i64, row_opt_str, row_str, shift_day,
    today_utc_day,
};
use paincave_core::physiology::{DailyPmcOptions, DailyPmcPoint, DailyTssInput, compute_daily_pmc};

/// Default threshold fallbacks when the athlete has not recorded any threshold snapshot yet.
pub const DEFAULT_FTP_WATTS: i64 = 250;
pub const DEFAULT_THRESHOLD_PACE_S_PER_KM: f64 = 270.0;
const MAX_PMC_DAYS: i64 = 14_610;

/// Resolve today's `YYYY-MM-DD` date in the athlete's configured IANA timezone (fallback UTC).
pub async fn athlete_local_today(rt: &dyn Runtime, user_id: &str) -> String {
    match rt
        .db_first(
            "SELECT timezone FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => local_day(rt, row_str(&row, "timezone").as_str()),
        _ => today_utc_day(rt),
    }
}

/// Serialized threshold snapshot returned across API routes and MCP tools.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThresholdSnapshot {
    pub id: Option<String>,
    pub effective_from: Option<String>,
    pub ftp_watts: Option<i64>,
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<i64>,
    pub hrmax_bpm: Option<i64>,
    pub hrrest_bpm: Option<i64>,
    pub cp_watts: Option<i64>,
    pub w_prime_j: Option<i64>,
    pub weight_kg: Option<f64>,
    pub notes: Option<String>,
    pub created_at: Option<String>,
}

impl Default for ThresholdSnapshot {
    fn default() -> Self {
        Self {
            id: None,
            effective_from: None,
            ftp_watts: Some(DEFAULT_FTP_WATTS),
            threshold_pace_s_per_km: Some(DEFAULT_THRESHOLD_PACE_S_PER_KM),
            lthr_bpm: Some(170),
            hrmax_bpm: Some(190),
            hrrest_bpm: Some(50),
            cp_watts: None,
            w_prime_j: None,
            weight_kg: Some(70.0),
            notes: None,
            created_at: None,
        }
    }
}

/// Convert a DB `athlete_profile` row into its API JSON representation with parsed `primary_sports` and `features`.
pub fn format_profile_row(row: &SqlRow) -> Value {
    let primary_sports: Vec<String> = parse_json_or(
        row_opt_str(row, "primary_sports_json").as_deref(),
        vec!["cycling".to_owned()],
    );
    let features: Value = parse_json_or(
        row_opt_str(row, "features_json").as_deref(),
        json!({ "indoor_trainer": true }),
    );
    json!({
        "user_id": row_str(row, "user_id"),
        "display_name": row_str(row, "display_name"),
        "timezone": row_str(row, "timezone"),
        "units": row_str(row, "units"),
        "primary_sports": primary_sports,
        "features": features,
        "created_at": row_str(row, "created_at"),
        "updated_at": row_str(row, "updated_at"),
    })
}

/// Fetch (or auto-create) the athlete profile for `user_id`.
pub async fn get_or_create_profile(rt: &dyn Runtime, user_id: &str) -> Result<Value, String> {
    if let Some(row) = rt
        .db_first(
            "SELECT user_id, display_name, timezone, units, primary_sports_json, features_json, created_at, updated_at
             FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?
    {
        return Ok(format_profile_row(&row));
    }

    let is_owner = user_id == crate::auth::DEFAULT_OWNER_USER_ID
        || crate::auth::resolve_primary_owner_user_id(rt)
            .await
            .map(|id| id == user_id)
            .unwrap_or(false);
    ensure_athlete_profile(rt, user_id, "Athlete", is_owner).await?;
    let row = rt
        .db_first(
            "SELECT user_id, display_name, timezone, units, primary_sports_json, features_json, created_at, updated_at
             FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Athlete profile missing after initialization".to_owned())?;
    Ok(format_profile_row(&row))
}

/// Resolve the most recent `athlete_thresholds` snapshot effective on or before `on_day`.
pub async fn get_effective_thresholds(
    rt: &dyn Runtime,
    user_id: &str,
    on_day: Option<&str>,
) -> Result<Option<ThresholdSnapshot>, String> {
    let row = match on_day {
        Some(day) => {
            rt.db_first(
                "SELECT id, effective_from, ftp_watts, threshold_pace_s_per_km, lthr_bpm, hrmax_bpm, hrrest_bpm, cp_watts, w_prime_j, weight_kg, notes, created_at
                 FROM athlete_thresholds
                 WHERE user_id = ? AND effective_from <= ?
                 ORDER BY effective_from DESC, created_at DESC LIMIT 1",
                &[SqlVal::from(user_id), SqlVal::from(day)],
            )
            .await?
        }
        None => {
            rt.db_first(
                "SELECT id, effective_from, ftp_watts, threshold_pace_s_per_km, lthr_bpm, hrmax_bpm, hrrest_bpm, cp_watts, w_prime_j, weight_kg, notes, created_at
                 FROM athlete_thresholds
                 WHERE user_id = ?
                 ORDER BY effective_from DESC, created_at DESC LIMIT 1",
                &[SqlVal::from(user_id)],
            )
            .await?
        }
    };

    Ok(row.map(|r| threshold_from_row(&r)))
}

fn threshold_from_row(r: &SqlRow) -> ThresholdSnapshot {
    ThresholdSnapshot {
        id: row_opt_str(r, "id"),
        effective_from: row_opt_str(r, "effective_from"),
        ftp_watts: row_opt_i64(r, "ftp_watts"),
        threshold_pace_s_per_km: row_opt_f64(r, "threshold_pace_s_per_km"),
        lthr_bpm: row_opt_i64(r, "lthr_bpm"),
        hrmax_bpm: row_opt_i64(r, "hrmax_bpm"),
        hrrest_bpm: row_opt_i64(r, "hrrest_bpm"),
        cp_watts: row_opt_i64(r, "cp_watts"),
        w_prime_j: row_opt_i64(r, "w_prime_j"),
        weight_kg: row_opt_f64(r, "weight_kg"),
        notes: row_opt_str(r, "notes"),
        created_at: row_opt_str(r, "created_at"),
    }
}

/// Fetch active training blocks with parsed `constraints` JSON objects.
pub async fn list_active_training_blocks(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<Vec<Value>, String> {
    let rows = rt
        .db_all(
            "SELECT id, user_id, name, sport, goal_event, target_date, phase, start_date, end_date, weekly_hours_target, constraints_json, active, created_at, updated_at
             FROM training_blocks
             WHERE user_id = ? AND active = 1
             ORDER BY start_date DESC, created_at DESC",
            &[SqlVal::from(user_id)],
        )
        .await?;
    Ok(rows.iter().map(format_block_row).collect())
}

/// Convert a DB `training_blocks` row into API JSON with parsed `constraints`.
pub fn format_block_row(r: &SqlRow) -> Value {
    let constraints: Value =
        parse_json_or(row_opt_str(r, "constraints_json").as_deref(), json!({}));
    json!({
        "id": row_str(r, "id"),
        "user_id": row_str(r, "user_id"),
        "name": row_str(r, "name"),
        "sport": row_opt_str(r, "sport"),
        "goal_event": row_opt_str(r, "goal_event"),
        "target_date": row_opt_str(r, "target_date"),
        "phase": row_str(r, "phase"),
        "start_date": row_str(r, "start_date"),
        "end_date": row_opt_str(r, "end_date"),
        "weekly_hours_target": row_f64(r, "weekly_hours_target"),
        "constraints": constraints,
        "active": row_bool(r, "active"),
        "created_at": row_str(r, "created_at"),
        "updated_at": row_str(r, "updated_at"),
    })
}

/// Fetch active (non-archived) coaching / memory notes for `user_id`.
pub async fn list_active_coaching_notes(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<Vec<Value>, String> {
    let rows = rt
        .db_all(
            "SELECT id, user_id, category, sport, content, active, created_at, updated_at
             FROM coaching_notes
             WHERE user_id = ? AND active = 1
             ORDER BY created_at DESC",
            &[SqlVal::from(user_id)],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|r| {
            json!({
                "id": row_str(r, "id"),
                "category": row_str(r, "category"),
                "sport": row_opt_str(r, "sport"),
                "content": row_str(r, "content"),
                "active": row_bool(r, "active"),
                "created_at": row_str(r, "created_at"),
                "updated_at": row_str(r, "updated_at"),
            })
        })
        .collect())
}

async fn load_prior_ctl_window(
    rt: &dyn Runtime,
    user_id: &str,
    start_day: &str,
) -> Result<Vec<f64>, String> {
    let win_start = shift_day(start_day, -7).unwrap_or_else(|| start_day.to_owned());
    let win_end = shift_day(start_day, -1).unwrap_or_else(|| start_day.to_owned());
    let win_rows = rt
        .db_all(
            "SELECT day, ctl FROM daily_pmc
             WHERE user_id = ? AND day >= ? AND day <= ?
             ORDER BY day ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(win_start),
                SqlVal::from(win_end),
            ],
        )
        .await?;
    let mut ctl_by_day: BTreeMap<String, f64> = BTreeMap::new();
    for r in &win_rows {
        ctl_by_day.insert(row_str(r, "day"), row_f64(r, "ctl"));
    }
    let mut window = Vec::with_capacity(7);
    for offset in -7..=-1 {
        let day_key = shift_day(start_day, offset).unwrap_or_default();
        window.push(ctl_by_day.get(&day_key).copied().unwrap_or(0.0));
    }
    Ok(window)
}

/// Recompute `daily_pmc` for `user_id` starting from `from_day` through `max(today, latest_ride_day)`.
/// Deletes stale trailing rows if rides were deleted so the series stays consistent.
pub async fn recompute_pmc_from_day(
    rt: &dyn Runtime,
    user_id: &str,
    from_day: &str,
) -> Result<Vec<DailyPmcPoint>, String> {
    let today = athlete_local_today(rt, user_id).await;

    let max_future_day = shift_day(&today, 365).unwrap_or_else(|| today.clone());
    let max_ride_row = rt
        .db_first(
            "SELECT MAX(ride_day) AS max_day FROM rides WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?;
    let max_ride_day = max_ride_row.and_then(|r| row_opt_str(&r, "max_day"));
    let end_day = match max_ride_day {
        Some(ref d) if d.as_str() > today.as_str() => {
            if d.as_str() > max_future_day.as_str() {
                max_future_day.clone()
            } else {
                d.clone()
            }
        }
        _ => today.clone(),
    };
    let earliest_allowed =
        shift_day(&end_day, -(MAX_PMC_DAYS - 1)).unwrap_or_else(|| end_day.clone());
    let clamped_from_day = if from_day < earliest_allowed.as_str() {
        earliest_allowed.as_str()
    } else {
        from_day
    };

    let prior_day_row = rt
        .db_first(
            "SELECT day, ctl, atl
             FROM daily_pmc
             WHERE user_id = ? AND day < ?
             ORDER BY day DESC LIMIT 1",
            &[SqlVal::from(user_id), SqlVal::from(clamped_from_day)],
        )
        .await?;

    let (initial_ctl, initial_atl, raw_start_day) = match prior_day_row {
        Some(ref r) => {
            let prior_day = row_str(r, "day");
            let next_after =
                shift_day(&prior_day, 1).unwrap_or_else(|| clamped_from_day.to_owned());
            let effective_start = if next_after.as_str() < clamped_from_day {
                next_after
            } else {
                clamped_from_day.to_owned()
            };
            (row_f64(r, "ctl"), row_f64(r, "atl"), effective_start)
        }
        None => (0.0, 0.0, clamped_from_day.to_owned()),
    };
    let start_day = if raw_start_day.as_str() < earliest_allowed.as_str() {
        earliest_allowed
    } else {
        raw_start_day
    };

    let prior_ctl_window = load_prior_ctl_window(rt, user_id, &start_day).await?;

    let agg_rows = rt
        .db_all(
            "SELECT ride_day AS day, COALESCE(SUM(tss), 0) AS total_tss
             FROM rides
             WHERE user_id = ? AND ride_day >= ?
             GROUP BY ride_day
             ORDER BY ride_day ASC",
            &[SqlVal::from(user_id), SqlVal::from(start_day.as_str())],
        )
        .await?;

    let inputs: Vec<DailyTssInput> = agg_rows
        .iter()
        .map(|r| DailyTssInput {
            day: row_str(r, "day"),
            total_tss: row_f64(r, "total_tss"),
        })
        .collect();

    let points = compute_daily_pmc(
        &inputs,
        Some(DailyPmcOptions {
            start_day: Some(start_day.clone()),
            end_day: Some(end_day.clone()),
            initial_ctl: Some(initial_ctl),
            initial_atl: Some(initial_atl),
            prior_ctl_window: Some(prior_ctl_window),
        }),
    )?;

    // Upsert 10 PMC rows per statement, with batches capped at 50 statements.
    let now = now_iso_utc(rt);
    let mut stmts: Vec<(String, Vec<SqlVal>)> = Vec::new();
    for chunk in points.chunks(10) {
        let value_groups = (0..chunk.len())
            .map(|_| "(?, ?, ?, ?, ?, ?, ?, ?)")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO daily_pmc (user_id, day, total_tss, ctl, atl, tsb, ramp_rate_7d, updated_at)
             VALUES {value_groups}
             ON CONFLICT(user_id, day) DO UPDATE SET
               total_tss = excluded.total_tss,
               ctl = excluded.ctl,
               atl = excluded.atl,
               tsb = excluded.tsb,
               ramp_rate_7d = excluded.ramp_rate_7d,
               updated_at = excluded.updated_at"
        );
        let mut params = Vec::with_capacity(chunk.len() * 8);
        for p in chunk {
            params.push(SqlVal::from(user_id));
            params.push(SqlVal::from(p.day.as_str()));
            params.push(SqlVal::from(p.total_tss));
            params.push(SqlVal::from(p.ctl));
            params.push(SqlVal::from(p.atl));
            params.push(SqlVal::from(p.tsb));
            params.push(SqlVal::from(p.ramp_rate_7d));
            params.push(SqlVal::from(now.as_str()));
        }
        stmts.push((sql, params));
    }
    for chunk in stmts.chunks(50) {
        rt.db_batch(chunk.to_vec()).await?;
    }

    rt.db_run(
        "DELETE FROM daily_pmc WHERE user_id = ? AND day > ?",
        &[SqlVal::from(user_id), SqlVal::from(end_day)],
    )
    .await?;

    Ok(points)
}

/// Project future CTL/ATL/TSB through `target_end_day` by incorporating planned sessions.
pub async fn project_pmc_with_planned_sessions(
    rt: &dyn Runtime,
    user_id: &str,
    target_end_day: &str,
) -> Result<Vec<DailyPmcPoint>, String> {
    project_pmc_with_planned_sessions_range(rt, user_id, None, target_end_day).await
}

/// Project future CTL/ATL/TSB (or bounded historical PMC when `target_end_day < today`)
/// with an optional lower bound `historical_start_day`.
pub async fn project_pmc_with_planned_sessions_range(
    rt: &dyn Runtime,
    user_id: &str,
    historical_start_day: Option<&str>,
    target_end_day: &str,
) -> Result<Vec<DailyPmcPoint>, String> {
    let today = athlete_local_today(rt, user_id).await;
    let max_end_day = shift_day(&today, 365).unwrap_or_else(|| today.clone());
    let end_day = if !is_valid_day(target_end_day) {
        today.clone()
    } else if target_end_day > max_end_day.as_str() {
        max_end_day
    } else {
        target_end_day.to_owned()
    };

    if end_day.as_str() < today.as_str() {
        let start_date = historical_start_day
            .filter(|d| is_valid_day(d))
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| shift_day(&end_day, -365).unwrap_or_else(|| end_day.clone()));
        let rows = rt
            .db_all(
                "SELECT day, total_tss, ctl, atl, tsb, ramp_rate_7d
                 FROM daily_pmc
                 WHERE user_id = ? AND day >= ? AND day <= ?
                 ORDER BY day ASC",
                &[
                    SqlVal::from(user_id),
                    SqlVal::from(start_date.as_str()),
                    SqlVal::from(end_day.as_str()),
                ],
            )
            .await?;
        return Ok(rows
            .iter()
            .map(|r| DailyPmcPoint {
                day: row_str(r, "day"),
                total_tss: row_f64(r, "total_tss"),
                ctl: row_f64(r, "ctl"),
                atl: row_f64(r, "atl"),
                tsb: row_f64(r, "tsb"),
                ramp_rate_7d: row_f64(r, "ramp_rate_7d"),
            })
            .collect());
    }

    let today_actual = rt
        .db_first(
            "SELECT day, total_tss, ctl, atl FROM daily_pmc
             WHERE user_id = ? AND day = ?",
            &[SqlVal::from(user_id), SqlVal::from(today.as_str())],
        )
        .await?;
    let today_actual_tss = today_actual
        .as_ref()
        .map(|r| row_f64(r, "total_tss"))
        .unwrap_or(0.0);

    let yesterday = shift_day(&today, -1).unwrap_or_else(|| today.clone());
    let planned_today_row = rt
        .db_first(
            "SELECT COUNT(*) AS planned_count,
                    COALESCE(SUM(w.predicted_tss), 0) AS planned_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id AND w.user_id = ps.user_id
             WHERE ps.user_id = ?
               AND ps.status = 'planned'
               AND ps.scheduled_date = ?",
            &[SqlVal::from(user_id), SqlVal::from(today.as_str())],
        )
        .await?;
    let planned_today_count = planned_today_row
        .as_ref()
        .map(|r| row_i64(r, "planned_count"))
        .unwrap_or(0);
    let remaining_work_today = planned_today_count > 0;

    let (init_ctl, init_atl, start_day) = if remaining_work_today {
        let yesterday_baseline = rt
            .db_first(
                "SELECT day, ctl, atl FROM daily_pmc
                 WHERE user_id = ? AND day = ?",
                &[SqlVal::from(user_id), SqlVal::from(yesterday.as_str())],
            )
            .await?;
        let yesterday_or_prior = match yesterday_baseline {
            Some(r) => Some(r),
            None => {
                rt.db_first(
                    "SELECT day, ctl, atl FROM daily_pmc
                     WHERE user_id = ? AND day <= ?
                     ORDER BY day DESC LIMIT 1",
                    &[SqlVal::from(user_id), SqlVal::from(yesterday.as_str())],
                )
                .await?
            }
        };
        match yesterday_or_prior {
            Some(r) => {
                let bday = row_str(&r, "day");
                let next_day = shift_day(&bday, 1).unwrap_or_else(|| today.clone());
                (row_f64(&r, "ctl"), row_f64(&r, "atl"), next_day)
            }
            None => (0.0, 0.0, today.clone()),
        }
    } else {
        let baseline = rt
            .db_first(
                "SELECT day, ctl, atl FROM daily_pmc
                 WHERE user_id = ? AND day <= ?
                 ORDER BY day DESC LIMIT 1",
                &[SqlVal::from(user_id), SqlVal::from(today.as_str())],
            )
            .await?;
        match baseline {
            Some(r) => {
                let bday = row_str(&r, "day");
                let next_day = shift_day(&bday, 1).unwrap_or_else(|| today.clone());
                (row_f64(&r, "ctl"), row_f64(&r, "atl"), next_day)
            }
            None => (0.0, 0.0, today.clone()),
        }
    };

    if start_day.as_str() > end_day.as_str() {
        let rows = rt
            .db_all(
                "SELECT day, total_tss, ctl, atl, tsb, ramp_rate_7d
                 FROM daily_pmc
                 WHERE user_id = ? AND day = ?
                 ORDER BY day ASC",
                &[SqlVal::from(user_id), SqlVal::from(end_day.as_str())],
            )
            .await?;
        return Ok(rows
            .iter()
            .map(|r| DailyPmcPoint {
                day: row_str(r, "day"),
                total_tss: row_f64(r, "total_tss"),
                ctl: row_f64(r, "ctl"),
                atl: row_f64(r, "atl"),
                tsb: row_f64(r, "tsb"),
                ramp_rate_7d: row_f64(r, "ramp_rate_7d"),
            })
            .collect());
    }

    let prior_ctl_window = load_prior_ctl_window(rt, user_id, &start_day).await?;

    let planned_rows = rt
        .db_all(
            "SELECT ps.scheduled_date AS day, COALESCE(SUM(w.predicted_tss), 0) AS planned_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id AND w.user_id = ps.user_id
             WHERE ps.user_id = ?
               AND ps.status = 'planned'
               AND ps.scheduled_date >= ?
               AND ps.scheduled_date <= ?
             GROUP BY ps.scheduled_date",
            &[
                SqlVal::from(user_id),
                SqlVal::from(today.as_str()),
                SqlVal::from(end_day.as_str()),
            ],
        )
        .await?;

    let mut tss_by_day: BTreeMap<String, f64> = BTreeMap::new();
    for r in &planned_rows {
        let day = row_str(r, "day");
        let planned_tss = row_f64(r, "planned_tss");
        *tss_by_day.entry(day).or_insert(0.0) += planned_tss.max(0.0);
    }
    if start_day.as_str() <= today.as_str() && end_day.as_str() >= today.as_str() {
        *tss_by_day.entry(today.clone()).or_insert(0.0) += today_actual_tss.max(0.0);
    }
    let inputs: Vec<DailyTssInput> = tss_by_day
        .into_iter()
        .map(|(day, total_tss)| DailyTssInput { day, total_tss })
        .collect();

    compute_daily_pmc(
        &inputs,
        Some(DailyPmcOptions {
            start_day: Some(start_day),
            end_day: Some(end_day.to_owned()),
            initial_ctl: Some(init_ctl),
            initial_atl: Some(init_atl),
            prior_ctl_window: Some(prior_ctl_window),
        }),
    )
}

/// Fetch earliest recorded ride day for full multi-year PMC rebuilds.
pub async fn find_earliest_ride_day(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<Option<String>, String> {
    let row = rt
        .db_first(
            "SELECT MIN(ride_day) AS min_day FROM rides WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?;
    Ok(row.and_then(|r| row_opt_str(&r, "min_day")))
}

/// Compute ISO week `(mon, sun)` helper exposed for schedule/running guardrails.
pub fn week_bounds(day: &str) -> Option<(String, String)> {
    iso_week_bounds(day)
}
