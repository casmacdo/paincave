//! Authentication, Google OAuth, Better Auth compatible session cookies, owner lock,
//! per-user device tokens, and MCP Bearer/OAuth verification.

use std::collections::HashSet;

use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, HttpRequestOut, Runtime, SqlVal, env_non_empty,
    format_iso_utc, now_iso_utc, now_unix_s, pct_decode, pct_encode, resolve_public_origin,
    row_opt_str, row_str,
};

/// Default owner placeholder user ID migrated forward from schema 0001..0004.
pub const DEFAULT_OWNER_USER_ID: &str = "default_owner";

const SESSION_COOKIE_HTTPS: &str = "__Secure-better-auth.session_token";
const SESSION_COOKIE_HTTP: &str = "better-auth.session_token";
const LEGACY_SESSION_COOKIE: &str = "paincave_session";
const GOOGLE_STATE_COOKIE_HTTPS: &str = "__Secure-paincave_oauth_state";
const GOOGLE_STATE_COOKIE_HTTP: &str = "paincave_oauth_state";
const SESSION_TTL_SECS: i64 = 7 * 24 * 3600;
const OAUTH_STATE_TTL_SECS: i64 = 600;
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";
const LOCAL_PREVIEW_USER_ID: &str = "local_preview";
const LOCAL_PREVIEW_EMAIL: &str = "local-preview@localhost";
const LOCAL_PREVIEW_NAME: &str = "Local Preview";

/// How the caller authenticated on the current request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    None,
    Session,
    Bridge,
    Importer,
    Bearer,
    OAuth,
}

/// Resolved caller identity passed down to route and service handlers.
#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user_id: String,
    pub method: AuthMethod,
}

/// Signed-in user details associated with a session cookie.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionUser {
    pub id: String,
    pub email: String,
    pub name: String,
    pub image: Option<String>,
}

/// Errors emitted while creating a user with allowlist / single-owner hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthCreateError {
    BadInput(String),
    Forbidden(String),
    Internal(String),
}

impl AuthCreateError {
    /// Human-readable error message.
    pub fn message(&self) -> &str {
        match self {
            Self::BadInput(m) | Self::Forbidden(m) | Self::Internal(m) => m,
        }
    }
}

/// Resolve Better Auth / session signing secret (`BETTER_AUTH_SECRET` or `SESSION_SIGNING_SECRET`).
/// Fails closed (`None`) if unset or shorter than 16 characters.
pub fn resolve_auth_secret(rt: &dyn Runtime) -> Option<String> {
    env_non_empty(rt, "BETTER_AUTH_SECRET")
        .or_else(|| env_non_empty(rt, "SESSION_SIGNING_SECRET"))
        .filter(|s| s.len() >= 16)
}

/// Ordered candidate master encryption secrets (`BETTER_AUTH_SECRET`, `SESSION_SIGNING_SECRET`).
pub fn resolve_encryption_secrets(rt: &dyn Runtime) -> Vec<String> {
    let mut secrets = Vec::new();
    for name in ["BETTER_AUTH_SECRET", "SESSION_SIGNING_SECRET"] {
        if let Some(val) = env_non_empty(rt, name)
            && val.len() >= 16
            && !secrets.iter().any(|s| s == &val)
        {
            secrets.push(val);
        }
    }
    secrets
}

/// Encrypt a provider token or credential using a v2 AES-GCM payload bound to owner/provider.
pub fn encrypt_provider_secret(
    rt: &dyn Runtime,
    user_id: &str,
    provider: &str,
    plaintext: &str,
) -> Result<String, String> {
    let secrets = resolve_encryption_secrets(rt);
    let Some(master) = secrets.first() else {
        return Err(
            "Encryption secret (BETTER_AUTH_SECRET / SESSION_SIGNING_SECRET) is not configured"
                .to_owned(),
        );
    };
    let aad = paincave_core::crypto::secret_aad(user_id, provider);
    paincave_core::crypto::encrypt_secret_v2(plaintext, master, &aad)
        .map_err(|e| format!("Failed to encrypt provider secret: {e}"))
}

/// Decrypt a stored provider secret, rejecting unknown encrypted formats and authenticating v2 AAD.
pub fn decrypt_provider_secret(
    rt: &dyn Runtime,
    user_id: &str,
    provider: &str,
    stored: &str,
) -> Result<String, String> {
    let secrets = resolve_encryption_secrets(rt);
    if !stored.starts_with("enc:") {
        return Ok(stored.to_owned());
    }
    if !stored.starts_with("enc:v1:") && !stored.starts_with("enc:v2:") {
        return Err("Unrecognized encrypted provider secret format".to_owned());
    }
    if secrets.is_empty() {
        return Err(
            "Encryption secret (BETTER_AUTH_SECRET / SESSION_SIGNING_SECRET) is not configured"
                .to_owned(),
        );
    }
    let aad = paincave_core::crypto::secret_aad(user_id, provider);
    for secret in &secrets {
        if stored.starts_with("enc:v2:")
            && let Ok(plain) = paincave_core::crypto::decrypt_secret_v2(stored, secret, &aad)
        {
            return Ok(plain);
        }
        if stored.starts_with("enc:v1:")
            && let Ok(plain) = paincave_core::crypto::decrypt_secret(stored, secret)
        {
            return Ok(plain);
        }
    }
    Err("Failed to decrypt provider secret".to_owned())
}

/// Whether Google OAuth credentials + session signing secret are configured.
pub fn is_google_oauth_configured(rt: &dyn Runtime) -> bool {
    resolve_auth_secret(rt).is_some()
        && env_non_empty(rt, "GOOGLE_CLIENT_ID").is_some()
        && env_non_empty(rt, "GOOGLE_CLIENT_SECRET").is_some()
}

/// Parse normalized lowercased allowlist emails from `ALLOWED_USER_EMAILS` and `ALLOWED_OWNER_EMAIL`.
pub fn parse_allowed_user_emails(rt: &dyn Runtime) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for var_name in ["ALLOWED_USER_EMAILS", "ALLOWED_OWNER_EMAIL"] {
        if let Some(raw) = env_non_empty(rt, var_name) {
            for part in raw.split(',') {
                let norm = part.trim().to_ascii_lowercase();
                if norm.contains('@') && seen.insert(norm.clone()) {
                    out.push(norm);
                }
            }
        }
    }
    out
}

/// Constant-time string comparison backing device tokens, cookies, and OAuth secrets.
pub fn timing_safe_compare(provided: &str, expected: &str) -> bool {
    paincave_core::crypto::timing_safe_compare(provided, expected)
}

/// Sign a Better Auth `session.token` into `<token>.<base64_hmac_sha256>`.
pub fn sign_session_cookie_value(token: &str, secret: &str) -> String {
    let sig = paincave_core::crypto::hmac_sha256_base64(secret, token);
    format!("{token}.{sig}")
}

/// Verify and unwrap a Better Auth signed cookie value (raw or URL-encoded).
pub fn verify_session_cookie_value(cookie_val: &str, secret: &str) -> Option<String> {
    let decoded = pct_decode(cookie_val);
    let (token, sig) = decoded.rsplit_once('.')?;
    if token.is_empty() || sig.is_empty() {
        return None;
    }
    let expected = paincave_core::crypto::hmac_sha256_base64(secret, token);
    if timing_safe_compare(sig, &expected) {
        Some(token.to_owned())
    } else {
        None
    }
}

/// Look up the earliest registered `user.id`, falling back to `'default_owner'`.
pub async fn resolve_primary_owner_user_id(rt: &dyn Runtime) -> Result<String, String> {
    let row = rt
        .db_first(
            "SELECT id FROM user ORDER BY createdAt ASC, id ASC LIMIT 1",
            &[],
        )
        .await?;
    Ok(row
        .and_then(|r| row_opt_str(&r, "id"))
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| DEFAULT_OWNER_USER_ID.to_owned()))
}

/// Ensure an `athlete_profile` row exists for `user_id`, returning whether indoor trainer defaults on.
pub async fn ensure_athlete_profile(
    rt: &dyn Runtime,
    user_id: &str,
    display_name: &str,
    default_indoor_trainer: bool,
) -> Result<(), String> {
    let existing = rt
        .db_first(
            "SELECT user_id FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?;
    if existing.is_some() {
        return Ok(());
    }
    let name = if display_name.trim().is_empty() {
        "Athlete"
    } else {
        display_name.trim()
    };
    let sports = if default_indoor_trainer {
        r#"["cycling","strength"]"#
    } else {
        r#"["running","strength"]"#
    };
    let features = if default_indoor_trainer {
        r#"{"indoor_trainer":true}"#
    } else {
        r#"{"indoor_trainer":false}"#
    };
    let now = now_iso_utc(rt);
    rt.db_run(
        "INSERT OR IGNORE INTO athlete_profile
           (user_id, display_name, timezone, units, primary_sports_json, features_json, created_at, updated_at)
         VALUES (?, ?, 'UTC', 'metric', ?, ?, ?, ?)",
        &[
            SqlVal::from(user_id),
            SqlVal::from(name),
            SqlVal::from(sports),
            SqlVal::from(features),
            SqlVal::from(now.as_str()),
            SqlVal::from(now.as_str()),
        ],
    )
    .await?;
    Ok(())
}

/// Adopt all rows belonging to legacy `'default_owner'` into the first registered `user_id`.
pub async fn adopt_default_owner_rows(rt: &dyn Runtime, new_user_id: &str) -> Result<(), String> {
    if new_user_id == DEFAULT_OWNER_USER_ID {
        return Ok(());
    }
    let mut stmts: Vec<(String, Vec<SqlVal>)> = Vec::with_capacity(20);
    for table in [
        "athlete_thresholds",
        "training_blocks",
        "coaching_notes",
        "workouts",
        "rides",
        "planned_sessions",
        "routes",
        "activity_laps",
        "mcp_oauth_codes",
        "mcp_oauth_tokens",
        "oauth_states",
        "user_device_tokens",
    ] {
        stmts.push((
            format!("UPDATE {table} SET user_id = ? WHERE user_id = ?"),
            vec![
                SqlVal::from(new_user_id),
                SqlVal::from(DEFAULT_OWNER_USER_ID),
            ],
        ));
    }
    for pk_table in [
        "athlete_profile",
        "daily_pmc",
        "daily_biometrics",
        "provider_connections",
    ] {
        stmts.push((
            format!("UPDATE OR IGNORE {pk_table} SET user_id = ? WHERE user_id = ?"),
            vec![
                SqlVal::from(new_user_id),
                SqlVal::from(DEFAULT_OWNER_USER_ID),
            ],
        ));
        stmts.push((
            format!("DELETE FROM {pk_table} WHERE user_id = ?"),
            vec![SqlVal::from(DEFAULT_OWNER_USER_ID)],
        ));
    }
    rt.db_batch(stmts).await
}

/// Create a new Better Auth user with allowlist + single-owner lock + first-owner adoption hooks.
pub async fn create_user_with_hooks(
    rt: &dyn Runtime,
    email: &str,
    name: &str,
    image: Option<&str>,
) -> Result<SessionUser, AuthCreateError> {
    let norm_email = email.trim().to_ascii_lowercase();
    if norm_email.is_empty() || !norm_email.contains('@') {
        return Err(AuthCreateError::BadInput(
            "Valid email address is required".to_owned(),
        ));
    }

    let allowed = parse_allowed_user_emails(rt);
    let cnt_row = rt
        .db_first("SELECT COUNT(*) AS cnt FROM user", &[])
        .await
        .map_err(AuthCreateError::Internal)?;
    let existing_users = cnt_row
        .and_then(|r| crate::runtime::row_opt_i64(&r, "cnt"))
        .unwrap_or(0);

    if !allowed.is_empty() {
        if !allowed.iter().any(|a| a == &norm_email) {
            return Err(AuthCreateError::Forbidden(
                "Signups are restricted to invited accounts on this instance.".to_owned(),
            ));
        }
    } else if existing_users >= 1 {
        return Err(AuthCreateError::Forbidden(
            "This PainCave instance already has a registered owner account.".to_owned(),
        ));
    }

    let user_id = paincave_core::crypto::generate_uuid_v4();
    let clean_name = if name.trim().is_empty() {
        norm_email.split('@').next().unwrap_or("Athlete").to_owned()
    } else {
        name.trim().to_owned()
    };
    let now = now_iso_utc(rt);

    rt.db_run(
        "INSERT INTO user (id, name, email, emailVerified, image, createdAt, updatedAt)
         VALUES (?, ?, ?, 1, ?, ?, ?)",
        &[
            SqlVal::from(user_id.as_str()),
            SqlVal::from(clean_name.as_str()),
            SqlVal::from(norm_email.as_str()),
            SqlVal::from(image),
            SqlVal::from(now.as_str()),
            SqlVal::from(now.as_str()),
        ],
    )
    .await
    .map_err(|e| {
        if e.contains("UNIQUE") {
            AuthCreateError::Forbidden("An account with this email already exists.".to_owned())
        } else {
            AuthCreateError::Internal(e)
        }
    })?;

    let is_first_user = existing_users == 0;
    if is_first_user {
        adopt_default_owner_rows(rt, &user_id)
            .await
            .map_err(AuthCreateError::Internal)?;
        ensure_athlete_profile(rt, &user_id, &clean_name, true)
            .await
            .map_err(AuthCreateError::Internal)?;
    } else {
        ensure_athlete_profile(rt, &user_id, &clean_name, false)
            .await
            .map_err(AuthCreateError::Internal)?;
    }

    Ok(SessionUser {
        id: user_id,
        email: norm_email,
        name: clean_name,
        image: image.map(ToOwned::to_owned),
    })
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
    Ok(Some((user, token)))
}

fn parse_flexible_utc(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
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
            "SELECT token_hash, user_id, scope FROM user_device_tokens WHERE token_hash = ?",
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
    match get_better_auth_session_user(rt, req).await {
        Ok(Some((user, _))) => Ok(AuthContext {
            user_id: user.id,
            method: AuthMethod::Session,
        }),
        Ok(None) => Err(AppResponse::error(401, "Unauthorized")),
        Err(_) => Err(AppResponse::error(500, "Failed to verify session")),
    }
}

/// Allow either `X-Bridge-Token` (per-user device token or static env fallback) or a UI session.
pub async fn require_bridge_or_ui_auth(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<AuthContext, AppResponse> {
    if let Some(bridge_tok) = req.header("X-Bridge-Token") {
        let tok = bridge_tok.trim();
        if let Ok(Some(uid)) = lookup_device_token_user(rt, tok, &["bridge"]).await {
            return Ok(AuthContext {
                user_id: uid,
                method: AuthMethod::Bridge,
            });
        }
        let Some(expected) = env_non_empty(rt, "BRIDGE_DEVICE_TOKEN").filter(|s| s.len() >= 16)
        else {
            return Err(AppResponse::error(
                503,
                "Bridge device authentication is not configured",
            ));
        };
        if !timing_safe_compare(tok, &expected) {
            return Err(AppResponse::error(401, "Invalid bridge device token"));
        }
        let uid = resolve_primary_owner_user_id(rt)
            .await
            .map_err(|_| AppResponse::error(500, "Failed to resolve primary owner"))?;
        return Ok(AuthContext {
            user_id: uid,
            method: AuthMethod::Bridge,
        });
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
        .or_else(|| {
            req.header("Authorization").and_then(|h| {
                h.strip_prefix("Bearer ")
                    .or_else(|| h.strip_prefix("bearer "))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            })
        });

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

    let Some(auth_hdr) = req.header("Authorization") else {
        return Err(unauth());
    };
    let Some(token) = auth_hdr
        .strip_prefix("Bearer ")
        .or_else(|| auth_hdr.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Err(unauth());
    };

    if let Some(expected) = static_mcp.as_deref()
        && timing_safe_compare(token, expected)
    {
        let uid = resolve_primary_owner_user_id(rt)
            .await
            .map_err(|_| AppResponse::error(500, "Failed to resolve primary owner"))?;
        return Ok(AuthContext {
            user_id: uid,
            method: AuthMethod::Bearer,
        });
    }

    if let Ok(Some(uid)) = lookup_device_token_user(rt, token, &["mcp"]).await {
        return Ok(AuthContext {
            user_id: uid,
            method: AuthMethod::Bearer,
        });
    }

    if token.len() >= 16 {
        let token_hash = paincave_core::crypto::sha256_hex(token.as_bytes());
        let now_s = now_unix_s(rt);
        if let Ok(Some(row)) = rt
            .db_first(
                "SELECT user_id FROM mcp_oauth_tokens
                 WHERE token_hash = ? AND revoked = 0 AND expires_at > ?",
                &[SqlVal::from(token_hash), SqlVal::from(now_s)],
            )
            .await
        {
            return Ok(AuthContext {
                user_id: row_str(&row, "user_id"),
                method: AuthMethod::OAuth,
            });
        }
    }

    Err(unauth())
}

// ---------------------------------------------------------------------------
// `/api/auth/*` HTTP Route Handlers
// ---------------------------------------------------------------------------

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

#[derive(Debug, Deserialize)]
struct CreateTokenBody {
    label: String,
    scope: String,
}

/// Dispatch all `/api/auth/*` endpoints.
pub async fn handle_auth_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let path = req.path();
    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/auth/me") | (HttpMethod::Get, "/api/auth/status") => {
            handle_auth_me(rt, req).await
        }
        (HttpMethod::Post, "/api/auth/local-preview") => handle_local_preview_login(rt, req).await,
        (HttpMethod::Post, "/api/auth/logout") | (HttpMethod::Post, "/api/auth/sign-out") => {
            handle_logout(rt, req).await
        }
        (HttpMethod::Get, "/api/auth/get-session") => handle_get_session(rt, req).await,
        (HttpMethod::Post, "/api/auth/sign-in/social") => handle_social_signin(rt, req).await,
        (HttpMethod::Get, "/api/auth/callback/google") => handle_google_callback(rt, req).await,
        (HttpMethod::Post, "/api/auth/login") => AppResponse::error(404, "Not found"),
        (HttpMethod::Post, "/api/auth/sign-in/email") => {
            AppResponse::error(400, "Email and password authentication is disabled")
        }
        (HttpMethod::Get, "/api/auth/tokens") | (HttpMethod::Get, "/api/auth/device-tokens") => {
            handle_list_tokens(rt, req).await
        }
        (HttpMethod::Post, "/api/auth/tokens") | (HttpMethod::Post, "/api/auth/device-tokens") => {
            handle_create_token(rt, req).await
        }
        (HttpMethod::Delete, p)
            if p.starts_with("/api/auth/tokens/") || p.starts_with("/api/auth/device-tokens/") =>
        {
            let hash = p
                .strip_prefix("/api/auth/tokens/")
                .or_else(|| p.strip_prefix("/api/auth/device-tokens/"))
                .unwrap_or("");
            handle_delete_token(rt, req, &pct_decode(hash)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn handle_auth_me(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let secret_opt = resolve_auth_secret(rt);
    let configured = secret_opt.is_some();
    let local_preview = is_local_preview_available(rt, req);
    let allowed = parse_allowed_user_emails(rt);
    let owner_cnt = rt
        .db_first("SELECT COUNT(*) AS cnt FROM user", &[])
        .await
        .ok()
        .flatten()
        .and_then(|r| crate::runtime::row_opt_i64(&r, "cnt"))
        .unwrap_or(0);
    let has_owner = owner_cnt > 0;
    let owner_restricted = !allowed.is_empty();
    let allow_registration = !allowed.is_empty() || !has_owner;

    let session_user = if configured {
        get_better_auth_session_user(rt, req)
            .await
            .ok()
            .flatten()
            .map(|(u, _)| u)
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
    matches!(
        url.host_str(),
        Some("localhost") | Some("127.0.0.1") | Some("::1")
    )
}

fn is_local_preview_available(rt: &dyn Runtime, req: &AppRequest) -> bool {
    is_local_preview_request(rt, req) && resolve_auth_secret(rt).is_some()
}

async fn handle_local_preview_login(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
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

    let session_id = paincave_core::crypto::generate_uuid_v4();
    let session_token = paincave_core::crypto::generate_secure_token_hex(24);
    let expires_at = format_iso_utc(rt.now_utc() + chrono::Duration::seconds(SESSION_TTL_SECS));
    if let Err(e) = rt
        .db_run(
            "INSERT INTO session (id, expiresAt, token, createdAt, updatedAt, userId)
             VALUES (?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(session_id),
                SqlVal::from(expires_at),
                SqlVal::from(session_token.as_str()),
                SqlVal::from(now.as_str()),
                SqlVal::from(now.as_str()),
                SqlVal::from(user_id.as_str()),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    let signed_cookie_val = pct_encode(&sign_session_cookie_value(&session_token, &secret));
    let is_https = is_https_request(rt, req);
    let cookie_name = if is_https {
        SESSION_COOKIE_HTTPS
    } else {
        SESSION_COOKIE_HTTP
    };
    let secure_attr = if is_https { "; Secure" } else { "" };
    let set_cookie = format!(
        "{cookie_name}={signed_cookie_val}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECS}{secure_attr}"
    );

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

async fn handle_get_session(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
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

async fn handle_logout(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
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

async fn handle_social_signin(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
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

async fn handle_google_callback(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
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

    let existing = rt
        .db_first(
            "SELECT id, email, name, image FROM user WHERE lower(email) = ?",
            &[SqlVal::from(norm_email.as_str())],
        )
        .await
        .ok()
        .flatten();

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

    // Issue Better Auth session
    let session_id = paincave_core::crypto::generate_uuid_v4();
    let session_token = paincave_core::crypto::generate_secure_token_hex(24);
    let expires_at = format_iso_utc(rt.now_utc() + chrono::Duration::seconds(SESSION_TTL_SECS));
    if let Err(e) = rt
        .db_run(
            "INSERT INTO session (id, expiresAt, token, createdAt, updatedAt, userId)
             VALUES (?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(session_id),
                SqlVal::from(expires_at),
                SqlVal::from(session_token.as_str()),
                SqlVal::from(now_str.as_str()),
                SqlVal::from(now_str),
                SqlVal::from(user.id),
            ],
        )
        .await
    {
        return with_cleared_google_state_cookie(AppResponse::error(500, e), rt, req);
    }

    let signed_cookie_val = pct_encode(&sign_session_cookie_value(&session_token, &secret));
    let cookie_name = if is_https {
        SESSION_COOKIE_HTTPS
    } else {
        SESSION_COOKIE_HTTP
    };
    let secure_attr = if is_https { "; Secure" } else { "" };
    let set_cookie = format!(
        "{cookie_name}={signed_cookie_val}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECS}{secure_attr}"
    );

    with_cleared_google_state_cookie(
        AppResponse::redirect(payload.callback_url).append_header("Set-Cookie", set_cookie),
        rt,
        req,
    )
}

async fn handle_list_tokens(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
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

async fn handle_create_token(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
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

async fn handle_delete_token(rt: &dyn Runtime, req: &AppRequest, hash: &str) -> AppResponse {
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

#[cfg(test)]
mod tests {
    use super::{append_error_query, clear_cookie_header, sanitize_relative_redirect};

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
