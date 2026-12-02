//! `/api/routes/*` endpoints (UI-only SIM route presets, GPX upload, and FIT GPS extraction).

use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::require_ui_auth;
use crate::multipart::parse_multipart;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, R2PutMeta, Runtime, SqlRow, SqlVal, now_iso_utc,
    pct_decode, row_f64, row_i64, row_str,
};
use paincave_core::fit::{parse_fit_records, unwrap_fit_zip_bytes};
use paincave_core::routes::{
    AnalyzedRoute, built_in_route_presets, extract_route_from_samples, get_built_in_route_preset,
    parse_gpx_route,
};

#[derive(Debug, Deserialize)]
struct GpxJsonBody {
    name: Option<String>,
    gpx_xml: String,
}

/// Dispatch all `/api/routes/*` endpoints.
pub async fn handle_route_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let uid = &auth.user_id;
    let path = req.path();

    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/routes") => list_routes(rt, uid).await,
        (HttpMethod::Post, "/api/routes/gpx") => import_gpx_route(rt, uid, req).await,
        (HttpMethod::Post, p) if p.starts_with("/api/routes/from-ride/") => {
            let uuid = p.strip_prefix("/api/routes/from-ride/").unwrap_or("");
            extract_from_ride(rt, uid, &pct_decode(uuid)).await
        }
        (HttpMethod::Get, p) if p.starts_with("/api/routes/") => {
            let id = p.strip_prefix("/api/routes/").unwrap_or("");
            get_route(rt, uid, &pct_decode(id)).await
        }
        (HttpMethod::Delete, p) if p.starts_with("/api/routes/") => {
            let id = p.strip_prefix("/api/routes/").unwrap_or("");
            delete_route(rt, uid, &pct_decode(id)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

fn format_user_route_summary(r: &SqlRow) -> Value {
    json!({
        "id": row_str(r, "id"),
        "user_id": row_str(r, "user_id"),
        "name": row_str(r, "name"),
        "source": row_str(r, "source"),
        "is_preset": false,
        "distance_m": row_f64(r, "distance_m"),
        "total_ascent_m": row_f64(r, "total_ascent_m"),
        "max_grade_pct": row_f64(r, "max_grade_pct"),
        "point_count": row_i64(r, "point_count"),
        "created_at": row_str(r, "created_at"),
    })
}

async fn list_routes(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    let rows = match rt
        .db_all(
            "SELECT * FROM routes WHERE user_id = ? ORDER BY created_at DESC",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(r) => r,
        Err(e) => return AppResponse::error(500, e),
    };

    let mut routes: Vec<Value> = rows.iter().map(format_user_route_summary).collect();
    for preset in built_in_route_presets() {
        routes.push(json!({
            "id": preset.id,
            "name": preset.name,
            "description": preset.description,
            "source": "preset",
            "is_preset": true,
            "distance_m": preset.distance_m,
            "total_ascent_m": preset.total_ascent_m,
            "total_descent_m": preset.total_descent_m,
            "max_grade_pct": preset.max_grade_pct,
            "loop_route": preset.loop_route,
            "point_count": preset.points.len(),
        }));
    }

    AppResponse::json(200, &json!({ "routes": routes }))
}

async fn get_route(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    if let Some(preset) = get_built_in_route_preset(id) {
        return AppResponse::json(
            200,
            &json!({
                "route": {
                    "id": preset.id,
                    "name": preset.name,
                    "description": preset.description,
                    "source": "preset",
                    "is_preset": true,
                    "distance_m": preset.distance_m,
                    "total_ascent_m": preset.total_ascent_m,
                    "total_descent_m": preset.total_descent_m,
                    "max_grade_pct": preset.max_grade_pct,
                    "loop_route": preset.loop_route,
                    "point_count": preset.points.len(),
                },
                "points": preset.points,
            }),
        );
    }

    let Some(row) = rt
        .db_first(
            "SELECT * FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Route not found");
    };

    let key = row_str(&row, "r2_route_key");
    let Some(raw) = rt.r2_get(&key).await.ok().flatten() else {
        return AppResponse::error(404, "Route geometry missing from storage");
    };
    let parsed: Value = serde_json::from_slice(&raw).unwrap_or_else(|_| json!({ "points": [] }));
    let points = parsed.get("points").cloned().unwrap_or_else(|| json!([]));

    AppResponse::json(
        200,
        &json!({
            "route": format_user_route_summary(&row),
            "points": points,
        }),
    )
}

async fn persist_user_route(
    rt: &dyn Runtime,
    user_id: &str,
    source: &str,
    analyzed: &AnalyzedRoute,
    override_name: Option<&str>,
) -> Result<(Value, Value), String> {
    let id = paincave_core::crypto::generate_uuid_v4();
    let r2_key = format!("users/{user_id}/routes/{id}.json");
    let name = override_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&analyzed.name);
    let now = now_iso_utc(rt);

    let payload_bytes = serde_json::to_vec(&json!({ "points": analyzed.points }))
        .map_err(|e| format!("Failed to serialize route points: {e}"))?;
    rt.r2_put(
        &r2_key,
        payload_bytes,
        R2PutMeta {
            content_type: Some("application/json".to_owned()),
            custom: vec![
                ("user_id".to_owned(), user_id.to_owned()),
                ("route_id".to_owned(), id.clone()),
            ],
        },
    )
    .await?;

    rt.db_run(
        "INSERT INTO routes (
           id, user_id, name, source, distance_m, total_ascent_m, max_grade_pct,
           point_count, r2_route_key, created_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            SqlVal::from(id.as_str()),
            SqlVal::from(user_id),
            SqlVal::from(name),
            SqlVal::from(source),
            SqlVal::from(analyzed.distance_m),
            SqlVal::from(analyzed.total_ascent_m),
            SqlVal::from(analyzed.max_grade_pct),
            SqlVal::from(analyzed.points.len()),
            SqlVal::from(r2_key),
            SqlVal::from(now),
        ],
    )
    .await?;

    let row = rt
        .db_first(
            "SELECT * FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Route missing after insert".to_owned())?;

    let points_val = serde_json::to_value(&analyzed.points).unwrap_or_else(|_| json!([]));
    Ok((format_user_route_summary(&row), points_val))
}

async fn import_gpx_route(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let ct = req.header("Content-Type").unwrap_or("");
    let (name_override, gpx_xml): (Option<String>, String) =
        if ct.to_ascii_lowercase().contains("multipart/form-data") {
            let parts = match parse_multipart(ct, &req.body) {
                Ok(p) => p,
                Err(e) => return AppResponse::error(400, e),
            };
            let name = parts
                .iter()
                .find(|p| p.name == "name")
                .map(|p| String::from_utf8_lossy(&p.data).into_owned());
            let Some(file_part) = parts.iter().find(|p| p.name == "file") else {
                return AppResponse::error(400, "Missing multipart file field");
            };
            if file_part.data.len() > 5 * 1024 * 1024 {
                return AppResponse::error(400, "GPX file exceeds 5MB limit");
            }
            (name, String::from_utf8_lossy(&file_part.data).into_owned())
        } else {
            let body: GpxJsonBody = match req.json() {
                Ok(b) => b,
                Err(e) => return AppResponse::error(400, e),
            };
            (body.name, body.gpx_xml)
        };

    let fallback_name = name_override
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Imported Route");
    let analyzed = match parse_gpx_route(&gpx_xml, fallback_name) {
        Ok(a) => a,
        Err(e) => return AppResponse::error(400, e),
    };

    match persist_user_route(rt, user_id, "gpx", &analyzed, name_override.as_deref()).await {
        Ok((route, points)) => AppResponse::json(201, &json!({ "route": route, "points": points })),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn extract_from_ride(rt: &dyn Runtime, user_id: &str, ride_uuid: &str) -> AppResponse {
    let Some(ride) = rt
        .db_first(
            "SELECT name, r2_fit_key FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(user_id)],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Ride not found");
    };
    let r2_key = row_str(&ride, "r2_fit_key");
    let Some(raw) = rt.r2_get(&r2_key).await.ok().flatten() else {
        return AppResponse::error(404, "FIT file missing from storage");
    };
    let fit_bytes = unwrap_fit_zip_bytes(&raw);
    let parsed = match parse_fit_records(&fit_bytes) {
        Ok(p) => p,
        Err(e) => return AppResponse::error(400, e),
    };

    let route_name = format!("{} Route", row_str(&ride, "name"));
    let analyzed = match extract_route_from_samples(&parsed.samples, &route_name) {
        Ok(a) => a,
        Err(e) => return AppResponse::error(400, e),
    };

    match persist_user_route(rt, user_id, "fit_extract", &analyzed, None).await {
        Ok((route, points)) => AppResponse::json(201, &json!({ "route": route, "points": points })),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn delete_route(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    if get_built_in_route_preset(id).is_some() {
        return AppResponse::error(400, "Built-in route presets cannot be deleted");
    }
    let Some(row) = rt
        .db_first(
            "SELECT r2_route_key FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Route not found");
    };

    let r2_key = row_str(&row, "r2_route_key");
    let _ = rt.r2_delete(&r2_key).await;
    match rt
        .db_run(
            "DELETE FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(_) => AppResponse::json(200, &json!({ "ok": true })),
        Err(e) => AppResponse::error(500, e),
    }
}
