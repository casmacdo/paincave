//! `/api/garmin/*` endpoints: connection status, Personal API key connect, sync, and disconnect.

use serde::Deserialize;
use serde_json::json;

use crate::auth::require_ui_auth;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, row_opt_i64, row_opt_str,
};
use crate::services::garmin_client::connect_garmin_personal_key;
use crate::services::garmin_sync::{GarminSyncOptions, sync_garmin_user};

#[derive(Debug, Deserialize)]
struct ConnectGarminBody {
    api_key: String,
}

#[derive(Debug, Deserialize)]
struct SyncGarminBody {
    days: Option<i64>,
    start_date: Option<String>,
    end_date: Option<String>,
    skip_pmc_recompute: Option<bool>,
    max_activities: Option<usize>,
    include_biometrics: Option<bool>,
}

/// Dispatch all `/api/garmin/*` routes.
pub async fn handle_garmin_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let uid = &auth.user_id;
    let path = req.path();

    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/garmin/status") => garmin_status(rt, uid).await,
        (HttpMethod::Post, "/api/garmin/connect") => garmin_connect(rt, uid, req).await,
        (HttpMethod::Post, "/api/garmin/sync") => garmin_sync(rt, uid, req).await,
        (HttpMethod::Delete, "/api/garmin/disconnect") => garmin_disconnect(rt, uid).await,
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn garmin_status_payload(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<serde_json::Value, String> {
    let row = rt
        .db_first(
            "SELECT last_sync_at, last_error, expires_at
             FROM provider_connections
             WHERE user_id = ? AND provider = 'garmin_personal'",
            &[SqlVal::from(user_id)],
        )
        .await?;
    Ok(match row {
        Some(r) => json!({
            "connected": true,
            "last_sync_at": row_opt_str(&r, "last_sync_at"),
            "last_error": row_opt_str(&r, "last_error"),
            "token_expires_at": row_opt_i64(&r, "expires_at"),
        }),
        None => json!({
            "connected": false,
            "last_sync_at": null,
            "last_error": null,
            "token_expires_at": null,
        }),
    })
}

async fn garmin_status(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    match garmin_status_payload(rt, user_id).await {
        Ok(val) => AppResponse::json(200, &val),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn garmin_connect(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: ConnectGarminBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(err) = connect_garmin_personal_key(rt, user_id, &body.api_key).await {
        let status = if err.is_internal() {
            500
        } else if err.is_rate_limited() {
            429
        } else {
            400
        };
        return AppResponse::error(status, err.message());
    }
    match garmin_status_payload(rt, user_id).await {
        Ok(status) => AppResponse::json(200, &json!({ "ok": true, "status": status })),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn garmin_sync(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: SyncGarminBody = if req.body.is_empty() {
        SyncGarminBody {
            days: None,
            start_date: None,
            end_date: None,
            skip_pmc_recompute: None,
            max_activities: None,
            include_biometrics: None,
        }
    } else {
        match req.json() {
            Ok(b) => b,
            Err(e) => return AppResponse::error(400, e),
        }
    };

    let res = match sync_garmin_user(
        rt,
        user_id,
        GarminSyncOptions {
            days: body.days,
            start_date: body.start_date,
            end_date: body.end_date,
            skip_pmc_recompute: body.skip_pmc_recompute.unwrap_or(false),
            max_activities: body.max_activities,
            include_biometrics: body.include_biometrics,
        },
    )
    .await
    {
        Ok(r) => r,
        Err(err) => return err.into_response(),
    };

    let status = if res.ok {
        200
    } else if res.rate_limited {
        429
    } else {
        400
    };
    AppResponse::json(status, &res)
}

async fn garmin_disconnect(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    match rt
        .db_run(
            "DELETE FROM provider_connections WHERE user_id = ? AND provider = 'garmin_personal'",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(_) => AppResponse::json(200, &json!({ "ok": true })),
        Err(e) => AppResponse::error(500, e),
    }
}
