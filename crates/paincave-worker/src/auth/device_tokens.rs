//! Per-user device tokens (`bridge`, `importer`, `mcp`), Bearer extraction, and MCP OAuth verification.

use serde::Deserialize;
use serde_json::json;

use crate::auth::secrets::{parse_allowed_user_emails, resolve_auth_secret, timing_safe_compare};
use crate::auth::session::require_ui_auth;
use crate::auth::users::resolve_primary_owner_user_id;
use crate::auth::{AuthContext, AuthMethod};
use crate::runtime::{
    AppRequest, AppResponse, Runtime, SqlVal, env_non_empty, now_iso_utc, now_unix_s,
    resolve_public_origin, row_opt_str, row_str,
};

#[derive(Debug, Deserialize)]
struct CreateTokenBody {
    label: String,
    scope: String,
}

fn extract_bearer_token(req: &AppRequest) -> Option<String> {
    let auth_hdr = req.header("Authorization")?.trim();
    if auth_hdr.len() < 7 || !auth_hdr[..7].eq_ignore_ascii_case("bearer ") {
        return None;
    }
    let token = auth_hdr[7..].trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
}

fn email_allowed(allowed: &[String], email: Option<&str>) -> bool {
    if allowed.is_empty() {
        return true;
    }
    email
        .map(|e| e.trim().to_ascii_lowercase())
        .is_some_and(|norm| allowed.iter().any(|a| a == &norm))
}

async fn lookup_device_token_user(
    rt: &dyn Runtime,
    raw_token: &str,
    allowed_scopes: &[&str],
) -> Result<Option<String>, String> {
    if raw_token.len() < 16 {
        return Ok(None);
    }
    let hash = paincave_core::crypto::sha256_hex(raw_token.as_bytes());
    let row = rt
        .db_first(
            "SELECT t.token_hash, t.user_id, t.scope, u.email
             FROM user_device_tokens t
             LEFT JOIN user u ON u.id = t.user_id
             WHERE t.token_hash = ?",
            &[SqlVal::from(hash.as_str())],
        )
        .await?;
    let Some(r) = row else {
        return Ok(None);
    };
    let scope = row_str(&r, "scope");
    if !allowed_scopes.iter().any(|s| *s == scope) {
        return Ok(None);
    }
    let allowed = parse_allowed_user_emails(rt);
    let email = row_opt_str(&r, "email");
    if !email_allowed(&allowed, email.as_deref()) {
        return Ok(None);
    }
    let user_id = row_str(&r, "user_id");
    let now = now_iso_utc(rt);
    let _ = rt
        .db_run(
            "UPDATE user_device_tokens SET last_used_at = ? WHERE token_hash = ?",
            &[SqlVal::from(now), SqlVal::from(hash)],
        )
        .await;
    Ok(Some(user_id))
}

/// Allow either `X-Bridge-Token` (per-user device token or static env fallback) or a UI session.
pub async fn require_bridge_or_ui_auth(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<AuthContext, AppResponse> {
    if let Some(bridge_tok) = req.header("X-Bridge-Token") {
        let tok = bridge_tok.trim();
        let static_bridge = env_non_empty(rt, "BRIDGE_DEVICE_TOKEN").filter(|s| s.len() >= 16);
        let auth_configured = resolve_auth_secret(rt).is_some() || static_bridge.is_some();
        if !auth_configured {
            return Err(AppResponse::error(
                503,
                "Bridge device authentication is not configured",
            ));
        }

        match lookup_device_token_user(rt, tok, &["bridge"]).await {
            Ok(Some(uid)) => {
                return Ok(AuthContext {
                    user_id: uid,
                    method: AuthMethod::Bridge,
                });
            }
            Ok(None) => {}
            Err(_) => {
                return Err(AppResponse::error(
                    500,
                    "Failed to verify bridge device token",
                ));
            }
        }

        if let Some(expected) = static_bridge.as_deref()
            && timing_safe_compare(tok, expected)
        {
            let uid = resolve_primary_owner_user_id(rt)
                .await
                .map_err(|_| AppResponse::error(500, "Failed to resolve primary owner"))?;
            return Ok(AuthContext {
                user_id: uid,
                method: AuthMethod::Bridge,
            });
        }
        return Err(AppResponse::error(401, "Invalid bridge device token"));
    }
    require_ui_auth(rt, req).await
}

/// Allow `X-Importer-Token` / `Authorization: Bearer` (scoped `'importer'` or `'bridge'`) or UI session.
pub async fn require_importer_or_ui_auth(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<AuthContext, AppResponse> {
    let header_token = req
        .header("X-Importer-Token")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| extract_bearer_token(req));

    if let Some(tok) = header_token {
        match lookup_device_token_user(rt, &tok, &["importer", "bridge"]).await {
            Ok(Some(uid)) => {
                return Ok(AuthContext {
                    user_id: uid,
                    method: AuthMethod::Bearer,
                });
            }
            Ok(None) => return Err(AppResponse::error(401, "Invalid importer token")),
            Err(_) => return Err(AppResponse::error(500, "Failed to verify importer token")),
        }
    }

    require_ui_auth(rt, req).await
}

/// Verify `/mcp` authentication: static `MCP_BEARER_TOKEN`, per-user `mcp` device token, or OAuth access token.
pub async fn verify_mcp_auth(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<AuthContext, AppResponse> {
    let static_mcp = env_non_empty(rt, "MCP_BEARER_TOKEN").filter(|s| s.len() >= 16);
    let auth_secret = resolve_auth_secret(rt);
    if static_mcp.is_none() && auth_secret.is_none() {
        return Err(AppResponse::error(
            503,
            "MCP authentication is not configured",
        ));
    }

    let origin = resolve_public_origin(rt, req).unwrap_or_else(|_| req.origin());
    let challenge =
        format!(r#"Bearer resource_metadata="{origin}/.well-known/oauth-protected-resource""#);
    let unauth = || {
        AppResponse::error(401, "Unauthorized").set_header("WWW-Authenticate", challenge.clone())
    };

    let Some(token) = extract_bearer_token(req) else {
        return Err(unauth());
    };

    if let Some(expected) = static_mcp.as_deref()
        && timing_safe_compare(&token, expected)
    {
        let uid = resolve_primary_owner_user_id(rt)
            .await
            .map_err(|_| AppResponse::error(500, "Failed to resolve primary owner"))?;
        return Ok(AuthContext {
            user_id: uid,
            method: AuthMethod::Bearer,
        });
    }

    match lookup_device_token_user(rt, &token, &["mcp"]).await {
        Ok(Some(uid)) => {
            return Ok(AuthContext {
                user_id: uid,
                method: AuthMethod::Bearer,
            });
        }
        Ok(None) => {}
        Err(_) => return Err(AppResponse::error(500, "Failed to verify MCP token")),
    }

    if token.len() >= 16 {
        let token_hash = paincave_core::crypto::sha256_hex(token.as_bytes());
        let now_s = now_unix_s(rt);
        let row = rt
            .db_first(
                "SELECT t.user_id, u.email
                 FROM mcp_oauth_tokens t
                 LEFT JOIN user u ON u.id = t.user_id
                 WHERE t.token_hash = ? AND t.revoked = 0 AND t.expires_at > ?",
                &[SqlVal::from(token_hash), SqlVal::from(now_s)],
            )
            .await
            .map_err(|_| AppResponse::error(500, "Failed to verify MCP OAuth token"))?;
        if let Some(row) = row {
            let allowed = parse_allowed_user_emails(rt);
            let email = row_opt_str(&row, "email");
            if email_allowed(&allowed, email.as_deref()) {
                return Ok(AuthContext {
                    user_id: row_str(&row, "user_id"),
                    method: AuthMethod::OAuth,
                });
            }
        }
    }

    Err(unauth())
}

pub(crate) async fn handle_list_tokens(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match rt
        .db_all(
            "SELECT token_hash, label, scope, last_used_at, created_at
             FROM user_device_tokens
             WHERE user_id = ?
             ORDER BY created_at DESC",
            &[SqlVal::from(auth.user_id)],
        )
        .await
    {
        Ok(rows) => AppResponse::json(200, &json!({ "tokens": rows })),
        Err(e) => AppResponse::error(500, e),
    }
}

pub(crate) async fn handle_create_token(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let body: CreateTokenBody = match req.json() {
        Ok(b) => b,
        Err(msg) => return AppResponse::error(400, msg),
    };
    let label = body.label.trim();
    if label.is_empty() || label.len() > 80 {
        return AppResponse::error(400, "Token label must be 1..80 characters");
    }
    if !matches!(body.scope.as_str(), "bridge" | "importer" | "mcp") {
        return AppResponse::error(400, "Scope must be bridge, importer, or mcp");
    }

    let raw_token = format!(
        "pc_{}_{}",
        body.scope,
        paincave_core::crypto::generate_secure_token_hex(24)
    );
    let token_hash = paincave_core::crypto::sha256_hex(raw_token.as_bytes());
    let now = now_iso_utc(rt);

    match rt
        .db_run(
            "INSERT INTO user_device_tokens (token_hash, user_id, label, scope, created_at)
             VALUES (?, ?, ?, ?, ?)",
            &[
                SqlVal::from(token_hash.as_str()),
                SqlVal::from(auth.user_id),
                SqlVal::from(label),
                SqlVal::from(body.scope.as_str()),
                SqlVal::from(now),
            ],
        )
        .await
    {
        Ok(_) => AppResponse::json(
            201,
            &json!({
                "token": raw_token,
                "token_hash": token_hash,
                "label": label,
                "scope": body.scope,
            }),
        ),
        Err(e) => AppResponse::error(500, e),
    }
}

pub(crate) async fn handle_delete_token(
    rt: &dyn Runtime,
    req: &AppRequest,
    hash: &str,
) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    if hash.trim().is_empty() {
        return AppResponse::error(400, "Token hash is required");
    }
    match rt
        .db_run(
            "DELETE FROM user_device_tokens WHERE token_hash = ? AND user_id = ?",
            &[SqlVal::from(hash), SqlVal::from(auth.user_id)],
        )
        .await
    {
        Ok(meta) if meta.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Token not found"),
        Err(e) => AppResponse::error(500, e),
    }
}
