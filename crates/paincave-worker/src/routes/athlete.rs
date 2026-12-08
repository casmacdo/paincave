//! `/api/athlete/*` routes: profile, dated thresholds, training blocks, and coaching notes.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::require_ui_auth;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, is_valid_day, normalize_timezone_name,
    now_iso_utc, pct_decode, row_bool, row_opt_f64, row_opt_i64, row_opt_str, row_str,
};
use crate::services::pmc_store::{
    format_block_row, get_effective_thresholds, get_or_create_profile,
};

#[derive(Debug, Deserialize)]
struct UpdateProfileBody {
    display_name: Option<String>,
    timezone: Option<String>,
    units: Option<String>,
    primary_sports: Option<Vec<String>>,
    features: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct CreateThresholdBody {
    effective_from: String,
    ftp_watts: Option<i64>,
    threshold_pace_s_per_km: Option<f64>,
    lthr_bpm: Option<i64>,
    hrmax_bpm: Option<i64>,
    hrrest_bpm: Option<i64>,
    cp_watts: Option<i64>,
    w_prime_j: Option<i64>,
    weight_kg: Option<f64>,
    notes: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpsertBlockBody {
    name: String,
    sport: Option<String>,
    goal_event: Option<String>,
    target_date: Option<String>,
    phase: String,
    start_date: String,
    end_date: Option<String>,
    weekly_hours_target: f64,
    constraints: Option<Value>,
    active: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct CreateNoteBody {
    category: String,
    sport: Option<String>,
    content: String,
}

/// Shared threshold metric range validator used by both REST `/api/athlete/thresholds` and MCP tools.
#[allow(clippy::too_many_arguments)]
pub fn validate_threshold_values(
    ftp_watts: Option<i64>,
    threshold_pace_s_per_km: Option<f64>,
    lthr_bpm: Option<i64>,
    hrmax_bpm: Option<i64>,
    hrrest_bpm: Option<i64>,
    cp_watts: Option<i64>,
    w_prime_j: Option<i64>,
    weight_kg: Option<f64>,
    notes: Option<&str>,
) -> Result<(), String> {
    if ftp_watts.is_none()
        && threshold_pace_s_per_km.is_none()
        && lthr_bpm.is_none()
        && hrmax_bpm.is_none()
        && hrrest_bpm.is_none()
        && cp_watts.is_none()
        && w_prime_j.is_none()
        && weight_kg.is_none()
    {
        return Err("At least one threshold metric is required".to_owned());
    }
    if let Some(v) = ftp_watts
        && !(50..=600).contains(&v)
    {
        return Err("ftp_watts must be between 50 and 600".to_owned());
    }
    if let Some(v) = threshold_pace_s_per_km
        && (!v.is_finite() || !(120.0..=900.0).contains(&v))
    {
        return Err("threshold_pace_s_per_km must be between 120 and 900".to_owned());
    }
    if let Some(v) = lthr_bpm
        && !(100..=230).contains(&v)
    {
        return Err("lthr_bpm must be between 100 and 230".to_owned());
    }
    if let Some(v) = hrmax_bpm
        && !(120..=240).contains(&v)
    {
        return Err("hrmax_bpm must be between 120 and 240".to_owned());
    }
    if let Some(v) = hrrest_bpm
        && !(30..=120).contains(&v)
    {
        return Err("hrrest_bpm must be between 30 and 120".to_owned());
    }
    if let Some(v) = cp_watts
        && !(50..=600).contains(&v)
    {
        return Err("cp_watts must be between 50 and 600".to_owned());
    }
    if let Some(v) = w_prime_j
        && !(2000..=60000).contains(&v)
    {
        return Err("w_prime_j must be between 2000 and 60000".to_owned());
    }
    if let Some(v) = weight_kg
        && (!v.is_finite() || !(35.0..=200.0).contains(&v))
    {
        return Err("weight_kg must be between 35 and 200".to_owned());
    }
    if let Some(notes) = notes
        && notes.chars().count() > 500
    {
        return Err("notes must be at most 500 characters".to_owned());
    }
    Ok(())
}

/// Shared validator for training block weekday constraints JSON object.
pub fn validate_training_block_constraints(constraints: &Value) -> Result<(), String> {
    let Some(obj) = constraints.as_object() else {
        return Err("constraints must be an object".to_owned());
    };
    const ALLOWED: [&str; 14] = [
        "mon",
        "tue",
        "wed",
        "thu",
        "fri",
        "sat",
        "sun",
        "mon_max_min",
        "tue_max_min",
        "wed_max_min",
        "thu_max_min",
        "fri_max_min",
        "sat_max_min",
        "sun_max_min",
    ];
    for (key, value) in obj {
        if !ALLOWED.contains(&key.as_str()) {
            return Err(format!("unknown training block constraint field '{key}'"));
        }
        if key.ends_with("_max_min") {
            let Some(n) = value.as_i64() else {
                return Err(format!("constraint '{key}' must be an integer"));
            };
            if !(0..=1440).contains(&n) {
                return Err(format!("constraint '{key}' must be within 0..=1440"));
            }
        } else if value.as_str().is_none_or(|v| v != "rest" && v != "train") {
            return Err(format!("constraint '{key}' must be 'rest' or 'train'"));
        }
    }
    Ok(())
}

fn validate_threshold_body(body: &CreateThresholdBody) -> Result<(), String> {
    if !is_valid_day(&body.effective_from) {
        return Err("effective_from must be YYYY-MM-DD".to_owned());
    }
    validate_threshold_values(
        body.ftp_watts,
        body.threshold_pace_s_per_km,
        body.lthr_bpm,
        body.hrmax_bpm,
        body.hrrest_bpm,
        body.cp_watts,
        body.w_prime_j,
        body.weight_kg,
        body.notes.as_deref(),
    )
}

/// Dispatch all `/api/athlete/*` routes.
pub async fn handle_athlete_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let uid = &auth.user_id;
    let path = req.path();

    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/athlete/profile") => get_profile(rt, uid).await,
        (HttpMethod::Put, "/api/athlete/profile") => put_profile(rt, uid, req).await,
        (HttpMethod::Get, "/api/athlete/thresholds") => list_thresholds(rt, uid).await,
        (HttpMethod::Post, "/api/athlete/thresholds") => create_threshold(rt, uid, req).await,
        (HttpMethod::Delete, p) if p.starts_with("/api/athlete/thresholds/") => {
            let id = p.strip_prefix("/api/athlete/thresholds/").unwrap_or("");
            delete_threshold(rt, uid, &pct_decode(id)).await
        }
        (HttpMethod::Get, "/api/athlete/blocks") => list_blocks(rt, uid).await,
        (HttpMethod::Post, "/api/athlete/blocks") => create_block(rt, uid, req).await,
        (HttpMethod::Put, p) if p.starts_with("/api/athlete/blocks/") => {
            let id = p.strip_prefix("/api/athlete/blocks/").unwrap_or("");
            update_block(rt, uid, &pct_decode(id), req).await
        }
        (HttpMethod::Get, "/api/athlete/notes") => list_notes(rt, uid, req).await,
        (HttpMethod::Post, "/api/athlete/notes") => create_note(rt, uid, req).await,
        (HttpMethod::Delete, p) if p.starts_with("/api/athlete/notes/") => {
            let id = p.strip_prefix("/api/athlete/notes/").unwrap_or("");
            archive_note(rt, uid, &pct_decode(id)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn get_profile(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    let profile = match get_or_create_profile(rt, user_id).await {
        Ok(p) => p,
        Err(e) => return AppResponse::error(500, e),
    };
    let latest_thresholds = match get_effective_thresholds(rt, user_id, None).await {
        Ok(t) => t,
        Err(e) => return AppResponse::error(500, e),
    };
    AppResponse::json(
        200,
        &json!({
            "profile": profile,
            "latest_thresholds": latest_thresholds,
        }),
    )
}

async fn put_profile(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: UpdateProfileBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(e) = get_or_create_profile(rt, user_id).await {
        return AppResponse::error(500, e);
    }

    let current = match rt
        .db_first(
            "SELECT * FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Profile not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let display_name = match body.display_name {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 100 {
                return AppResponse::error(400, "display_name must be 1..=100 characters");
            }
            trimmed.to_owned()
        }
        None => row_str(&current, "display_name"),
    };
    let timezone = match body.timezone {
        Some(value) => match normalize_timezone_name(&value) {
            Some(tz) => tz,
            None => {
                return AppResponse::error(400, "timezone must be a valid IANA timezone name");
            }
        },
        None => row_str(&current, "timezone"),
    };
    let units = body.units.unwrap_or_else(|| row_str(&current, "units"));
    if units != "metric" && units != "imperial" {
        return AppResponse::error(400, "units must be metric or imperial");
    }

    let sports_json = match body.primary_sports {
        Some(list) => {
            if list.is_empty() || list.len() > 10 {
                return AppResponse::error(400, "primary_sports must contain 1..=10 entries");
            }
            for s in &list {
                if !matches!(
                    s.as_str(),
                    "cycling" | "running" | "strength" | "mobility" | "other"
                ) {
                    return AppResponse::error(400, format!("Unsupported sport '{s}'"));
                }
            }
            serde_json::to_string(&list).unwrap_or_else(|_| r#"["cycling"]"#.to_owned())
        }
        None => row_str(&current, "primary_sports_json"),
    };
    let features_json = match body.features {
        Some(val) => {
            if !val.is_object() {
                return AppResponse::error(400, "features must be a JSON object");
            }
            let encoded = serde_json::to_string(&val)
                .unwrap_or_else(|_| r#"{"indoor_trainer":true}"#.to_owned());
            if encoded.len() > 4096 {
                return AppResponse::error(400, "features object exceeds maximum size");
            }
            encoded
        }
        None => row_str(&current, "features_json"),
    };
    let now = now_iso_utc(rt);

    if let Err(e) = rt
        .db_run(
            "UPDATE athlete_profile
             SET display_name = ?, timezone = ?, units = ?, primary_sports_json = ?, features_json = ?, updated_at = ?
             WHERE user_id = ?",
            &[
                SqlVal::from(display_name),
                SqlVal::from(timezone),
                SqlVal::from(units),
                SqlVal::from(sports_json),
                SqlVal::from(features_json),
                SqlVal::from(now),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    get_profile(rt, user_id).await
}

async fn list_thresholds(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    match rt
        .db_all(
            "SELECT * FROM athlete_thresholds WHERE user_id = ? ORDER BY effective_from DESC, created_at DESC",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(rows) => {
            let formatted: Vec<Value> = rows
                .iter()
                .map(|r| {
                    json!({
                        "id": row_str(r, "id"),
                        "effective_from": row_str(r, "effective_from"),
                        "ftp_watts": row_opt_i64(r, "ftp_watts"),
                        "threshold_pace_s_per_km": row_opt_f64(r, "threshold_pace_s_per_km"),
                        "lthr_bpm": row_opt_i64(r, "lthr_bpm"),
                        "hrmax_bpm": row_opt_i64(r, "hrmax_bpm"),
                        "hrrest_bpm": row_opt_i64(r, "hrrest_bpm"),
                        "cp_watts": row_opt_i64(r, "cp_watts"),
                        "w_prime_j": row_opt_i64(r, "w_prime_j"),
                        "weight_kg": row_opt_f64(r, "weight_kg"),
                        "notes": row_opt_str(r, "notes"),
                        "created_at": row_str(r, "created_at"),
                    })
                })
                .collect();
            AppResponse::json(200, &json!({ "thresholds": formatted }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn create_threshold(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: CreateThresholdBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(e) = validate_threshold_body(&body) {
        return AppResponse::error(400, e);
    }

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    if let Err(e) = rt
        .db_run(
            "INSERT INTO athlete_thresholds (
               id, user_id, effective_from, ftp_watts, threshold_pace_s_per_km,
               lthr_bpm, hrmax_bpm, hrrest_bpm, cp_watts, w_prime_j, weight_kg, notes, created_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(body.effective_from.as_str()),
                SqlVal::from(body.ftp_watts),
                SqlVal::from(body.threshold_pace_s_per_km),
                SqlVal::from(body.lthr_bpm),
                SqlVal::from(body.hrmax_bpm),
                SqlVal::from(body.hrrest_bpm),
                SqlVal::from(body.cp_watts),
                SqlVal::from(body.w_prime_j),
                SqlVal::from(body.weight_kg),
                SqlVal::from(body.notes.as_deref()),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    let row = match rt
        .db_first(
            "SELECT * FROM athlete_thresholds WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(500, "Threshold missing after insert"),
        Err(e) => return AppResponse::error(500, e),
    };
    AppResponse::json(201, &json!({ "threshold": row }))
}

async fn delete_threshold(rt: &dyn Runtime, user_id: &str, threshold_id: &str) -> AppResponse {
    if threshold_id.trim().is_empty() {
        return AppResponse::error(400, "Threshold id is required");
    }
    match rt
        .db_run(
            "DELETE FROM athlete_thresholds WHERE id = ? AND user_id = ?",
            &[SqlVal::from(threshold_id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(meta) if meta.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Threshold not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn list_blocks(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    match rt
        .db_all(
            "SELECT * FROM training_blocks WHERE user_id = ? ORDER BY active DESC, start_date DESC",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(rows) => {
            let blocks: Vec<Value> = rows.iter().map(format_block_row).collect();
            AppResponse::json(200, &json!({ "blocks": blocks }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

fn normalize_opt_nonempty(opt: &Option<String>) -> Option<&str> {
    opt.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn validate_block_body(body: &UpsertBlockBody) -> Result<(), String> {
    let name_trimmed = body.name.trim();
    if name_trimmed.is_empty() || name_trimmed.chars().count() > 120 {
        return Err("Block name must be 1..=120 characters".to_owned());
    }
    if let Some(goal) = body.goal_event.as_deref()
        && goal.chars().count() > 200
    {
        return Err("goal_event must be at most 200 characters".to_owned());
    }
    if !matches!(
        body.phase.as_str(),
        "base" | "build" | "peak" | "taper" | "recovery"
    ) {
        return Err("Invalid training block phase".to_owned());
    }
    if !is_valid_day(&body.start_date) {
        return Err("start_date must be YYYY-MM-DD".to_owned());
    }
    let end_date = normalize_opt_nonempty(&body.end_date);
    if let Some(end_d) = end_date {
        if !is_valid_day(end_d) {
            return Err("end_date must be YYYY-MM-DD".to_owned());
        }
        if body.start_date.as_str() > end_d {
            return Err("start_date must be on or before end_date".to_owned());
        }
    }
    if let Some(ref sport) = body.sport
        && !matches!(
            sport.as_str(),
            "cycling" | "running" | "strength" | "mobility" | "other"
        )
    {
        return Err(format!("Unknown sport '{sport}'"));
    }
    if let Some(target) = normalize_opt_nonempty(&body.target_date)
        && !is_valid_day(target)
    {
        return Err("target_date must be YYYY-MM-DD".to_owned());
    }
    if !(body.weekly_hours_target.is_finite()
        && body.weekly_hours_target > 0.0
        && body.weekly_hours_target <= 35.0)
    {
        return Err("weekly_hours_target must be > 0 and <= 35".to_owned());
    }
    if let Some(constraints) = body.constraints.as_ref() {
        validate_training_block_constraints(constraints)?;
    }
    Ok(())
}

async fn create_block(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: UpsertBlockBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(e) = validate_block_body(&body) {
        return AppResponse::error(400, e);
    }
    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    let constraints_json = body
        .constraints
        .as_ref()
        .and_then(|v| serde_json::to_string(v).ok())
        .unwrap_or_else(|| "{}".to_owned());
    let active = body.active.unwrap_or(true);
    let target_date = normalize_opt_nonempty(&body.target_date);
    let end_date = normalize_opt_nonempty(&body.end_date);

    if let Err(e) = rt
        .db_run(
            "INSERT INTO training_blocks (
               id, user_id, name, sport, goal_event, target_date, phase,
               start_date, end_date, weekly_hours_target, constraints_json, active, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(body.name.trim()),
                SqlVal::from(body.sport.as_deref()),
                SqlVal::from(body.goal_event.as_deref()),
                SqlVal::from(target_date),
                SqlVal::from(body.phase.as_str()),
                SqlVal::from(body.start_date.as_str()),
                SqlVal::from(end_date),
                SqlVal::from(body.weekly_hours_target),
                SqlVal::from(constraints_json),
                SqlVal::from(active),
                SqlVal::from(now.as_str()),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    match rt
        .db_first(
            "SELECT * FROM training_blocks WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(201, &json!({ "block": format_block_row(&r) })),
        _ => AppResponse::error(500, "Block missing after insert"),
    }
}

async fn update_block(
    rt: &dyn Runtime,
    user_id: &str,
    block_id: &str,
    req: &AppRequest,
) -> AppResponse {
    let body: UpsertBlockBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(e) = validate_block_body(&body) {
        return AppResponse::error(400, e);
    }
    let now = now_iso_utc(rt);
    let constraints_json = body
        .constraints
        .as_ref()
        .and_then(|v| serde_json::to_string(v).ok())
        .unwrap_or_else(|| "{}".to_owned());
    let active = body.active.unwrap_or(true);
    let target_date = normalize_opt_nonempty(&body.target_date);
    let end_date = normalize_opt_nonempty(&body.end_date);

    match rt
        .db_run(
            "UPDATE training_blocks
             SET name = ?, sport = ?, goal_event = ?, target_date = ?, phase = ?,
                 start_date = ?, end_date = ?, weekly_hours_target = ?,
                 constraints_json = ?, active = ?, updated_at = ?
             WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(body.name.trim()),
                SqlVal::from(body.sport.as_deref()),
                SqlVal::from(body.goal_event.as_deref()),
                SqlVal::from(target_date),
                SqlVal::from(body.phase.as_str()),
                SqlVal::from(body.start_date.as_str()),
                SqlVal::from(end_date),
                SqlVal::from(body.weekly_hours_target),
                SqlVal::from(constraints_json),
                SqlVal::from(active),
                SqlVal::from(now),
                SqlVal::from(block_id),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        Ok(m) if m.changes == 0 => return AppResponse::error(404, "Training block not found"),
        Err(e) => return AppResponse::error(500, e),
        Ok(_) => {}
    }

    match rt
        .db_first(
            "SELECT * FROM training_blocks WHERE id = ? AND user_id = ?",
            &[SqlVal::from(block_id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(200, &json!({ "block": format_block_row(&r) })),
        _ => AppResponse::error(404, "Training block not found"),
    }
}

async fn list_notes(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let include_archived = req.query_param("archived").as_deref() == Some("1");
    let sql = if include_archived {
        "SELECT * FROM coaching_notes WHERE user_id = ? ORDER BY active DESC, created_at DESC"
    } else {
        "SELECT * FROM coaching_notes WHERE user_id = ? AND active = 1 ORDER BY created_at DESC"
    };
    match rt.db_all(sql, &[SqlVal::from(user_id)]).await {
        Ok(rows) => {
            let notes: Vec<Value> = rows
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
                .collect();
            AppResponse::json(200, &json!({ "notes": notes }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn create_note(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: CreateNoteBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if !matches!(
        body.category.as_str(),
        "injury" | "preference" | "response" | "equipment" | "schedule" | "health" | "general"
    ) {
        return AppResponse::error(400, "Invalid coaching note category");
    }
    let content = body.content.trim();
    if content.is_empty() || content.chars().count() > 1000 {
        return AppResponse::error(400, "Note content must be 1..=1000 characters");
    }
    if let Some(ref s) = body.sport
        && !matches!(
            s.as_str(),
            "cycling" | "running" | "strength" | "mobility" | "other"
        )
    {
        return AppResponse::error(400, "Invalid sport tag");
    }

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    if let Err(e) = rt
        .db_run(
            "INSERT INTO coaching_notes (id, user_id, category, sport, content, active, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, 1, ?, ?)",
            &[
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(body.category.as_str()),
                SqlVal::from(body.sport.as_deref()),
                SqlVal::from(content),
                SqlVal::from(now.as_str()),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    match rt
        .db_first(
            "SELECT * FROM coaching_notes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(
            201,
            &json!({
                "note": {
                    "id": row_str(&r, "id"),
                    "category": row_str(&r, "category"),
                    "sport": row_opt_str(&r, "sport"),
                    "content": row_str(&r, "content"),
                    "active": row_bool(&r, "active"),
                    "created_at": row_str(&r, "created_at"),
                    "updated_at": row_str(&r, "updated_at"),
                }
            }),
        ),
        _ => AppResponse::error(500, "Note missing after insert"),
    }
}

async fn archive_note(rt: &dyn Runtime, user_id: &str, note_id: &str) -> AppResponse {
    let now = now_iso_utc(rt);
    match rt
        .db_run(
            "UPDATE coaching_notes SET active = 0, updated_at = ? WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(now),
                SqlVal::from(note_id),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        Ok(m) if m.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Note not found"),
        Err(e) => AppResponse::error(500, e),
    }
}
