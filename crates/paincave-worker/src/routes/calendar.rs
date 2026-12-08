//! `/api/calendar/*` routes: calendar view and planned session scheduling/rescheduling/deleting.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::require_ui_auth;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, is_valid_day, now_iso_utc, pct_decode,
    row_i64, row_opt_f64, row_opt_str, row_str, shift_day,
};
use crate::services::rides_service::format_ride_row;
use crate::services::workouts_service::{ScheduleExclusion, check_schedule_warnings_excluding};

#[derive(Debug, Deserialize)]
struct ScheduleSessionBody {
    scheduled_date: String,
    workout_id: String,
    coach_rationale: Option<String>,
    replace_existing: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct PatchSessionBody {
    scheduled_date: Option<String>,
    status: Option<String>,
    coach_rationale: Option<String>,
}

const MAX_CALENDAR_SPAN_DAYS: i64 = 366;
const MAX_COACH_RATIONALE_CHARS: usize = 1000;

fn format_planned_session_row(r: &crate::runtime::SqlRow) -> Value {
    json!({
        "id": row_str(r, "id"),
        "user_id": row_str(r, "user_id"),
        "scheduled_date": row_str(r, "scheduled_date"),
        "workout_id": row_str(r, "workout_id"),
        "status": row_str(r, "status"),
        "coach_rationale": row_str(r, "coach_rationale"),
        "completed_ride_uuid": row_opt_str(r, "completed_ride_uuid"),
        "created_at": row_str(r, "created_at"),
        "updated_at": row_str(r, "updated_at"),
        "workout_name": row_str(r, "workout_name"),
        "workout_sport": row_str(r, "workout_sport"),
        "workout_category": row_str(r, "workout_category"),
        "workout_duration_s": row_i64(r, "workout_duration_s"),
        "workout_predicted_tss": row_opt_f64(r, "workout_predicted_tss"),
    })
}

/// Dispatch all `/api/calendar/*` routes.
pub async fn handle_calendar_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let uid = &auth.user_id;
    let path = req.path();

    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/calendar") => get_calendar(rt, uid, req).await,
        (HttpMethod::Post, "/api/calendar/sessions") => schedule_session(rt, uid, req).await,
        (HttpMethod::Patch, p) if p.starts_with("/api/calendar/sessions/") => {
            let id = p.strip_prefix("/api/calendar/sessions/").unwrap_or("");
            patch_session(rt, uid, &pct_decode(id), req).await
        }
        (HttpMethod::Delete, p) if p.starts_with("/api/calendar/sessions/") => {
            let id = p.strip_prefix("/api/calendar/sessions/").unwrap_or("");
            delete_session(rt, uid, &pct_decode(id)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn get_calendar(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let start = req.query_param("start").unwrap_or_default();
    let end = req.query_param("end").unwrap_or_default();
    if !is_valid_day(&start) || !is_valid_day(&end) {
        return AppResponse::error(
            400,
            "start and end query parameters must be valid YYYY-MM-DD",
        );
    }
    if start > end {
        return AppResponse::error(400, "start_date must be on or before end_date");
    }
    let last_allowed = match shift_day(&start, MAX_CALENDAR_SPAN_DAYS - 1) {
        Some(day) => day,
        None => return AppResponse::error(400, "Invalid start date"),
    };
    if end > last_allowed {
        return AppResponse::error(
            400,
            format!("Date range too large: calendar spans at most {MAX_CALENDAR_SPAN_DAYS} days"),
        );
    }

    let planned = match rt
        .db_all(
            "SELECT ps.*, w.name AS workout_name, w.sport AS workout_sport, w.category AS workout_category,
                    w.duration_s AS workout_duration_s, w.predicted_tss AS workout_predicted_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id AND w.user_id = ps.user_id
             WHERE ps.user_id = ? AND ps.scheduled_date >= ? AND ps.scheduled_date <= ?
             ORDER BY ps.scheduled_date ASC, ps.created_at ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(start.as_str()),
                SqlVal::from(end.as_str()),
            ],
        )
        .await
    {
        Ok(rows) => rows
            .iter()
            .map(format_planned_session_row)
            .collect::<Vec<Value>>(),
        Err(e) => return AppResponse::error(500, e),
    };

    let rides = match rt
        .db_all(
            "SELECT * FROM rides WHERE user_id = ? AND ride_day >= ? AND ride_day <= ? ORDER BY started_at ASC",
            &[SqlVal::from(user_id), SqlVal::from(start), SqlVal::from(end)],
        )
        .await
    {
        Ok(rows) => rows.iter().map(format_ride_row).collect::<Vec<Value>>(),
        Err(e) => return AppResponse::error(500, e),
    };

    AppResponse::json(
        200,
        &json!({
            "planned_sessions": planned,
            "completed_rides": rides,
        }),
    )
}

async fn schedule_session(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: ScheduleSessionBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if !is_valid_day(&body.scheduled_date) {
        return AppResponse::error(400, "scheduled_date must be YYYY-MM-DD");
    }
    let rationale = body.coach_rationale.as_deref().unwrap_or("");
    if rationale.chars().count() > MAX_COACH_RATIONALE_CHARS {
        return AppResponse::error(
            400,
            format!("coach_rationale must be at most {MAX_COACH_RATIONALE_CHARS} characters"),
        );
    }

    let workout = match rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[
                SqlVal::from(body.workout_id.as_str()),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        Ok(Some(w)) => w,
        Ok(None) => return AppResponse::error(404, "Workout not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let replace = body.replace_existing.unwrap_or(false);
    if !replace {
        match rt
            .db_first(
                "SELECT id FROM planned_sessions
                 WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'",
                &[
                    SqlVal::from(user_id),
                    SqlVal::from(body.scheduled_date.as_str()),
                ],
            )
            .await
        {
            Ok(Some(_)) => {
                return AppResponse::error(
                    409,
                    "A planned session already exists on this date; pass replace_existing=true to overwrite",
                );
            }
            Ok(None) => {}
            Err(e) => return AppResponse::error(500, e),
        }
    }

    let exclusion = if replace {
        ScheduleExclusion::PlannedOnDate(&body.scheduled_date)
    } else {
        ScheduleExclusion::None
    };
    let warnings = match check_schedule_warnings_excluding(
        rt,
        user_id,
        &body.scheduled_date,
        &workout,
        exclusion,
    )
    .await
    {
        Ok(w) => w,
        Err(e) => return AppResponse::error(500, e),
    };

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    let insert_sql = "INSERT INTO planned_sessions (
               id, user_id, scheduled_date, workout_id, status, coach_rationale, created_at, updated_at
             ) VALUES (?, ?, ?, ?, 'planned', ?, ?, ?)";
    let insert_params = vec![
        SqlVal::from(id.as_str()),
        SqlVal::from(user_id),
        SqlVal::from(body.scheduled_date.as_str()),
        SqlVal::from(body.workout_id.as_str()),
        SqlVal::from(rationale),
        SqlVal::from(now.as_str()),
        SqlVal::from(now),
    ];

    let write_res = if replace {
        rt.db_batch(vec![
            (
                "DELETE FROM planned_sessions WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'".to_owned(),
                vec![
                    SqlVal::from(user_id),
                    SqlVal::from(body.scheduled_date.as_str()),
                ],
            ),
            (insert_sql.to_owned(), insert_params),
        ])
        .await
    } else {
        rt.db_run(insert_sql, &insert_params).await.map(|_| ())
    };
    if let Err(e) = write_res {
        return AppResponse::error(500, e);
    }

    match rt
        .db_first(
            "SELECT ps.*, w.name AS workout_name, w.sport AS workout_sport, w.category AS workout_category,
                    w.duration_s AS workout_duration_s, w.predicted_tss AS workout_predicted_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id AND w.user_id = ps.user_id
             WHERE ps.id = ? AND ps.user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => AppResponse::json(
            201,
            &json!({ "session": format_planned_session_row(&row), "warnings": warnings }),
        ),
        _ => AppResponse::error(500, "Session missing after insert"),
    }
}

async fn patch_session(rt: &dyn Runtime, user_id: &str, id: &str, req: &AppRequest) -> AppResponse {
    let body: PatchSessionBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    let existing = match rt
        .db_first(
            "SELECT * FROM planned_sessions WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return AppResponse::error(404, "Planned session not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let scheduled_date = match body.scheduled_date {
        Some(ref d) => {
            if !is_valid_day(d) {
                return AppResponse::error(400, "scheduled_date must be YYYY-MM-DD");
            }
            d.clone()
        }
        None => row_str(&existing, "scheduled_date"),
    };
    let status = match body.status {
        Some(ref s) => {
            if !matches!(s.as_str(), "planned" | "completed" | "skipped") {
                return AppResponse::error(400, "status must be planned, completed, or skipped");
            }
            s.clone()
        }
        None => row_str(&existing, "status"),
    };
    let rationale = body
        .coach_rationale
        .unwrap_or_else(|| row_str(&existing, "coach_rationale"));
    if rationale.chars().count() > MAX_COACH_RATIONALE_CHARS {
        return AppResponse::error(
            400,
            format!("coach_rationale must be at most {MAX_COACH_RATIONALE_CHARS} characters"),
        );
    }
    let now = now_iso_utc(rt);
    let mut warnings = Vec::<String>::new();
    if status == "planned"
        && let Some(workout_id) = row_opt_str(&existing, "workout_id").filter(|wid| !wid.is_empty())
    {
        match rt
            .db_first(
                "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
                &[SqlVal::from(workout_id.as_str()), SqlVal::from(user_id)],
            )
            .await
        {
            Ok(Some(workout)) => {
                warnings = match check_schedule_warnings_excluding(
                    rt,
                    user_id,
                    &scheduled_date,
                    &workout,
                    ScheduleExclusion::Session(id),
                )
                .await
                {
                    Ok(w) => w,
                    Err(e) => return AppResponse::error(500, e),
                };
            }
            Ok(None) => {}
            Err(e) => return AppResponse::error(500, e),
        }
    }

    let clear_completed_link = status != "completed";
    if let Err(e) = rt
        .db_run(
            "UPDATE planned_sessions
             SET scheduled_date = ?,
                 status = ?,
                 coach_rationale = ?,
                 completed_ride_uuid = CASE WHEN ? = 1 THEN NULL ELSE completed_ride_uuid END,
                 updated_at = ?
             WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(scheduled_date),
                SqlVal::from(status),
                SqlVal::from(rationale),
                SqlVal::from(clear_completed_link),
                SqlVal::from(now),
                SqlVal::from(id),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    match rt
        .db_first(
            "SELECT ps.*, w.name AS workout_name, w.sport AS workout_sport, w.category AS workout_category,
                    w.duration_s AS workout_duration_s, w.predicted_tss AS workout_predicted_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id AND w.user_id = ps.user_id
             WHERE ps.id = ? AND ps.user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => AppResponse::json(
            200,
            &json!({ "session": format_planned_session_row(&row), "warnings": warnings }),
        ),
        Ok(None) => AppResponse::error(404, "Planned session not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn delete_session(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    match rt
        .db_run(
            "DELETE FROM planned_sessions WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(m) if m.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Planned session not found"),
        Err(e) => AppResponse::error(500, e),
    }
}
