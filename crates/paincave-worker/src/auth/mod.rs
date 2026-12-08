//! Authentication, Google OAuth, Better Auth compatible session cookies, owner lock,
//! per-user device tokens, and MCP Bearer/OAuth verification.

pub mod device_tokens;
pub mod google_oauth;
pub mod secrets;
pub mod session;
pub mod users;

pub use device_tokens::{require_bridge_or_ui_auth, require_importer_or_ui_auth, verify_mcp_auth};
pub use secrets::{
    decrypt_provider_secret, encrypt_provider_secret, is_google_oauth_configured,
    parse_allowed_user_emails, resolve_auth_secret, resolve_encryption_secrets,
    timing_safe_compare,
};
pub use session::{
    clear_cookie_header, get_better_auth_session_user, is_https_request, require_ui_auth,
    sign_session_cookie_value, verify_session_cookie_value,
};
pub use users::{
    DEFAULT_OWNER_USER_ID, adopt_default_owner_rows, create_user_with_hooks,
    ensure_athlete_profile, resolve_primary_owner_user_id,
};

use serde::{Deserialize, Serialize};

use crate::runtime::{AppRequest, AppResponse, HttpMethod, Runtime, pct_decode};

/// How the caller authenticated on the current request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    Session,
    Bridge,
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

/// Dispatch all `/api/auth/*` endpoints.
pub async fn handle_auth_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let path = req.path();
    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/auth/me") | (HttpMethod::Get, "/api/auth/status") => {
            session::handle_auth_me(rt, req).await
        }
        (HttpMethod::Post, "/api/auth/local-preview") => {
            session::handle_local_preview_login(rt, req).await
        }
        (HttpMethod::Post, "/api/auth/logout") | (HttpMethod::Post, "/api/auth/sign-out") => {
            session::handle_logout(rt, req).await
        }
        (HttpMethod::Get, "/api/auth/get-session") => session::handle_get_session(rt, req).await,
        (HttpMethod::Post, "/api/auth/sign-in/social") => {
            google_oauth::handle_social_signin(rt, req).await
        }
        (HttpMethod::Get, "/api/auth/callback/google") => {
            google_oauth::handle_google_callback(rt, req).await
        }
        (HttpMethod::Post, "/api/auth/login") => AppResponse::error(404, "Not found"),
        (HttpMethod::Post, "/api/auth/sign-in/email") => {
            AppResponse::error(400, "Email and password authentication is disabled")
        }
        (HttpMethod::Get, "/api/auth/tokens") | (HttpMethod::Get, "/api/auth/device-tokens") => {
            device_tokens::handle_list_tokens(rt, req).await
        }
        (HttpMethod::Post, "/api/auth/tokens") | (HttpMethod::Post, "/api/auth/device-tokens") => {
            device_tokens::handle_create_token(rt, req).await
        }
        (HttpMethod::Delete, p)
            if p.starts_with("/api/auth/tokens/") || p.starts_with("/api/auth/device-tokens/") =>
        {
            let hash = p
                .strip_prefix("/api/auth/tokens/")
                .or_else(|| p.strip_prefix("/api/auth/device-tokens/"))
                .unwrap_or("");
            device_tokens::handle_delete_token(rt, req, &pct_decode(hash)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}
