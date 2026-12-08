//! Better Auth compatible session cookies, CSRF origin guards, local preview, and logout.

use chrono::DateTime;
use serde_json::{Value, json};
use url::Url;

use crate::auth::secrets::{
    is_google_oauth_configured, parse_allowed_user_emails, resolve_auth_secret, timing_safe_compare,
};
use crate::auth::users::{adopt_default_owner_rows, ensure_athlete_profile};
use crate::auth::{AuthContext, AuthMethod, SessionUser};
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, env_non_empty, format_iso_utc,
    now_iso_utc, pct_decode, pct_encode, resolve_public_origin, row_opt_i64, row_opt_str, row_str,
};

pub(crate) const SESSION_COOKIE_HTTPS: &str = "__Secure-better-auth.session_token";
pub(crate) const SESSION_COOKIE_HTTP: &str = "better-auth.session_token";
const LEGACY_SESSION_COOKIE: &str = "paincave_session";
pub(crate) const SESSION_TTL_SECS: i64 = 7 * 24 * 3600;
const LOCAL_PREVIEW_USER_ID: &str = "local_preview";
const LOCAL_PREVIEW_EMAIL: &str = "local-preview@localhost";
const LOCAL_PREVIEW_NAME: &str = "Local Preview";

/// Sign a Better Auth `session.token` into `<token>.<base64_hmac_sha256>`.
pub fn sign_session_cookie_value(token: &str, secret: &str) -> Result<String, String> {
    let sig = paincave_core::crypto::try_hmac_sha256_base64(secret, token)
        .map_err(|e| format!("Failed to sign session cookie: {e}"))?;
    Ok(format!("{token}.{sig}"))
}

/// Verify and unwrap a Better Auth signed cookie value (raw or URL-encoded).
pub fn verify_session_cookie_value(cookie_val: &str, secret: &str) -> Option<String> {
    let decoded = pct_decode(cookie_val);
    let (token, sig) = decoded.rsplit_once('.')?;
    if token.is_empty() || sig.is_empty() {
        return None;
    }
    let expected = paincave_core::crypto::try_hmac_sha256_base64(secret, token).ok()?;
    if timing_safe_compare(sig, &expected) {
        Some(token.to_owned())
    } else {
        None
    }
}

pub(crate) fn parse_flexible_utc(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s.trim()) {
        return Some(dt.with_timezone(&chrono::Utc));
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%d %H:%M:%S") {
        return Some(naive.and_utc());
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%dT%H:%M:%S%.fZ") {
        return Some(naive.and_utc());
    }
    None
}

/// Persist a new Better Auth `session` row and return the formatted `Set-Cookie` header value.
pub(crate) async fn issue_session_cookie(
    rt: &dyn Runtime,
    req: &AppRequest,
    secret: &str,
    user_id: &str,
) -> Result<String, String> {
    let now = now_iso_utc(rt);
    let session_id = paincave_core::crypto::generate_uuid_v4();
    let session_token = paincave_core::crypto::generate_secure_token_hex(24);
    let expires_at = format_iso_utc(rt.now_utc() + chrono::Duration::seconds(SESSION_TTL_SECS));

    rt.db_run(
        "INSERT INTO session (id, expiresAt, token, createdAt, updatedAt, userId)
         VALUES (?, ?, ?, ?, ?, ?)",
        &[
            SqlVal::from(session_id),
            SqlVal::from(expires_at),
            SqlVal::from(session_token.as_str()),
            SqlVal::from(now.as_str()),
            SqlVal::from(now),
            SqlVal::from(user_id),
        ],
    )
    .await?;

    let signed_cookie_val = pct_encode(&sign_session_cookie_value(&session_token, secret)?);
    let is_https = is_https_request(rt, req);
    let cookie_name = if is_https {
        SESSION_COOKIE_HTTPS
    } else {
        SESSION_COOKIE_HTTP
    };
    let secure_attr = if is_https { "; Secure" } else { "" };
    Ok(format!(
        "{cookie_name}={signed_cookie_val}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECS}{secure_attr}"
    ))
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

/// Enforce origin / fetch-metadata CSRF checks on cookie-authenticated state-changing requests.
/// Allows requests where both `Origin` and `Sec-Fetch-Site` are absent (e.g. non-browser clients).
pub(crate) fn verify_cookie_csrf(rt: &dyn Runtime, req: &AppRequest) -> Result<(), AppResponse> {
    if matches!(
        req.method,
        HttpMethod::Get | HttpMethod::Head | HttpMethod::Options
    ) {
        return Ok(());
    }
    if let Some(sfs) = req.header("Sec-Fetch-Site") {
        let sfs_lower = sfs.trim().to_ascii_lowercase();
        if matches!(sfs_lower.as_str(), "cross-site" | "same-site") {
            return Err(AppResponse::error(403, "Cross-site request rejected"));
        }
    }
    if let Some(origin_hdr) = req.header("Origin") {
        let Some(origin) = normalized_http_origin(origin_hdr) else {
            return Err(AppResponse::error(403, "Cross-origin request rejected"));
        };
        let request_matches = normalized_http_origin(&req.origin())
            .is_some_and(|expected| origin.eq_ignore_ascii_case(&expected));
        let public_matches = resolve_public_origin(rt, req)
            .ok()
            .and_then(|o| normalized_http_origin(&o))
            .is_some_and(|expected| origin.eq_ignore_ascii_case(&expected));
        if !request_matches && !public_matches {
            return Err(AppResponse::error(403, "Cross-origin request rejected"));
        }
    }
    Ok(())
}

/// Extract valid signed session user from request cookies (`None` if unauthenticated).
pub async fn get_better_auth_session_user(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<Option<(SessionUser, String)>, String> {
    let Some(secret) = resolve_auth_secret(rt) else {
        return Ok(None);
    };
    let is_https = is_https_request(rt, req);
    let cookie_names: &[&str] = if is_https {
        &[SESSION_COOKIE_HTTPS]
    } else {
        &[SESSION_COOKIE_HTTPS, SESSION_COOKIE_HTTP]
    };
    let mut raw_token: Option<String> = None;
    for cookie_name in cookie_names {
        if let Some(val) = req.cookie(cookie_name)
            && let Some(tok) = verify_session_cookie_value(&val, &secret)
        {
            raw_token = Some(tok);
            break;
        }
    }
    let Some(token) = raw_token else {
        return Ok(None);
    };

    let row = rt
        .db_first(
            "SELECT s.token, s.expiresAt, u.id, u.email, u.name, u.image
             FROM session s
             INNER JOIN user u ON u.id = s.userId
             WHERE s.token = ?",
            &[SqlVal::from(token.as_str())],
        )
        .await?;
    let Some(r) = row else {
        return Ok(None);
    };
    let expires_at = row_str(&r, "expiresAt");
    let now = rt.now_utc();
    let not_expired = parse_flexible_utc(&expires_at)
        .map(|exp| exp > now)
        .unwrap_or(false);
    if !not_expired {
        return Ok(None);
    }
    let user = SessionUser {
        id: row_str(&r, "id"),
        email: row_str(&r, "email"),
        name: row_str(&r, "name"),
        image: row_opt_str(&r, "image"),
    };
    let allowed = parse_allowed_user_emails(rt);
    if !allowed.is_empty()
        && !allowed
            .iter()
            .any(|a| a == &user.email.trim().to_ascii_lowercase())
    {
        return Ok(None);
    }
    Ok(Some((user, token)))
}

/// Require an authenticated browser UI session (`401` if missing/invalid, `503` if secret unset).
pub async fn require_ui_auth(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<AuthContext, AppResponse> {
    if resolve_auth_secret(rt).is_none() {
        return Err(AppResponse::error(
            503,
            "Authentication secret is not configured",
        ));
    }
    verify_cookie_csrf(rt, req)?;
    match get_better_auth_session_user(rt, req).await {
        Ok(Some((user, _))) => Ok(AuthContext {
            user_id: user.id,
            method: AuthMethod::Session,
        }),
        Ok(None) => Err(AppResponse::error(401, "Unauthorized")),
        Err(_) => Err(AppResponse::error(500, "Failed to verify session")),
    }
}

pub(crate) async fn handle_auth_me(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let secret_opt = resolve_auth_secret(rt);
    let configured = secret_opt.is_some();
    let local_preview = is_local_preview_available(rt, req);
    let allowed = parse_allowed_user_emails(rt);
    let owner_cnt = match rt.db_first("SELECT COUNT(*) AS cnt FROM user", &[]).await {
        Ok(row) => row.and_then(|r| row_opt_i64(&r, "cnt")).unwrap_or(0),
        Err(e) => return AppResponse::error(500, e),
    };
    let has_owner = owner_cnt > 0;
    let owner_restricted = !allowed.is_empty();
    let allow_registration = !allowed.is_empty() || !has_owner;

    let session_user = if configured {
        match get_better_auth_session_user(rt, req).await {
            Ok(opt) => opt.map(|(u, _)| u),
            Err(e) => return AppResponse::error(500, e),
        }
    } else {
        None
    };
    let authenticated = session_user.is_some();
    let auth_mode: Option<&str> = if authenticated {
        Some("better_auth")
    } else {
        None
    };

    AppResponse::json(
        200,
        &json!({
            "authenticated": authenticated,
            "configured": configured,
            "auth_mode": auth_mode,
            "user": session_user,
            "has_owner": has_owner,
            "owner_email_restricted": owner_restricted,
            "allow_registration": allow_registration,
            "local_preview": local_preview,
            "providers": {
                "google": is_google_oauth_configured(rt),
            },
        }),
    )
}

fn is_local_preview_request(rt: &dyn Runtime, req: &AppRequest) -> bool {
    let development =
        env_non_empty(rt, "APP_ENV").is_some_and(|value| value.eq_ignore_ascii_case("development"));
    if !development {
        return false;
    }
    let Some(url) = req.parsed_url() else {
        return false;
    };
    url.host_str()
        .map(|h| h.trim_matches(['[', ']']))
        .is_some_and(|h| matches!(h, "localhost" | "127.0.0.1" | "::1"))
}

fn is_local_preview_available(rt: &dyn Runtime, req: &AppRequest) -> bool {
    is_local_preview_request(rt, req) && resolve_auth_secret(rt).is_some()
}

pub(crate) async fn handle_local_preview_login(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if !is_local_preview_request(rt, req) {
        return AppResponse::error(
            403,
            "Local preview sign-in is only available from a local development server",
        );
    }
    let Some(secret) = resolve_auth_secret(rt) else {
        return AppResponse::error(503, "Authentication secret is not configured");
    };

    let now = now_iso_utc(rt);
    let existing = rt
        .db_first(
            "SELECT id, name, email, image FROM user ORDER BY createdAt ASC, id ASC LIMIT 1",
            &[],
        )
        .await;

    let (user_id, name, email) = match existing {
        Ok(Some(row)) => (
            row_opt_str(&row, "id").unwrap_or_default(),
            row_opt_str(&row, "name").unwrap_or_else(|| LOCAL_PREVIEW_NAME.to_owned()),
            row_opt_str(&row, "email").unwrap_or_else(|| LOCAL_PREVIEW_EMAIL.to_owned()),
        ),
        Ok(None) => {
            if let Err(e) = rt
                .db_run(
                    "INSERT INTO user (id, name, email, emailVerified, image, createdAt, updatedAt)
                     VALUES (?, ?, ?, 1, NULL, ?, ?)",
                    &[
                        SqlVal::from(LOCAL_PREVIEW_USER_ID),
                        SqlVal::from(LOCAL_PREVIEW_NAME),
                        SqlVal::from(LOCAL_PREVIEW_EMAIL),
                        SqlVal::from(now.as_str()),
                        SqlVal::from(now.as_str()),
                    ],
                )
                .await
            {
                return AppResponse::error(500, e);
            }
            (
                LOCAL_PREVIEW_USER_ID.to_owned(),
                LOCAL_PREVIEW_NAME.to_owned(),
                LOCAL_PREVIEW_EMAIL.to_owned(),
            )
        }
        Err(e) => return AppResponse::error(500, e),
    };

    if user_id.is_empty() {
        return AppResponse::error(500, "Could not resolve local preview user");
    }
    if let Err(e) = ensure_athlete_profile(rt, &user_id, &name, true).await {
        return AppResponse::error(500, e);
    }
    if let Err(e) = adopt_default_owner_rows(rt, &user_id).await {
        return AppResponse::error(500, e);
    }

    let set_cookie = match issue_session_cookie(rt, req, &secret, &user_id).await {
        Ok(cookie) => cookie,
        Err(e) => return AppResponse::error(500, e),
    };

    AppResponse::json(
        200,
        &json!({
            "ok": true,
            "authenticated": true,
            "user": {
                "id": user_id,
                "name": name,
                "email": email,
            },
        }),
    )
    .append_header("Set-Cookie", set_cookie)
}

pub(crate) async fn handle_get_session(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if resolve_auth_secret(rt).is_none() {
        return AppResponse::error(503, "Authentication secret is not configured");
    }
    match get_better_auth_session_user(rt, req).await {
        Ok(Some((user, _))) => AppResponse::json(
            200,
            &json!({
                "session": { "userId": user.id },
                "user": user,
            }),
        ),
        Ok(None) => AppResponse::json(200, &Value::Null),
        Err(_) => AppResponse::error(500, "Failed to verify session"),
    }
}

pub(crate) async fn handle_logout(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if let Err(resp) = verify_cookie_csrf(rt, req) {
        return resp;
    }
    if let Some(secret) = resolve_auth_secret(rt) {
        for cookie_name in [SESSION_COOKIE_HTTPS, SESSION_COOKIE_HTTP] {
            if let Some(val) = req.cookie(cookie_name)
                && let Some(token) = verify_session_cookie_value(&val, &secret)
            {
                let _ = rt
                    .db_run(
                        "DELETE FROM session WHERE token = ?",
                        &[SqlVal::from(token)],
                    )
                    .await;
            }
        }
    }
    let is_https = is_https_request(rt, req);
    AppResponse::json(200, &json!({ "ok": true, "success": true }))
        .append_header(
            "Set-Cookie",
            clear_cookie_header(SESSION_COOKIE_HTTPS, "/", true),
        )
        .append_header(
            "Set-Cookie",
            clear_cookie_header(SESSION_COOKIE_HTTP, "/", is_https),
        )
        .append_header(
            "Set-Cookie",
            clear_cookie_header(LEGACY_SESSION_COOKIE, "/", is_https),
        )
}

/// True when the request arrived over HTTPS (taking `PUBLIC_APP_URL` into account).
pub fn is_https_request(rt: &dyn Runtime, req: &AppRequest) -> bool {
    if let Ok(origin) = resolve_public_origin(rt, req) {
        return origin.starts_with("https://");
    }
    req.url.starts_with("https://")
}

/// Build an expiring `Set-Cookie` header value clearing `name`.
pub fn clear_cookie_header(name: &str, path: &str, secure: bool) -> String {
    let sec = if secure { "; Secure" } else { "" };
    format!("{name}=; Path={path}; HttpOnly; SameSite=Lax; Max-Age=0{sec}")
}
