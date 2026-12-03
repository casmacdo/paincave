//! 13 read-only MCP tools with resilient LLM-argument coercion.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::runtime::{
    Runtime, SqlVal, is_valid_day, row_f64, row_i64, row_opt_f64, row_opt_i64, row_opt_str,
    row_str, shift_day, today_utc_day,
};
use crate::services::fitness_service::{
    compute_biometrics_baseline, get_biometrics_history, get_fitness_overview,
};
use crate::services::pmc_store::{
    get_effective_thresholds, get_or_create_profile, list_active_coaching_notes,
    list_active_training_blocks, project_pmc_with_planned_sessions,
};
use crate::services::rides_service::{format_interval_row, format_ride_row};
use crate::services::workouts_service::format_workout_row;
use paincave_core::fit::{downsample_records, parse_fit_records, unwrap_fit_zip_bytes_checked};
use paincave_core::physiology::to_fixed_dp;

/// Tool descriptor returned by MCP `tools/list`.
#[derive(Debug, Clone)]
pub struct McpToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: fn() -> Value,
}

/// Coerce optional integer arguments that LLMs may pass as strings (`"42"`) or `null`/`""`.
pub fn arg_opt_i64(args: &Map<String, Value>, key: &str) -> Result<Option<i64>, String> {
    let Some(val) = args.get(key) else {
        return Ok(None);
    };
    match val {
        Value::Null => Ok(None),
        Value::Number(n) => n
            .as_i64()
            .or_else(|| {
                n.as_f64()
                    .filter(|f| f.is_finite())
                    .map(|f| f.round() as i64)
            })
            .map(Some)
            .ok_or_else(|| format!("Argument '{key}' must be an integer")),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                trimmed
                    .parse::<f64>()
                    .ok()
                    .filter(|f| f.is_finite())
                    .map(|f| Some(f.round() as i64))
                    .ok_or_else(|| format!("Argument '{key}' must be an integer"))
            }
        }
        _ => Err(format!("Argument '{key}' must be an integer")),
    }
}

/// Coerce optional float arguments that LLMs may pass as strings or `null`/`""`.
pub fn arg_opt_f64(args: &Map<String, Value>, key: &str) -> Result<Option<f64>, String> {
    let Some(val) = args.get(key) else {
        return Ok(None);
    };
    match val {
        Value::Null => Ok(None),
        Value::Number(n) => n
            .as_f64()
            .filter(|f| f.is_finite())
            .map(Some)
            .ok_or_else(|| format!("Argument '{key}' must be a number")),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                trimmed
                    .parse::<f64>()
                    .ok()
                    .filter(|f| f.is_finite())
                    .map(Some)
                    .ok_or_else(|| format!("Argument '{key}' must be a number"))
            }
        }
        _ => Err(format!("Argument '{key}' must be a number")),
    }
}

/// Coerce optional string arguments (`""` and `null` become `None`).
pub fn arg_opt_str(args: &Map<String, Value>, key: &str) -> Option<String> {
    match args.get(key) {
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_owned())
            }
        }
        _ => None,
    }
}

/// Coerce optional boolean arguments (accepts booleans or `"true"`/`"false"`).
pub fn arg_opt_bool(args: &Map<String, Value>, key: &str) -> Result<Option<bool>, String> {
    let Some(val) = args.get(key) else {
        return Ok(None);
    };
    match val {
        Value::Null => Ok(None),
        Value::Bool(b) => Ok(Some(*b)),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "" => Ok(None),
            "true" | "1" => Ok(Some(true)),
            "false" | "0" => Ok(Some(false)),
            _ => Err(format!("Argument '{key}' must be a boolean")),
        },
        _ => Err(format!("Argument '{key}' must be a boolean")),
    }
}

/// Catalog of all 13 read-only MCP tools.
pub fn read_tool_specs() -> &'static [McpToolSpec] {
    &[
        McpToolSpec {
            name: "get_health_and_training_brief",
            description: "Single-call holistic snapshot: athlete profile, thresholds, active blocks, coaching memory notes, 7d vs 60d readiness biometrics, multi-sport training load & running ACWR, recent activities, and upcoming 7-day calendar.",
            input_schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "days": { "type": "integer", "minimum": 7, "maximum": 30, "description": "Lookback window in days for recent activities (default 14)." }
                    }
                })
            },
        },
        McpToolSpec {
            name: "get_biometrics_history",
            description: "Fetch daily readiness biometrics (HRV RMSSD, resting HR, sleep stages & score, Body Battery, weight) and 7d vs 60d baseline summary.",
            input_schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "days": { "type": "integer", "minimum": 7, "maximum": 180, "description": "Lookback window in days (default 60)." }
                    }
                })
            },
        },
        McpToolSpec {
            name: "get_athlete_context",
            description: "Return athlete profile, latest and historical dated thresholds, active training blocks, and active coaching/memory notes.",
            input_schema: || json!({ "type": "object", "properties": {} }),
        },
        McpToolSpec {
            name: "get_fitness_overview",
            description: "Return current PMC (CTL/ATL/TSB/ramp_rate_7d), daily PMC series, weekly TSS rollups, 42d/90d MMP peak curves, and CP/W' estimate.",
            input_schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "days": { "type": "integer", "minimum": 7, "maximum": 365, "description": "Days of PMC/rollup history (default 42)." }
                    }
                })
            },
        },
        McpToolSpec {
            name: "list_recent_rides",
            description: "List compact summaries of recent rides/activities over the last N days.",
            input_schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "days": { "type": "integer", "minimum": 1, "maximum": 365 },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 100 },
                        "source": { "type": "string" },
                        "sport": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "list_activities",
            description: "List multi-sport activities filtered by date range, sport, or source.",
            input_schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "start_date": { "type": "string" },
                        "end_date": { "type": "string" },
                        "days": { "type": "integer", "minimum": 1, "maximum": 365 },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 100 },
                        "sport": { "type": "string" },
                        "source": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "get_ride_detail",
            description: "Fetch full metrics, intervals, peak powers, lap splits, and linked workout for a ride.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["ride_uuid"],
                    "properties": {
                        "ride_uuid": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "get_activity_detail",
            description: "Alias of get_ride_detail accepting either activity_uuid or ride_uuid.",
            input_schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "activity_uuid": { "type": "string" },
                        "ride_uuid": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "get_ride_timeseries",
            description: "Decode stored .fit telemetry from R2 and downsample into N-second average buckets.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["ride_uuid"],
                    "properties": {
                        "ride_uuid": { "type": "string" },
                        "bucket_seconds": { "type": "integer", "minimum": 5, "maximum": 300 }
                    }
                })
            },
        },
        McpToolSpec {
            name: "get_calendar",
            description: "Fetch planned sessions, completed activities, and deterministic projected PMC curve over [start_date, end_date].",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["start_date", "end_date"],
                    "properties": {
                        "start_date": { "type": "string" },
                        "end_date": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "list_workouts",
            description: "List non-archived structured workouts in the user's library.",
            input_schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "sport": { "type": "string" },
                        "category": { "type": "string" },
                        "query": { "type": "string" },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                    }
                })
            },
        },
        McpToolSpec {
            name: "get_workout",
            description: "Fetch complete workout specification JSON and predicted physiological metrics.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["workout_id"],
                    "properties": {
                        "workout_id": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "get_training_history_summary",
            description: "Return compact multi-year rollups by year/month/sport, peak CTL per year, and yearly 60s/300s/1200s power bests.",
            input_schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "years": { "type": "integer", "minimum": 1, "maximum": 15 },
                        "sport": { "type": "string" }
                    }
                })
            },
        },
    ]
}

/// Attempt to dispatch a read tool call; returns `None` if `name` belongs to write tools or is unknown.
pub async fn dispatch_read_tool(
    rt: &dyn Runtime,
    user_id: &str,
    name: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value, String>> {
    match name {
        "get_health_and_training_brief" => Some(tool_health_brief(rt, user_id, args).await),
        "get_biometrics_history" => Some(tool_biometrics_history(rt, user_id, args).await),
        "get_athlete_context" => Some(tool_athlete_context(rt, user_id).await),
        "get_fitness_overview" => Some(tool_fitness_overview(rt, user_id, args).await),
        "list_recent_rides" => Some(tool_list_recent_rides(rt, user_id, args).await),
        "list_activities" => Some(tool_list_activities(rt, user_id, args).await),
        "get_ride_detail" | "get_activity_detail" => {
            Some(tool_get_activity_detail(rt, user_id, args).await)
        }
        "get_ride_timeseries" => Some(tool_ride_timeseries(rt, user_id, args).await),
        "get_calendar" => Some(tool_get_calendar(rt, user_id, args).await),
        "list_workouts" => Some(tool_list_workouts(rt, user_id, args).await),
        "get_workout" => Some(tool_get_workout(rt, user_id, args).await),
        "get_training_history_summary" => Some(tool_history_summary(rt, user_id, args).await),
        _ => None,
    }
}

async fn tool_health_brief(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let days = arg_opt_i64(args, "days")?.unwrap_or(14).clamp(7, 30);
    let today = today_utc_day(rt);
    let since_recent = shift_day(&today, -(days - 1)).unwrap_or_else(|| today.clone());
    let since_7d = shift_day(&today, -6).unwrap_or_else(|| today.clone());
    let since_28d = shift_day(&today, -27).unwrap_or_else(|| today.clone());
    let upcoming_end = shift_day(&today, 7).unwrap_or_else(|| today.clone());

    let profile = get_or_create_profile(rt, user_id).await?;
    let latest_thresholds = get_effective_thresholds(rt, user_id, None).await?;
    let active_blocks = list_active_training_blocks(rt, user_id).await?;
    let active_memory_notes = list_active_coaching_notes(rt, user_id).await?;
    let readiness = compute_biometrics_baseline(rt, user_id).await?;

    let latest_pmc = rt
        .db_first(
            "SELECT day, total_tss, ctl, atl, tsb, ramp_rate_7d
             FROM daily_pmc WHERE user_id = ? AND day <= ? ORDER BY day DESC LIMIT 1",
            &[SqlVal::from(user_id), SqlVal::from(today.as_str())],
        )
        .await?;
    let current_pmc = match latest_pmc {
        Some(ref r) => json!({
            "day": row_str(r, "day"),
            "total_tss": row_f64(r, "total_tss"),
            "ctl": row_f64(r, "ctl"),
            "atl": row_f64(r, "atl"),
            "tsb": row_f64(r, "tsb"),
            "ramp_rate_7d": row_f64(r, "ramp_rate_7d"),
        }),
        None => json!({
            "day": today,
            "total_tss": 0.0,
            "ctl": 0.0,
            "atl": 0.0,
            "tsb": 0.0,
            "ramp_rate_7d": 0.0,
        }),
    };

    // 7d load breakdown by sport + 28d running volume ACWR
    let last_7d_rows = rt
        .db_all(
            "SELECT sport, COUNT(*) AS sessions, COALESCE(SUM(duration_s), 0) AS duration_s,
                    COALESCE(SUM(tss), 0) AS tss, COALESCE(SUM(distance_m), 0) AS distance_m
             FROM rides WHERE user_id = ? AND ride_day >= ? AND ride_day <= ?
             GROUP BY sport",
            &[
                SqlVal::from(user_id),
                SqlVal::from(since_7d.as_str()),
                SqlVal::from(today.as_str()),
            ],
        )
        .await?;

    let mut running_7d_m = 0.0_f64;
    let mut by_sport = Map::new();
    for r in &last_7d_rows {
        let sp = row_str(r, "sport");
        let dist_m = row_f64(r, "distance_m");
        if sp == "running" {
            running_7d_m = dist_m;
        }
        by_sport.insert(
            sp,
            json!({
                "sessions": row_i64(r, "sessions"),
                "hours": to_fixed_dp(row_f64(r, "duration_s") / 3600.0, 2),
                "tss": to_fixed_dp(row_f64(r, "tss"), 1),
                "distance_km": to_fixed_dp(dist_m / 1000.0, 2),
            }),
        );
    }

    let run_28d_row = rt
        .db_first(
            "SELECT COALESCE(SUM(distance_m), 0) AS dist_m
             FROM rides WHERE user_id = ? AND sport = 'running' AND ride_day >= ? AND ride_day <= ?",
            &[
                SqlVal::from(user_id),
                SqlVal::from(since_28d.as_str()),
                SqlVal::from(today.as_str()),
            ],
        )
        .await?;
    let run_28d_m = run_28d_row.map(|r| row_f64(&r, "dist_m")).unwrap_or(0.0);
    let running_7d_km = to_fixed_dp(running_7d_m / 1000.0, 2);
    let running_28d_weekly_avg_km = to_fixed_dp((run_28d_m / 1000.0) / 4.0, 2);
    let running_acwr = if running_28d_weekly_avg_km > 0.0 {
        Some(to_fixed_dp(running_7d_km / running_28d_weekly_avg_km, 2))
    } else {
        None
    };

    let recent_rows = rt
        .db_all(
            "SELECT ride_uuid, name, sport, ride_day, duration_s, distance_m, tss,
                    np_watts, avg_pace_s_per_km, avg_hr, rpe
             FROM rides
             WHERE user_id = ? AND ride_day >= ? AND ride_day <= ?
             ORDER BY started_at DESC LIMIT 25",
            &[
                SqlVal::from(user_id),
                SqlVal::from(since_recent),
                SqlVal::from(today.as_str()),
            ],
        )
        .await?;
    let recent_activities: Vec<Value> = recent_rows
        .iter()
        .map(|r| {
            json!({
                "ride_uuid": row_str(r, "ride_uuid"),
                "name": row_str(r, "name"),
                "sport": row_str(r, "sport"),
                "ride_day": row_str(r, "ride_day"),
                "duration_s": row_i64(r, "duration_s"),
                "distance_m": row_opt_f64(r, "distance_m"),
                "tss": row_f64(r, "tss"),
                "np_watts": row_opt_i64(r, "np_watts"),
                "avg_pace_s_per_km": row_opt_f64(r, "avg_pace_s_per_km"),
                "avg_hr": row_opt_i64(r, "avg_hr"),
                "rpe": row_opt_i64(r, "rpe"),
            })
        })
        .collect();

    let upcoming_rows = rt
        .db_all(
            "SELECT ps.id, ps.scheduled_date, ps.workout_id, ps.status, ps.coach_rationale,
                    w.name AS workout_name, w.sport AS workout_sport, w.duration_s, w.predicted_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id
             WHERE ps.user_id = ? AND ps.scheduled_date >= ? AND ps.scheduled_date <= ?
             ORDER BY ps.scheduled_date ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(today),
                SqlVal::from(upcoming_end),
            ],
        )
        .await?;
    let upcoming_calendar: Vec<Value> = upcoming_rows
        .iter()
        .map(|r| {
            json!({
                "id": row_str(r, "id"),
                "scheduled_date": row_str(r, "scheduled_date"),
                "workout_id": row_str(r, "workout_id"),
                "workout_name": row_str(r, "workout_name"),
                "workout_sport": row_str(r, "workout_sport"),
                "status": row_str(r, "status"),
                "duration_s": row_i64(r, "duration_s"),
                "predicted_tss": row_opt_f64(r, "predicted_tss"),
                "coach_rationale": row_str(r, "coach_rationale"),
            })
        })
        .collect();

    Ok(json!({
        "athlete": profile,
        "latest_thresholds": latest_thresholds,
        "active_blocks": active_blocks,
        "active_memory_notes": active_memory_notes,
        "readiness": readiness,
        "training_load": {
            "current_pmc": current_pmc,
            "last_7d_sessions_by_sport": Value::Object(by_sport),
            "running_7d_km": running_7d_km,
            "running_28d_weekly_avg_km": running_28d_weekly_avg_km,
            "running_acwr": running_acwr,
        },
        "recent_activities": recent_activities,
        "upcoming_calendar": upcoming_calendar,
    }))
}

async fn tool_biometrics_history(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let days = arg_opt_i64(args, "days")?.unwrap_or(60).clamp(7, 180);
    get_biometrics_history(rt, user_id, days).await
}

async fn tool_athlete_context(rt: &dyn Runtime, user_id: &str) -> Result<Value, String> {
    let profile = get_or_create_profile(rt, user_id).await?;
    let latest_thresholds = get_effective_thresholds(rt, user_id, None).await?;
    let th_rows = rt
        .db_all(
            "SELECT * FROM athlete_thresholds WHERE user_id = ? ORDER BY effective_from DESC, created_at DESC LIMIT 10",
            &[SqlVal::from(user_id)],
        )
        .await?;
    let active_blocks = list_active_training_blocks(rt, user_id).await?;
    let coaching_notes = list_active_coaching_notes(rt, user_id).await?;

    Ok(json!({
        "profile": profile,
        "latest_thresholds": latest_thresholds,
        "threshold_history": th_rows,
        "active_blocks": active_blocks,
        "coaching_notes": coaching_notes,
    }))
}

async fn tool_fitness_overview(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let days = arg_opt_i64(args, "days")?.unwrap_or(42).clamp(7, 365);
    get_fitness_overview(rt, user_id, days).await
}

async fn tool_list_recent_rides(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let days = arg_opt_i64(args, "days")?.unwrap_or(28).clamp(1, 365);
    let limit = arg_opt_i64(args, "limit")?.unwrap_or(20).clamp(1, 100);
    let source = arg_opt_str(args, "source");
    let sport = arg_opt_str(args, "sport");

    let today = today_utc_day(rt);
    let since = shift_day(&today, -(days - 1)).unwrap_or_else(|| today.clone());

    let mut sql = "SELECT * FROM rides WHERE user_id = ? AND ride_day >= ?".to_owned();
    let mut params = vec![SqlVal::from(user_id), SqlVal::from(since)];
    if let Some(ref src) = source {
        sql.push_str(" AND source = ?");
        params.push(SqlVal::from(src.as_str()));
    }
    if let Some(ref sp) = sport {
        sql.push_str(" AND sport = ?");
        params.push(SqlVal::from(sp.as_str()));
    }
    sql.push_str(" ORDER BY started_at DESC LIMIT ?");
    params.push(SqlVal::from(limit));

    let rows = rt.db_all(&sql, &params).await?;
    let rides: Vec<Value> = rows.iter().map(format_ride_row).collect();
    Ok(json!({ "rides": rides }))
}

async fn tool_list_activities(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let days = arg_opt_i64(args, "days")?.unwrap_or(28).clamp(1, 365);
    let limit = arg_opt_i64(args, "limit")?.unwrap_or(25).clamp(1, 100);
    let source = arg_opt_str(args, "source");
    let sport = arg_opt_str(args, "sport");
    let today = today_utc_day(rt);

    let start_date = arg_opt_str(args, "start_date")
        .unwrap_or_else(|| shift_day(&today, -(days - 1)).unwrap_or_else(|| today.clone()));
    let end_date = arg_opt_str(args, "end_date").unwrap_or(today);
    if !is_valid_day(&start_date) || !is_valid_day(&end_date) {
        return Err("start_date and end_date must be valid YYYY-MM-DD".to_owned());
    }

    let mut sql =
        "SELECT * FROM rides WHERE user_id = ? AND ride_day >= ? AND ride_day <= ?".to_owned();
    let mut params = vec![
        SqlVal::from(user_id),
        SqlVal::from(start_date),
        SqlVal::from(end_date),
    ];
    if let Some(ref sp) = sport {
        sql.push_str(" AND sport = ?");
        params.push(SqlVal::from(sp.as_str()));
    }
    if let Some(ref src) = source {
        sql.push_str(" AND source = ?");
        params.push(SqlVal::from(src.as_str()));
    }
    sql.push_str(" ORDER BY started_at DESC LIMIT ?");
    params.push(SqlVal::from(limit));

    let rows = rt.db_all(&sql, &params).await?;
    let activities: Vec<Value> = rows.iter().map(format_ride_row).collect();
    Ok(json!({ "activities": activities }))
}

async fn tool_get_activity_detail(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let ride_uuid = arg_opt_str(args, "activity_uuid")
        .or_else(|| arg_opt_str(args, "ride_uuid"))
        .ok_or_else(|| "ride_uuid or activity_uuid is required".to_owned())?;

    let ride = rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| format!("Activity not found: {ride_uuid}"))?;

    let intervals = rt
        .db_all(
            "SELECT * FROM ride_intervals WHERE ride_uuid = ? ORDER BY step_index ASC",
            &[SqlVal::from(ride_uuid.as_str())],
        )
        .await?
        .iter()
        .map(format_interval_row)
        .collect::<Vec<Value>>();

    let peaks = rt
        .db_all(
            "SELECT duration_s, watts, w_per_kg FROM ride_peaks WHERE ride_uuid = ? ORDER BY duration_s ASC",
            &[SqlVal::from(ride_uuid.as_str())],
        )
        .await?
        .iter()
        .map(|r| {
            json!({
                "duration_s": row_i64(r, "duration_s"),
                "watts": row_i64(r, "watts"),
                "w_per_kg": row_opt_f64(r, "w_per_kg"),
            })
        })
        .collect::<Vec<Value>>();

    let laps = rt
        .db_all(
            "SELECT lap_index, duration_s, distance_m, avg_pace_s_per_km, gap_s_per_km,
                    avg_power, avg_hr, max_hr, avg_cadence, elevation_gain_m, elevation_loss_m
             FROM activity_laps WHERE ride_uuid = ? AND user_id = ? ORDER BY lap_index ASC",
            &[SqlVal::from(ride_uuid.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .iter()
        .map(|r| {
            json!({
                "lap_index": row_i64(r, "lap_index"),
                "duration_s": row_i64(r, "duration_s"),
                "distance_m": row_opt_f64(r, "distance_m"),
                "avg_pace_s_per_km": row_opt_f64(r, "avg_pace_s_per_km"),
                "gap_s_per_km": row_opt_f64(r, "gap_s_per_km"),
                "avg_power": row_opt_i64(r, "avg_power"),
                "avg_hr": row_opt_i64(r, "avg_hr"),
                "max_hr": row_opt_i64(r, "max_hr"),
                "avg_cadence": row_opt_i64(r, "avg_cadence"),
                "elevation_gain_m": row_opt_f64(r, "elevation_gain_m"),
                "elevation_loss_m": row_opt_f64(r, "elevation_loss_m"),
            })
        })
        .collect::<Vec<Value>>();

    let workout = match row_opt_str(&ride, "workout_id") {
        Some(wid) => rt
            .db_first(
                "SELECT * FROM workouts WHERE id = ? AND user_id = ?",
                &[SqlVal::from(wid), SqlVal::from(user_id)],
            )
            .await?
            .map(|r| format_workout_row(&r)),
        None => None,
    };

    Ok(json!({
        "ride": format_ride_row(&ride),
        "intervals": intervals,
        "peaks": peaks,
        "laps": laps,
        "workout": workout,
    }))
}

async fn tool_ride_timeseries(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let ride_uuid =
        arg_opt_str(args, "ride_uuid").ok_or_else(|| "ride_uuid is required".to_owned())?;
    let bucket_s = arg_opt_i64(args, "bucket_seconds")?
        .unwrap_or(30)
        .clamp(5, 300) as u32;

    let ride = rt
        .db_first(
            "SELECT name, r2_fit_key FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| format!("Ride not found: {ride_uuid}"))?;

    let r2_key = row_str(&ride, "r2_fit_key");
    let raw = rt
        .r2_get(&r2_key)
        .await?
        .filter(|b| !b.is_empty())
        .ok_or_else(|| "FIT telemetry not available in storage".to_owned())?;
    let fit_bytes = unwrap_fit_zip_bytes_checked(&raw)?;
    let parsed = parse_fit_records(&fit_bytes)?;
    let points = downsample_records(&parsed.samples, bucket_s);

    Ok(json!({
        "ride_uuid": ride_uuid,
        "name": row_str(&ride, "name"),
        "bucket_seconds": bucket_s,
        "raw_samples": parsed.samples.len(),
        "points": points,
    }))
}

async fn tool_get_calendar(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let start_date =
        arg_opt_str(args, "start_date").ok_or_else(|| "start_date is required".to_owned())?;
    let end_date =
        arg_opt_str(args, "end_date").ok_or_else(|| "end_date is required".to_owned())?;
    if !is_valid_day(&start_date) || !is_valid_day(&end_date) || start_date > end_date {
        return Err("Invalid start_date or end_date (expected YYYY-MM-DD)".to_owned());
    }

    let planned = rt
        .db_all(
            "SELECT ps.*, w.name AS workout_name, w.sport AS workout_sport, w.category AS workout_category,
                    w.duration_s AS workout_duration_s, w.predicted_tss AS workout_predicted_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id
             WHERE ps.user_id = ? AND ps.scheduled_date >= ? AND ps.scheduled_date <= ?
             ORDER BY ps.scheduled_date ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(start_date.as_str()),
                SqlVal::from(end_date.as_str()),
            ],
        )
        .await?;

    let rides = rt
        .db_all(
            "SELECT * FROM rides WHERE user_id = ? AND ride_day >= ? AND ride_day <= ? ORDER BY started_at ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(start_date.as_str()),
                SqlVal::from(end_date.as_str()),
            ],
        )
        .await?
        .iter()
        .map(format_ride_row)
        .collect::<Vec<Value>>();

    let projected = project_pmc_with_planned_sessions(rt, user_id, &end_date).await?;

    Ok(json!({
        "start_date": start_date,
        "end_date": end_date,
        "planned_sessions": planned,
        "completed_rides": rides,
        "projected_pmc": projected,
    }))
}

async fn tool_list_workouts(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let sport = arg_opt_str(args, "sport");
    let category = arg_opt_str(args, "category");
    let query = arg_opt_str(args, "query");
    let limit = arg_opt_i64(args, "limit")?.unwrap_or(25).clamp(1, 100);

    let mut sql = "SELECT * FROM workouts WHERE user_id = ? AND archived = 0".to_owned();
    let mut params = vec![SqlVal::from(user_id)];
    if let Some(ref s) = sport {
        sql.push_str(" AND sport = ?");
        params.push(SqlVal::from(s.as_str()));
    }
    if let Some(ref c) = category {
        sql.push_str(" AND category = ?");
        params.push(SqlVal::from(c.as_str()));
    }
    if let Some(ref q) = query {
        sql.push_str(" AND (lower(name) LIKE ? OR lower(description) LIKE ?)");
        let pat = format!("%{}%", q.to_ascii_lowercase());
        params.push(SqlVal::from(pat.clone()));
        params.push(SqlVal::from(pat));
    }
    sql.push_str(" ORDER BY updated_at DESC LIMIT ?");
    params.push(SqlVal::from(limit));

    let rows = rt.db_all(&sql, &params).await?;
    let workouts: Vec<Value> = rows.iter().map(format_workout_row).collect();
    Ok(json!({ "workouts": workouts }))
}

async fn tool_get_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let wid = arg_opt_str(args, "workout_id").ok_or_else(|| "workout_id is required".to_owned())?;
    let row = rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(wid.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| format!("Workout not found: {wid}"))?;
    Ok(format_workout_row(&row))
}

async fn tool_history_summary(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let years = arg_opt_i64(args, "years")?.unwrap_or(5).clamp(1, 15);
    let sport_filter = arg_opt_str(args, "sport");
    let today = today_utc_day(rt);
    let since_day = shift_day(&today, -(years * 365)).unwrap_or_else(|| "2000-01-01".to_owned());

    let mut sql = "SELECT ride_day, sport, duration_s, distance_m, tss, avg_pace_s_per_km
                   FROM rides WHERE user_id = ? AND ride_day >= ?"
        .to_owned();
    let mut params = vec![SqlVal::from(user_id), SqlVal::from(since_day.as_str())];
    if let Some(ref sp) = sport_filter {
        sql.push_str(" AND sport = ?");
        params.push(SqlVal::from(sp.as_str()));
    }
    sql.push_str(" ORDER BY ride_day ASC");

    let rows = rt.db_all(&sql, &params).await?;
    let total_activities = rows.len();

    #[derive(Default)]
    struct RollupAcc {
        sessions: i64,
        duration_s: i64,
        distance_m: f64,
        tss: f64,
        fastest_pace: Option<f64>,
    }

    let mut by_year_sport: BTreeMap<(String, String), RollupAcc> = BTreeMap::new();
    let mut by_month_sport: BTreeMap<(String, String), RollupAcc> = BTreeMap::new();

    for r in &rows {
        let day = row_str(r, "ride_day");
        let year = day.get(0..4).unwrap_or("2000").to_owned();
        let month = day.get(0..7).unwrap_or("2000-01").to_owned();
        let sport = row_str(r, "sport");
        let dur = row_i64(r, "duration_s");
        let dist = row_opt_f64(r, "distance_m").unwrap_or(0.0);
        let tss = row_f64(r, "tss");
        let pace = row_opt_f64(r, "avg_pace_s_per_km").filter(|&p| p > 0.0);

        for acc in [
            by_year_sport.entry((year, sport.clone())).or_default(),
            by_month_sport.entry((month, sport)).or_default(),
        ] {
            acc.sessions += 1;
            acc.duration_s += dur;
            acc.distance_m += dist;
            acc.tss += tss;
            if let Some(p) = pace {
                acc.fastest_pace = Some(acc.fastest_pace.map_or(p, |cur| cur.min(p)));
            }
        }
    }

    let yearly_rollups: Vec<Value> = by_year_sport
        .into_iter()
        .map(|((year, sport), acc)| {
            json!({
                "year": year,
                "sport": sport,
                "sessions": acc.sessions,
                "hours": to_fixed_dp(acc.duration_s as f64 / 3600.0, 2),
                "distance_km": to_fixed_dp(acc.distance_m / 1000.0, 1),
                "tss": to_fixed_dp(acc.tss, 1),
                "fastest_pace_s_per_km": acc.fastest_pace,
            })
        })
        .collect();

    let monthly_rollups: Vec<Value> = by_month_sport
        .into_iter()
        .rev()
        .take(24)
        .map(|((month, sport), acc)| {
            json!({
                "month": month,
                "sport": sport,
                "sessions": acc.sessions,
                "hours": to_fixed_dp(acc.duration_s as f64 / 3600.0, 2),
                "distance_km": to_fixed_dp(acc.distance_m / 1000.0, 1),
                "tss": to_fixed_dp(acc.tss, 1),
            })
        })
        .collect();

    let ctl_rows = rt
        .db_all(
            "SELECT substr(day, 1, 4) AS year, MAX(ctl) AS peak_ctl
             FROM daily_pmc WHERE user_id = ? AND day >= ?
             GROUP BY substr(day, 1, 4) ORDER BY year DESC",
            &[SqlVal::from(user_id), SqlVal::from(since_day.as_str())],
        )
        .await?;
    let yearly_peak_ctl: Vec<Value> = ctl_rows
        .iter()
        .map(|r| json!({ "year": row_str(r, "year"), "peak_ctl": to_fixed_dp(row_f64(r, "peak_ctl"), 1) }))
        .collect();

    let peak_rows = rt
        .db_all(
            "SELECT substr(r.ride_day, 1, 4) AS year, rp.duration_s, MAX(rp.watts) AS max_watts
             FROM ride_peaks rp
             INNER JOIN rides r ON r.ride_uuid = rp.ride_uuid
             WHERE r.user_id = ? AND r.ride_day >= ? AND rp.duration_s IN (60, 300, 1200)
             GROUP BY substr(r.ride_day, 1, 4), rp.duration_s
             ORDER BY year DESC, rp.duration_s ASC",
            &[SqlVal::from(user_id), SqlVal::from(since_day)],
        )
        .await?;
    let yearly_power_bests: Vec<Value> = peak_rows
        .iter()
        .map(|r| {
            json!({
                "year": row_str(r, "year"),
                "duration_s": row_i64(r, "duration_s"),
                "watts": row_i64(r, "max_watts"),
            })
        })
        .collect();

    Ok(json!({
        "years": years,
        "total_activities": total_activities,
        "yearly_rollups": yearly_rollups,
        "monthly_rollups": monthly_rollups,
        "yearly_peak_ctl": yearly_peak_ctl,
        "yearly_power_bests": yearly_power_bests,
    }))
}
