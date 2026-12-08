//! Secret resolution, AES-GCM v2 provider credential encryption, and email allowlists.

use std::collections::HashSet;

use crate::runtime::{Runtime, env_non_empty};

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
    if secrets.is_empty() {
        return Err(
            "Encryption secret (BETTER_AUTH_SECRET / SESSION_SIGNING_SECRET) is not configured"
                .to_owned(),
        );
    }
    if !stored.starts_with("enc:") {
        return Ok(stored.to_owned());
    }
    if !stored.starts_with("enc:v1:") && !stored.starts_with("enc:v2:") {
        return Err("Unrecognized encrypted provider secret format".to_owned());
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
