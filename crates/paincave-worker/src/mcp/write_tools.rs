//! 11 state-mutating MCP tools with physiological guardrails, dry-run checks, and coaching memory notes.

use serde_json::{Map, Value, json};

use crate::mcp::read_tools::{McpToolSpec, arg_opt_bool, arg_opt_f64, arg_opt_i64, arg_opt_str};
use crate::runtime::{Runtime, SqlVal, is_valid_day, now_iso_utc, row_bool, row_opt_str, row_str};
use crate::services::pmc_store::{format_block_row, project_pmc_with_planned_sessions};
use crate::services::workouts_service::{
    check_schedule_warnings, create_workout_record, prepare_and_validate_workout,
    update_workout_record,
};

/// Catalog of all 11 state-mutating MCP tools.
pub fn write_tool_specs() -> &'static [McpToolSpec] {
    &[
        McpToolSpec {
            name: "create_workout",
            description: "Validate and optionally save a cycling, running, or strength workout spec (supports dry_run).",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["spec"],
                    "properties": {
                        "spec": { "type": "object" },
                        "dry_run": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "update_workout",
            description: "Update an existing workout spec after guardrail verification (increments version).",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["workout_id", "spec"],
                    "properties": {
                        "workout_id": { "type": "string" },
                        "spec": { "type": "object" },
                        "dry_run": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "schedule_workout",
            description: "Schedule a saved workout on a date, returning block constraint & multi-sport interference warnings plus projected PMC on that date.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["scheduled_date", "workout_id"],
                    "properties": {
                        "scheduled_date": { "type": "string" },
                        "workout_id": { "type": "string" },
                        "coach_rationale": { "type": "string" },
                        "replace_existing": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "move_or_cancel_session",
            description: "Move, skip, or delete an existing planned session.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["session_id", "action"],
                    "properties": {
                        "session_id": { "type": "string" },
                        "action": { "type": "string", "enum": ["move", "skip", "delete"] },
                        "new_date": { "type": "string" },
                        "reason": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "upsert_training_block",
            description: "Create or update an active training block with phase, weekly hours target, and day constraints.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["name", "phase", "start_date", "weekly_hours_target"],
                    "properties": {
                        "id": { "type": "string" },
                        "name": { "type": "string" },
                        "sport": { "type": "string" },
                        "goal_event": { "type": "string" },
                        "target_date": { "type": "string" },
                        "phase": { "type": "string" },
                        "start_date": { "type": "string" },
                        "end_date": { "type": "string" },
                        "weekly_hours_target": { "type": "number" },
                        "constraints": { "type": "object" },
                        "active": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "save_memory_note",
            description: "Save a durable LLM coaching/health memory note across conversations.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["category", "content"],
                    "properties": {
                        "category": { "type": "string" },
                        "sport": { "type": "string" },
                        "content": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "update_memory_note",
            description: "Update the content/category/sport of an existing coaching memory note.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["note_id"],
                    "properties": {
                        "note_id": { "type": "string" },
                        "category": { "type": "string" },
                        "sport": { "type": "string" },
                        "content": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "archive_memory_note",
            description: "Archive (soft-delete) an obsolete coaching memory note.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["note_id"],
                    "properties": {
                        "note_id": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "save_coaching_note",
            description: "Save a coaching preference, injury, equipment, or schedule note.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["category", "content"],
                    "properties": {
                        "category": { "type": "string" },
                        "sport": { "type": "string" },
                        "content": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "archive_coaching_note",
            description: "Archive a coaching note.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["note_id"],
                    "properties": {
                        "note_id": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "log_threshold_update",
            description: "Append a dated athlete threshold snapshot (FTP watts, running threshold pace, LTHR, HRmax, weight).",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["effective_from"],
                    "properties": {
                        "effective_from": { "type": "string" },
                        "ftp_watts": { "type": "integer" },
                        "threshold_pace_s_per_km": { "type": "number" },
                        "lthr_bpm": { "type": "integer" },
                        "hrmax_bpm": { "type": "integer" },
                        "hrrest_bpm": { "type": "integer" },
                        "cp_watts": { "type": "integer" },
                        "w_prime_j": { "type": "integer" },
                        "weight_kg": { "type": "number" },
                        "notes": { "type": "string" }
                    }
                })
            },
        },
    ]
}

/// Dispatch a state-mutating MCP tool call; returns `None` if unrecognized.
pub async fn dispatch_write_tool(
    rt: &dyn Runtime,
    user_id: &str,
    name: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value, String>> {
    match name {
        "create_workout" => Some(tool_create_workout(rt, user_id, args).await),
        "update_workout" => Some(tool_update_workout(rt, user_id, args).await),
        "schedule_workout" => Some(tool_schedule_workout(rt, user_id, args).await),
        "move_or_cancel_session" => Some(tool_move_or_cancel_session(rt, user_id, args).await),
        "upsert_training_block" => Some(tool_upsert_training_block(rt, user_id, args).await),
        "save_memory_note" | "save_coaching_note" => Some(tool_save_note(rt, user_id, args).await),
        "update_memory_note" => Some(tool_update_note(rt, user_id, args).await),
        "archive_memory_note" | "archive_coaching_note" => {
            Some(tool_archive_note(rt, user_id, args).await)
        }
        "log_threshold_update" => Some(tool_log_threshold_update(rt, user_id, args).await),
        _ => None,
    }
}

async fn tool_create_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let spec = args
        .get("spec")
        .cloned()
        .ok_or_else(|| "spec object is required".to_owned())?;
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);

    if dry_run {
        let prep = prepare_and_validate_workout(rt, user_id, spec).await?;
        return Ok(json!({
            "dry_run": true,
            "valid": true,
            "sport": prep.sport,
            "predicted": prep.prediction,
            "warnings": prep.warnings,
        }));
    }

    let (workout, predicted, warnings) = create_workout_record(rt, user_id, spec, "llm").await?;
    let workout_id = workout["id"].as_str().unwrap_or("").to_owned();
    let sport = workout["sport"].as_str().unwrap_or("cycling").to_owned();
    Ok(json!({
        "dry_run": false,
        "workout_id": workout_id,
        "sport": sport,
        "workout": workout,
        "predicted": predicted,
        "warnings": warnings,
    }))
}

async fn tool_update_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let wid = arg_opt_str(args, "workout_id").ok_or_else(|| "workout_id is required".to_owned())?;
    let spec = args
        .get("spec")
        .cloned()
        .ok_or_else(|| "spec object is required".to_owned())?;
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);

    if dry_run {
        let prep = prepare_and_validate_workout(rt, user_id, spec).await?;
        return Ok(json!({
            "dry_run": true,
            "workout_id": wid,
            "sport": prep.sport,
            "predicted": prep.prediction,
            "warnings": prep.warnings,
        }));
    }

    let (workout, predicted, warnings) = update_workout_record(rt, user_id, &wid, spec)
        .await?
        .ok_or_else(|| format!("Workout not found: {wid}"))?;
    Ok(json!({
        "dry_run": false,
        "workout_id": wid,
        "sport": workout["sport"],
        "workout": workout,
        "predicted": predicted,
        "warnings": warnings,
    }))
}

async fn tool_schedule_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let scheduled_date = arg_opt_str(args, "scheduled_date")
        .ok_or_else(|| "scheduled_date is required".to_owned())?;
    if !is_valid_day(&scheduled_date) {
        return Err("scheduled_date must be YYYY-MM-DD".to_owned());
    }
    let workout_id =
        arg_opt_str(args, "workout_id").ok_or_else(|| "workout_id is required".to_owned())?;
    let coach_rationale = arg_opt_str(args, "coach_rationale").unwrap_or_default();
    let replace = arg_opt_bool(args, "replace_existing")?.unwrap_or(false);

    let workout = rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(workout_id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| format!("Workout not found: {workout_id}"))?;

    if !replace
        && rt
            .db_first(
                "SELECT id FROM planned_sessions WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'",
                &[SqlVal::from(user_id), SqlVal::from(scheduled_date.as_str())],
            )
            .await?
            .is_some()
    {
        return Err("A planned session already exists on that date; set replace_existing=true to overwrite".to_owned());
    }

    let warnings = check_schedule_warnings(rt, user_id, &scheduled_date, &workout).await?;

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    let insert_sql = "INSERT INTO planned_sessions (
           id, user_id, scheduled_date, workout_id, status, coach_rationale, created_at, updated_at
         ) VALUES (?, ?, ?, ?, 'planned', ?, ?, ?)";
    let insert_params = vec![
        SqlVal::from(id.as_str()),
        SqlVal::from(user_id),
        SqlVal::from(scheduled_date.as_str()),
        SqlVal::from(workout_id.as_str()),
        SqlVal::from(coach_rationale.as_str()),
        SqlVal::from(now.as_str()),
        SqlVal::from(now),
    ];
    if replace {
        rt.db_batch(vec![
            (
                "DELETE FROM planned_sessions WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'".to_owned(),
                vec![SqlVal::from(user_id), SqlVal::from(scheduled_date.as_str())],
            ),
            (insert_sql.to_owned(), insert_params),
        ])
        .await?;
    } else {
        rt.db_run(insert_sql, &insert_params).await?;
    }

    let projected = project_pmc_with_planned_sessions(rt, user_id, &scheduled_date).await?;
    let projected_on_date = projected.into_iter().find(|p| p.day == scheduled_date);

    Ok(json!({
        "scheduled": true,
        "session_id": id,
        "scheduled_date": scheduled_date,
        "workout_id": workout_id,
        "warnings": warnings,
        "projected_pmc_on_date": projected_on_date,
    }))
}

async fn tool_move_or_cancel_session(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let session_id =
        arg_opt_str(args, "session_id").ok_or_else(|| "session_id is required".to_owned())?;
    let action = arg_opt_str(args, "action").ok_or_else(|| "action is required".to_owned())?;
    let now = now_iso_utc(rt);

    let existing = rt
        .db_first(
            "SELECT * FROM planned_sessions WHERE id = ? AND user_id = ?",
            &[SqlVal::from(session_id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| format!("Session not found: {session_id}"))?;

    match action.as_str() {
        "delete" => {
            rt.db_run(
                "DELETE FROM planned_sessions WHERE id = ? AND user_id = ?",
                &[SqlVal::from(session_id.as_str()), SqlVal::from(user_id)],
            )
            .await?;
            Ok(json!({ "ok": true, "session_id": session_id, "action": "delete" }))
        }
        "skip" => {
            let reason = arg_opt_str(args, "reason")
                .unwrap_or_else(|| row_str(&existing, "coach_rationale"));
            rt.db_run(
                "UPDATE planned_sessions SET status = 'skipped', coach_rationale = ?, updated_at = ? WHERE id = ? AND user_id = ?",
                &[
                    SqlVal::from(reason),
                    SqlVal::from(now),
                    SqlVal::from(session_id.as_str()),
                    SqlVal::from(user_id),
                ],
            )
            .await?;
            Ok(json!({ "ok": true, "session_id": session_id, "action": "skip" }))
        }
        "move" => {
            let new_date = arg_opt_str(args, "new_date")
                .ok_or_else(|| "new_date is required for move action".to_owned())?;
            if !is_valid_day(&new_date) {
                return Err("new_date must be YYYY-MM-DD".to_owned());
            }
            let reason = arg_opt_str(args, "reason")
                .unwrap_or_else(|| row_str(&existing, "coach_rationale"));
            rt.db_run(
                "UPDATE planned_sessions SET scheduled_date = ?, status = 'planned', coach_rationale = ?, updated_at = ? WHERE id = ? AND user_id = ?",
                &[
                    SqlVal::from(new_date.as_str()),
                    SqlVal::from(reason),
                    SqlVal::from(now),
                    SqlVal::from(session_id.as_str()),
                    SqlVal::from(user_id),
                ],
            )
            .await?;
            Ok(json!({
                "ok": true,
                "session_id": session_id,
                "action": "move",
                "new_date": new_date,
            }))
        }
        _ => Err("action must be move, skip, or delete".to_owned()),
    }
}

async fn tool_upsert_training_block(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let name = arg_opt_str(args, "name").ok_or_else(|| "name is required".to_owned())?;
    let phase = arg_opt_str(args, "phase").ok_or_else(|| "phase is required".to_owned())?;
    if !matches!(
        phase.as_str(),
        "base" | "build" | "peak" | "taper" | "recovery"
    ) {
        return Err("phase must be base, build, peak, taper, or recovery".to_owned());
    }
    let start_date =
        arg_opt_str(args, "start_date").ok_or_else(|| "start_date is required".to_owned())?;
    if !is_valid_day(&start_date) {
        return Err("start_date must be YYYY-MM-DD".to_owned());
    }
    let end_date = arg_opt_str(args, "end_date");
    if let Some(ref e) = end_date
        && !is_valid_day(e)
    {
        return Err("end_date must be YYYY-MM-DD".to_owned());
    }
    let weekly_hours_target = arg_opt_f64(args, "weekly_hours_target")?
        .ok_or_else(|| "weekly_hours_target is required".to_owned())?;
    if !(weekly_hours_target > 0.0 && weekly_hours_target <= 35.0) {
        return Err("weekly_hours_target must be > 0 and <= 35".to_owned());
    }

    let sport = arg_opt_str(args, "sport");
    let goal_event = arg_opt_str(args, "goal_event");
    let target_date = arg_opt_str(args, "target_date");
    let active = arg_opt_bool(args, "active")?.unwrap_or(true);
    let constraints_json = args
        .get("constraints")
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::to_string(v).ok())
        .unwrap_or_else(|| "{}".to_owned());
    let now = now_iso_utc(rt);

    let existing_id = arg_opt_str(args, "id");
    let block_id = if let Some(ref bid) = existing_id {
        let updated = rt
            .db_run(
                "UPDATE training_blocks SET
                   name = ?, sport = ?, goal_event = ?, target_date = ?, phase = ?,
                   start_date = ?, end_date = ?, weekly_hours_target = ?,
                   constraints_json = ?, active = ?, updated_at = ?
                 WHERE id = ? AND user_id = ?",
                &[
                    SqlVal::from(name.as_str()),
                    SqlVal::from(sport.as_deref()),
                    SqlVal::from(goal_event.as_deref()),
                    SqlVal::from(target_date.as_deref()),
                    SqlVal::from(phase.as_str()),
                    SqlVal::from(start_date.as_str()),
                    SqlVal::from(end_date.as_deref()),
                    SqlVal::from(weekly_hours_target),
                    SqlVal::from(constraints_json.as_str()),
                    SqlVal::from(active),
                    SqlVal::from(now.as_str()),
                    SqlVal::from(bid.as_str()),
                    SqlVal::from(user_id),
                ],
            )
            .await?;
        if updated.changes == 0 {
            return Err(format!("Training block not found: {bid}"));
        }
        bid.clone()
    } else {
        let id = paincave_core::crypto::generate_uuid_v4();
        rt.db_run(
            "INSERT INTO training_blocks (
               id, user_id, name, sport, goal_event, target_date, phase,
               start_date, end_date, weekly_hours_target, constraints_json, active, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(name.as_str()),
                SqlVal::from(sport.as_deref()),
                SqlVal::from(goal_event.as_deref()),
                SqlVal::from(target_date.as_deref()),
                SqlVal::from(phase.as_str()),
                SqlVal::from(start_date.as_str()),
                SqlVal::from(end_date.as_deref()),
                SqlVal::from(weekly_hours_target),
                SqlVal::from(constraints_json.as_str()),
                SqlVal::from(active),
                SqlVal::from(now.as_str()),
                SqlVal::from(now),
            ],
        )
        .await?;
        id
    };

    let row = rt
        .db_first(
            "SELECT * FROM training_blocks WHERE id = ? AND user_id = ?",
            &[SqlVal::from(block_id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Training block missing".to_owned())?;
    Ok(json!({ "block": format_block_row(&row) }))
}

async fn tool_save_note(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let category =
        arg_opt_str(args, "category").ok_or_else(|| "category is required".to_owned())?;
    if !matches!(
        category.as_str(),
        "injury" | "preference" | "response" | "equipment" | "schedule" | "health" | "general"
    ) {
        return Err("Invalid category".to_owned());
    }
    let sport = arg_opt_str(args, "sport");
    if let Some(ref s) = sport
        && !matches!(
            s.as_str(),
            "cycling" | "running" | "strength" | "mobility" | "other"
        )
    {
        return Err("Invalid sport tag".to_owned());
    }
    let content = arg_opt_str(args, "content").ok_or_else(|| "content is required".to_owned())?;
    if content.chars().count() > 1000 {
        return Err("Note content max length is 1000 characters".to_owned());
    }

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    rt.db_run(
        "INSERT INTO coaching_notes (id, user_id, category, sport, content, active, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, 1, ?, ?)",
        &[
            SqlVal::from(id.as_str()),
            SqlVal::from(user_id),
            SqlVal::from(category.as_str()),
            SqlVal::from(sport.as_deref()),
            SqlVal::from(content.as_str()),
            SqlVal::from(now.as_str()),
            SqlVal::from(now),
        ],
    )
    .await?;

    let r = rt
        .db_first(
            "SELECT * FROM coaching_notes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Note missing after insert".to_owned())?;

    Ok(json!({
        "note": {
            "id": row_str(&r, "id"),
            "category": row_str(&r, "category"),
            "sport": row_opt_str(&r, "sport"),
            "content": row_str(&r, "content"),
            "active": row_bool(&r, "active"),
            "created_at": row_str(&r, "created_at"),
        }
    }))
}

async fn tool_update_note(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let note_id = arg_opt_str(args, "note_id").ok_or_else(|| "note_id is required".to_owned())?;
    let existing = rt
        .db_first(
            "SELECT * FROM coaching_notes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(note_id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| format!("Note not found: {note_id}"))?;

    let category = arg_opt_str(args, "category").unwrap_or_else(|| row_str(&existing, "category"));
    let sport = arg_opt_str(args, "sport").or_else(|| row_opt_str(&existing, "sport"));
    let content = arg_opt_str(args, "content").unwrap_or_else(|| row_str(&existing, "content"));
    let now = now_iso_utc(rt);

    rt.db_run(
        "UPDATE coaching_notes SET category = ?, sport = ?, content = ?, updated_at = ? WHERE id = ? AND user_id = ?",
        &[
            SqlVal::from(category),
            SqlVal::from(sport),
            SqlVal::from(content),
            SqlVal::from(now),
            SqlVal::from(note_id.as_str()),
            SqlVal::from(user_id),
        ],
    )
    .await?;

    let r = rt
        .db_first(
            "SELECT * FROM coaching_notes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(note_id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Note missing after update".to_owned())?;

    Ok(json!({
        "note": {
            "id": row_str(&r, "id"),
            "category": row_str(&r, "category"),
            "sport": row_opt_str(&r, "sport"),
            "content": row_str(&r, "content"),
            "active": row_bool(&r, "active"),
            "created_at": row_str(&r, "created_at"),
            "updated_at": row_str(&r, "updated_at"),
        }
    }))
}

async fn tool_archive_note(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let note_id = arg_opt_str(args, "note_id").ok_or_else(|| "note_id is required".to_owned())?;
    let now = now_iso_utc(rt);
    let res = rt
        .db_run(
            "UPDATE coaching_notes SET active = 0, updated_at = ? WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(now),
                SqlVal::from(note_id.as_str()),
                SqlVal::from(user_id),
            ],
        )
        .await?;
    if res.changes == 0 {
        return Err(format!("Note not found: {note_id}"));
    }
    Ok(json!({ "ok": true, "archived": note_id }))
}

async fn tool_log_threshold_update(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let effective_from = arg_opt_str(args, "effective_from")
        .ok_or_else(|| "effective_from is required".to_owned())?;
    if !is_valid_day(&effective_from) {
        return Err("effective_from must be YYYY-MM-DD".to_owned());
    }
    let ftp_watts = arg_opt_i64(args, "ftp_watts")?;
    let threshold_pace = arg_opt_f64(args, "threshold_pace_s_per_km")?;
    let lthr_bpm = arg_opt_i64(args, "lthr_bpm")?;
    let hrmax_bpm = arg_opt_i64(args, "hrmax_bpm")?;
    let hrrest_bpm = arg_opt_i64(args, "hrrest_bpm")?;
    let cp_watts = arg_opt_i64(args, "cp_watts")?;
    let w_prime_j = arg_opt_i64(args, "w_prime_j")?;
    let weight_kg = arg_opt_f64(args, "weight_kg")?;
    let notes = arg_opt_str(args, "notes");

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    rt.db_run(
        "INSERT INTO athlete_thresholds (
           id, user_id, effective_from, ftp_watts, threshold_pace_s_per_km,
           lthr_bpm, hrmax_bpm, hrrest_bpm, cp_watts, w_prime_j, weight_kg, notes, created_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            SqlVal::from(id.as_str()),
            SqlVal::from(user_id),
            SqlVal::from(effective_from.as_str()),
            SqlVal::from(ftp_watts),
            SqlVal::from(threshold_pace),
            SqlVal::from(lthr_bpm),
            SqlVal::from(hrmax_bpm),
            SqlVal::from(hrrest_bpm),
            SqlVal::from(cp_watts),
            SqlVal::from(w_prime_j),
            SqlVal::from(weight_kg),
            SqlVal::from(notes),
            SqlVal::from(now),
        ],
    )
    .await?;

    let row = rt
        .db_first(
            "SELECT * FROM athlete_thresholds WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Threshold snapshot missing after insert".to_owned())?;

    Ok(json!({ "threshold": row }))
}
