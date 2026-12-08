//! 14 state-mutating MCP tools (including the `save_coaching_note` / `archive_coaching_note` compatibility aliases) with physiological guardrails, dry-run checks, and coaching memory notes.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::mcp::error::ToolError;
use crate::mcp::read_tools::{McpToolSpec, arg_opt_bool, arg_opt_f64, arg_opt_i64, arg_opt_str};
use crate::routes::athlete::{validate_threshold_values, validate_training_block_constraints};
use crate::runtime::{
    Runtime, SqlRow, SqlVal, is_valid_day, now_iso_utc, row_bool, row_f64, row_opt_f64,
    row_opt_i64, row_opt_str, row_str, shift_day,
};
use crate::services::pmc_store::{
    format_block_row, project_pmc_with_planned_sessions, recompute_pmc_from_day,
};
use crate::services::workouts_service::{
    ScheduleExclusion, check_schedule_warnings_excluding, create_workout_record,
    prepare_and_validate_workout, update_workout_record,
};
use paincave_core::physiology::{DailyPmcOptions, DailyPmcPoint, DailyTssInput, compute_daily_pmc};

/// Per-type variants mirror the `#[serde(deny_unknown_fields)]` cycling step structs.
fn cycling_atomic_step_schemas() -> Vec<Value> {
    let common = |step_type: &str, extra: Value| {
        let mut props = json!({
            "type": { "const": step_type },
            "duration_s": { "type": "integer", "minimum": 5, "maximum": 14400 },
            "label": { "type": "string", "maxLength": 80 },
            "cadence_rpm": { "type": "integer", "minimum": 40, "maximum": 140 },
            "text_cue": { "type": "string", "maxLength": 200 }
        });
        if let (Some(base), Some(extra)) = (props.as_object_mut(), extra.as_object()) {
            for (k, v) in extra {
                base.insert(k.clone(), v.clone());
            }
        }
        let mut required = vec!["type", "duration_s"];
        if step_type == "slope" {
            required.push("grade_pct");
        }
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": required,
            "properties": props
        })
    };
    vec![
        common(
            "steady",
            json!({
                "target_ftp": { "type": "number", "exclusiveMinimum": 0 },
                "target_watts": { "type": "integer", "minimum": 1, "maximum": 2500 }
            }),
        ),
        common(
            "ramp",
            json!({
                "duration_s": { "type": "integer", "minimum": 10, "maximum": 7200 },
                "start_ftp": { "type": "number", "exclusiveMinimum": 0 },
                "end_ftp": { "type": "number", "exclusiveMinimum": 0 },
                "start_watts": { "type": "integer", "minimum": 1, "maximum": 2500 },
                "end_watts": { "type": "integer", "minimum": 1, "maximum": 2500 }
            }),
        ),
        common(
            "slope",
            json!({ "grade_pct": { "type": "number", "minimum": -10, "maximum": 20 } }),
        ),
        common(
            "free_ride",
            json!({ "resistance_pct": { "type": "number", "minimum": 0, "maximum": 100 } }),
        ),
    ]
}

fn running_atomic_step_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type"],
        "properties": {
            "type": { "enum": ["warmup","steady","interval","recovery","cooldown"] },
            "duration_s": { "type": "integer", "minimum": 10, "maximum": 21600 },
            "distance_m": { "type": "integer", "minimum": 50, "maximum": 100000 },
            "pace_zone": { "type": "string", "enum": ["recovery","easy","marathon","threshold","interval","repetition"] },
            "pace_range_s_per_km": { "type": "array", "minItems": 2, "maxItems": 2, "items": { "type": "number", "minimum": 120, "maximum": 900 } },
            "hr_zone": { "type": "string", "enum": ["Z1","Z2","Z3","Z4","Z5"] },
            "hr_range_bpm": { "type": "array", "minItems": 2, "maxItems": 2, "items": { "type": "integer", "minimum": 60, "maximum": 230 } },
            "rpe": { "type": "number", "minimum": 1, "maximum": 10 },
            "open_target": { "type": "boolean" },
            "label": { "type": "string", "maxLength": 80 },
            "text_cue": { "type": "string", "maxLength": 200 }
        }
    })
}

fn workout_spec_json_schema() -> Value {
    let cycling_atomic = cycling_atomic_step_schemas();
    let mut cycling_step_variants = vec![json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type","count","steps"],
        "properties": {
            "type": { "const": "repeat" },
            "label": { "type": "string", "maxLength": 80 },
            "count": { "type": "integer", "minimum": 2, "maximum": 50 },
            "steps": {
                "type": "array",
                "minItems": 1,
                "maxItems": 20,
                "items": { "oneOf": cycling_atomic.clone() }
            }
        }
    })];
    cycling_step_variants.extend(cycling_atomic);
    let running_atomic = running_atomic_step_schema();
    let cycling = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version", "sport", "name", "category", "steps"],
        "properties": {
            "schema_version": { "type": "integer", "const": 1 },
            "sport": { "type": "string", "const": "cycling" },
            "name": { "type": "string", "minLength": 1, "maxLength": 120 },
            "description": { "type": "string", "maxLength": 1000 },
            "category": { "type": "string", "enum": ["recovery","endurance","tempo","sweet_spot","threshold","vo2max","anaerobic","sprint","test","custom"] },
            "steps": {
                "type": "array",
                "minItems": 1,
                "maxItems": 100,
                "items": { "oneOf": cycling_step_variants }
            }
        }
    });
    let running = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version", "sport", "name", "category", "steps"],
        "properties": {
            "schema_version": { "type": "integer", "const": 1 },
            "sport": { "type": "string", "const": "running" },
            "name": { "type": "string", "minLength": 1, "maxLength": 120 },
            "description": { "type": "string", "maxLength": 1000 },
            "category": { "type": "string", "enum": ["recovery","easy","long_run","tempo","threshold","intervals","hills","strides","race","custom"] },
            "steps": {
                "type": "array",
                "minItems": 1,
                "maxItems": 100,
                "items": {
                    "oneOf": [
                        {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["type","count","steps"],
                            "properties": {
                                "type": { "const": "repeat" },
                                "label": { "type": "string", "maxLength": 80 },
                                "count": { "type": "integer", "minimum": 2, "maximum": 50 },
                                "steps": { "type": "array", "minItems": 1, "maxItems": 12, "items": running_atomic.clone() }
                            }
                        },
                        running_atomic
                    ]
                }
            }
        }
    });
    let strength = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version","sport","name","category","blocks"],
        "properties": {
            "schema_version": { "type": "integer", "const": 1 },
            "sport": { "type": "string", "const": "strength" },
            "name": { "type": "string", "minLength": 1, "maxLength": 120 },
            "description": { "type": "string", "maxLength": 1000 },
            "category": { "type": "string", "enum": ["full_body","lower_body","upper_body","core_stability","power_plyo","mobility_prehab","custom"] },
            "estimated_duration_min": { "type": "integer", "minimum": 10, "maximum": 180 },
            "blocks": {
                "type": "array",
                "minItems": 1,
                "maxItems": 12,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["label","exercises"],
                    "properties": {
                        "label": { "type": "string", "minLength": 1, "maxLength": 80 },
                        "block_type": { "type": "string", "enum": ["warmup","main","superset","circuit","accessory","mobility"] },
                        "exercises": {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": 20,
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["name","sets","reps"],
                                "properties": {
                                    "name": { "type": "string", "minLength": 1, "maxLength": 120 },
                                    "movement_pattern": { "type": "string", "enum": ["squat","hinge","lunge","push","pull","core","plyo","carry","full_body","mobility"] },
                                    "sets": { "type": "integer", "minimum": 1, "maximum": 20 },
                                    "reps": { "oneOf": [{"type":"integer","minimum":1,"maximum":200},{"type":"string","minLength":1,"maxLength":40}] },
                                    "target_rpe_or_rir": { "type": "string", "maxLength": 40 },
                                    "load_notes": { "type": "string", "maxLength": 120 },
                                    "rest_s": { "type": "integer", "minimum": 0, "maximum": 600 },
                                    "tempo": { "type": "string", "maxLength": 24 },
                                    "notes": { "type": "string", "maxLength": 240 }
                                }
                            }
                        }
                    }
                }
            }
        }
    });
    json!({
        "oneOf": [cycling, running, strength]
    })
}

fn training_constraints_json_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "mon": { "type": "string", "enum": ["rest","train"] },
            "tue": { "type": "string", "enum": ["rest","train"] },
            "wed": { "type": "string", "enum": ["rest","train"] },
            "thu": { "type": "string", "enum": ["rest","train"] },
            "fri": { "type": "string", "enum": ["rest","train"] },
            "sat": { "type": "string", "enum": ["rest","train"] },
            "sun": { "type": "string", "enum": ["rest","train"] },
            "mon_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "tue_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "wed_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "thu_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "fri_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "sat_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "sun_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 }
        }
    })
}

fn validate_training_constraints(value: &Value) -> Result<(), ToolError> {
    validate_training_block_constraints(value).map_err(ToolError::invalid)
}

/// Catalog of all 14 state-mutating MCP tools.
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
                        "spec": workout_spec_json_schema(),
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
                        "spec": workout_spec_json_schema(),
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
                        "replace_existing": { "type": "boolean" },
                        "dry_run": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "schedule_batch",
            description: "Schedule or dry-run multiple saved workouts in one request.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["sessions"],
                    "properties": {
                        "sessions": {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": 50,
                            "items": {
                                "type": "object",
                                "required": ["scheduled_date","workout_id"],
                                "additionalProperties": false,
                                "properties": {
                                    "scheduled_date": { "type": "string", "format": "date" },
                                    "workout_id": { "type": "string" },
                                    "coach_rationale": { "type": "string" },
                                    "replace_existing": { "type": "boolean" }
                                }
                            }
                        },
                        "dry_run": { "type": "boolean" }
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
                        "constraints": training_constraints_json_schema(),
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
                        "category": { "type": "string", "enum": ["injury","preference","response","equipment","schedule","health","general"] },
                        "sport": { "type": "string", "enum": ["cycling","running","strength","mobility","other"] },
                        "content": { "type": "string", "maxLength": 1000 }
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
                        "category": { "type": "string", "enum": ["injury","preference","response","equipment","schedule","health","general"] },
                        "sport": { "type": ["string","null"] },
                        "content": { "type": "string", "maxLength": 1000 }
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
            name: "update_activity_metadata",
            description: "Update activity name, debrief RPE/feel, notes, linked workout, or TSS override.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["activity_uuid"],
                    "properties": {
                        "activity_uuid": { "type": "string" },
                        "name": { "type": "string", "maxLength": 200 },
                        "notes": { "type": "string", "maxLength": 2000 },
                        "rpe": { "type": ["integer","null"], "minimum": 1, "maximum": 10 },
                        "feel": { "type": ["integer","null"], "minimum": 1, "maximum": 5 },
                        "workout_id": { "type": ["string","null"] },
                        "tss_override": { "type": ["number","null"], "minimum": 0, "maximum": 1000 }
                    }
                })
            },
        },
        McpToolSpec {
            name: "archive_workout",
            description: "Soft-archive a superseded workout from the active library.",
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
            name: "save_coaching_note",
            description: "Deprecated alias kept for compatibility; prefer save_memory_note. Saves a coaching preference, injury, equipment, or schedule note.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["category", "content"],
                    "properties": {
                        "category": { "type": "string", "enum": ["injury","preference","response","equipment","schedule","health","general"] },
                        "sport": { "type": "string", "enum": ["cycling","running","strength","mobility","other"] },
                        "content": { "type": "string", "maxLength": 1000 }
                    }
                })
            },
        },
        McpToolSpec {
            name: "archive_coaching_note",
            description: "Deprecated alias kept for compatibility; prefer archive_memory_note. Archives a coaching note.",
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
                        "ftp_watts": { "type": "integer", "minimum": 50, "maximum": 600 },
                        "threshold_pace_s_per_km": { "type": "number", "minimum": 120, "maximum": 900 },
                        "lthr_bpm": { "type": "integer", "minimum": 100, "maximum": 230 },
                        "hrmax_bpm": { "type": "integer", "minimum": 120, "maximum": 240 },
                        "hrrest_bpm": { "type": "integer", "minimum": 30, "maximum": 120 },
                        "cp_watts": { "type": "integer", "minimum": 50, "maximum": 600 },
                        "w_prime_j": { "type": "integer", "minimum": 2000, "maximum": 60000 },
                        "weight_kg": { "type": "number", "minimum": 35, "maximum": 200 },
                        "notes": { "type": "string", "maxLength": 500 }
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
) -> Option<Result<Value, ToolError>> {
    match name {
        "create_workout" => Some(tool_create_workout(rt, user_id, args).await),
        "update_workout" => Some(tool_update_workout(rt, user_id, args).await),
        "schedule_workout" => Some(tool_schedule_workout(rt, user_id, args).await),
        "schedule_batch" => Some(tool_schedule_batch(rt, user_id, args).await),
        "move_or_cancel_session" => Some(tool_move_or_cancel_session(rt, user_id, args).await),
        "upsert_training_block" => Some(tool_upsert_training_block(rt, user_id, args).await),
        "save_memory_note" | "save_coaching_note" => Some(tool_save_note(rt, user_id, args).await),
        "update_memory_note" => Some(tool_update_note(rt, user_id, args).await),
        "archive_memory_note" | "archive_coaching_note" => {
            Some(tool_archive_note(rt, user_id, args).await)
        }
        "update_activity_metadata" => Some(tool_update_activity_metadata(rt, user_id, args).await),
        "archive_workout" => Some(tool_archive_workout(rt, user_id, args).await),
        "log_threshold_update" => Some(tool_log_threshold_update(rt, user_id, args).await),
        _ => None,
    }
}

async fn tool_create_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let spec = args
        .get("spec")
        .cloned()
        .ok_or_else(|| ToolError::invalid("spec object is required"))?;
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);

    let prep = prepare_and_validate_workout(rt, user_id, spec).await?;
    if dry_run {
        return Ok(json!({
            "dry_run": true,
            "valid": true,
            "sport": prep.sport,
            "predicted": prep.prediction,
            "warnings": prep.warnings,
        }));
    }

    let (workout, predicted, warnings) = create_workout_record(rt, user_id, prep, "llm").await?;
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
) -> Result<Value, ToolError> {
    let wid = arg_opt_str(args, "workout_id")
        .ok_or_else(|| ToolError::invalid("workout_id is required"))?;
    let existing = rt
        .db_first(
            "SELECT id FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(wid.as_str()), SqlVal::from(user_id)],
        )
        .await?;
    if existing.is_none() {
        return Err(ToolError::not_found(format!("Workout not found: {wid}")));
    }
    let spec = args
        .get("spec")
        .cloned()
        .ok_or_else(|| ToolError::invalid("spec object is required"))?;
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);

    let prep = prepare_and_validate_workout(rt, user_id, spec).await?;
    if dry_run {
        return Ok(json!({
            "dry_run": true,
            "workout_id": wid,
            "sport": prep.sport,
            "predicted": prep.prediction,
            "warnings": prep.warnings,
        }));
    }

    let (workout, predicted, warnings) = update_workout_record(rt, user_id, &wid, prep)
        .await?
        .ok_or_else(|| ToolError::not_found(format!("Workout not found: {wid}")))?;
    Ok(json!({
        "dry_run": false,
        "workout_id": wid,
        "sport": workout["sport"],
        "workout": workout,
        "predicted": predicted,
        "warnings": warnings,
    }))
}

async fn project_pmc_virtual_deltas(
    rt: &dyn Runtime,
    user_id: &str,
    target_end_day: &str,
    deltas_by_day: &BTreeMap<String, f64>,
) -> Result<Vec<DailyPmcPoint>, String> {
    let projected = project_pmc_with_planned_sessions(rt, user_id, target_end_day).await?;
    if projected.is_empty() {
        return Ok(Vec::new());
    }

    let start_day = projected
        .first()
        .map(|p| p.day.as_str())
        .unwrap_or(target_end_day);
    let end_day = projected
        .last()
        .map(|p| p.day.clone())
        .unwrap_or_else(|| target_end_day.to_owned());

    let prior = rt
        .db_first(
            "SELECT day, ctl, atl FROM daily_pmc
             WHERE user_id = ? AND day < ?
             ORDER BY day DESC LIMIT 1",
            &[SqlVal::from(user_id), SqlVal::from(start_day)],
        )
        .await?;
    let initial_ctl = prior.as_ref().map(|r| row_f64(r, "ctl")).unwrap_or(0.0);
    let initial_atl = prior.as_ref().map(|r| row_f64(r, "atl")).unwrap_or(0.0);

    let prior_window = if let Some(win_start) = shift_day(start_day, -7)
        && let Some(win_end) = shift_day(start_day, -1)
    {
        rt.db_all(
            "SELECT ctl FROM daily_pmc
             WHERE user_id = ? AND day >= ? AND day <= ?
             ORDER BY day ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(win_start),
                SqlVal::from(win_end),
            ],
        )
        .await?
    } else {
        Vec::new()
    };

    let inputs = projected
        .iter()
        .map(|point| DailyTssInput {
            day: point.day.clone(),
            total_tss: (point.total_tss + deltas_by_day.get(&point.day).copied().unwrap_or(0.0))
                .max(0.0),
        })
        .collect::<Vec<_>>();

    compute_daily_pmc(
        &inputs,
        Some(DailyPmcOptions {
            start_day: Some(start_day.to_owned()),
            end_day: Some(end_day),
            initial_ctl: Some(initial_ctl),
            initial_atl: Some(initial_atl),
            prior_ctl_window: Some(
                prior_window
                    .iter()
                    .map(|r| row_f64(r, "ctl"))
                    .collect::<Vec<_>>(),
            ),
        }),
    )
}

async fn project_pmc_virtual_schedule(
    rt: &dyn Runtime,
    user_id: &str,
    target_end_day: &str,
    scheduled_date: &str,
    predicted_tss: f64,
    replace_existing: bool,
) -> Result<Option<DailyPmcPoint>, String> {
    let existing_tss = if replace_existing {
        let row = rt
            .db_first(
                "SELECT COALESCE(SUM(w.predicted_tss), 0) AS existing_tss
                 FROM planned_sessions ps
                 INNER JOIN workouts w ON w.id = ps.workout_id AND w.user_id = ps.user_id
                 WHERE ps.user_id = ?
                   AND ps.scheduled_date = ?
                   AND ps.status = 'planned'",
                &[SqlVal::from(user_id), SqlVal::from(scheduled_date)],
            )
            .await?;
        row.as_ref()
            .map(|r| row_f64(r, "existing_tss"))
            .unwrap_or(0.0)
            .max(0.0)
    } else {
        0.0
    };
    let delta = if replace_existing {
        predicted_tss.max(0.0) - existing_tss
    } else {
        predicted_tss.max(0.0)
    };
    let mut deltas = BTreeMap::new();
    deltas.insert(scheduled_date.to_owned(), delta);
    let recomputed = project_pmc_virtual_deltas(rt, user_id, target_end_day, &deltas).await?;
    Ok(recomputed
        .into_iter()
        .find(|point| point.day == scheduled_date))
}

async fn tool_schedule_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let scheduled_date = arg_opt_str(args, "scheduled_date")
        .ok_or_else(|| ToolError::invalid("scheduled_date is required"))?;
    if !is_valid_day(&scheduled_date) {
        return Err(ToolError::invalid("scheduled_date must be YYYY-MM-DD"));
    }
    let workout_id = arg_opt_str(args, "workout_id")
        .ok_or_else(|| ToolError::invalid("workout_id is required"))?;
    let coach_rationale = arg_opt_str(args, "coach_rationale").unwrap_or_default();
    let replace = arg_opt_bool(args, "replace_existing")?.unwrap_or(false);
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);

    let workout = rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(workout_id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::not_found(format!("Workout not found: {workout_id}")))?;

    if !replace
        && rt
            .db_first(
                "SELECT id FROM planned_sessions WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'",
                &[SqlVal::from(user_id), SqlVal::from(scheduled_date.as_str())],
            )
            .await?
            .is_some()
    {
        return Err(ToolError::invalid("A planned session already exists on that date; set replace_existing=true to overwrite"));
    }

    let exclusion = if replace {
        ScheduleExclusion::PlannedOnDate(&scheduled_date)
    } else {
        ScheduleExclusion::None
    };
    let warnings =
        check_schedule_warnings_excluding(rt, user_id, &scheduled_date, &workout, exclusion)
            .await?;
    if dry_run {
        let predicted_tss = row_opt_f64(&workout, "predicted_tss")
            .unwrap_or(0.0)
            .max(0.0);
        let projected_on_date = project_pmc_virtual_schedule(
            rt,
            user_id,
            &scheduled_date,
            &scheduled_date,
            predicted_tss,
            replace,
        )
        .await?;
        return Ok(json!({
            "dry_run": true,
            "scheduled": false,
            "would_schedule": true,
            "scheduled_date": scheduled_date,
            "workout_id": workout_id,
            "replace_existing": replace,
            "warnings": warnings,
            "projected_pmc_on_date": projected_on_date,
        }));
    }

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

async fn tool_schedule_batch(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let sessions = args
        .get("sessions")
        .and_then(Value::as_array)
        .ok_or_else(|| ToolError::invalid("sessions must be an array"))?;
    if sessions.is_empty() || sessions.len() > 50 {
        return Err(ToolError::invalid("sessions must contain 1..=50 entries"));
    }
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);

    struct BatchItem {
        scheduled_date: String,
        workout_id: String,
        coach_rationale: String,
        replace_existing: bool,
        workout: SqlRow,
        predicted_tss: f64,
        warnings: Vec<String>,
    }

    // 1. Validate syntax & load referenced workouts and existing planned dates upfront.
    let mut errors = Vec::<Value>::new();
    let mut raw_items: Vec<(usize, String, String, String, bool)> =
        Vec::with_capacity(sessions.len());
    let mut unique_workout_ids: Vec<String> = Vec::new();
    let mut unique_dates: Vec<String> = Vec::new();

    for (index, session) in sessions.iter().enumerate() {
        let Some(obj) = session.as_object() else {
            errors.push(json!({ "index": index, "error": "session must be an object" }));
            continue;
        };
        let scheduled_date = arg_opt_str(obj, "scheduled_date");
        let workout_id = arg_opt_str(obj, "workout_id");
        let (Some(scheduled_date), Some(workout_id)) = (scheduled_date, workout_id) else {
            errors.push(json!({
                "index": index,
                "error": "scheduled_date and workout_id are required"
            }));
            continue;
        };
        if !is_valid_day(&scheduled_date) {
            errors.push(json!({
                "index": index,
                "error": "scheduled_date must be YYYY-MM-DD"
            }));
            continue;
        }
        let replace_existing = match arg_opt_bool(obj, "replace_existing") {
            Ok(v) => v.unwrap_or(false),
            Err(e) => {
                errors.push(json!({ "index": index, "error": e.client_message() }));
                continue;
            }
        };
        let coach_rationale = arg_opt_str(obj, "coach_rationale").unwrap_or_default();
        if !unique_workout_ids.contains(&workout_id) {
            unique_workout_ids.push(workout_id.clone());
        }
        if !unique_dates.contains(&scheduled_date) {
            unique_dates.push(scheduled_date.clone());
        }
        raw_items.push((
            index,
            scheduled_date,
            workout_id,
            coach_rationale,
            replace_existing,
        ));
    }

    let mut workouts_by_id: HashMap<String, SqlRow> = HashMap::new();
    if !unique_workout_ids.is_empty() {
        let placeholders = std::iter::repeat_n("?", unique_workout_ids.len())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT * FROM workouts WHERE user_id = ? AND archived = 0 AND id IN ({placeholders})"
        );
        let mut params = vec![SqlVal::from(user_id)];
        params.extend(
            unique_workout_ids
                .iter()
                .map(|id| SqlVal::from(id.as_str())),
        );
        for row in rt.db_all(&sql, &params).await? {
            workouts_by_id.insert(row_str(&row, "id"), row);
        }
    }

    let mut existing_planned_tss: HashMap<String, f64> = HashMap::new();
    let mut occupied_dates: HashSet<String> = HashSet::new();
    if !unique_dates.is_empty() {
        let placeholders = std::iter::repeat_n("?", unique_dates.len())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT ps.scheduled_date, COALESCE(SUM(w.predicted_tss), 0) AS existing_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id AND w.user_id = ps.user_id
             WHERE ps.user_id = ? AND ps.status = 'planned'
               AND ps.scheduled_date IN ({placeholders})
             GROUP BY ps.scheduled_date"
        );
        let mut params = vec![SqlVal::from(user_id)];
        params.extend(unique_dates.iter().map(|d| SqlVal::from(d.as_str())));
        for row in rt.db_all(&sql, &params).await? {
            let day = row_str(&row, "scheduled_date");
            occupied_dates.insert(day.clone());
            existing_planned_tss.insert(day, row_f64(&row, "existing_tss").max(0.0));
        }
    }

    // 2. Check workout existence and DB + intra-batch date conflicts before writing anything.
    let mut prepared: Vec<BatchItem> = Vec::with_capacity(raw_items.len());
    for (index, scheduled_date, workout_id, coach_rationale, replace_existing) in raw_items {
        let Some(workout) = workouts_by_id.get(&workout_id).cloned() else {
            errors.push(json!({
                "index": index,
                "error": format!("Workout not found: {workout_id}")
            }));
            continue;
        };
        if !replace_existing && occupied_dates.contains(&scheduled_date) {
            errors.push(json!({
                "index": index,
                "error": "A planned session already exists on that date; set replace_existing=true to overwrite"
            }));
            continue;
        }
        occupied_dates.insert(scheduled_date.clone());
        let predicted_tss = row_opt_f64(&workout, "predicted_tss")
            .unwrap_or(0.0)
            .max(0.0);
        prepared.push(BatchItem {
            scheduled_date,
            workout_id,
            coach_rationale,
            replace_existing,
            workout,
            predicted_tss,
            warnings: Vec::new(),
        });
    }

    if !errors.is_empty() {
        return Ok(json!({
            "dry_run": dry_run,
            "scheduled": false,
            "sessions": [],
            "errors": errors,
        }));
    }

    // 3. Evaluate schedule warnings for every validated item.
    for item in &mut prepared {
        let exclusion = if item.replace_existing {
            ScheduleExclusion::PlannedOnDate(&item.scheduled_date)
        } else {
            ScheduleExclusion::None
        };
        item.warnings = check_schedule_warnings_excluding(
            rt,
            user_id,
            &item.scheduled_date,
            &item.workout,
            exclusion,
        )
        .await?;
    }

    let max_date = prepared
        .iter()
        .map(|item| item.scheduled_date.as_str())
        .max()
        .unwrap_or("")
        .to_owned();

    if dry_run {
        let mut net_tss_by_day: BTreeMap<String, f64> = BTreeMap::new();
        for item in &prepared {
            if item.replace_existing {
                net_tss_by_day.insert(item.scheduled_date.clone(), item.predicted_tss);
            } else {
                let base = net_tss_by_day
                    .get(&item.scheduled_date)
                    .copied()
                    .unwrap_or_else(|| {
                        existing_planned_tss
                            .get(&item.scheduled_date)
                            .copied()
                            .unwrap_or(0.0)
                    });
                net_tss_by_day.insert(item.scheduled_date.clone(), base + item.predicted_tss);
            }
        }
        let mut deltas: BTreeMap<String, f64> = BTreeMap::new();
        for (day, new_tss) in net_tss_by_day {
            let old_tss = existing_planned_tss.get(&day).copied().unwrap_or(0.0);
            deltas.insert(day, new_tss - old_tss);
        }
        let projected = project_pmc_virtual_deltas(rt, user_id, &max_date, &deltas).await?;
        let pmc_by_day: HashMap<String, DailyPmcPoint> =
            projected.into_iter().map(|p| (p.day.clone(), p)).collect();
        let results: Vec<Value> = prepared
            .into_iter()
            .map(|item| {
                let pmc = pmc_by_day.get(&item.scheduled_date);
                json!({
                    "dry_run": true,
                    "scheduled": false,
                    "would_schedule": true,
                    "scheduled_date": item.scheduled_date,
                    "workout_id": item.workout_id,
                    "replace_existing": item.replace_existing,
                    "warnings": item.warnings,
                    "projected_pmc_on_date": pmc,
                })
            })
            .collect();
        return Ok(json!({
            "dry_run": true,
            "scheduled": false,
            "sessions": results,
            "errors": [],
        }));
    }

    // 4. Commit all sessions atomically in a single D1 batch (max 50 * 2 = 100 statements).
    let now = now_iso_utc(rt);
    let mut stmts: Vec<(String, Vec<SqlVal>)> = Vec::with_capacity(prepared.len() * 2);
    let mut created_ids: Vec<String> = Vec::with_capacity(prepared.len());
    for item in &prepared {
        if item.replace_existing {
            stmts.push((
                "DELETE FROM planned_sessions WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'"
                    .to_owned(),
                vec![
                    SqlVal::from(user_id),
                    SqlVal::from(item.scheduled_date.as_str()),
                ],
            ));
        }
        let id = paincave_core::crypto::generate_uuid_v4();
        stmts.push((
            "INSERT INTO planned_sessions (
               id, user_id, scheduled_date, workout_id, status, coach_rationale, created_at, updated_at
             ) VALUES (?, ?, ?, ?, 'planned', ?, ?, ?)"
                .to_owned(),
            vec![
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(item.scheduled_date.as_str()),
                SqlVal::from(item.workout_id.as_str()),
                SqlVal::from(item.coach_rationale.as_str()),
                SqlVal::from(now.as_str()),
                SqlVal::from(now.as_str()),
            ],
        ));
        created_ids.push(id);
    }
    rt.db_batch(stmts).await?;

    let projected = project_pmc_with_planned_sessions(rt, user_id, &max_date).await?;
    let pmc_by_day: HashMap<String, DailyPmcPoint> =
        projected.into_iter().map(|p| (p.day.clone(), p)).collect();
    let results: Vec<Value> = prepared
        .into_iter()
        .zip(created_ids)
        .map(|(item, id)| {
            let pmc = pmc_by_day.get(&item.scheduled_date);
            json!({
                "scheduled": true,
                "session_id": id,
                "scheduled_date": item.scheduled_date,
                "workout_id": item.workout_id,
                "warnings": item.warnings,
                "projected_pmc_on_date": pmc,
            })
        })
        .collect();

    Ok(json!({
        "dry_run": false,
        "scheduled": true,
        "sessions": results,
        "errors": [],
    }))
}

async fn tool_update_activity_metadata(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let activity_uuid = arg_opt_str(args, "activity_uuid")
        .ok_or_else(|| ToolError::invalid("activity_uuid is required"))?;
    let existing = rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(activity_uuid.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::not_found(format!("Activity not found: {activity_uuid}")))?;

    let name = match args.get("name") {
        Some(Value::String(name)) => {
            let name = name.trim();
            if name.is_empty() || name.chars().count() > 200 {
                return Err(ToolError::invalid("name must be 1..=200 characters"));
            }
            name.to_owned()
        }
        Some(_) => return Err(ToolError::invalid("name must be a string")),
        None => row_str(&existing, "name"),
    };
    let notes = match args.get("notes") {
        Some(Value::String(notes)) => {
            if notes.chars().count() > 2000 {
                return Err(ToolError::invalid("notes must be at most 2000 characters"));
            }
            notes.to_owned()
        }
        Some(_) => return Err(ToolError::invalid("notes must be a string")),
        None => row_str(&existing, "notes"),
    };
    let rpe = if args.contains_key("rpe") {
        let val = arg_opt_i64(args, "rpe")?;
        if let Some(v) = val
            && !(1..=10).contains(&v)
        {
            return Err(ToolError::invalid("rpe must be between 1 and 10"));
        }
        val
    } else {
        row_opt_i64(&existing, "rpe")
    };
    let feel = if args.contains_key("feel") {
        let val = arg_opt_i64(args, "feel")?;
        if let Some(v) = val
            && !(1..=5).contains(&v)
        {
            return Err(ToolError::invalid("feel must be between 1 and 5"));
        }
        val
    } else {
        row_opt_i64(&existing, "feel")
    };
    let workout_id = match args.get("workout_id") {
        Some(Value::Null) => None,
        Some(Value::String(wid)) => {
            let wid = wid.trim();
            if wid.is_empty() {
                None
            } else {
                let workout = rt
                    .db_first(
                        "SELECT id FROM workouts WHERE id = ? AND user_id = ?",
                        &[SqlVal::from(wid), SqlVal::from(user_id)],
                    )
                    .await?;
                if workout.is_none() {
                    return Err(ToolError::not_found(format!("Workout not found: {wid}")));
                }
                Some(wid.to_owned())
            }
        }
        Some(_) => return Err(ToolError::invalid("workout_id must be a string or null")),
        None => row_opt_str(&existing, "workout_id"),
    };
    let (tss, tss_source, tss_overridden) = match args.get("tss_override") {
        Some(Value::Null) | None => (
            row_f64(&existing, "tss"),
            row_opt_str(&existing, "tss_source").unwrap_or_else(|| "duration_fallback".to_owned()),
            false,
        ),
        Some(_) => {
            let tss = arg_opt_f64(args, "tss_override")?
                .ok_or_else(|| ToolError::invalid("tss_override must be a number or null"))?;
            if !tss.is_finite() || !(0.0..=1000.0).contains(&tss) {
                return Err(ToolError::invalid(
                    "tss_override must be finite and within 0..=1000",
                ));
            }
            (tss, "manual".to_owned(), true)
        }
    };
    let now = now_iso_utc(rt);
    rt.db_run(
        "UPDATE rides SET name = ?, notes = ?, rpe = ?, feel = ?, workout_id = ?, tss = ?, tss_source = ?, updated_at = ?
         WHERE ride_uuid = ? AND user_id = ?",
        &[
            SqlVal::from(name.clone()),
            SqlVal::from(notes.clone()),
            SqlVal::from(rpe),
            SqlVal::from(feel),
            SqlVal::from(workout_id.clone()),
            SqlVal::from(tss),
            SqlVal::from(tss_source.clone()),
            SqlVal::from(now),
            SqlVal::from(activity_uuid.as_str()),
            SqlVal::from(user_id),
        ],
    )
    .await?;
    if tss_overridden {
        recompute_pmc_from_day(rt, user_id, &row_str(&existing, "ride_day")).await?;
    }

    Ok(json!({
        "updated": true,
        "activity_uuid": activity_uuid,
        "name": name,
        "rpe": rpe,
        "feel": feel,
        "workout_id": workout_id,
        "tss": tss,
        "tss_source": tss_source,
    }))
}

async fn tool_archive_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let workout_id = arg_opt_str(args, "workout_id")
        .ok_or_else(|| ToolError::invalid("workout_id is required"))?;
    let existing = rt
        .db_first(
            "SELECT id FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(workout_id.as_str()), SqlVal::from(user_id)],
        )
        .await?;
    if existing.is_none() {
        return Err(ToolError::not_found(format!(
            "Workout not found: {workout_id}"
        )));
    }
    let now = now_iso_utc(rt);
    rt.db_run(
        "UPDATE workouts SET archived = 1, updated_at = ? WHERE id = ? AND user_id = ?",
        &[
            SqlVal::from(now),
            SqlVal::from(workout_id.as_str()),
            SqlVal::from(user_id),
        ],
    )
    .await?;
    Ok(json!({
        "archived": true,
        "workout_id": workout_id,
    }))
}

async fn tool_move_or_cancel_session(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let session_id = arg_opt_str(args, "session_id")
        .ok_or_else(|| ToolError::invalid("session_id is required"))?;
    let action =
        arg_opt_str(args, "action").ok_or_else(|| ToolError::invalid("action is required"))?;
    let now = now_iso_utc(rt);

    let existing = rt
        .db_first(
            "SELECT * FROM planned_sessions WHERE id = ? AND user_id = ?",
            &[SqlVal::from(session_id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::not_found(format!("Session not found: {session_id}")))?;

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
                "UPDATE planned_sessions
                 SET status = 'skipped', completed_ride_uuid = NULL, coach_rationale = ?, updated_at = ?
                 WHERE id = ? AND user_id = ?",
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
                .ok_or_else(|| ToolError::invalid("new_date is required for move action"))?;
            if !is_valid_day(&new_date) {
                return Err(ToolError::invalid("new_date must be YYYY-MM-DD"));
            }
            let reason = arg_opt_str(args, "reason")
                .unwrap_or_else(|| row_str(&existing, "coach_rationale"));
            rt.db_run(
                "UPDATE planned_sessions
                 SET scheduled_date = ?, status = 'planned', completed_ride_uuid = NULL, coach_rationale = ?, updated_at = ?
                 WHERE id = ? AND user_id = ?",
                &[
                    SqlVal::from(new_date.as_str()),
                    SqlVal::from(reason),
                    SqlVal::from(now),
                    SqlVal::from(session_id.as_str()),
                    SqlVal::from(user_id),
                ],
            )
            .await?;
            let mut warnings = Vec::new();
            if let Some(workout_id) =
                row_opt_str(&existing, "workout_id").filter(|id| !id.is_empty())
                && let Some(workout) = rt
                    .db_first(
                        "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
                        &[SqlVal::from(workout_id.as_str()), SqlVal::from(user_id)],
                    )
                    .await?
            {
                warnings = check_schedule_warnings_excluding(
                    rt,
                    user_id,
                    &new_date,
                    &workout,
                    ScheduleExclusion::Session(session_id.as_str()),
                )
                .await?;
            }
            Ok(json!({
                "ok": true,
                "session_id": session_id,
                "action": "move",
                "new_date": new_date,
                "warnings": warnings,
            }))
        }
        _ => Err(ToolError::invalid("action must be move, skip, or delete")),
    }
}

async fn tool_upsert_training_block(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let name = arg_opt_str(args, "name").ok_or_else(|| ToolError::invalid("name is required"))?;
    let phase =
        arg_opt_str(args, "phase").ok_or_else(|| ToolError::invalid("phase is required"))?;
    if !matches!(
        phase.as_str(),
        "base" | "build" | "peak" | "taper" | "recovery"
    ) {
        return Err(ToolError::invalid(
            "phase must be base, build, peak, taper, or recovery",
        ));
    }
    let start_date = arg_opt_str(args, "start_date")
        .ok_or_else(|| ToolError::invalid("start_date is required"))?;
    if !is_valid_day(&start_date) {
        return Err(ToolError::invalid("start_date must be YYYY-MM-DD"));
    }
    let end_date = arg_opt_str(args, "end_date");
    if let Some(ref e) = end_date
        && !is_valid_day(e)
    {
        return Err(ToolError::invalid("end_date must be YYYY-MM-DD"));
    }
    if let Some(ref end) = end_date
        && start_date > *end
    {
        return Err(ToolError::invalid(
            "start_date must be on or before end_date",
        ));
    }
    let weekly_hours_target = arg_opt_f64(args, "weekly_hours_target")?
        .ok_or_else(|| ToolError::invalid("weekly_hours_target is required"))?;
    if !(weekly_hours_target > 0.0 && weekly_hours_target <= 35.0) {
        return Err(ToolError::invalid(
            "weekly_hours_target must be > 0 and <= 35",
        ));
    }

    let sport = arg_opt_str(args, "sport");
    if let Some(ref sport) = sport
        && !matches!(
            sport.as_str(),
            "cycling" | "running" | "strength" | "mobility" | "other"
        )
    {
        return Err(ToolError::invalid(format!(
            "INVALID_REQUEST: unknown sport '{sport}'"
        )));
    }
    let goal_event = arg_opt_str(args, "goal_event");
    let target_date = arg_opt_str(args, "target_date");
    if let Some(ref target) = target_date
        && !is_valid_day(target)
    {
        return Err(ToolError::invalid("target_date must be YYYY-MM-DD"));
    }
    let active_arg = arg_opt_bool(args, "active")?;
    let constraints_arg = args.get("constraints");
    let explicit_constraints_json = match constraints_arg {
        None => None,
        Some(Value::Null) => Some("{}".to_owned()),
        Some(c) => {
            validate_training_constraints(c)?;
            Some(
                serde_json::to_string(c)
                    .map_err(|e| format!("Serialize constraints error: {e}"))?,
            )
        }
    };
    let now = now_iso_utc(rt);

    let existing_id = arg_opt_str(args, "id");
    let block_id = if let Some(ref bid) = existing_id {
        let existing_row = rt
            .db_first(
                "SELECT constraints_json, active FROM training_blocks WHERE id = ? AND user_id = ?",
                &[SqlVal::from(bid.as_str()), SqlVal::from(user_id)],
            )
            .await?
            .ok_or_else(|| ToolError::not_found(format!("Training block not found: {bid}")))?;
        let constraints_json =
            explicit_constraints_json.unwrap_or_else(|| row_str(&existing_row, "constraints_json"));
        let active = active_arg.unwrap_or_else(|| row_bool(&existing_row, "active"));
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
            return Err(ToolError::not_found(format!(
                "Training block not found: {bid}"
            )));
        }
        bid.clone()
    } else {
        let constraints_json = explicit_constraints_json.unwrap_or_else(|| "{}".to_owned());
        let active = active_arg.unwrap_or(true);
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
        .ok_or_else(|| ToolError::Internal("Training block missing after upsert".to_owned()))?;
    Ok(json!({ "block": format_block_row(&row) }))
}

async fn tool_save_note(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let category =
        arg_opt_str(args, "category").ok_or_else(|| ToolError::invalid("category is required"))?;
    if !matches!(
        category.as_str(),
        "injury" | "preference" | "response" | "equipment" | "schedule" | "health" | "general"
    ) {
        return Err(ToolError::invalid("Invalid category"));
    }
    let sport = arg_opt_str(args, "sport");
    if let Some(ref s) = sport
        && !matches!(
            s.as_str(),
            "cycling" | "running" | "strength" | "mobility" | "other"
        )
    {
        return Err(ToolError::invalid("Invalid sport tag"));
    }
    let content =
        arg_opt_str(args, "content").ok_or_else(|| ToolError::invalid("content is required"))?;
    if content.chars().count() > 1000 {
        return Err(ToolError::invalid(
            "Note content max length is 1000 characters",
        ));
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
        .ok_or_else(|| ToolError::Internal("Note missing after insert".to_owned()))?;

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
) -> Result<Value, ToolError> {
    let note_id =
        arg_opt_str(args, "note_id").ok_or_else(|| ToolError::invalid("note_id is required"))?;
    let existing = rt
        .db_first(
            "SELECT * FROM coaching_notes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(note_id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::not_found(format!("Note not found: {note_id}")))?;

    let category = match args.get("category") {
        Some(Value::String(category)) => {
            let category = category.trim();
            if !matches!(
                category,
                "injury"
                    | "preference"
                    | "response"
                    | "equipment"
                    | "schedule"
                    | "health"
                    | "general"
            ) {
                return Err(ToolError::invalid("Invalid category"));
            }
            category.to_owned()
        }
        Some(Value::Null) | None => row_str(&existing, "category"),
        Some(_) => return Err(ToolError::invalid("category must be a string")),
    };
    let sport = match args.get("sport") {
        Some(Value::String(sport)) => {
            let sport = sport.trim();
            if sport.is_empty() {
                None
            } else if matches!(
                sport,
                "cycling" | "running" | "strength" | "mobility" | "other"
            ) {
                Some(sport.to_owned())
            } else {
                return Err(ToolError::invalid("Invalid sport tag"));
            }
        }
        Some(Value::Null) => None,
        Some(_) => return Err(ToolError::invalid("sport must be a string or null")),
        None => row_opt_str(&existing, "sport"),
    };
    let content = match args.get("content") {
        Some(Value::String(content)) => {
            let trimmed = content.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 1000 {
                return Err(ToolError::invalid(
                    "Note content must be 1..=1000 characters",
                ));
            }
            trimmed.to_owned()
        }
        Some(Value::Null) | None => row_str(&existing, "content"),
        Some(_) => return Err(ToolError::invalid("content must be a string")),
    };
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
        .ok_or_else(|| ToolError::Internal("Note missing after update".to_owned()))?;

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
) -> Result<Value, ToolError> {
    let note_id =
        arg_opt_str(args, "note_id").ok_or_else(|| ToolError::invalid("note_id is required"))?;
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
        return Err(ToolError::not_found(format!("Note not found: {note_id}")));
    }
    Ok(json!({ "ok": true, "archived": note_id }))
}

async fn tool_log_threshold_update(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let effective_from = arg_opt_str(args, "effective_from")
        .ok_or_else(|| ToolError::invalid("effective_from is required"))?;
    if !is_valid_day(&effective_from) {
        return Err(ToolError::invalid("effective_from must be YYYY-MM-DD"));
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

    validate_threshold_values(
        ftp_watts,
        threshold_pace,
        lthr_bpm,
        hrmax_bpm,
        hrrest_bpm,
        cp_watts,
        w_prime_j,
        weight_kg,
        notes.as_deref(),
    )
    .map_err(ToolError::invalid)?;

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
        .ok_or_else(|| ToolError::Internal("Threshold snapshot missing after insert".to_owned()))?;

    Ok(json!({ "threshold": row }))
}
