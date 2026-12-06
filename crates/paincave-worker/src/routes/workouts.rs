//! `/api/workouts/*` routes: library CRUD, guardrail validation, `.zwo`/`.erg`/`.fit` exports, and flattened steps.

use serde_json::{Value, json};

use crate::auth::require_ui_auth;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, now_iso_utc, pct_decode, row_str,
};
use crate::services::pmc_store::{
    DEFAULT_FTP_WATTS, DEFAULT_THRESHOLD_PACE_S_PER_KM, get_effective_thresholds,
};
use crate::services::workouts_service::{
    create_workout_record, format_workout_row, prepare_and_validate_workout, update_workout_record,
};
use paincave_core::fit::{EncodeFitWorkoutOptions, encode_workout_to_fit};
use paincave_core::workout::{
    AnyWorkoutSpec, flatten_workout, to_erg_text, to_mrc_text, to_zwo_xml,
};

fn escape_like(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn workout_error_status(msg: &str) -> u16 {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("d1")
        || lower.contains("database")
        || lower.contains("sql")
        || lower.contains("db ")
        || lower.contains("no such table")
        || lower.contains("missing after")
        || lower.contains("write failure")
    {
        500
    } else {
        400
    }
}

/// Dispatch all `/api/workouts/*` routes.
pub async fn handle_workout_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let uid = &auth.user_id;
    let path = req.path();

    if req.method == HttpMethod::Get && path == "/api/workouts" {
        return list_workouts(rt, uid, req).await;
    }
    if req.method == HttpMethod::Post && path == "/api/workouts" {
        return create_workout(rt, uid, req).await;
    }

    let Some(rest) = path.strip_prefix("/api/workouts/") else {
        return AppResponse::error(404, "Not found");
    };

    if let Some(id) = rest.strip_suffix("/export.zwo") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        return export_workout(rt, uid, &pct_decode(id), "zwo").await;
    }
    if let Some(id) = rest.strip_suffix("/export.erg") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        return export_workout(rt, uid, &pct_decode(id), "erg").await;
    }
    if let Some(id) = rest.strip_suffix("/export.mrc") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        return export_workout(rt, uid, &pct_decode(id), "mrc").await;
    }
    if let Some(id) = rest.strip_suffix("/export.fit") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        return export_workout(rt, uid, &pct_decode(id), "fit").await;
    }
    if let Some(id) = rest.strip_suffix("/export") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        let fmt = req
            .query_param("format")
            .unwrap_or_else(|| "fit".to_owned());
        return export_workout(rt, uid, &pct_decode(id), &fmt).await;
    }
    if let Some(id) = rest.strip_suffix("/flattened") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        return flattened_workout(rt, uid, &pct_decode(id)).await;
    }

    if !rest.contains('/') {
        let wid = pct_decode(rest);
        return match req.method {
            HttpMethod::Get => get_workout(rt, uid, &wid).await,
            HttpMethod::Put => update_workout(rt, uid, &wid, req).await,
            HttpMethod::Delete => archive_workout(rt, uid, &wid).await,
            _ => AppResponse::error(405, "Method not allowed"),
        };
    }

    AppResponse::error(404, "Not found")
}

async fn list_workouts(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let sport = req.query_param("sport").filter(|s| !s.trim().is_empty());
    let category = req.query_param("category").filter(|s| !s.trim().is_empty());
    let q = req.query_param("q").filter(|s| !s.trim().is_empty());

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
    if let Some(ref query) = q {
        sql.push_str(
            " AND (lower(name) LIKE ? ESCAPE '\\' OR lower(description) LIKE ? ESCAPE '\\')",
        );
        let pat = format!("%{}%", escape_like(&query.trim().to_ascii_lowercase()));
        params.push(SqlVal::from(pat.clone()));
        params.push(SqlVal::from(pat));
    }
    sql.push_str(" ORDER BY updated_at DESC");

    match rt.db_all(&sql, &params).await {
        Ok(rows) => {
            let formatted: Vec<Value> = rows.iter().map(format_workout_row).collect();
            AppResponse::json(200, &json!({ "workouts": formatted }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn get_workout(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    match rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(200, &json!({ "workout": format_workout_row(&r) })),
        Ok(None) => AppResponse::error(404, "Workout not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn create_workout(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let raw: Value = match req.json() {
        Ok(v) => v,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(msg) = prepare_and_validate_workout(rt, user_id, raw.clone()).await {
        return AppResponse::error(workout_error_status(&msg), msg);
    }
    let created_by = match req.query_param("source").as_deref() {
        Some("import") => "import",
        _ => "user",
    };

    match create_workout_record(rt, user_id, raw, created_by).await {
        Ok((workout, predicted, warnings)) => AppResponse::json(
            201,
            &json!({
                "workout": workout,
                "predicted": predicted,
                "warnings": warnings,
            }),
        ),
        Err(msg) => AppResponse::error(workout_error_status(&msg), msg),
    }
}

async fn update_workout(
    rt: &dyn Runtime,
    user_id: &str,
    id: &str,
    req: &AppRequest,
) -> AppResponse {
    let raw: Value = match req.json() {
        Ok(v) => v,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(msg) = prepare_and_validate_workout(rt, user_id, raw.clone()).await {
        return AppResponse::error(workout_error_status(&msg), msg);
    }
    match update_workout_record(rt, user_id, id, raw).await {
        Ok(Some((workout, predicted, warnings))) => AppResponse::json(
            200,
            &json!({
                "workout": workout,
                "predicted": predicted,
                "warnings": warnings,
            }),
        ),
        Ok(None) => AppResponse::error(404, "Workout not found"),
        Err(msg) => AppResponse::error(workout_error_status(&msg), msg),
    }
}

async fn archive_workout(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    let now = now_iso_utc(rt);
    match rt
        .db_run(
            "UPDATE workouts SET archived = 1, updated_at = ? WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(now), SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(m) if m.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Workout not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn export_workout(rt: &dyn Runtime, user_id: &str, id: &str, format: &str) -> AppResponse {
    let fmt = format.to_ascii_lowercase();
    if !matches!(fmt.as_str(), "fit" | "zwo" | "erg" | "mrc") {
        return AppResponse::error(400, "Export format must be fit, zwo, erg, or mrc");
    }
    let row = match rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Workout not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let spec: AnyWorkoutSpec = match serde_json::from_str(&row_str(&row, "spec_json")) {
        Ok(s) => s,
        Err(e) => return AppResponse::error(500, format!("Corrupt workout spec: {e}")),
    };
    let thresholds = match get_effective_thresholds(rt, user_id, None).await {
        Ok(t) => t.unwrap_or_default(),
        Err(e) => return AppResponse::error(500, e),
    };
    let ftp_watts = thresholds
        .ftp_watts
        .unwrap_or(DEFAULT_FTP_WATTS)
        .clamp(50, 600) as u16;
    let threshold_pace = thresholds
        .threshold_pace_s_per_km
        .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);
    let safe_name = sanitize_filename(spec.name());

    match fmt.as_str() {
        "zwo" => match spec {
            AnyWorkoutSpec::Cycling(bike) => match to_zwo_xml(&bike, ftp_watts) {
                Ok(xml) => {
                    AppResponse::bytes(200, "application/xml; charset=utf-8", xml.into_bytes())
                        .set_header(
                            "Content-Disposition",
                            format!("attachment; filename=\"{safe_name}.zwo\""),
                        )
                }
                Err(e) => AppResponse::error(400, e),
            },
            _ => AppResponse::error(400, "ZWO export is only supported for cycling workouts"),
        },
        "erg" => match spec {
            AnyWorkoutSpec::Cycling(bike) => match to_erg_text(&bike, ftp_watts) {
                Ok(erg) => AppResponse::bytes(200, "text/plain; charset=utf-8", erg.into_bytes())
                    .set_header(
                        "Content-Disposition",
                        format!("attachment; filename=\"{safe_name}.erg\""),
                    ),
                Err(e) => AppResponse::error(400, e),
            },
            _ => AppResponse::error(400, "ERG export is only supported for cycling workouts"),
        },
        "mrc" => match spec {
            AnyWorkoutSpec::Cycling(bike) => match to_mrc_text(&bike, ftp_watts) {
                Ok(mrc) => AppResponse::bytes(200, "text/plain; charset=utf-8", mrc.into_bytes())
                    .set_header(
                        "Content-Disposition",
                        format!("attachment; filename=\"{safe_name}.mrc\""),
                    ),
                Err(e) => AppResponse::error(400, e),
            },
            _ => AppResponse::error(400, "MRC export is only supported for cycling workouts"),
        },
        "fit" => {
            let bytes = encode_workout_to_fit(
                &spec,
                &EncodeFitWorkoutOptions {
                    ftp_watts: Some(ftp_watts),
                    threshold_pace_s_per_km: Some(threshold_pace),
                    created_at_iso: Some(now_iso_utc(rt)),
                },
            );
            AppResponse::bytes(200, "application/vnd.ant.fit", bytes).set_header(
                "Content-Disposition",
                format!("attachment; filename=\"{safe_name}.fit\""),
            )
        }
        _ => AppResponse::error(400, "Unsupported format"),
    }
}

async fn flattened_workout(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    let row = match rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Workout not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let spec: AnyWorkoutSpec = match serde_json::from_str(&row_str(&row, "spec_json")) {
        Ok(s) => s,
        Err(e) => return AppResponse::error(500, format!("Corrupt workout spec: {e}")),
    };
    let thresholds = match get_effective_thresholds(rt, user_id, None).await {
        Ok(t) => t.unwrap_or_default(),
        Err(e) => return AppResponse::error(500, e),
    };
    let ftp_watts = thresholds
        .ftp_watts
        .unwrap_or(DEFAULT_FTP_WATTS)
        .clamp(50, 600) as u16;
    let threshold_pace = thresholds
        .threshold_pace_s_per_km
        .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);

    let steps: Value = match &spec {
        AnyWorkoutSpec::Cycling(bike) => match flatten_workout(bike, ftp_watts) {
            Ok(s) => json!(s),
            Err(e) => return AppResponse::error(400, e),
        },
        AnyWorkoutSpec::Running(run) => {
            match paincave_core::workout::flatten_run_workout(run, threshold_pace) {
                Ok(s) => json!(s),
                Err(e) => return AppResponse::error(400, e),
            }
        }
        AnyWorkoutSpec::Strength(_) => json!([]),
    };

    AppResponse::json(
        200,
        &json!({
            "workout_id": id,
            "name": spec.name(),
            "sport": row_str(&row, "sport"),
            "ftp_watts": ftp_watts,
            "lthr_bpm": thresholds.lthr_bpm,
            "hrmax_bpm": thresholds.hrmax_bpm,
            "weight_kg": thresholds.weight_kg,
            "steps": steps,
        }),
    )
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "workout".to_owned()
    } else {
        trimmed.to_owned()
    }
}
