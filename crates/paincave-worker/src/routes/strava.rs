//! `/api/strava/*` endpoints: connection status, OAuth connect, CSRF callback, and manual retry.

use serde_json::json;

use crate::auth::{require_bridge_or_ui_auth, require_ui_auth};
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, now_iso_utc, now_unix_s, pct_decode,
    row_opt_i64, row_opt_str, row_str,
};
use crate::services::strava_client::{
    build_strava_authorize_url, exchange_strava_code, is_strava_configured, upload_fit_to_strava,
};

const STRAVA_STATE_TTL_SECS: i64 = 600;

/// Dispatch all `/api/strava/*` routes.
pub async fn handle_strava_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let path = req.path();
    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/strava/status") => strava_status(rt, req).await,
        (HttpMethod::Get, "/api/strava/connect") => strava_connect(rt, req).await,
        (HttpMethod::Get, "/api/strava/callback") => strava_callback(rt, req).await,
        (HttpMethod::Post, p) if p.starts_with("/api/strava/retry/") => {
            let uuid = p.strip_prefix("/api/strava/retry/").unwrap_or("");
            strava_retry(rt, req, &pct_decode(uuid)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn strava_status(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let configured = is_strava_configured(rt);
    let conn = rt
        .db_first(
            "SELECT external_athlete_id, scope, expires_at
             FROM provider_connections WHERE user_id = ? AND provider = 'strava'",
            &[SqlVal::from(auth.user_id)],
        )
        .await
        .ok()
        .flatten();

    match conn {
        Some(r) => AppResponse::json(
            200,
            &json!({
                "configured": configured,
                "connected": true,
                "athlete_external_id": row_opt_str(&r, "external_athlete_id"),
                "scope": row_opt_str(&r, "scope"),
                "expires_at": row_opt_i64(&r, "expires_at"),
            }),
        ),
        None => AppResponse::json(
            200,
            &json!({
                "configured": configured,
                "connected": false,
                "athlete_external_id": null,
                "scope": null,
                "expires_at": null,
            }),
        ),
    }
}

async fn strava_connect(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_bridge_or_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    if !is_strava_configured(rt) {
        return AppResponse::error(503, "Strava OAuth is not configured");
    }

    let raw_state = paincave_core::crypto::generate_secure_token_hex(24);
    let state_hash = paincave_core::crypto::sha256_hex(raw_state.as_bytes());
    let expires_at = now_unix_s(rt) + STRAVA_STATE_TTL_SECS;
    let now = now_iso_utc(rt);

    if let Err(e) = rt
        .db_run(
            "INSERT INTO oauth_states (state_hash, user_id, provider, expires_at, created_at)
             VALUES (?, ?, 'strava', ?, ?)",
            &[
                SqlVal::from(state_hash),
                SqlVal::from(auth.user_id),
                SqlVal::from(expires_at),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    let authorize_url = match build_strava_authorize_url(rt, req, &raw_state) {
        Ok(u) => u,
        Err(e) => return AppResponse::error(500, e),
    };

    if req.query_param("mode").as_deref() == Some("json") {
        return AppResponse::json(200, &json!({ "authorize_url": authorize_url }));
    }

    AppResponse::redirect(authorize_url)
}

async fn strava_callback(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if let Some(err) = req.query_param("error") {
        return AppResponse::error(400, format!("Strava authorization denied: {err}"));
    }
    let state = req.query_param("state").unwrap_or_default();
    let code = req.query_param("code").unwrap_or_default();
    if state.is_empty() || code.is_empty() {
        return AppResponse::error(400, "Missing state or code");
    }
    if !is_strava_configured(rt) {
        return AppResponse::error(503, "Strava OAuth is not configured");
    }

    let state_hash = paincave_core::crypto::sha256_hex(state.as_bytes());
    let Some(row) = rt
        .db_first(
            "SELECT user_id, expires_at FROM oauth_states WHERE state_hash = ? AND provider = 'strava'",
            &[SqlVal::from(state_hash.as_str())],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(400, "Invalid or already consumed OAuth state");
    };

    let _ = rt
        .db_run(
            "DELETE FROM oauth_states WHERE state_hash = ?",
            &[SqlVal::from(state_hash)],
        )
        .await;

    let expires_at = row_opt_i64(&row, "expires_at").unwrap_or(0);
    if expires_at < now_unix_s(rt) {
        return AppResponse::error(400, "OAuth state expired");
    }

    let user_id = row_str(&row, "user_id");
    match exchange_strava_code(rt, &user_id, &code).await {
        Ok(()) => AppResponse::redirect("/?strava=connected"),
        Err(e) => AppResponse::error(502, e),
    }
}

async fn strava_retry(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_bridge_or_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match upload_fit_to_strava(rt, &auth.user_id, ride_uuid).await {
        Ok(Some(res)) => AppResponse::json(200, &res),
        Ok(None) => AppResponse::error(404, "Ride not found"),
        Err(e) => AppResponse::error(500, e),
    }
}
