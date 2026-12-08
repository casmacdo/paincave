//! Google OAuth 2.0 + PKCE S256 sign-in initiation and callback handlers.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::secrets::{parse_allowed_user_emails, resolve_auth_secret, timing_safe_compare};
use crate::auth::session::{
    clear_cookie_header, is_https_request, issue_session_cookie, parse_flexible_utc,
};
use crate::auth::users::create_user_with_hooks;
use crate::auth::{AuthCreateError, SessionUser};
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, HttpRequestOut, Runtime, SqlVal, env_non_empty,
    format_iso_utc, now_iso_utc, pct_decode, pct_encode, resolve_public_origin, row_opt_str,
    row_str,
};

const GOOGLE_STATE_COOKIE_HTTPS: &str = "__Secure-paincave_oauth_state";
const GOOGLE_STATE_COOKIE_HTTP: &str = "paincave_oauth_state";
const OAUTH_STATE_TTL_SECS: i64 = 600;
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";

#[derive(Debug, Deserialize)]
struct SocialSignInBody {
    provider: String,
    #[serde(rename = "callbackURL")]
    callback_url: Option<String>,
    #[serde(rename = "errorCallbackURL")]
    error_callback_url: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct OAuthVerificationPayload {
    callback_url: String,
    error_callback_url: String,
    code_verifier: String,
}

pub(crate) async fn handle_social_signin(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if resolve_auth_secret(rt).is_none() {
        return AppResponse::error(503, "Authentication secret is not configured");
    }
    let body: SocialSignInBody = match req.json() {
        Ok(b) => b,
        Err(msg) => return AppResponse::error(400, msg),
    };
    if !body.provider.eq_ignore_ascii_case("google") {
        return AppResponse::error(400, "Only Google OAuth is supported");
    }
    let Some(client_id) = env_non_empty(rt, "GOOGLE_CLIENT_ID") else {
        return AppResponse::error(503, "Google OAuth client is not configured");
    };
    if env_non_empty(rt, "GOOGLE_CLIENT_SECRET").is_none() {
        return AppResponse::error(503, "Google OAuth secret is not configured");
    }

    let base_url = match resolve_public_origin(rt, req) {
        Ok(u) => u,
        Err(msg) => return AppResponse::error(500, msg),
    };
    let redirect_uri = format!("{base_url}/api/auth/callback/google");
    let state = paincave_core::crypto::generate_secure_token_hex(16);
    let code_verifier = paincave_core::crypto::generate_secure_token_hex(32);
    let challenge = paincave_core::crypto::sha256_base64url(code_verifier.as_bytes());
    let callback_url = sanitize_relative_redirect(body.callback_url.as_deref());
    let error_callback_url = sanitize_relative_redirect(body.error_callback_url.as_deref());

    let payload = OAuthVerificationPayload {
        callback_url,
        error_callback_url,
        code_verifier,
    };
    let payload_json = serde_json::to_string(&payload).unwrap_or_default();
    let now = rt.now_utc();
    let expires_at = now + chrono::Duration::seconds(OAUTH_STATE_TTL_SECS);
    let verif_id = paincave_core::crypto::generate_uuid_v4();
    let ident = format!("google-oauth-state:{state}");

    if let Err(e) = rt
        .db_run(
            "INSERT INTO verification (id, identifier, value, expiresAt, createdAt, updatedAt)
             VALUES (?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(verif_id),
                SqlVal::from(ident),
                SqlVal::from(payload_json),
                SqlVal::from(format_iso_utc(expires_at)),
                SqlVal::from(format_iso_utc(now)),
                SqlVal::from(format_iso_utc(now)),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    let auth_url = format!(
        "{GOOGLE_AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}&code_challenge={}&code_challenge_method=S256&prompt=select_account",
        pct_encode(&client_id),
        pct_encode(&redirect_uri),
        pct_encode("openid email profile"),
        pct_encode(&state),
        pct_encode(&challenge),
    );

    let is_https = is_https_request(rt, req);
    let state_cookie_name = if is_https {
        GOOGLE_STATE_COOKIE_HTTPS
    } else {
        GOOGLE_STATE_COOKIE_HTTP
    };
    let secure_attr = if is_https { "; Secure" } else { "" };
    let state_cookie = format!(
        "{state_cookie_name}={}; Path=/api/auth/callback/google; HttpOnly; SameSite=Lax; Max-Age={OAUTH_STATE_TTL_SECS}{secure_attr}",
        pct_encode(&state),
    );

    AppResponse::json(200, &json!({ "url": auth_url, "redirect": true }))
        .append_header("Set-Cookie", state_cookie)
}

fn with_cleared_google_state_cookie(
    resp: AppResponse,
    rt: &dyn Runtime,
    req: &AppRequest,
) -> AppResponse {
    let is_https = is_https_request(rt, req);
    resp.append_header(
        "Set-Cookie",
        clear_cookie_header(GOOGLE_STATE_COOKIE_HTTPS, "/api/auth/callback/google", true),
    )
    .append_header(
        "Set-Cookie",
        clear_cookie_header(
            GOOGLE_STATE_COOKIE_HTTP,
            "/api/auth/callback/google",
            is_https,
        ),
    )
}

pub(crate) async fn handle_google_callback(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let Some(secret) = resolve_auth_secret(rt) else {
        return with_cleared_google_state_cookie(
            AppResponse::error(503, "Authentication secret is not configured"),
            rt,
            req,
        );
    };
    let Some(client_id) = env_non_empty(rt, "GOOGLE_CLIENT_ID") else {
        return with_cleared_google_state_cookie(
            AppResponse::error(503, "Google OAuth is not configured"),
            rt,
            req,
        );
    };
    let Some(client_secret) = env_non_empty(rt, "GOOGLE_CLIENT_SECRET") else {
        return with_cleared_google_state_cookie(
            AppResponse::error(503, "Google OAuth is not configured"),
            rt,
            req,
        );
    };

    let state = req.query_param("state").unwrap_or_default();
    let code = req.query_param("code").unwrap_or_default();
    let oauth_err = req.query_param("error");

    if state.is_empty() {
        return with_cleared_google_state_cookie(
            AppResponse::error(400, "Missing OAuth state"),
            rt,
            req,
        );
    }

    let is_https = is_https_request(rt, req);
    let cookie_state = if is_https {
        req.cookie(GOOGLE_STATE_COOKIE_HTTPS)
    } else {
        req.cookie(GOOGLE_STATE_COOKIE_HTTP)
            .or_else(|| req.cookie(GOOGLE_STATE_COOKIE_HTTPS))
    }
    .map(|v| pct_decode(&v))
    .unwrap_or_default();
    if !timing_safe_compare(&cookie_state, &state) {
        return with_cleared_google_state_cookie(
            AppResponse::error(400, "Missing or mismatched OAuth state cookie"),
            rt,
            req,
        );
    }

    let ident = format!("google-oauth-state:{state}");
    let row = match rt
        .db_first(
            "SELECT id, value, expiresAt FROM verification WHERE identifier = ?",
            &[SqlVal::from(ident.as_str())],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return with_cleared_google_state_cookie(
                AppResponse::error(400, "Invalid or expired OAuth state"),
                rt,
                req,
            );
        }
        Err(e) => return with_cleared_google_state_cookie(AppResponse::error(500, e), rt, req),
    };
    let verif_id = row_str(&row, "id");
    let deleted = rt
        .db_run(
            "DELETE FROM verification WHERE id = ?",
            &[SqlVal::from(verif_id)],
        )
        .await;
    if !matches!(deleted, Ok(meta) if meta.changes == 1) {
        return with_cleared_google_state_cookie(
            AppResponse::error(400, "Invalid or already consumed OAuth state"),
            rt,
            req,
        );
    }

    let expires_at = row_str(&row, "expiresAt");
    let not_expired = parse_flexible_utc(&expires_at)
        .map(|exp| exp > rt.now_utc())
        .unwrap_or(false);
    if !not_expired {
        return with_cleared_google_state_cookie(
            AppResponse::error(400, "OAuth state expired"),
            rt,
            req,
        );
    }

    let payload: OAuthVerificationPayload = match serde_json::from_str(&row_str(&row, "value")) {
        Ok(p) => p,
        Err(_) => {
            return with_cleared_google_state_cookie(
                AppResponse::error(400, "Corrupt OAuth verification state"),
                rt,
                req,
            );
        }
    };

    if let Some(err_code) = oauth_err {
        return with_cleared_google_state_cookie(
            AppResponse::redirect(append_error_query(&payload.error_callback_url, &err_code)),
            rt,
            req,
        );
    }
    if code.is_empty() {
        return with_cleared_google_state_cookie(
            AppResponse::redirect(append_error_query(
                &payload.error_callback_url,
                "missing_code",
            )),
            rt,
            req,
        );
    }

    let base_url = match resolve_public_origin(rt, req) {
        Ok(u) => u,
        Err(msg) => return with_cleared_google_state_cookie(AppResponse::error(500, msg), rt, req),
    };
    let redirect_uri = format!("{base_url}/api/auth/callback/google");

    let form_body = format!(
        "code={}&client_id={}&client_secret={}&redirect_uri={}&grant_type=authorization_code&code_verifier={}",
        pct_encode(&code),
        pct_encode(&client_id),
        pct_encode(&client_secret),
        pct_encode(&redirect_uri),
        pct_encode(&payload.code_verifier),
    );
    let token_resp = match rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Post,
            url: GOOGLE_TOKEN_URL.to_owned(),
            headers: vec![(
                "Content-Type".to_owned(),
                "application/x-www-form-urlencoded".to_owned(),
            )],
            body: Some(form_body.into_bytes()),
        })
        .await
    {
        Ok(r) if r.is_ok() => r,
        _ => {
            return with_cleared_google_state_cookie(
                AppResponse::redirect(append_error_query(
                    &payload.error_callback_url,
                    "oauth_token_exchange_failed",
                )),
                rt,
                req,
            );
        }
    };

    #[derive(Deserialize)]
    struct GoogleTokenJson {
        access_token: String,
        #[allow(dead_code)]
        refresh_token: Option<String>,
        #[allow(dead_code)]
        id_token: Option<String>,
        scope: Option<String>,
    }
    #[derive(Deserialize)]
    struct GoogleUserInfo {
        sub: String,
        email: String,
        email_verified: Option<bool>,
        name: Option<String>,
        picture: Option<String>,
    }

    let token_json: GoogleTokenJson = match token_resp.json() {
        Ok(t) => t,
        Err(_) => {
            return with_cleared_google_state_cookie(
                AppResponse::redirect(append_error_query(
                    &payload.error_callback_url,
                    "invalid_token_response",
                )),
                rt,
                req,
            );
        }
    };

    let userinfo_resp = match rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Get,
            url: GOOGLE_USERINFO_URL.to_owned(),
            headers: vec![(
                "Authorization".to_owned(),
                format!("Bearer {}", token_json.access_token),
            )],
            body: None,
        })
        .await
    {
        Ok(r) if r.is_ok() => r,
        _ => {
            return with_cleared_google_state_cookie(
                AppResponse::redirect(append_error_query(
                    &payload.error_callback_url,
                    "userinfo_failed",
                )),
                rt,
                req,
            );
        }
    };
    let info: GoogleUserInfo = match userinfo_resp.json() {
        Ok(u) => u,
        Err(_) => {
            return with_cleared_google_state_cookie(
                AppResponse::redirect(append_error_query(
                    &payload.error_callback_url,
                    "invalid_userinfo",
                )),
                rt,
                req,
            );
        }
    };
    if info.email_verified != Some(true) {
        return with_cleared_google_state_cookie(
            AppResponse::redirect(append_error_query(
                &payload.error_callback_url,
                "email_not_verified",
            )),
            rt,
            req,
        );
    }

    let norm_email = info.email.trim().to_ascii_lowercase();
    let allowed = parse_allowed_user_emails(rt);
    if !allowed.is_empty() && !allowed.iter().any(|a| a == &norm_email) {
        return with_cleared_google_state_cookie(
            AppResponse::redirect(append_error_query(
                &payload.error_callback_url,
                "access_denied",
            )),
            rt,
            req,
        );
    }

    let existing = match rt
        .db_first(
            "SELECT id, email, name, image FROM user WHERE lower(email) = ?",
            &[SqlVal::from(norm_email.as_str())],
        )
        .await
    {
        Ok(row) => row,
        Err(e) => return with_cleared_google_state_cookie(AppResponse::error(500, e), rt, req),
    };

    let now_str = now_iso_utc(rt);
    let user = if let Some(u) = existing {
        let uid = row_str(&u, "id");
        let name = info
            .name
            .as_deref()
            .unwrap_or(&row_str(&u, "name"))
            .to_owned();
        let img = info.picture.or_else(|| row_opt_str(&u, "image"));
        let _ = rt
            .db_run(
                "UPDATE user SET name = ?, image = ?, updatedAt = ? WHERE id = ?",
                &[
                    SqlVal::from(name.as_str()),
                    SqlVal::from(img.as_deref()),
                    SqlVal::from(now_str.as_str()),
                    SqlVal::from(uid.as_str()),
                ],
            )
            .await;
        SessionUser {
            id: uid,
            email: norm_email.clone(),
            name,
            image: img,
        }
    } else {
        match create_user_with_hooks(
            rt,
            &norm_email,
            info.name.as_deref().unwrap_or(""),
            info.picture.as_deref(),
        )
        .await
        {
            Ok(u) => u,
            Err(AuthCreateError::Internal(e)) => {
                rt.log_json(
                    "error",
                    "google oauth user creation failed",
                    json!({ "detail": e }),
                );
                return with_cleared_google_state_cookie(
                    AppResponse::redirect(append_error_query(
                        &payload.error_callback_url,
                        "internal_error",
                    )),
                    rt,
                    req,
                );
            }
            Err(err) => {
                return with_cleared_google_state_cookie(
                    AppResponse::redirect(append_error_query(
                        &payload.error_callback_url,
                        err.message(),
                    )),
                    rt,
                    req,
                );
            }
        }
    };

    // Link / update Google OAuth account row (do not persist unused Google tokens)
    let _ = rt
        .db_run(
            "DELETE FROM account WHERE userId = ? AND providerId = 'google'",
            &[SqlVal::from(user.id.as_str())],
        )
        .await;
    let account_id = paincave_core::crypto::generate_uuid_v4();
    let _ = rt
        .db_run(
            "INSERT INTO account
               (id, accountId, providerId, userId, accessToken, refreshToken, idToken, scope, createdAt, updatedAt)
             VALUES (?, ?, 'google', ?, NULL, NULL, NULL, ?, ?, ?)",
            &[
                SqlVal::from(account_id),
                SqlVal::from(info.sub),
                SqlVal::from(user.id.as_str()),
                SqlVal::from(token_json.scope),
                SqlVal::from(now_str.as_str()),
                SqlVal::from(now_str.as_str()),
            ],
        )
        .await;

    let set_cookie = match issue_session_cookie(rt, req, &secret, &user.id).await {
        Ok(cookie) => cookie,
        Err(e) => return with_cleared_google_state_cookie(AppResponse::error(500, e), rt, req),
    };

    with_cleared_google_state_cookie(
        AppResponse::redirect(payload.callback_url).append_header("Set-Cookie", set_cookie),
        rt,
        req,
    )
}

fn sanitize_relative_redirect(raw: Option<&str>) -> String {
    match raw {
        Some(s)
            if s.starts_with('/')
                && !s.starts_with("//")
                && !s.contains('\\')
                && !s.bytes().any(|b| b < 0x20 || b == 0x7f) =>
        {
            s.to_owned()
        }
        _ => "/".to_owned(),
    }
}

fn append_error_query(target: &str, err_code: &str) -> String {
    let (before_hash, hash_opt) = match target.split_once('#') {
        Some((before, frag)) => (before, Some(frag)),
        None => (target, None),
    };
    let sep = if before_hash.contains('?') { '&' } else { '?' };
    match hash_opt {
        Some(frag) => format!("{before_hash}{sep}error={}#{frag}", pct_encode(err_code)),
        None => format!("{before_hash}{sep}error={}", pct_encode(err_code)),
    }
}

#[cfg(test)]
mod tests {
    use super::{append_error_query, sanitize_relative_redirect};
    use crate::auth::clear_cookie_header;

    #[test]
    fn cleared_oauth_cookies_use_callback_paths() {
        assert!(
            clear_cookie_header(
                "__Secure-paincave_oauth_state",
                "/api/auth/callback/google",
                true,
            )
            .contains("Path=/api/auth/callback/google")
        );
        assert!(
            clear_cookie_header(
                "__Secure-paincave_strava_state",
                "/api/strava/callback",
                true,
            )
            .contains("Path=/api/strava/callback")
        );
    }

    #[test]
    fn sanitize_relative_redirect_blocks_open_redirects_and_control_chars() {
        assert_eq!(sanitize_relative_redirect(Some("/settings")), "/settings");
        assert_eq!(sanitize_relative_redirect(Some("//evil.com")), "/");
        assert_eq!(sanitize_relative_redirect(Some("/\\evil.com")), "/");
        assert_eq!(sanitize_relative_redirect(Some("https://evil.com")), "/");
        assert_eq!(
            sanitize_relative_redirect(Some("/ok\r\nSet-Cookie: a=1")),
            "/"
        );
        assert_eq!(sanitize_relative_redirect(None), "/");
    }

    #[test]
    fn append_error_query_preserves_fragments_and_existing_params() {
        assert_eq!(
            append_error_query("/", "access_denied"),
            "/?error=access_denied"
        );
        assert_eq!(
            append_error_query("/#settings", "access_denied"),
            "/?error=access_denied#settings"
        );
        assert_eq!(
            append_error_query("/oauth/authorize?client_id=1", "missing_code"),
            "/oauth/authorize?client_id=1&error=missing_code"
        );
        assert_eq!(
            append_error_query("/oauth/authorize?client_id=1#top", "invalid_userinfo"),
            "/oauth/authorize?client_id=1&error=invalid_userinfo#top"
        );
    }
}
