//! Outbound-only Strava OAuth & `.fit` upload client.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::{decrypt_provider_secret, encrypt_provider_secret};
use crate::multipart::MultipartBuilder;
use crate::runtime::{
    AppRequest, HttpMethod, HttpRequestOut, Runtime, SqlRow, SqlVal, env_non_empty, now_iso_utc,
    now_unix_s, pct_encode, resolve_public_origin, row_f64, row_i64, row_opt_f64, row_opt_i64,
    row_opt_str, row_str,
};
use paincave_core::fit::{parse_fit_records, unwrap_fit_zip_bytes_checked};
use paincave_core::physiology::js_round;

pub const STRAVA_AUTHORIZE_URL: &str = "https://www.strava.com/oauth/authorize";
pub const STRAVA_TOKEN_URL: &str = "https://www.strava.com/oauth/token";
pub const STRAVA_UPLOAD_URL: &str = "https://www.strava.com/api/v3/uploads";

/// Work-interval summary slice passed into `format_strava_ride_description`.
#[derive(Debug, Clone)]
pub struct StravaWorkIntervalInfo {
    pub label: String,
    pub actual_duration_s: u32,
    pub actual_avg_watts: Option<u16>,
}

/// Ride summary fields rendered into Strava activity descriptions.
#[derive(Debug, Clone)]
pub struct StravaRideDescriptionInput {
    pub notes: String,
    pub duration_s: u32,
    pub work_kj: f64,
    pub avg_power: Option<u16>,
    pub np_watts: Option<u16>,
    pub intensity_factor: Option<f64>,
    pub tss: f64,
    pub avg_hr: Option<u16>,
    pub compliance_pct: Option<f64>,
    pub rpe: Option<u8>,
    pub feel: Option<u8>,
}

/// Output returned after attempting a Strava upload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StravaUploadOutcome {
    pub ride_uuid: String,
    pub status: String,
    pub upload_id: Option<String>,
    pub activity_id: Option<String>,
    pub error: Option<String>,
}

/// Whether Strava OAuth client credentials are configured.
pub fn is_strava_configured(rt: &dyn Runtime) -> bool {
    env_non_empty(rt, "STRAVA_CLIENT_ID").is_some()
        && env_non_empty(rt, "STRAVA_CLIENT_SECRET").is_some()
}

/// Resolve the canonical Strava OAuth callback URL (`/api/strava/callback`).
pub fn resolve_strava_callback_url(rt: &dyn Runtime, req: &AppRequest) -> Result<String, String> {
    let origin = resolve_public_origin(rt, req)?;
    Ok(format!("{origin}/api/strava/callback"))
}

/// Construct the Strava authorize redirect URL bound to a single-use CSRF `state` token.
pub fn build_strava_authorize_url(
    rt: &dyn Runtime,
    req: &AppRequest,
    state: &str,
) -> Result<String, String> {
    let client_id =
        env_non_empty(rt, "STRAVA_CLIENT_ID").ok_or_else(|| "Strava not configured".to_owned())?;
    if env_non_empty(rt, "STRAVA_CLIENT_SECRET").is_none() {
        return Err("Strava secret not configured".to_owned());
    }
    let callback = resolve_strava_callback_url(rt, req)?;
    Ok(format!(
        "{STRAVA_AUTHORIZE_URL}?client_id={}&redirect_uri={}&response_type=code&approval_prompt=auto&scope={}&state={}",
        pct_encode(&client_id),
        pct_encode(&callback),
        pct_encode("activity:write,read"),
        pct_encode(state),
    ))
}

#[derive(Debug, Deserialize)]
struct StravaTokenResponse {
    access_token: String,
    refresh_token: String,
    expires_at: i64,
    scope: Option<String>,
    athlete: Option<StravaAthleteInfo>,
}

#[derive(Debug, Deserialize)]
struct StravaAthleteInfo {
    id: Value,
}

/// Exchange an OAuth authorization code with Strava and persist into `provider_connections`.
pub async fn exchange_strava_code(
    rt: &dyn Runtime,
    user_id: &str,
    code: &str,
) -> Result<(), String> {
    let client_id =
        env_non_empty(rt, "STRAVA_CLIENT_ID").ok_or_else(|| "Strava not configured".to_owned())?;
    let client_secret = env_non_empty(rt, "STRAVA_CLIENT_SECRET")
        .ok_or_else(|| "Strava secret not configured".to_owned())?;

    let body = format!(
        "client_id={}&client_secret={}&code={}&grant_type=authorization_code",
        pct_encode(&client_id),
        pct_encode(&client_secret),
        pct_encode(code),
    );
    let resp = rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Post,
            url: STRAVA_TOKEN_URL.to_owned(),
            headers: vec![(
                "Content-Type".to_owned(),
                "application/x-www-form-urlencoded".to_owned(),
            )],
            body: Some(body.into_bytes()),
        })
        .await?;
    if !resp.is_ok() {
        return Err(format!(
            "Strava token exchange failed ({}): {}",
            resp.status,
            sanitize_strava_upstream_text(&resp.text())
        ));
    }

    let tok: StravaTokenResponse = resp.json()?;
    let ext_id = tok.athlete.and_then(|a| match a.id {
        Value::String(s) => Some(s),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    });
    let scope = tok
        .scope
        .unwrap_or_else(|| "activity:write,read".to_owned());
    let now = now_iso_utc(rt);
    let enc_access = encrypt_provider_secret(rt, user_id, "strava", &tok.access_token)?;
    let enc_refresh = encrypt_provider_secret(rt, user_id, "strava", &tok.refresh_token)?;

    rt.db_run(
        "INSERT INTO provider_connections (
           user_id, provider, access_token, refresh_token, expires_at, scope,
           external_athlete_id, updated_at
         ) VALUES (?, 'strava', ?, ?, ?, ?, ?, ?)
         ON CONFLICT(user_id, provider) DO UPDATE SET
           access_token = excluded.access_token,
           refresh_token = excluded.refresh_token,
           expires_at = excluded.expires_at,
           scope = excluded.scope,
           external_athlete_id = COALESCE(excluded.external_athlete_id, provider_connections.external_athlete_id),
           last_error = NULL,
           updated_at = excluded.updated_at",
        &[
            SqlVal::from(user_id),
            SqlVal::from(enc_access),
            SqlVal::from(enc_refresh),
            SqlVal::from(tok.expires_at),
            SqlVal::from(scope),
            SqlVal::from(ext_id),
            SqlVal::from(now),
        ],
    )
    .await?;

    Ok(())
}

/// Return a non-expired Strava access token for `user_id`, refreshing via `refresh_token` if needed.
pub async fn get_valid_strava_access_token(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<Option<String>, String> {
    let Some(row) = rt
        .db_first(
            "SELECT access_token, refresh_token, expires_at
             FROM provider_connections
             WHERE user_id = ? AND provider = 'strava'",
            &[SqlVal::from(user_id)],
        )
        .await?
    else {
        return Ok(None);
    };

    let stored_access = row_opt_str(&row, "access_token").unwrap_or_default();
    let stored_refresh = row_opt_str(&row, "refresh_token").unwrap_or_default();
    let expires_at = row_i64(&row, "expires_at");
    if stored_access.is_empty() {
        return Ok(None);
    }

    if expires_at > now_unix_s(rt) + 60 {
        let plain_access = decrypt_provider_secret(rt, user_id, "strava", &stored_access)?;
        return Ok(Some(plain_access));
    }
    if stored_refresh.is_empty() {
        return Err("Strava refresh token missing".to_owned());
    }
    let refresh_token = decrypt_provider_secret(rt, user_id, "strava", &stored_refresh)?;

    let client_id =
        env_non_empty(rt, "STRAVA_CLIENT_ID").ok_or_else(|| "Strava not configured".to_owned())?;
    let client_secret = env_non_empty(rt, "STRAVA_CLIENT_SECRET")
        .ok_or_else(|| "Strava secret not configured".to_owned())?;

    let body = format!(
        "client_id={}&client_secret={}&refresh_token={}&grant_type=refresh_token",
        pct_encode(&client_id),
        pct_encode(&client_secret),
        pct_encode(&refresh_token),
    );
    let resp = rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Post,
            url: STRAVA_TOKEN_URL.to_owned(),
            headers: vec![(
                "Content-Type".to_owned(),
                "application/x-www-form-urlencoded".to_owned(),
            )],
            body: Some(body.into_bytes()),
        })
        .await?;
    if !resp.is_ok() {
        return Err(format!(
            "Strava token refresh failed ({}): {}",
            resp.status,
            sanitize_strava_upstream_text(&resp.text())
        ));
    }

    let fresh: StravaTokenResponse = resp.json()?;
    let now = now_iso_utc(rt);
    let enc_access = encrypt_provider_secret(rt, user_id, "strava", &fresh.access_token)?;
    let enc_refresh = encrypt_provider_secret(rt, user_id, "strava", &fresh.refresh_token)?;
    rt.db_run(
        "UPDATE provider_connections
         SET access_token = ?, refresh_token = ?, expires_at = ?, updated_at = ?, last_error = NULL
         WHERE user_id = ? AND provider = 'strava'",
        &[
            SqlVal::from(enc_access),
            SqlVal::from(enc_refresh),
            SqlVal::from(fresh.expires_at),
            SqlVal::from(now),
            SqlVal::from(user_id),
        ],
    )
    .await?;

    Ok(Some(fresh.access_token))
}

/// Format an informative Strava description capped at 1500 characters.
pub fn format_strava_ride_description(
    ride: &StravaRideDescriptionInput,
    work_intervals: &[StravaWorkIntervalInfo],
) -> String {
    let mut paragraphs: Vec<String> = Vec::new();
    let trimmed_notes = ride.notes.trim();
    if !trimmed_notes.is_empty() {
        paragraphs.push(trimmed_notes.to_owned());
    }

    let mut stats: Vec<String> = Vec::new();
    if let Some(np) = ride.np_watts {
        stats.push(format!("NP {np}W"));
    } else if let Some(avg_w) = ride.avg_power {
        stats.push(format!("Avg {avg_w}W"));
    }
    if let Some(if_val) = ride.intensity_factor {
        stats.push(format!("IF {if_val:.2}"));
    }
    if ride.tss > 0.0 {
        stats.push(format!("TSS {}", js_round(ride.tss) as i64));
    }
    if ride.work_kj > 0.0 {
        stats.push(format!("{} kJ", js_round(ride.work_kj) as i64));
    }
    if let Some(hr) = ride.avg_hr {
        stats.push(format!("Avg HR {hr} bpm"));
    }
    if let Some(comp) = ride.compliance_pct {
        stats.push(format!("Compliance {}%", js_round(comp) as i64));
    }
    if !stats.is_empty() {
        paragraphs.push(stats.join(" · "));
    }

    if !work_intervals.is_empty() {
        let total_s: u32 = work_intervals.iter().map(|i| i.actual_duration_s).sum();
        let total_min = js_round(f64::from(total_s) / 60.0) as i64;
        let watts_samples: Vec<u16> = work_intervals
            .iter()
            .filter_map(|i| i.actual_avg_watts)
            .collect();
        let line = if !watts_samples.is_empty() {
            let avg_w = js_round(
                watts_samples.iter().map(|w| f64::from(*w)).sum::<f64>()
                    / (watts_samples.len() as f64),
            ) as i64;
            format!(
                "Work intervals: {} ({total_min}m @ {avg_w}W avg)",
                work_intervals.len()
            )
        } else {
            format!("Work intervals: {} ({total_min}m)", work_intervals.len())
        };
        paragraphs.push(line);
    }

    let mut feel_parts: Vec<String> = Vec::new();
    if let Some(rpe) = ride.rpe {
        feel_parts.push(format!("RPE {rpe}/10"));
    }
    if let Some(feel) = ride.feel {
        feel_parts.push(format!("Feel {feel}/5"));
    }
    if !feel_parts.is_empty() {
        paragraphs.push(feel_parts.join(" · "));
    }

    let joined = paragraphs.join("\n\n");
    if joined.chars().count() <= 1500 {
        joined
    } else {
        joined.chars().take(1500).collect()
    }
}

/// Upload a ride's `.fit` artifact from R2 to Strava `/api/v3/uploads` and record result in D1.
pub async fn upload_fit_to_strava(
    rt: &dyn Runtime,
    user_id: &str,
    ride_uuid: &str,
) -> Result<Option<StravaUploadOutcome>, String> {
    let Some(ride) = rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(user_id)],
        )
        .await?
    else {
        return Ok(None);
    };

    let token = match get_valid_strava_access_token(rt, user_id).await {
        Ok(Some(t)) => t,
        Ok(None) => {
            return Ok(Some(StravaUploadOutcome {
                ride_uuid: ride_uuid.to_owned(),
                status: "not_connected".to_owned(),
                upload_id: None,
                activity_id: None,
                error: None,
            }));
        }
        Err(err) => {
            let err = sanitize_strava_upstream_text(&err);
            if is_retryable_strava_error(&err) {
                record_strava_pending(rt, user_id, ride_uuid, &err).await;
            } else {
                record_strava_failure(rt, user_id, ride_uuid, &err).await;
            }
            return Ok(Some(StravaUploadOutcome {
                ride_uuid: ride_uuid.to_owned(),
                status: if is_retryable_strava_error(&err) {
                    "pending".to_owned()
                } else {
                    "failed".to_owned()
                },
                upload_id: None,
                activity_id: None,
                error: Some(err),
            }));
        }
    };

    let r2_key = row_str(&ride, "r2_fit_key");
    let raw_bytes = match rt.r2_get(&r2_key).await? {
        Some(b) if !b.is_empty() => b,
        _ => {
            let err = "FIT file missing from storage".to_owned();
            record_strava_failure(rt, user_id, ride_uuid, &err).await;
            return Ok(Some(StravaUploadOutcome {
                ride_uuid: ride_uuid.to_owned(),
                status: "failed".to_owned(),
                upload_id: None,
                activity_id: None,
                error: Some(err),
            }));
        }
    };

    let fit_bytes = match unwrap_fit_zip_bytes_checked(&raw_bytes) {
        Ok(b) => b,
        Err(e) => {
            let err = format!("Invalid FIT archive: {e}");
            record_strava_failure(rt, user_id, ride_uuid, &err).await;
            return Ok(Some(StravaUploadOutcome {
                ride_uuid: ride_uuid.to_owned(),
                status: "failed".to_owned(),
                upload_id: None,
                activity_id: None,
                error: Some(err),
            }));
        }
    };
    let parsed = parse_fit_records(&fit_bytes).ok();
    let ride_source = row_str(&ride, "source");
    let has_gps = parsed.as_ref().is_some_and(|p| p.has_gps);
    let sub_sport = parsed.as_ref().and_then(|p| p.sub_sport);
    let is_virtual_gps = has_gps && (sub_sport == Some(58) || ride_source == "indoor_bridge");
    let is_indoor_without_gps =
        !has_gps && (ride_source == "indoor_bridge" || matches!(sub_sport, Some(5 | 6)));

    let interval_rows = rt
        .db_all(
            "SELECT label, actual_duration_s, actual_avg_watts
             FROM ride_intervals
             WHERE ride_uuid = ? AND is_work_interval = 1
             ORDER BY step_index ASC",
            &[SqlVal::from(ride_uuid)],
        )
        .await?;
    let work_intervals: Vec<StravaWorkIntervalInfo> = interval_rows
        .iter()
        .map(|r| StravaWorkIntervalInfo {
            label: row_str(r, "label"),
            actual_duration_s: row_i64(r, "actual_duration_s").max(0) as u32,
            actual_avg_watts: row_opt_i64(r, "actual_avg_watts").map(|w| w.max(0) as u16),
        })
        .collect();

    let desc = format_strava_ride_description(&ride_desc_input_from_row(&ride), &work_intervals);
    let ride_name = row_str(&ride, "name");

    let mut builder = MultipartBuilder::new()
        .text("data_type", "fit")
        .text("external_id", ride_uuid)
        .text("name", &ride_name)
        .text("description", &desc);
    if is_virtual_gps {
        builder = builder.text("sport_type", "VirtualRide");
    } else if is_indoor_without_gps {
        builder = builder
            .text("sport_type", "VirtualRide")
            .text("trainer", "1");
    }
    let (content_type, body) = builder
        .file(
            "file",
            &format!("{ride_uuid}.fit"),
            "application/vnd.ant.fit",
            &fit_bytes,
        )
        .finish();

    let resp = rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Post,
            url: STRAVA_UPLOAD_URL.to_owned(),
            headers: vec![
                ("Authorization".to_owned(), format!("Bearer {token}")),
                ("Content-Type".to_owned(), content_type),
            ],
            body: Some(body),
        })
        .await;

    let resp = match resp {
        Ok(r) => r,
        Err(err) => {
            let err = sanitize_strava_upstream_text(&err);
            record_strava_pending(rt, user_id, ride_uuid, &err).await;
            return Ok(Some(StravaUploadOutcome {
                ride_uuid: ride_uuid.to_owned(),
                status: "pending".to_owned(),
                upload_id: None,
                activity_id: None,
                error: Some(err),
            }));
        }
    };

    if !resp.is_ok() {
        let detail = sanitize_strava_upstream_text(&resp.text());
        let err = format!("Strava upload error ({}): {}", resp.status, detail);
        if resp.status == 429 || (500..=599).contains(&resp.status) {
            record_strava_pending(rt, user_id, ride_uuid, &err).await;
        } else {
            record_strava_failure(rt, user_id, ride_uuid, &err).await;
        }
        return Ok(Some(StravaUploadOutcome {
            ride_uuid: ride_uuid.to_owned(),
            status: if resp.status == 429 || (500..=599).contains(&resp.status) {
                "pending".to_owned()
            } else {
                "failed".to_owned()
            },
            upload_id: None,
            activity_id: None,
            error: Some(err),
        }));
    }

    #[derive(Deserialize)]
    struct StravaUploadResp {
        id_str: Option<String>,
        id: Option<Value>,
        activity_id: Option<Value>,
        error: Option<String>,
    }

    let parsed_resp: StravaUploadResp = match resp.json() {
        Ok(v) => v,
        Err(err) => {
            record_strava_failure(rt, user_id, ride_uuid, &err).await;
            return Ok(Some(StravaUploadOutcome {
                ride_uuid: ride_uuid.to_owned(),
                status: "failed".to_owned(),
                upload_id: None,
                activity_id: None,
                error: Some(err),
            }));
        }
    };

    if let Some(err_str) = parsed_resp.error.filter(|s| !s.trim().is_empty()) {
        let err_str = sanitize_strava_upstream_text(&err_str);
        record_strava_failure(rt, user_id, ride_uuid, &err_str).await;
        return Ok(Some(StravaUploadOutcome {
            ride_uuid: ride_uuid.to_owned(),
            status: "failed".to_owned(),
            upload_id: None,
            activity_id: None,
            error: Some(err_str),
        }));
    }

    let upload_id = parsed_resp
        .id_str
        .or_else(|| parsed_resp.id.map(value_to_id_string));
    let activity_id = parsed_resp.activity_id.and_then(|v| match v {
        Value::Null => None,
        other => Some(value_to_id_string(other)),
    });
    let now = now_iso_utc(rt);

    rt.db_run(
        "UPDATE rides
         SET strava_upload_status = 'uploaded',
             strava_upload_id = ?,
             strava_activity_id = ?,
             strava_error = NULL,
             updated_at = ?
         WHERE ride_uuid = ? AND user_id = ?",
        &[
            SqlVal::from(upload_id.as_deref()),
            SqlVal::from(activity_id.as_deref()),
            SqlVal::from(now),
            SqlVal::from(ride_uuid),
            SqlVal::from(user_id),
        ],
    )
    .await?;

    Ok(Some(StravaUploadOutcome {
        ride_uuid: ride_uuid.to_owned(),
        status: "uploaded".to_owned(),
        upload_id,
        activity_id,
        error: None,
    }))
}

fn value_to_id_string(v: Value) -> String {
    match v {
        Value::String(s) => s,
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn ride_desc_input_from_row(r: &SqlRow) -> StravaRideDescriptionInput {
    StravaRideDescriptionInput {
        notes: row_str(r, "notes"),
        duration_s: row_i64(r, "duration_s").max(0) as u32,
        work_kj: row_f64(r, "work_kj"),
        avg_power: row_opt_i64(r, "avg_power").map(|w| w.max(0) as u16),
        np_watts: row_opt_i64(r, "np_watts").map(|w| w.max(0) as u16),
        intensity_factor: row_opt_f64(r, "intensity_factor"),
        tss: row_f64(r, "tss"),
        avg_hr: row_opt_i64(r, "avg_hr").map(|h| h.max(0) as u16),
        compliance_pct: row_opt_f64(r, "compliance_pct"),
        rpe: row_opt_i64(r, "rpe").map(|v| v.clamp(1, 10) as u8),
        feel: row_opt_i64(r, "feel").map(|v| v.clamp(1, 5) as u8),
    }
}

fn sanitize_strava_upstream_text(raw: &str) -> String {
    let sanitized = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(500)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let sanitized = sanitized.trim();
    if sanitized.is_empty() {
        "Upstream response omitted".to_owned()
    } else {
        sanitized.to_owned()
    }
}

fn is_retryable_strava_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("(429)")
        || lower.contains("(5")
        || lower.contains("network")
        || lower.contains("timeout")
        || lower.contains("timed out")
        || lower.contains("connection")
        || lower.contains("fetch")
}

async fn record_strava_pending(rt: &dyn Runtime, user_id: &str, ride_uuid: &str, err: &str) {
    let now = now_iso_utc(rt);
    let err = sanitize_strava_upstream_text(err);
    let _ = rt
        .db_run(
            "UPDATE rides
             SET strava_upload_status = 'pending', strava_error = ?, updated_at = ?
             WHERE ride_uuid = ? AND user_id = ?",
            &[
                SqlVal::from(err),
                SqlVal::from(now),
                SqlVal::from(ride_uuid),
                SqlVal::from(user_id),
            ],
        )
        .await;
}

async fn record_strava_failure(rt: &dyn Runtime, user_id: &str, ride_uuid: &str, err: &str) {
    let now = now_iso_utc(rt);
    let err = sanitize_strava_upstream_text(err);
    let _ = rt
        .db_run(
            "UPDATE rides
             SET strava_upload_status = 'failed', strava_error = ?, updated_at = ?
             WHERE ride_uuid = ? AND user_id = ?",
            &[
                SqlVal::from(err),
                SqlVal::from(now),
                SqlVal::from(ride_uuid),
                SqlVal::from(user_id),
            ],
        )
        .await;
}

/// Retry up to 10 pending Strava uploads during the hourly Worker cron sweep.
pub async fn retry_pending_strava_uploads(rt: &dyn Runtime) -> Result<usize, String> {
    if !is_strava_configured(rt) {
        return Ok(0);
    }
    let rows = rt
        .db_all(
            "SELECT r.ride_uuid, r.user_id
             FROM rides r
             INNER JOIN provider_connections pc
               ON pc.user_id = r.user_id AND pc.provider = 'strava'
             WHERE r.strava_upload_status = 'pending' AND r.fit_bytes > 0
             ORDER BY r.created_at ASC LIMIT 10",
            &[],
        )
        .await?;

    let mut retried = 0usize;
    for row in &rows {
        let uid = row_str(row, "user_id");
        let uuid = row_str(row, "ride_uuid");
        match upload_fit_to_strava(rt, &uid, &uuid).await {
            Ok(Some(res)) if res.status == "uploaded" => retried += 1,
            Ok(_) => {}
            Err(err) => {
                rt.log_json(
                    "warn",
                    "strava cron retry failed",
                    json!({ "ride_uuid": uuid, "error": err }),
                );
            }
        }
    }
    Ok(retried)
}
