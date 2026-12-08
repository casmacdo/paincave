//! `/api/routes/*` endpoints (GPX upload, FIT GPS extraction, route duplication/editing, and default loop).

use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::require_ui_auth;
use crate::multipart::parse_multipart;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, R2PutMeta, Runtime, SqlRow, SqlVal, now_iso_utc,
    pct_decode, row_f64, row_i64, row_opt_str, row_str,
};
use crate::services::pmc_store::get_or_create_profile;
use paincave_core::fit::{parse_fit_records, unwrap_fit_zip_bytes_checked};
use paincave_core::protocol::RoutePoint;
use paincave_core::routes::{
    AnalyzedRoute, BuiltInRoutePreset, built_in_route_presets, extract_route_from_samples,
    get_built_in_route_preset, parse_gpx_route, trim_route_points,
};

#[derive(Debug, Deserialize)]
struct GpxJsonBody {
    name: Option<String>,
    gpx_xml: String,
}

#[derive(Debug, Deserialize)]
struct UpdateRouteBody {
    name: Option<String>,
    loop_route: Option<bool>,
    trim_start_idx: Option<usize>,
    trim_end_idx: Option<usize>,
    save_as_copy: Option<bool>,
    set_default: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
struct DuplicateRouteBody {
    name: Option<String>,
    loop_route: Option<bool>,
    set_default: Option<bool>,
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
        (HttpMethod::Get, "/api/routes/default") => get_default_route(rt, uid).await,
        (HttpMethod::Post, "/api/routes/gpx") => import_gpx_route(rt, uid, req).await,
        (HttpMethod::Post, p) if p.starts_with("/api/routes/from-ride/") => {
            let uuid = p.strip_prefix("/api/routes/from-ride/").unwrap_or("");
            extract_from_ride(rt, uid, &pct_decode(uuid)).await
        }
        (HttpMethod::Post, p) if p.starts_with("/api/routes/") && p.ends_with("/duplicate") => {
            let id = p
                .strip_prefix("/api/routes/")
                .and_then(|s| s.strip_suffix("/duplicate"))
                .unwrap_or("");
            duplicate_route(rt, uid, &pct_decode(id), req).await
        }
        (HttpMethod::Post, p) if p.starts_with("/api/routes/") && p.ends_with("/default") => {
            let id = p
                .strip_prefix("/api/routes/")
                .and_then(|s| s.strip_suffix("/default"))
                .unwrap_or("");
            set_default_route(rt, uid, &pct_decode(id)).await
        }
        (HttpMethod::Patch, p) if p.starts_with("/api/routes/") => {
            let id = p.strip_prefix("/api/routes/").unwrap_or("");
            update_route(rt, uid, &pct_decode(id), req).await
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

fn all_presets() -> Vec<BuiltInRoutePreset> {
    built_in_route_presets()
}

fn format_preset_summary(preset: &BuiltInRoutePreset, default_route_id: &str) -> Value {
    json!({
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
        "is_default": preset.id == default_route_id,
        "point_count": preset.points.len(),
    })
}

fn format_user_route_summary(r: &SqlRow, default_route_id: &str) -> Value {
    let id = row_str(r, "id");
    let loop_route = r
        .get("loop_route")
        .map(|_| row_i64(r, "loop_route") != 0)
        .unwrap_or(true);
    json!({
        "id": id,
        "user_id": row_str(r, "user_id"),
        "name": row_str(r, "name"),
        "source": row_str(r, "source"),
        "is_preset": false,
        "distance_m": row_f64(r, "distance_m"),
        "total_ascent_m": row_f64(r, "total_ascent_m"),
        "max_grade_pct": row_f64(r, "max_grade_pct"),
        "loop_route": loop_route,
        "is_default": id == default_route_id,
        "point_count": row_i64(r, "point_count"),
        "created_at": row_str(r, "created_at"),
    })
}

async fn resolve_default_route_id(
    rt: &dyn Runtime,
    user_id: &str,
    user_rows: &[SqlRow],
) -> Result<String, String> {
    get_or_create_profile(rt, user_id).await?;
    let prof = rt
        .db_first(
            "SELECT default_route_id FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?;
    if let Some(configured) = prof
        .as_ref()
        .and_then(|row| row_opt_str(row, "default_route_id"))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        let valid = get_built_in_route_preset(&configured).is_some()
            || user_rows
                .iter()
                .any(|r| row_str(r, "id") == configured.as_str());
        if valid {
            return Ok(configured);
        }
    }

    if let Some(montreal) = user_rows.iter().find(|r| {
        row_str(r, "name")
            .trim()
            .eq_ignore_ascii_case("Montreal Pro Tour")
    }) {
        return Ok(row_str(montreal, "id"));
    }

    if let Some(custom) = user_rows
        .iter()
        .find(|r| row_f64(r, "distance_m") >= 5000.0)
    {
        return Ok(row_str(custom, "id"));
    }

    Ok(String::new())
}

async fn resolve_default_route_id_fast(rt: &dyn Runtime, user_id: &str) -> Result<String, String> {
    get_or_create_profile(rt, user_id).await?;
    let prof = rt
        .db_first(
            "SELECT default_route_id FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?;
    if let Some(configured) = prof
        .as_ref()
        .and_then(|row| row_opt_str(row, "default_route_id"))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        if get_built_in_route_preset(&configured).is_some() {
            return Ok(configured);
        }
        let exists = rt
            .db_first(
                "SELECT id FROM routes WHERE id = ? AND user_id = ?",
                &[SqlVal::from(configured.as_str()), SqlVal::from(user_id)],
            )
            .await?
            .is_some();
        if exists {
            return Ok(configured);
        }
    }

    if let Some(montreal) = rt
        .db_first(
            "SELECT id FROM routes
             WHERE user_id = ? AND LOWER(TRIM(name)) = 'montreal pro tour'
             ORDER BY created_at DESC LIMIT 1",
            &[SqlVal::from(user_id)],
        )
        .await?
    {
        return Ok(row_str(&montreal, "id"));
    }

    if let Some(custom) = rt
        .db_first(
            "SELECT id FROM routes
             WHERE user_id = ? AND distance_m >= 5000.0
             ORDER BY created_at DESC LIMIT 1",
            &[SqlVal::from(user_id)],
        )
        .await?
    {
        return Ok(row_str(&custom, "id"));
    }

    Ok(String::new())
}

async fn load_user_route_rows(rt: &dyn Runtime, user_id: &str) -> Result<Vec<SqlRow>, String> {
    rt.db_all(
        "SELECT * FROM routes WHERE user_id = ? ORDER BY created_at DESC",
        &[SqlVal::from(user_id)],
    )
    .await
}

async fn list_routes(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    let rows = match load_user_route_rows(rt, user_id).await {
        Ok(r) => r,
        Err(e) => return AppResponse::error(500, e),
    };
    let default_id = match resolve_default_route_id(rt, user_id, &rows).await {
        Ok(id) => id,
        Err(e) => return AppResponse::error(500, e),
    };

    let mut routes: Vec<Value> = rows
        .iter()
        .map(|r| format_user_route_summary(r, &default_id))
        .collect();
    for preset in all_presets() {
        routes.push(format_preset_summary(&preset, &default_id));
    }

    AppResponse::json(200, &json!({ "routes": routes }))
}

async fn get_default_route(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    let default_id = match resolve_default_route_id_fast(rt, user_id).await {
        Ok(id) => id,
        Err(e) => return AppResponse::error(500, e),
    };
    if default_id.trim().is_empty() {
        return AppResponse::error(404, "No default route configured");
    }
    get_route_with_default(rt, user_id, &default_id, &default_id).await
}

async fn get_route(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    let default_id = match resolve_default_route_id_fast(rt, user_id).await {
        Ok(id) => id,
        Err(e) => return AppResponse::error(500, e),
    };
    get_route_with_default(rt, user_id, id, &default_id).await
}

async fn get_route_with_default(
    rt: &dyn Runtime,
    user_id: &str,
    id: &str,
    default_id: &str,
) -> AppResponse {
    if let Some(preset) = get_built_in_route_preset(id) {
        return AppResponse::json(
            200,
            &json!({
                "route": format_preset_summary(&preset, default_id),
                "points": preset.points,
            }),
        );
    }

    let row = match rt
        .db_first(
            "SELECT * FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return AppResponse::error(404, "Route not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let key = row_str(&row, "r2_route_key");
    if key.trim().is_empty() {
        return AppResponse::error(404, "Route geometry missing from storage");
    }
    let raw = match rt.r2_get(&key).await {
        Ok(Some(raw)) if !raw.is_empty() => raw,
        Ok(_) => return AppResponse::error(404, "Route geometry missing from storage"),
        Err(e) => return AppResponse::error(500, e),
    };
    let parsed: Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => {
            return AppResponse::error(500, format!("Corrupt route geometry in storage: {e}"));
        }
    };
    let Some(points) = parsed.get("points").filter(|v| v.is_array()).cloned() else {
        return AppResponse::error(
            500,
            "Corrupt route geometry in storage: missing points array",
        );
    };

    AppResponse::json(
        200,
        &json!({
            "route": format_user_route_summary(&row, default_id),
            "points": points,
        }),
    )
}

struct LoadedRouteForEdit {
    is_preset: bool,
    row_opt: Option<SqlRow>,
    points: Vec<RoutePoint>,
    name: String,
    loop_route: bool,
    distance_m: f64,
    total_ascent_m: f64,
    total_descent_m: f64,
    max_grade_pct: f64,
}

fn build_analyzed_from_existing(loaded: &LoadedRouteForEdit, name: &str) -> AnalyzedRoute {
    let mut min_ele = f64::INFINITY;
    let mut max_ele = f64::NEG_INFINITY;
    for pt in &loaded.points {
        if pt.elevation_m < min_ele {
            min_ele = pt.elevation_m;
        }
        if pt.elevation_m > max_ele {
            max_ele = pt.elevation_m;
        }
    }
    if !min_ele.is_finite() {
        min_ele = 0.0;
    }
    if !max_ele.is_finite() {
        max_ele = 0.0;
    }
    AnalyzedRoute {
        name: name.to_owned(),
        points: loaded.points.clone(),
        distance_m: loaded.distance_m,
        total_ascent_m: loaded.total_ascent_m,
        total_descent_m: loaded.total_descent_m,
        max_grade_pct: loaded.max_grade_pct,
        min_elevation_m: min_ele,
        max_elevation_m: max_ele,
    }
}

async fn load_route_points_for_edit(
    rt: &dyn Runtime,
    user_id: &str,
    id: &str,
) -> Result<LoadedRouteForEdit, AppResponse> {
    if let Some(preset) = get_built_in_route_preset(id) {
        return Ok(LoadedRouteForEdit {
            is_preset: true,
            row_opt: None,
            points: preset.points,
            name: preset.name,
            loop_route: preset.loop_route,
            distance_m: preset.distance_m,
            total_ascent_m: preset.total_ascent_m,
            total_descent_m: preset.total_descent_m,
            max_grade_pct: preset.max_grade_pct,
        });
    }

    let row = match rt
        .db_first(
            "SELECT * FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return Err(AppResponse::error(404, "Route not found")),
        Err(e) => return Err(AppResponse::error(500, e)),
    };

    let key = row_str(&row, "r2_route_key");
    if key.trim().is_empty() {
        return Err(AppResponse::error(
            404,
            "Route geometry missing from storage",
        ));
    }
    let raw = match rt.r2_get(&key).await {
        Ok(Some(raw)) if !raw.is_empty() => raw,
        Ok(_) => {
            return Err(AppResponse::error(
                404,
                "Route geometry missing from storage",
            ));
        }
        Err(e) => return Err(AppResponse::error(500, e)),
    };
    let parsed: Value = serde_json::from_slice(&raw)
        .map_err(|e| AppResponse::error(500, format!("Corrupt route geometry in storage: {e}")))?;
    let points_val = parsed.get("points").ok_or_else(|| {
        AppResponse::error(
            500,
            "Corrupt route geometry in storage: missing points array",
        )
    })?;
    let points: Vec<RoutePoint> = serde_json::from_value(points_val.clone())
        .map_err(|e| AppResponse::error(500, format!("Corrupt route geometry in storage: {e}")))?;
    let name = row_str(&row, "name");
    let loop_route = row
        .get("loop_route")
        .map(|_| row_i64(&row, "loop_route") != 0)
        .unwrap_or(true);
    let distance_m = row_f64(&row, "distance_m");
    let total_ascent_m = row_f64(&row, "total_ascent_m");
    let max_grade_pct = row_f64(&row, "max_grade_pct");
    Ok(LoadedRouteForEdit {
        is_preset: false,
        row_opt: Some(row),
        points,
        name,
        loop_route,
        distance_m,
        total_ascent_m,
        total_descent_m: 0.0,
        max_grade_pct,
    })
}

async fn persist_user_route(
    rt: &dyn Runtime,
    user_id: &str,
    source: &str,
    analyzed: &AnalyzedRoute,
    override_name: Option<&str>,
    loop_route: bool,
    default_route_id: Option<&str>,
) -> Result<(Value, Value, String), String> {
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

    if let Err(e) = rt
        .db_run(
            "INSERT INTO routes (
           id, user_id, name, source, distance_m, total_ascent_m, max_grade_pct,
           point_count, loop_route, r2_route_key, created_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(name),
                SqlVal::from(source),
                SqlVal::from(analyzed.distance_m),
                SqlVal::from(analyzed.total_ascent_m),
                SqlVal::from(analyzed.max_grade_pct),
                SqlVal::from(analyzed.points.len()),
                SqlVal::from(loop_route),
                SqlVal::from(r2_key.as_str()),
                SqlVal::from(now),
            ],
        )
        .await
    {
        let _ = rt.r2_delete(&r2_key).await;
        return Err(e);
    }

    let row = rt
        .db_first(
            "SELECT * FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Route missing after insert".to_owned())?;

    let points_val = serde_json::to_value(&analyzed.points).unwrap_or_else(|_| json!([]));
    let resolved_def = default_route_id.unwrap_or("");
    Ok((
        format_user_route_summary(&row, resolved_def),
        points_val,
        id,
    ))
}

async fn duplicate_route(
    rt: &dyn Runtime,
    user_id: &str,
    id: &str,
    req: &AppRequest,
) -> AppResponse {
    let body: DuplicateRouteBody = if req.body.iter().all(|b| b.is_ascii_whitespace()) {
        DuplicateRouteBody::default()
    } else {
        match req.json() {
            Ok(b) => b,
            Err(e) => return AppResponse::error(400, e),
        }
    };

    let loaded = match load_route_points_for_edit(rt, user_id, id).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if loaded.points.len() < 2 {
        return AppResponse::error(400, "Route copy requires at least 2 points");
    }

    let copy_name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| name.chars().take(140).collect::<String>())
        .unwrap_or_else(|| {
            format!("{} (Copy)", loaded.name)
                .chars()
                .take(140)
                .collect()
        });
    let copy_loop = body.loop_route.unwrap_or(loaded.loop_route);
    let analyzed = build_analyzed_from_existing(&loaded, &copy_name);
    let source = loaded
        .row_opt
        .as_ref()
        .map(|row| row_str(row, "source"))
        .unwrap_or_else(|| "gpx".to_owned());

    let (_, points_val, new_id) = match persist_user_route(
        rt,
        user_id,
        &source,
        &analyzed,
        Some(&copy_name),
        copy_loop,
        None,
    )
    .await
    {
        Ok(res) => res,
        Err(e) => return AppResponse::error(500, e),
    };

    if body.set_default.unwrap_or(false) {
        if let Err(e) = get_or_create_profile(rt, user_id).await {
            return AppResponse::error(500, e);
        }
        let now = now_iso_utc(rt);
        if let Err(e) = rt
            .db_run(
                "UPDATE athlete_profile SET default_route_id = ?, updated_at = ? WHERE user_id = ?",
                &[
                    SqlVal::from(new_id.as_str()),
                    SqlVal::from(now),
                    SqlVal::from(user_id),
                ],
            )
            .await
        {
            return AppResponse::error(500, e);
        }
    }

    let default_id = match resolve_default_route_id_fast(rt, user_id).await {
        Ok(id) => id,
        Err(e) => return AppResponse::error(500, e),
    };
    let route_val = match rt
        .db_first(
            "SELECT * FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(new_id.as_str()), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => format_user_route_summary(&row, &default_id),
        Ok(None) => json!({ "id": new_id, "name": copy_name }),
        Err(e) => return AppResponse::error(500, e),
    };

    AppResponse::json(201, &json!({ "route": route_val, "points": points_val }))
}

async fn update_route(rt: &dyn Runtime, user_id: &str, id: &str, req: &AppRequest) -> AppResponse {
    let body: UpdateRouteBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };

    let loaded = match load_route_points_for_edit(rt, user_id, id).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let save_as_copy = body.save_as_copy.unwrap_or(false);
    if loaded.is_preset && !save_as_copy {
        return AppResponse::error(
            400,
            "Built-in presets cannot be edited in place; save as a copy instead",
        );
    }

    let next_name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(140).collect::<String>())
        .unwrap_or_else(|| {
            if save_as_copy {
                format!("{} (Edit)", loaded.name)
                    .chars()
                    .take(140)
                    .collect()
            } else {
                loaded.name.clone()
            }
        });
    let next_loop = body.loop_route.unwrap_or(loaded.loop_route);
    let wants_trim = body.trim_start_idx.is_some() || body.trim_end_idx.is_some();

    let analyzed_opt = if wants_trim {
        let start_idx = body.trim_start_idx.unwrap_or(0);
        let end_idx = body
            .trim_end_idx
            .unwrap_or_else(|| loaded.points.len().saturating_sub(1));
        match trim_route_points(&loaded.points, start_idx, end_idx, &next_name) {
            Ok(a) => Some(a),
            Err(e) => return AppResponse::error(400, e),
        }
    } else if save_as_copy {
        if loaded.points.len() < 2 {
            return AppResponse::error(400, "Route copy requires at least 2 points");
        }
        Some(build_analyzed_from_existing(&loaded, &next_name))
    } else {
        None
    };

    if save_as_copy {
        let Some(ref analyzed) = analyzed_opt else {
            return AppResponse::error(400, "Route copy requires valid points");
        };
        let source = loaded
            .row_opt
            .as_ref()
            .map(|r| row_str(r, "source"))
            .unwrap_or_else(|| "gpx".to_owned());
        let persist_source = if source == "preset" {
            "gpx"
        } else {
            source.as_str()
        };
        let set_default = body.set_default.unwrap_or(false);
        let (_, points_val, new_id) = match persist_user_route(
            rt,
            user_id,
            persist_source,
            analyzed,
            Some(&next_name),
            next_loop,
            None,
        )
        .await
        {
            Ok(res) => res,
            Err(e) => return AppResponse::error(500, e),
        };
        if set_default {
            if let Err(e) = get_or_create_profile(rt, user_id).await {
                return AppResponse::error(500, e);
            }
            let now = now_iso_utc(rt);
            if let Err(e) = rt
                .db_run(
                    "UPDATE athlete_profile SET default_route_id = ?, updated_at = ? WHERE user_id = ?",
                    &[
                        SqlVal::from(new_id.as_str()),
                        SqlVal::from(now),
                        SqlVal::from(user_id),
                    ],
                )
                .await
            {
                return AppResponse::error(500, e);
            }
        }
        let default_id = match resolve_default_route_id_fast(rt, user_id).await {
            Ok(id) => id,
            Err(e) => return AppResponse::error(500, e),
        };
        let row = match rt
            .db_first(
                "SELECT * FROM routes WHERE id = ? AND user_id = ?",
                &[SqlVal::from(new_id.as_str()), SqlVal::from(user_id)],
            )
            .await
        {
            Ok(row) => row,
            Err(e) => return AppResponse::error(500, e),
        };
        let route_val = row
            .as_ref()
            .map(|r| format_user_route_summary(r, &default_id))
            .unwrap_or_else(|| json!({ "id": new_id, "name": next_name }));
        return AppResponse::json(201, &json!({ "route": route_val, "points": points_val }));
    }

    let Some(row) = loaded.row_opt else {
        return AppResponse::error(404, "Route not found");
    };
    let old_r2_key = row_str(&row, "r2_route_key");

    if let Some(ref analyzed) = analyzed_opt {
        let rev_uuid = paincave_core::crypto::generate_uuid_v4();
        let new_r2_key = format!("users/{user_id}/routes/{id}-{rev_uuid}.json");
        let payload_bytes = match serde_json::to_vec(&json!({ "points": analyzed.points })) {
            Ok(b) => b,
            Err(e) => return AppResponse::error(500, e.to_string()),
        };
        if let Err(e) = rt
            .r2_put(
                &new_r2_key,
                payload_bytes,
                R2PutMeta {
                    content_type: Some("application/json".to_owned()),
                    custom: vec![
                        ("user_id".to_owned(), user_id.to_owned()),
                        ("route_id".to_owned(), id.to_owned()),
                    ],
                },
            )
            .await
        {
            return AppResponse::error(500, e);
        }
        match rt
            .db_run(
                "UPDATE routes
                 SET name = ?, loop_route = ?, distance_m = ?, total_ascent_m = ?, max_grade_pct = ?, point_count = ?, r2_route_key = ?
                 WHERE id = ? AND user_id = ?",
                &[
                    SqlVal::from(next_name.as_str()),
                    SqlVal::from(next_loop),
                    SqlVal::from(analyzed.distance_m),
                    SqlVal::from(analyzed.total_ascent_m),
                    SqlVal::from(analyzed.max_grade_pct),
                    SqlVal::from(analyzed.points.len()),
                    SqlVal::from(new_r2_key.as_str()),
                    SqlVal::from(id),
                    SqlVal::from(user_id),
                ],
            )
            .await
        {
            Ok(meta) if meta.changes == 1 => {
                if !old_r2_key.trim().is_empty()
                    && old_r2_key != new_r2_key
                    && let Err(del_err) = rt.r2_delete(&old_r2_key).await
                {
                    rt.log_json(
                        "warn",
                        "Failed to delete previous route geometry object after in-place trim",
                        json!({ "route_id": id, "old_r2_key": old_r2_key, "error": del_err }),
                    );
                }
            }
            Ok(_) => {
                let _ = rt.r2_delete(&new_r2_key).await;
                return AppResponse::error(404, "Route not found");
            }
            Err(e) => {
                let _ = rt.r2_delete(&new_r2_key).await;
                return AppResponse::error(500, e);
            }
        }
    } else if let Err(e) = rt
        .db_run(
            "UPDATE routes SET name = ?, loop_route = ? WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(next_name.as_str()),
                SqlVal::from(next_loop),
                SqlVal::from(id),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    if body.set_default == Some(true) {
        if let Err(e) = get_or_create_profile(rt, user_id).await {
            return AppResponse::error(500, e);
        }
        let now = now_iso_utc(rt);
        if let Err(e) = rt
            .db_run(
                "UPDATE athlete_profile SET default_route_id = ?, updated_at = ? WHERE user_id = ?",
                &[SqlVal::from(id), SqlVal::from(now), SqlVal::from(user_id)],
            )
            .await
        {
            return AppResponse::error(500, e);
        }
    }

    get_route(rt, user_id, id).await
}

async fn set_default_route(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    if let Err(e) = get_or_create_profile(rt, user_id).await {
        return AppResponse::error(500, e);
    }
    let valid = if get_built_in_route_preset(id).is_some() {
        true
    } else {
        match rt
            .db_first(
                "SELECT id FROM routes WHERE id = ? AND user_id = ?",
                &[SqlVal::from(id), SqlVal::from(user_id)],
            )
            .await
        {
            Ok(Some(_)) => true,
            Ok(None) => false,
            Err(e) => return AppResponse::error(500, e),
        }
    };
    if !valid {
        return AppResponse::error(404, "Route not found");
    }

    let now = now_iso_utc(rt);
    if let Err(e) = rt
        .db_run(
            "UPDATE athlete_profile SET default_route_id = ?, updated_at = ? WHERE user_id = ?",
            &[SqlVal::from(id), SqlVal::from(now), SqlVal::from(user_id)],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    AppResponse::json(200, &json!({ "ok": true, "default_route_id": id }))
}

async fn import_gpx_route(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let ct = req.header("Content-Type").unwrap_or("");
    let (raw_name_override, gpx_xml): (Option<String>, String) =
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
            if body.gpx_xml.len() > 5 * 1024 * 1024 {
                return AppResponse::error(400, "GPX payload exceeds 5MB limit");
            }
            (body.name, body.gpx_xml)
        };

    let name_override = raw_name_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(140).collect::<String>());
    let fallback_name = name_override.as_deref().unwrap_or("Imported Route");
    let analyzed = match parse_gpx_route(&gpx_xml, fallback_name) {
        Ok(a) => a,
        Err(e) => return AppResponse::error(400, e),
    };

    match persist_user_route(
        rt,
        user_id,
        "gpx",
        &analyzed,
        name_override.as_deref(),
        true,
        None,
    )
    .await
    {
        Ok((route, points, _)) => {
            AppResponse::json(201, &json!({ "route": route, "points": points }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn extract_from_ride(rt: &dyn Runtime, user_id: &str, ride_uuid: &str) -> AppResponse {
    let ride = match rt
        .db_first(
            "SELECT name, r2_fit_key, fit_bytes FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return AppResponse::error(404, "Ride not found"),
        Err(e) => return AppResponse::error(500, e),
    };
    if row_i64(&ride, "fit_bytes") <= 0 {
        return AppResponse::error(404, "FIT file missing from storage");
    }
    let r2_key = row_str(&ride, "r2_fit_key");
    if r2_key.trim().is_empty() {
        return AppResponse::error(404, "FIT file missing from storage");
    }
    let raw = match rt.r2_get(&r2_key).await {
        Ok(Some(raw)) if !raw.is_empty() => raw,
        Ok(_) => return AppResponse::error(404, "FIT file missing from storage"),
        Err(e) => return AppResponse::error(500, e),
    };
    let fit_bytes = match unwrap_fit_zip_bytes_checked(&raw) {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, format!("Invalid FIT archive: {e}")),
    };
    let parsed = match parse_fit_records(&fit_bytes) {
        Ok(p) => p,
        Err(e) => return AppResponse::error(400, e),
    };

    let route_name = format!("{} Route", row_str(&ride, "name"));
    let analyzed = match extract_route_from_samples(&parsed.samples, &route_name) {
        Ok(a) => a,
        Err(e) => return AppResponse::error(400, e),
    };

    match persist_user_route(rt, user_id, "fit_extract", &analyzed, None, true, None).await {
        Ok((route, points, _)) => {
            AppResponse::json(201, &json!({ "route": route, "points": points }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn delete_route(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    if get_built_in_route_preset(id).is_some() {
        return AppResponse::error(400, "Built-in route presets cannot be deleted");
    }
    let row = match rt
        .db_first(
            "SELECT r2_route_key FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return AppResponse::error(404, "Route not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let r2_key = row_str(&row, "r2_route_key");
    let now = now_iso_utc(rt);
    if let Err(e) = rt
        .db_batch(vec![
            (
                "DELETE FROM routes WHERE id = ? AND user_id = ?".to_owned(),
                vec![SqlVal::from(id), SqlVal::from(user_id)],
            ),
            (
                "UPDATE athlete_profile SET default_route_id = NULL, updated_at = ? WHERE user_id = ? AND default_route_id = ?"
                    .to_owned(),
                vec![
                    SqlVal::from(now),
                    SqlVal::from(user_id),
                    SqlVal::from(id),
                ],
            ),
        ])
        .await
    {
        return AppResponse::error(500, e);
    }
    if !r2_key.trim().is_empty()
        && let Err(e) = rt.r2_delete(&r2_key).await
    {
        return AppResponse::error(500, e);
    }
    AppResponse::json(200, &json!({ "ok": true }))
}
