//! User creation hooks, atomic single-owner lock, athlete profile provisioning,
//! and AAD-safe `default_owner` row adoption.

use crate::auth::secrets::{
    decrypt_provider_secret, encrypt_provider_secret, parse_allowed_user_emails,
};
use crate::auth::{AuthCreateError, SessionUser};
use crate::runtime::{Runtime, SqlVal, now_iso_utc, row_opt_i64, row_opt_str, row_str};

/// Default owner placeholder user ID migrated forward from schema 0001..0004.
pub const DEFAULT_OWNER_USER_ID: &str = "default_owner";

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

fn reencrypt_opt_secret(
    rt: &dyn Runtime,
    new_user_id: &str,
    provider: &str,
    stored: Option<String>,
) -> Result<Option<String>, String> {
    let Some(val) = stored else {
        return Ok(None);
    };
    if val.is_empty() {
        return Ok(Some(val));
    }
    let plain = decrypt_provider_secret(rt, DEFAULT_OWNER_USER_ID, provider, &val)?;
    let reencrypted = encrypt_provider_secret(rt, new_user_id, provider, &plain)?;
    Ok(Some(reencrypted))
}

/// Adopt all rows belonging to legacy `'default_owner'` into the first registered `user_id`,
/// re-encrypting any `provider_connections` secrets under the new user's v2 AAD atomically.
pub async fn adopt_default_owner_rows(rt: &dyn Runtime, new_user_id: &str) -> Result<(), String> {
    if new_user_id == DEFAULT_OWNER_USER_ID {
        return Ok(());
    }

    let legacy_providers = rt
        .db_all(
            "SELECT provider, credentials_encrypted, access_token, refresh_token
             FROM provider_connections
             WHERE user_id = ?",
            &[SqlVal::from(DEFAULT_OWNER_USER_ID)],
        )
        .await?;

    let mut stmts: Vec<(String, Vec<SqlVal>)> = Vec::with_capacity(24 + legacy_providers.len());

    for row in legacy_providers {
        let provider = row_str(&row, "provider");
        let creds = reencrypt_opt_secret(
            rt,
            new_user_id,
            &provider,
            row_opt_str(&row, "credentials_encrypted"),
        )?;
        let access = reencrypt_opt_secret(
            rt,
            new_user_id,
            &provider,
            row_opt_str(&row, "access_token"),
        )?;
        let refresh = reencrypt_opt_secret(
            rt,
            new_user_id,
            &provider,
            row_opt_str(&row, "refresh_token"),
        )?;
        stmts.push((
            "UPDATE provider_connections
             SET credentials_encrypted = ?, access_token = ?, refresh_token = ?
             WHERE user_id = ? AND provider = ?"
                .to_owned(),
            vec![
                SqlVal::from(creds),
                SqlVal::from(access),
                SqlVal::from(refresh),
                SqlVal::from(DEFAULT_OWNER_USER_ID),
                SqlVal::from(provider),
            ],
        ));
    }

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

/// Create a new Better Auth user with allowlist + atomic single-owner lock + first-owner adoption hooks.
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
    let user_id = paincave_core::crypto::generate_uuid_v4();
    let clean_name = if name.trim().is_empty() {
        norm_email.split('@').next().unwrap_or("Athlete").to_owned()
    } else {
        name.trim().to_owned()
    };
    let now = now_iso_utc(rt);

    let is_first_user = if allowed.is_empty() {
        let meta = rt
            .db_run(
                "INSERT INTO user (id, name, email, emailVerified, image, createdAt, updatedAt)
                 SELECT ?, ?, ?, 1, ?, ?, ?
                 WHERE NOT EXISTS (SELECT 1 FROM user)",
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
                    AuthCreateError::Forbidden(
                        "An account with this email already exists.".to_owned(),
                    )
                } else {
                    AuthCreateError::Internal(e)
                }
            })?;
        if meta.changes != 1 {
            return Err(AuthCreateError::Forbidden(
                "This PainCave instance already has a registered owner account.".to_owned(),
            ));
        }
        true
    } else {
        if !allowed.iter().any(|a| a == &norm_email) {
            return Err(AuthCreateError::Forbidden(
                "Signups are restricted to invited accounts on this instance.".to_owned(),
            ));
        }
        let cnt_row = rt
            .db_first("SELECT COUNT(*) AS cnt FROM user", &[])
            .await
            .map_err(AuthCreateError::Internal)?;
        let existing_users = cnt_row.and_then(|r| row_opt_i64(&r, "cnt")).unwrap_or(0);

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
        existing_users == 0
    };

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
