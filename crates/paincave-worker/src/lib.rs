//! PainCave Pure-Rust Cloudflare Worker crate.
//!
//! All domain routing, auth, MCP, and physiology handlers run cleanly across
//! both `wasm32-unknown-unknown` (via `cf_runtime`) and native `rusqlite` tests.

pub mod auth;
#[cfg(target_arch = "wasm32")]
pub mod cf_runtime;
pub mod mcp;
pub mod multipart;
pub mod routes;
pub mod runtime;
pub mod services;

use std::rc::Rc;

use serde_json::json;

use crate::auth::handle_auth_routes;
use crate::mcp::oauth::handle_mcp_oauth_routes;
use crate::mcp::protocol::handle_mcp_request;
use crate::routes::athlete::handle_athlete_routes;
use crate::routes::calendar::handle_calendar_routes;
use crate::routes::fitness::handle_fitness_routes;
use crate::routes::garmin::handle_garmin_routes;
use crate::routes::import::handle_import_routes;
use crate::routes::rides::handle_ride_routes;
use crate::routes::routes_api::handle_route_routes;
use crate::routes::strava::handle_strava_routes;
use crate::routes::workouts::handle_workout_routes;
use crate::runtime::{AppRequest, AppResponse, HttpMethod, Runtime, env_non_empty};

/// Returns true when the URL path belongs to the dynamic Worker API/MCP/OAuth surface
/// rather than Cloudflare Static Assets SPA fallback.
pub fn is_dynamic_worker_path(path: &str) -> bool {
    path.starts_with("/api/")
        || path == "/mcp"
        || path.starts_with("/mcp/")
        || path.starts_with("/oauth/")
        || path.starts_with("/.well-known/")
}

/// Pure-Rust root request dispatcher shared identically between `wasm32` Workers and native tests.
pub async fn handle_request(rt: Rc<dyn Runtime>, req: AppRequest) -> AppResponse {
    let request_id = paincave_core::crypto::generate_uuid_v4();
    let path = req.path();

    let mut resp = route_inner(Rc::clone(&rt), &req, &path).await;
    if resp.status >= 500 {
        rt.log_json(
            "error",
            "request error response",
            json!({
                "request_id": request_id,
                "method": req.method.as_str(),
                "path": path,
                "status": resp.status,
            }),
        );
    }

    resp = apply_security_headers(resp, &path, req.method);
    resp
}

async fn route_inner(rt: Rc<dyn Runtime>, req: &AppRequest, path: &str) -> AppResponse {
    if req.method == HttpMethod::Get && path == "/api/health" {
        let app_env =
            env_non_empty(rt.as_ref(), "APP_ENV").unwrap_or_else(|| "development".to_owned());
        let build_sha = env_non_empty(rt.as_ref(), "BUILD_SHA").unwrap_or_else(|| "dev".to_owned());
        return AppResponse::json(
            200,
            &json!({
                "ok": true,
                "service": "paincave-worker",
                "env": app_env,
                "build_sha": build_sha,
            }),
        );
    }

    if req.method == HttpMethod::Get && path == "/api/version" {
        let app_env =
            env_non_empty(rt.as_ref(), "APP_ENV").unwrap_or_else(|| "development".to_owned());
        let build_sha = env_non_empty(rt.as_ref(), "BUILD_SHA").unwrap_or_else(|| "dev".to_owned());
        return AppResponse::json(
            200,
            &json!({
                "build_sha": build_sha,
                "app_env": app_env,
            }),
        );
    }

    if path.starts_with("/api/auth/") {
        return handle_auth_routes(rt.as_ref(), req).await;
    }
    if path.starts_with("/api/athlete/") {
        return handle_athlete_routes(rt.as_ref(), req).await;
    }
    if path == "/api/workouts" || path.starts_with("/api/workouts/") {
        return handle_workout_routes(rt.as_ref(), req).await;
    }
    if path == "/api/calendar" || path.starts_with("/api/calendar/") {
        return handle_calendar_routes(rt.as_ref(), req).await;
    }
    if path == "/api/rides" || path.starts_with("/api/rides/") {
        return handle_ride_routes(rt, req).await;
    }
    if path.starts_with("/api/fitness/") {
        return handle_fitness_routes(rt.as_ref(), req).await;
    }
    if path == "/api/routes" || path.starts_with("/api/routes/") {
        return handle_route_routes(rt.as_ref(), req).await;
    }
    if path.starts_with("/api/strava/") {
        return handle_strava_routes(rt.as_ref(), req).await;
    }
    if path.starts_with("/api/garmin/") {
        return handle_garmin_routes(rt.as_ref(), req).await;
    }
    if path.starts_with("/api/import/") {
        return handle_import_routes(rt.as_ref(), req).await;
    }
    if path == "/mcp" {
        return handle_mcp_request(rt.as_ref(), req).await;
    }
    if let Some(oauth_resp) = handle_mcp_oauth_routes(rt.as_ref(), req).await {
        return oauth_resp;
    }

    if is_dynamic_worker_path(path) {
        return AppResponse::error(404, "Not found");
    }

    match rt.fetch_asset(req).await {
        Ok(r) => r,
        Err(e) => AppResponse::error(500, e),
    }
}

/// Apply standard security headers and private short-lived caching to read-only data endpoints.
pub fn apply_security_headers(
    mut resp: AppResponse,
    path: &str,
    method: HttpMethod,
) -> AppResponse {
    resp = resp
        .set_header("X-Content-Type-Options", "nosniff")
        .set_header("X-Frame-Options", "DENY")
        .set_header("Referrer-Policy", "no-referrer");
    if path.starts_with("/api/") || path.starts_with("/oauth/") {
        let cacheable_read = method == HttpMethod::Get
            && (path.starts_with("/api/fitness/")
                || path.starts_with("/api/rides")
                || path.starts_with("/api/workouts")
                || path.starts_with("/api/calendar")
                || path.starts_with("/api/athlete/")
                || path.starts_with("/api/routes"));
        if cacheable_read {
            resp = resp
                .set_header(
                    "Cache-Control",
                    "private, max-age=10, stale-while-revalidate=30",
                )
                .set_header("Vary", "Cookie, Authorization");
        } else {
            resp = resp.set_header("Cache-Control", "no-store");
        }
    }
    resp
}
