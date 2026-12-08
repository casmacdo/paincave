//! MCP OAuth 2.1 + PKCE S256 + Dynamic Client Registration endpoints.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::json;
use url::Url;

use crate::auth::{get_better_auth_session_user, resolve_auth_secret, timing_safe_compare};
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, format_iso_utc, now_iso_utc, now_unix_s,
    pct_encode, resolve_public_origin, row_i64, row_opt_i64, row_str,
};

const MAX_REGISTERED_CLIENTS: i64 = 50;
const AUTH_CODE_TTL_SECS: i64 = 300;
const ACCESS_TOKEN_TTL_SECS: i64 = 3600;
const REFRESH_TOKEN_TTL_SECS: i64 = 30 * 24 * 3600;
const OAUTH_CONSENT_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

fn build_oauth_consent_csp(redirect_uri: &str) -> String {
    let extra_target = Url::parse(redirect_uri).ok().and_then(|parsed| {
        let scheme = parsed.scheme().to_ascii_lowercase();
        if scheme == "http" || scheme == "https" {
            let origin = parsed.origin().ascii_serialization();
            if origin != "null"
                && !origin
                    .bytes()
                    .any(|b| b <= 0x20 || b == 0x7f || b == b';' || b == b',')
            {
                return Some(origin);
            }
            None
        } else if !scheme.is_empty()
            && !scheme
                .bytes()
                .any(|b| b <= 0x20 || b == 0x7f || b == b';' || b == b',')
        {
            Some(format!("{scheme}:"))
        } else {
            None
        }
    });
    match extra_target {
        Some(target) => format!(
            "default-src 'none'; style-src 'unsafe-inline'; form-action 'self' {target}; frame-ancestors 'none'; base-uri 'none'"
        ),
        None => OAUTH_CONSENT_CSP.to_owned(),
    }
}

fn oauth_error(status: u16, error: &str, description: &str) -> AppResponse {
    AppResponse::json(
        status,
        &json!({
            "error": error,
            "error_description": description,
        }),
    )
    .set_header("Cache-Control", "no-store")
    .set_header("Pragma", "no-cache")
}

fn is_valid_code_challenge(value: &str) -> bool {
    value.len() == 43
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_valid_code_verifier(value: &str) -> bool {
    (43..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

async fn revoke_oauth_family(
    rt: &dyn Runtime,
    user_id: &str,
    client_id: &str,
) -> Result<(), String> {
    rt.db_run(
        "UPDATE mcp_oauth_tokens SET revoked = 1
         WHERE user_id = ? AND client_id = ? AND revoked = 0",
        &[SqlVal::from(user_id), SqlVal::from(client_id)],
    )
    .await
    .map(|_| ())
}

#[derive(Debug, Deserialize)]
struct DcrRequest {
    client_name: Option<String>,
    redirect_uris: Vec<String>,
    token_endpoint_auth_method: Option<String>,
}

/// Dispatch `/.well-known/*` and `/oauth/*` routes.
pub async fn handle_mcp_oauth_routes(rt: &dyn Runtime, req: &AppRequest) -> Option<AppResponse> {
    let path = req.path();
    let resp = match (req.method, path.as_str()) {
        (HttpMethod::Get, "/.well-known/oauth-protected-resource")
        | (HttpMethod::Get, "/.well-known/oauth-protected-resource/mcp") => {
            protected_resource_metadata(rt, req)
        }
        (HttpMethod::Get, "/.well-known/oauth-authorization-server") => {
            authorization_server_metadata(rt, req)
        }
        (HttpMethod::Post, "/oauth/register") => dynamic_client_register(rt, req).await,
        (HttpMethod::Get, "/oauth/authorize") => authorize_get(rt, req).await,
        (HttpMethod::Post, "/oauth/authorize") => authorize_post(rt, req).await,
        (HttpMethod::Post, "/oauth/token") => token_exchange(rt, req).await,
        _ => return None,
    };
    Some(resp)
}

fn protected_resource_metadata(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let origin = resolve_public_origin(rt, req).unwrap_or_else(|_| req.origin());
    AppResponse::json(
        200,
        &json!({
            "resource": format!("{origin}/mcp"),
            "authorization_servers": [origin],
            "bearer_methods_supported": ["header"],
            "scopes_supported": ["mcp:tools"],
        }),
    )
}

fn authorization_server_metadata(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let origin = resolve_public_origin(rt, req).unwrap_or_else(|_| req.origin());
    AppResponse::json(
        200,
        &json!({
            "issuer": origin,
            "authorization_endpoint": format!("{origin}/oauth/authorize"),
            "token_endpoint": format!("{origin}/oauth/token"),
            "registration_endpoint": format!("{origin}/oauth/register"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": ["none"],
            "scopes_supported": ["mcp:tools"],
        }),
    )
}

fn is_allowed_redirect_uri(raw: &str) -> Result<(), String> {
    if raw.len() > 1024 {
        return Err("redirect_uri exceeds 1024 characters".to_owned());
    }
    if raw != raw.trim() || raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(
            "redirect_uri must not contain control characters or leading/trailing whitespace"
                .to_owned(),
        );
    }
    let parsed = Url::parse(raw).map_err(|_| format!("Invalid redirect_uri: {raw}"))?;
    if raw != parsed.as_str() {
        return Err("redirect_uri must be in canonical normalized form".to_owned());
    }
    if parsed.fragment().is_some() {
        return Err("redirect_uri must not contain a fragment".to_owned());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("redirect_uri must not embed credentials".to_owned());
    }
    let scheme = parsed.scheme().to_ascii_lowercase();
    match scheme.as_str() {
        "https" => {
            if parsed.host_str().is_none() {
                return Err("https redirect_uri must include a host".to_owned());
            }
            Ok(())
        }
        "http" => {
            let host = parsed
                .host_str()
                .unwrap_or("")
                .trim_matches(['[', ']'])
                .to_ascii_lowercase();
            if matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1") {
                Ok(())
            } else {
                Err("Non-HTTPS redirect_uri is restricted to loopback hosts".to_owned())
            }
        }
        "javascript" | "data" | "vbscript" | "file" | "blob" | "ftp" => {
            Err("Unsafe redirect_uri scheme".to_owned())
        }
        other => {
            // RFC 8252 private-use app scheme (e.g. com.example.app://callback)
            if other.contains('.') && !other.starts_with('.') && !other.ends_with('.') {
                Ok(())
            } else {
                Err(format!("Unsupported redirect_uri scheme: {other}"))
            }
        }
    }
}

async fn dynamic_client_register(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if resolve_auth_secret(rt).is_none() {
        return AppResponse::error(503, "Authentication secret is not configured");
    }
    let body: DcrRequest = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if body.redirect_uris.is_empty() || body.redirect_uris.len() > 10 {
        return AppResponse::error(400, "redirect_uris must contain 1..=10 entries");
    }
    for raw in &body.redirect_uris {
        if let Err(msg) = is_allowed_redirect_uri(raw) {
            return AppResponse::error(400, msg);
        }
    }
    if let Some(ref m) = body.token_endpoint_auth_method
        && m != "none"
    {
        return AppResponse::error(
            400,
            "Only public clients (token_endpoint_auth_method=none) are supported",
        );
    }

    // Cap table at MAX_REGISTERED_CLIENTS; prune only unused clients first.
    let now_s = now_unix_s(rt);
    let prune_before_iso = format_iso_utc(rt.now_utc() - chrono::Duration::minutes(10));
    let mut cnt = match rt
        .db_first("SELECT COUNT(*) AS cnt FROM mcp_oauth_clients", &[])
        .await
    {
        Ok(Some(r)) => row_i64(&r, "cnt"),
        Ok(None) => 0,
        Err(e) => return AppResponse::error(500, e),
    };
    if cnt >= MAX_REGISTERED_CLIENTS {
        if let Err(e) = rt
            .db_run(
                "DELETE FROM mcp_oauth_clients
                 WHERE client_id IN (
                   SELECT c.client_id
                   FROM mcp_oauth_clients c
                   WHERE c.created_at < ?
                     AND NOT EXISTS (
                       SELECT 1 FROM mcp_oauth_tokens t
                       WHERE t.client_id = c.client_id
                         AND t.revoked = 0
                         AND t.refresh_expires_at >= ?
                     )
                     AND NOT EXISTS (
                       SELECT 1 FROM mcp_oauth_codes code
                       WHERE code.client_id = c.client_id
                         AND code.used = 0
                         AND code.expires_at >= ?
                     )
                   ORDER BY c.created_at ASC
                   LIMIT 10
                 )",
                &[
                    SqlVal::from(prune_before_iso.as_str()),
                    SqlVal::from(now_s),
                    SqlVal::from(now_s),
                ],
            )
            .await
        {
            return AppResponse::error(500, e);
        }
        cnt = match rt
            .db_first("SELECT COUNT(*) AS cnt FROM mcp_oauth_clients", &[])
            .await
        {
            Ok(Some(r)) => row_i64(&r, "cnt"),
            Ok(None) => 0,
            Err(e) => return AppResponse::error(500, e),
        };
        if cnt >= MAX_REGISTERED_CLIENTS {
            return AppResponse::error(429, "Maximum registered MCP OAuth clients reached");
        }
    }

    let client_id = format!("mcp_{}", paincave_core::crypto::generate_uuid_v4());
    let client_name: String = body
        .client_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("MCP Client")
        .chars()
        .take(120)
        .collect();
    let uris_json = serde_json::to_string(&body.redirect_uris).unwrap_or_else(|_| "[]".to_owned());
    let now = now_iso_utc(rt);

    if let Err(e) = rt
        .db_run(
            "INSERT INTO mcp_oauth_clients (client_id, client_name, redirect_uris_json, token_endpoint_auth_method, created_at)
             VALUES (?, ?, ?, 'none', ?)",
            &[
                SqlVal::from(client_id.as_str()),
                SqlVal::from(client_name.as_str()),
                SqlVal::from(uris_json),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    AppResponse::json(
        201,
        &json!({
            "client_id": client_id,
            "client_name": client_name,
            "redirect_uris": body.redirect_uris,
            "token_endpoint_auth_method": "none",
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
        }),
    )
}

async fn validate_authorize_params(
    rt: &dyn Runtime,
    client_id: &str,
    redirect_uri: &str,
    code_challenge: &str,
    code_challenge_method: &str,
    response_type: Option<&str>,
    scope: &str,
) -> Result<String, AppResponse> {
    if resolve_auth_secret(rt).is_none() {
        return Err(AppResponse::error(
            503,
            "Authentication secret is not configured",
        ));
    }
    if let Some(rt_val) = response_type
        && rt_val != "code"
    {
        return Err(AppResponse::error(400, "Unsupported response_type"));
    }
    if code_challenge_method != "S256" || !is_valid_code_challenge(code_challenge) {
        return Err(AppResponse::error(
            400,
            "PKCE S256 code_challenge must be 43 base64url characters",
        ));
    }
    if scope != "mcp:tools" {
        return Err(AppResponse::error(400, "Unsupported OAuth scope"));
    }
    let client_row = match rt
        .db_first(
            "SELECT client_name, redirect_uris_json FROM mcp_oauth_clients WHERE client_id = ?",
            &[SqlVal::from(client_id)],
        )
        .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return Err(AppResponse::error(400, "Unknown OAuth client_id")),
        Err(e) => return Err(AppResponse::error(500, e)),
    };

    let allowed: Vec<String> =
        serde_json::from_str(&row_str(&client_row, "redirect_uris_json")).unwrap_or_default();
    if !allowed.iter().any(|u| u == redirect_uri) {
        return Err(AppResponse::error(400, "Unregistered redirect_uri"));
    }

    Ok(row_str(&client_row, "client_name"))
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn normalized_http_origin(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }
    if parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.path() != "/"
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}

fn normalized_http_referer_origin(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if (parsed.scheme() != "http" && parsed.scheme() != "https")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}

fn browser_same_origin_fallback(req: &AppRequest, public_origin: &str) -> bool {
    let sec_fetch_same_origin = req
        .header("Sec-Fetch-Site")
        .map(|value| value.trim().eq_ignore_ascii_case("same-origin"))
        .unwrap_or(false);
    if !sec_fetch_same_origin {
        return false;
    }
    if let Some(referer_origin) = req
        .header("Referer")
        .and_then(normalized_http_referer_origin)
    {
        let public_matches = normalized_http_origin(public_origin)
            .is_some_and(|expected| referer_origin.eq_ignore_ascii_case(&expected));
        let request_matches = normalized_http_origin(&req.origin())
            .is_some_and(|expected| referer_origin.eq_ignore_ascii_case(&expected));
        if !public_matches && !request_matches {
            return false;
        }
    }
    true
}

fn compute_oauth_csrf_token(
    secret: &str,
    session_token: &str,
    client_id: &str,
    code_challenge: &str,
    redirect_uri: &str,
    scope: &str,
    state: &str,
) -> Result<String, String> {
    paincave_core::crypto::try_hmac_sha256_base64(
        secret,
        &format!(
            "oauth-csrf\0{session_token}\0{client_id}\0{code_challenge}\0{redirect_uri}\0{scope}\0{state}"
        ),
    )
    .map_err(|e| e.to_string())
}

async fn authorize_get(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let client_id = req.query_param("client_id").unwrap_or_default();
    let redirect_uri = req.query_param("redirect_uri").unwrap_or_default();
    let response_type = req.query_param("response_type").unwrap_or_default();
    let code_challenge = req.query_param("code_challenge").unwrap_or_default();
    let code_challenge_method = req.query_param("code_challenge_method").unwrap_or_default();
    let state = req.query_param("state").unwrap_or_default();
    let scope = req
        .query_param("scope")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "mcp:tools".to_owned());

    let client_name = match validate_authorize_params(
        rt,
        &client_id,
        &redirect_uri,
        &code_challenge,
        &code_challenge_method,
        Some(response_type.as_str()),
        &scope,
    )
    .await
    {
        Ok(name) => name,
        Err(resp) => return resp,
    };

    let session = match get_better_auth_session_user(rt, req).await {
        Ok(session) => session,
        Err(e) => return AppResponse::error(500, e),
    };

    let full_return = format!(
        "/oauth/authorize?{}",
        req.parsed_url()
            .and_then(|u| u.query().map(ToOwned::to_owned))
            .unwrap_or_default()
    );

    if let Some((user, session_token)) = session {
        let Some(secret) = resolve_auth_secret(rt) else {
            return AppResponse::error(503, "Authentication secret is not configured");
        };
        let csrf_token = match compute_oauth_csrf_token(
            &secret,
            &session_token,
            &client_id,
            &code_challenge,
            &redirect_uri,
            &scope,
            &state,
        ) {
            Ok(token) => token,
            Err(e) => return AppResponse::error(500, e),
        };
        let consent_csp = build_oauth_consent_csp(&redirect_uri);
        let html = format!(
            r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Authorize PainCave MCP</title></head>
<body>
  <main style="max-width:460px;margin:48px auto;font-family:system-ui,sans-serif">
    <h1>Authorize {}</h1>
    <p>Signed in as <strong>{}</strong>.</p>
    <p>Requested scope: <code>{}</code></p>
    <form method="POST" action="/oauth/authorize">
      <input type="hidden" name="client_id" value="{}" />
      <input type="hidden" name="redirect_uri" value="{}" />
      <input type="hidden" name="state" value="{}" />
      <input type="hidden" name="code_challenge" value="{}" />
      <input type="hidden" name="code_challenge_method" value="{}" />
      <input type="hidden" name="scope" value="{}" />
      <input type="hidden" name="csrf_token" value="{}" />
      <button type="submit">Approve Access</button>
    </form>
  </main>
</body>
</html>"#,
            escape_html(&client_name),
            escape_html(&user.email),
            escape_html(&scope),
            escape_html(&client_id),
            escape_html(&redirect_uri),
            escape_html(&state),
            escape_html(&code_challenge),
            escape_html(&code_challenge_method),
            escape_html(&scope),
            escape_html(&csrf_token),
        );
        AppResponse::html(200, html).set_header("Content-Security-Policy", consent_csp)
    } else {
        let sign_in_href = format!("/?returnTo={}", pct_encode(&full_return));
        let html = format!(
            r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Sign In — PainCave MCP</title></head>
<body>
  <main style="max-width:460px;margin:48px auto;font-family:system-ui,sans-serif">
    <h1>Authorize {}</h1>
    <p>Sign in with your Google account before approving MCP access.</p>
    <a href="{}">Sign In with Google</a>
  </main>
</body>
</html>"#,
            escape_html(&client_name),
            escape_html(&sign_in_href),
        );
        AppResponse::html(200, html).set_header("Content-Security-Policy", OAUTH_CONSENT_CSP)
    }
}

async fn authorize_post(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if let Some(sfs) = req.header("Sec-Fetch-Site")
        && sfs.trim().eq_ignore_ascii_case("cross-site")
    {
        return AppResponse::error(403, "Cross-origin OAuth approval rejected");
    }
    if let Some(origin) = req.header("Origin") {
        let public_origin = match resolve_public_origin(rt, req) {
            Ok(o) => o,
            Err(msg) => return AppResponse::error(500, msg),
        };
        if let Some(origin) = normalized_http_origin(origin) {
            let public_origin_matches = normalized_http_origin(&public_origin)
                .is_some_and(|expected| origin.eq_ignore_ascii_case(&expected));
            let request_origin_matches = normalized_http_origin(&req.origin())
                .is_some_and(|expected| origin.eq_ignore_ascii_case(&expected));
            if !public_origin_matches && !request_origin_matches {
                return AppResponse::error(403, "Cross-origin OAuth approval rejected");
            }
        } else if !browser_same_origin_fallback(req, &public_origin) {
            return AppResponse::error(403, "Cross-origin OAuth approval rejected");
        }
    }

    let params = parse_form_or_json(req);
    let client_id = params.get("client_id").cloned().unwrap_or_default();
    let redirect_uri = params.get("redirect_uri").cloned().unwrap_or_default();
    let state = params.get("state").cloned().unwrap_or_default();
    let code_challenge = params.get("code_challenge").cloned().unwrap_or_default();
    let code_challenge_method = params
        .get("code_challenge_method")
        .cloned()
        .unwrap_or_default();
    let scope = params
        .get("scope")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| "mcp:tools".to_owned());

    let client_name = match validate_authorize_params(
        rt,
        &client_id,
        &redirect_uri,
        &code_challenge,
        &code_challenge_method,
        None,
        &scope,
    )
    .await
    {
        Ok(name) => name,
        Err(resp) => return resp,
    };

    let session = match get_better_auth_session_user(rt, req).await {
        Ok(session) => session,
        Err(e) => return AppResponse::error(500, e),
    };
    let Some((user, session_token)) = session else {
        let return_target = format!(
            "/oauth/authorize?client_id={}&redirect_uri={}&response_type=code&code_challenge={}&code_challenge_method=S256&state={}&scope={}",
            pct_encode(&client_id),
            pct_encode(&redirect_uri),
            pct_encode(&code_challenge),
            pct_encode(&state),
            pct_encode(&scope),
        );
        let sign_in_href = format!("/?returnTo={}", pct_encode(&return_target));
        let html = format!(
            r#"<!doctype html>
<html lang="en"><body>
  <h1>Sign In Required</h1>
  <p>Client {} requires an active PainCave session.</p>
  <a href="{}">Sign In with Google</a>
</body></html>"#,
            escape_html(&client_name),
            escape_html(&sign_in_href),
        );
        return AppResponse::html(401, html)
            .set_header("Content-Security-Policy", OAUTH_CONSENT_CSP);
    };

    let Some(secret) = resolve_auth_secret(rt) else {
        return AppResponse::error(503, "Authentication secret is not configured");
    };
    let expected_csrf = match compute_oauth_csrf_token(
        &secret,
        &session_token,
        &client_id,
        &code_challenge,
        &redirect_uri,
        &scope,
        &state,
    ) {
        Ok(token) => token,
        Err(e) => return AppResponse::error(500, e),
    };
    let provided_csrf = params.get("csrf_token").map(String::as_str).unwrap_or("");
    if !timing_safe_compare(provided_csrf, &expected_csrf) {
        return AppResponse::error(403, "Invalid or missing CSRF token");
    }

    let raw_code = paincave_core::crypto::generate_secure_token_hex(24);
    let code_hash = paincave_core::crypto::sha256_hex(raw_code.as_bytes());
    let expires_at = now_unix_s(rt) + AUTH_CODE_TTL_SECS;

    if let Err(e) = rt
        .db_run(
            "INSERT INTO mcp_oauth_codes (
               code_hash, user_id, client_id, redirect_uri, code_challenge,
               code_challenge_method, scope, expires_at, used
             ) VALUES (?, ?, ?, ?, ?, 'S256', ?, ?, 0)",
            &[
                SqlVal::from(code_hash),
                SqlVal::from(user.id),
                SqlVal::from(client_id),
                SqlVal::from(redirect_uri.as_str()),
                SqlVal::from(code_challenge),
                SqlVal::from(scope),
                SqlVal::from(expires_at),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    let mut target = redirect_uri;
    let sep = if target.contains('?') { '&' } else { '?' };
    target.push_str(&format!("{sep}code={}", pct_encode(&raw_code)));
    if !state.is_empty() {
        target.push_str(&format!("&state={}", pct_encode(&state)));
    }
    AppResponse::redirect(target)
}

async fn token_exchange(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if resolve_auth_secret(rt).is_none() {
        return AppResponse::error(503, "Authentication secret is not configured");
    }
    let params = parse_form_or_json(req);
    let grant_type = params.get("grant_type").map(String::as_str).unwrap_or("");
    let now_s = now_unix_s(rt);
    let now_iso = now_iso_utc(rt);

    match grant_type {
        "authorization_code" => {
            let code = params.get("code").map(String::as_str).unwrap_or("");
            let redirect_uri = params.get("redirect_uri").map(String::as_str).unwrap_or("");
            let client_id = params.get("client_id").map(String::as_str).unwrap_or("");
            let code_verifier = params
                .get("code_verifier")
                .map(String::as_str)
                .unwrap_or("");
            if code.is_empty()
                || redirect_uri.is_empty()
                || client_id.is_empty()
                || code_verifier.is_empty()
            {
                return oauth_error(
                    400,
                    "invalid_request",
                    "Missing required authorization_code parameters",
                );
            }
            if !is_valid_code_verifier(code_verifier) {
                return oauth_error(
                    400,
                    "invalid_request",
                    "code_verifier must be 43..128 unreserved characters",
                );
            }

            let code_hash = paincave_core::crypto::sha256_hex(code.as_bytes());
            let row = match rt
                .db_first(
                    "SELECT user_id, client_id, redirect_uri, code_challenge, scope, expires_at, used
                     FROM mcp_oauth_codes WHERE code_hash = ?",
                    &[SqlVal::from(code_hash.as_str())],
                )
                .await
            {
                Ok(Some(row)) => row,
                Ok(None) => {
                    return oauth_error(400, "invalid_grant", "Invalid authorization code");
                }
                Err(e) => return AppResponse::error(500, e),
            };

            if row_i64(&row, "used") != 0 || row_i64(&row, "expires_at") < now_s {
                return oauth_error(
                    400,
                    "invalid_grant",
                    "Authorization code expired or already used",
                );
            }
            if row_str(&row, "client_id") != client_id
                || row_str(&row, "redirect_uri") != redirect_uri
            {
                return oauth_error(400, "invalid_grant", "Mismatched client_id or redirect_uri");
            }
            if row_str(&row, "scope") != "mcp:tools" {
                return oauth_error(400, "invalid_grant", "Unsupported authorization scope");
            }

            let challenge = row_str(&row, "code_challenge");
            let computed_challenge =
                paincave_core::crypto::sha256_base64url(code_verifier.as_bytes());
            if !paincave_core::crypto::timing_safe_compare(&computed_challenge, &challenge) {
                return oauth_error(400, "invalid_grant", "PKCE code_verifier mismatch");
            }

            let consumed = rt
                .db_run(
                    "UPDATE mcp_oauth_codes SET used = 1 WHERE code_hash = ? AND used = 0",
                    &[SqlVal::from(code_hash)],
                )
                .await;
            if !matches!(consumed, Ok(meta) if meta.changes == 1) {
                return oauth_error(400, "invalid_grant", "Authorization code already used");
            }

            issue_token_pair(
                rt,
                &row_str(&row, "user_id"),
                client_id,
                &row_str(&row, "scope"),
                now_s,
                &now_iso,
            )
            .await
        }
        "refresh_token" => {
            let raw_refresh = params
                .get("refresh_token")
                .map(String::as_str)
                .unwrap_or("");
            let client_id = params.get("client_id").map(String::as_str).unwrap_or("");
            if raw_refresh.is_empty() || client_id.is_empty() {
                return oauth_error(400, "invalid_request", "Missing refresh_token or client_id");
            }
            let refresh_hash = paincave_core::crypto::sha256_hex(raw_refresh.as_bytes());
            let row = match rt
                .db_first(
                    "SELECT token_hash, user_id, client_id, scope, refresh_expires_at, revoked
                     FROM mcp_oauth_tokens WHERE refresh_token_hash = ?",
                    &[SqlVal::from(refresh_hash.as_str())],
                )
                .await
            {
                Ok(Some(row)) => row,
                Ok(None) => return oauth_error(400, "invalid_grant", "Invalid refresh token"),
                Err(e) => return AppResponse::error(500, e),
            };

            let family_user_id = row_str(&row, "user_id");
            let family_client_id = row_str(&row, "client_id");
            if row_i64(&row, "revoked") != 0 {
                let _ = revoke_oauth_family(rt, &family_user_id, &family_client_id).await;
                return oauth_error(400, "invalid_grant", "Refresh token replay detected");
            }
            if row_opt_i64(&row, "refresh_expires_at").unwrap_or(0) < now_s
                || family_client_id != client_id
                || row_str(&row, "scope") != "mcp:tools"
            {
                return oauth_error(
                    400,
                    "invalid_grant",
                    "Refresh token expired, revoked, or mismatched",
                );
            }

            let old_hash = row_str(&row, "token_hash");
            let revoked = rt
                .db_run(
                    "UPDATE mcp_oauth_tokens SET revoked = 1 WHERE token_hash = ? AND revoked = 0",
                    &[SqlVal::from(old_hash)],
                )
                .await;
            if !matches!(revoked, Ok(meta) if meta.changes == 1) {
                let _ = revoke_oauth_family(rt, &family_user_id, &family_client_id).await;
                return oauth_error(400, "invalid_grant", "Refresh token replay detected");
            }

            issue_token_pair(
                rt,
                &row_str(&row, "user_id"),
                client_id,
                &row_str(&row, "scope"),
                now_s,
                &now_iso,
            )
            .await
        }
        _ => oauth_error(
            400,
            "unsupported_grant_type",
            "The requested grant_type is not supported",
        ),
    }
}

async fn issue_token_pair(
    rt: &dyn Runtime,
    user_id: &str,
    client_id: &str,
    scope: &str,
    now_s: i64,
    now_iso: &str,
) -> AppResponse {
    let raw_access = format!(
        "pcmcp_{}",
        paincave_core::crypto::generate_secure_token_hex(24)
    );
    let raw_refresh = format!(
        "pcref_{}",
        paincave_core::crypto::generate_secure_token_hex(24)
    );
    let access_hash = paincave_core::crypto::sha256_hex(raw_access.as_bytes());
    let refresh_hash = paincave_core::crypto::sha256_hex(raw_refresh.as_bytes());
    let access_exp = now_s + ACCESS_TOKEN_TTL_SECS;
    let refresh_exp = now_s + REFRESH_TOKEN_TTL_SECS;

    if let Err(e) = rt
        .db_run(
            "INSERT INTO mcp_oauth_tokens (
               token_hash, refresh_token_hash, user_id, client_id, scope,
               expires_at, refresh_expires_at, revoked, created_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?)",
            &[
                SqlVal::from(access_hash),
                SqlVal::from(refresh_hash),
                SqlVal::from(user_id),
                SqlVal::from(client_id),
                SqlVal::from(scope),
                SqlVal::from(access_exp),
                SqlVal::from(refresh_exp),
                SqlVal::from(now_iso),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    AppResponse::json(
        200,
        &json!({
            "access_token": raw_access,
            "token_type": "Bearer",
            "expires_in": ACCESS_TOKEN_TTL_SECS,
            "refresh_token": raw_refresh,
            "scope": scope,
        }),
    )
    .set_header("Cache-Control", "no-store")
    .set_header("Pragma", "no-cache")
}

fn parse_form_or_json(req: &AppRequest) -> HashMap<String, String> {
    if let Ok(serde_json::Value::Object(map)) = req.json::<serde_json::Value>() {
        let mut out = HashMap::new();
        for (k, v) in map {
            if let Some(s) = v.as_str() {
                out.insert(k, s.to_owned());
            }
        }
        return out;
    }
    req.form_urlencoded()
}
