//! Garmin Personal API client (`https://personal.connectapi.garmin.com`):
//! encrypted key storage, 24h JWT exchange (`Accept: text/plain, */*`),
//! activity listing, FIT ZIP unwrapping, and 5-endpoint daily biometrics fetcher.

use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::auth::{decrypt_provider_secret, encrypt_provider_secret};
use crate::runtime::{
    HttpMethod, HttpRequestOut, Runtime, SqlVal, now_iso_utc, now_unix_s, pct_encode, row_opt_i64,
    row_opt_str,
};
use crate::services::rides_service::BiometricsUpsertRow;
use paincave_core::fit::unwrap_fit_zip_bytes_checked;
use paincave_core::physiology::to_fixed_dp;

pub const GARMIN_PERSONAL_API_BASE: &str = "https://personal.connectapi.garmin.com";

/// Structured error so HTTP 429 rate limits and internal D1/crypto errors propagate cleanly.
#[derive(Debug, Clone)]
pub enum GarminClientError {
    RateLimited {
        message: String,
        retry_after_s: Option<u64>,
    },
    AuthFailed(String),
    Internal(String),
    Other(String),
}

impl GarminClientError {
    /// Human-readable message for logs and API error payloads.
    pub fn message(&self) -> &str {
        match self {
            Self::RateLimited { message, .. }
            | Self::AuthFailed(message)
            | Self::Internal(message)
            | Self::Other(message) => message,
        }
    }

    /// True if Garmin returned HTTP 429 Too Many Requests.
    pub fn is_rate_limited(&self) -> bool {
        matches!(self, Self::RateLimited { .. })
    }

    /// True if Garmin rejected the cached JWT with HTTP 401 or 403.
    pub fn is_auth_failed(&self) -> bool {
        matches!(self, Self::AuthFailed(_))
    }

    /// True if the error originated from internal D1 or encryption failures.
    pub fn is_internal(&self) -> bool {
        matches!(self, Self::Internal(_))
    }
}

fn sanitize_upstream_error(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() <= 500 {
        trimmed.to_owned()
    } else {
        let truncated: String = trimmed.chars().take(500).collect();
        format!("{truncated}...")
    }
}

/// Sanitize a Garmin activity name (trim, fallback `"Garmin Activity"`, cap 200 chars).
pub fn sanitize_garmin_activity_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "Garmin Activity".to_owned()
    } else {
        trimmed.chars().take(200).collect()
    }
}

/// Garmin activity summary entry returned by activitylist search.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GarminActivitySummary {
    pub activity_id: String,
    pub activity_name: String,
    pub type_key: String,
    pub start_time_gmt: String,
    pub duration_s: f64,
    pub distance_m: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub avg_cadence: Option<u16>,
}

/// Encrypt and validate a Garmin Personal API key via live token exchange, then save connection in D1.
pub async fn connect_garmin_personal_key(
    rt: &dyn Runtime,
    user_id: &str,
    raw_api_key: &str,
) -> Result<(String, i64), GarminClientError> {
    let trimmed = raw_api_key.trim();
    if trimmed.len() < 12 || trimmed.len() > 512 {
        return Err(GarminClientError::AuthFailed(
            "Garmin Personal API key length must be between 12 and 512 characters".to_owned(),
        ));
    }
    let encrypted = encrypt_provider_secret(rt, user_id, "garmin_personal", trimmed)
        .map_err(GarminClientError::Internal)?;

    let (jwt, exp) = exchange_garmin_personal_token(rt, trimmed).await?;
    let encrypted_jwt = encrypt_provider_secret(rt, user_id, "garmin_personal", &jwt)
        .map_err(GarminClientError::Internal)?;
    let now = now_iso_utc(rt);
    rt.db_run(
        "INSERT INTO provider_connections (
           user_id, provider, credentials_encrypted, access_token, expires_at,
           scope, last_error, updated_at
         ) VALUES (?, 'garmin_personal', ?, ?, ?, 'garmin_personal', NULL, ?)
         ON CONFLICT(user_id, provider) DO UPDATE SET
           credentials_encrypted = excluded.credentials_encrypted,
           access_token = excluded.access_token,
           expires_at = excluded.expires_at,
           last_error = NULL,
           updated_at = excluded.updated_at",
        &[
            SqlVal::from(user_id),
            SqlVal::from(encrypted),
            SqlVal::from(encrypted_jwt),
            SqlVal::from(exp),
            SqlVal::from(now),
        ],
    )
    .await
    .map_err(GarminClientError::Internal)?;

    Ok((jwt, exp))
}

/// Exchange a Personal API key (`Authorization: ApiKey ...`) for a short-lived (up to 24h) JWT.
///
/// MUST send `Accept: text/plain, */*` because Garmin Personal API returns HTTP 406 on `application/json`.
pub async fn exchange_garmin_personal_token(
    rt: &dyn Runtime,
    api_key: &str,
) -> Result<(String, i64), GarminClientError> {
    let url = format!(
        "{GARMIN_PERSONAL_API_BASE}/personalapitoken-service/personal-api/personal-api-key/token"
    );
    let resp = rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Post,
            url,
            headers: vec![
                ("Authorization".to_owned(), format!("ApiKey {api_key}")),
                ("Accept".to_owned(), "text/plain, */*".to_owned()),
            ],
            body: None,
        })
        .await
        .map_err(GarminClientError::Other)?;

    if resp.status == 429 {
        let retry_after_s = resp
            .header("Retry-After")
            .and_then(|s| s.trim().parse::<u64>().ok());
        return Err(GarminClientError::RateLimited {
            message: "Garmin Personal API rate limit (429) on token exchange".to_owned(),
            retry_after_s,
        });
    }
    if resp.status == 401 || resp.status == 403 {
        return Err(GarminClientError::AuthFailed(format!(
            "Garmin Personal API rejected key ({}): {}",
            resp.status,
            sanitize_upstream_error(&resp.text())
        )));
    }
    if !resp.is_ok() {
        return Err(GarminClientError::Other(format!(
            "Garmin token exchange failed ({}): {}",
            resp.status,
            sanitize_upstream_error(&resp.text())
        )));
    }

    let raw_text = resp.text().trim().to_owned();
    let now_s = now_unix_s(rt);
    let (token, expires_at) = if raw_text.starts_with('{') {
        let v: Value = serde_json::from_str(&raw_text)
            .map_err(|e| GarminClientError::Other(format!("Invalid token JSON: {e}")))?;
        let tok = v
            .get("access_token")
            .or_else(|| v.get("token"))
            .and_then(|s| s.as_str())
            .ok_or_else(|| GarminClientError::Other("Garmin JSON missing token field".to_owned()))?
            .to_owned();
        let exp = decode_jwt_exp(&tok)
            .map(|e| e - 300)
            .or_else(|| {
                v.get("expires_in")
                    .and_then(|x| x.as_i64())
                    .map(|ttl| now_s + ttl.min(86400) - 300)
            })
            .unwrap_or(now_s + 82800);
        (tok, exp)
    } else {
        let tok = raw_text.trim_matches('"').to_owned();
        if tok.is_empty() {
            return Err(GarminClientError::Other(
                "Garmin returned empty token".to_owned(),
            ));
        }
        let exp = decode_jwt_exp(&tok)
            .map(|e| e - 300)
            .unwrap_or(now_s + 82800);
        (tok, exp)
    };

    Ok((token, expires_at))
}

fn decode_jwt_exp(jwt: &str) -> Option<i64> {
    let payload_b64 = jwt.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    let val: Value = serde_json::from_slice(&decoded).ok()?;
    val.get("exp").and_then(|v| v.as_i64())
}

/// Return a valid cached JWT or refresh it using the decrypted Garmin API key.
pub async fn get_valid_garmin_access_token(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<String, GarminClientError> {
    let row = rt
        .db_first(
            "SELECT credentials_encrypted, access_token, expires_at
             FROM provider_connections
             WHERE user_id = ? AND provider = 'garmin_personal'",
            &[SqlVal::from(user_id)],
        )
        .await
        .map_err(GarminClientError::Internal)?
        .ok_or_else(|| {
            GarminClientError::AuthFailed("Garmin Personal API is not connected".to_owned())
        })?;

    let cached_raw = row_opt_str(&row, "access_token").unwrap_or_default();
    let cached_exp = row_opt_i64(&row, "expires_at").unwrap_or(0);
    let now_s = now_unix_s(rt);
    if !cached_raw.is_empty()
        && cached_exp > now_s + 120
        && let Ok(cached_tok) = decrypt_provider_secret(rt, user_id, "garmin_personal", &cached_raw)
        && !cached_tok.is_empty()
    {
        return Ok(cached_tok);
    }

    let encrypted = row_opt_str(&row, "credentials_encrypted").ok_or_else(|| {
        GarminClientError::AuthFailed("Garmin Personal API credentials missing".to_owned())
    })?;
    let raw_key = decrypt_provider_secret(rt, user_id, "garmin_personal", &encrypted)
        .map_err(GarminClientError::Internal)?;

    let (fresh_tok, fresh_exp) = exchange_garmin_personal_token(rt, &raw_key).await?;
    let encrypted_jwt = encrypt_provider_secret(rt, user_id, "garmin_personal", &fresh_tok)
        .map_err(GarminClientError::Internal)?;
    let now_iso = now_iso_utc(rt);
    rt.db_run(
        "UPDATE provider_connections
         SET access_token = ?, expires_at = ?, last_error = NULL, updated_at = ?
         WHERE user_id = ? AND provider = 'garmin_personal'",
        &[
            SqlVal::from(encrypted_jwt),
            SqlVal::from(fresh_exp),
            SqlVal::from(now_iso),
            SqlVal::from(user_id),
        ],
    )
    .await
    .map_err(GarminClientError::Internal)?;

    Ok(fresh_tok)
}

/// Clear a rejected cached JWT and exchange the Personal API key once for a fresh JWT.
pub async fn invalidate_and_refresh_garmin_access_token(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<String, GarminClientError> {
    let now_iso = now_iso_utc(rt);
    rt.db_run(
        "UPDATE provider_connections
         SET access_token = '', expires_at = 0, updated_at = ?
         WHERE user_id = ? AND provider = 'garmin_personal'",
        &[SqlVal::from(now_iso.as_str()), SqlVal::from(user_id)],
    )
    .await
    .map_err(GarminClientError::Internal)?;

    get_valid_garmin_access_token(rt, user_id).await
}

async fn garmin_get_json(
    rt: &dyn Runtime,
    access_token: &str,
    url: String,
) -> Result<Value, GarminClientError> {
    let resp = rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Get,
            url,
            headers: vec![
                ("Authorization".to_owned(), format!("Bearer {access_token}")),
                ("Accept".to_owned(), "application/json, */*".to_owned()),
            ],
            body: None,
        })
        .await
        .map_err(GarminClientError::Other)?;

    if resp.status == 429 {
        let retry_after_s = resp
            .header("Retry-After")
            .and_then(|s| s.trim().parse::<u64>().ok());
        return Err(GarminClientError::RateLimited {
            message: "Garmin Personal API returned HTTP 429 Too Many Requests".to_owned(),
            retry_after_s,
        });
    }
    if resp.status == 401 || resp.status == 403 {
        return Err(GarminClientError::AuthFailed(format!(
            "Garmin authentication error ({})",
            resp.status
        )));
    }
    if !resp.is_ok() {
        return Err(GarminClientError::Other(format!(
            "Garmin API error ({}): {}",
            resp.status,
            sanitize_upstream_error(&resp.text())
        )));
    }
    if resp.status == 204 || resp.body.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(Value::Null);
    }
    resp.json().map_err(GarminClientError::Other)
}

/// Query Garmin activity list over `[start_day, end_day]`.
pub async fn fetch_garmin_activities(
    rt: &dyn Runtime,
    access_token: &str,
    start_day: &str,
    end_day: &str,
) -> Result<Vec<GarminActivitySummary>, GarminClientError> {
    let url = format!(
        "{GARMIN_PERSONAL_API_BASE}/activitylist-service/activities/search/activities?startDate={}&endDate={}&limit=100",
        pct_encode(start_day),
        pct_encode(end_day),
    );
    let val = garmin_get_json(rt, access_token, url).await?;
    let items: &[Value] = if let Some(arr) = val.as_array() {
        arr
    } else if let Some(arr) = val.get("activities").and_then(|v| v.as_array()) {
        arr
    } else if let Some(arr) = val.get("activityList").and_then(|v| v.as_array()) {
        arr
    } else {
        &[]
    };

    let mut out = Vec::new();
    for item in items {
        let Some(id_val) = item.get("activityId") else {
            continue;
        };
        let activity_id = match id_val {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => continue,
        };
        let activity_name = sanitize_garmin_activity_name(
            item.get("activityName")
                .and_then(|v| v.as_str())
                .unwrap_or(""),
        );
        let type_key = item
            .get("activityType")
            .and_then(|at| at.get("typeKey"))
            .and_then(|v| v.as_str())
            .unwrap_or("other")
            .to_owned();
        let start_time_gmt = item
            .get("startTimeGMT")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let duration_s = item
            .get("duration")
            .and_then(val_as_nonneg_f64)
            .unwrap_or(0.0);
        let distance_m = item.get("distance").and_then(val_as_nonneg_f64);
        let elevation_gain_m = item.get("elevationGain").and_then(val_as_nonneg_f64);
        let avg_hr = item.get("averageHR").and_then(val_as_pos_u16);
        let max_hr = item.get("maxHR").and_then(val_as_pos_u16);
        let avg_cadence = item
            .get("averageRunningCadenceInStepsPerMinute")
            .or_else(|| item.get("averageBikingCadenceInRevPerMinute"))
            .and_then(val_as_pos_u16);

        out.push(GarminActivitySummary {
            activity_id,
            activity_name,
            type_key,
            start_time_gmt,
            duration_s,
            distance_m,
            elevation_gain_m,
            avg_hr,
            max_hr,
            avg_cadence,
        });
    }
    Ok(out)
}

/// Download a single Garmin activity file and unwrap any ZIP container to raw `.fit` bytes.
pub async fn download_garmin_activity_fit(
    rt: &dyn Runtime,
    access_token: &str,
    activity_id: &str,
) -> Result<Vec<u8>, GarminClientError> {
    let url = format!(
        "{GARMIN_PERSONAL_API_BASE}/download-service/files/activity/{}",
        pct_encode(activity_id)
    );
    let resp = rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Get,
            url,
            headers: vec![
                ("Authorization".to_owned(), format!("Bearer {access_token}")),
                (
                    "Accept".to_owned(),
                    "application/octet-stream, */*".to_owned(),
                ),
            ],
            body: None,
        })
        .await
        .map_err(GarminClientError::Other)?;

    if resp.status == 429 {
        let retry_after_s = resp
            .header("Retry-After")
            .and_then(|s| s.trim().parse::<u64>().ok());
        return Err(GarminClientError::RateLimited {
            message: "Garmin Personal API returned HTTP 429 on FIT download".to_owned(),
            retry_after_s,
        });
    }
    if resp.status == 401 || resp.status == 403 {
        return Err(GarminClientError::AuthFailed(format!(
            "Garmin authentication error ({})",
            resp.status
        )));
    }
    if !resp.is_ok() {
        return Err(GarminClientError::Other(format!(
            "Garmin FIT download failed ({}): {}",
            resp.status,
            sanitize_upstream_error(&resp.text())
        )));
    }
    unwrap_fit_zip_bytes_checked(&resp.body)
        .map_err(|e| GarminClientError::Other(format!("Invalid Garmin FIT ZIP: {e}")))
}

fn bio_day<'a>(
    map: &'a mut BTreeMap<String, BiometricsUpsertRow>,
    day: &str,
) -> &'a mut BiometricsUpsertRow {
    map.entry(day.to_owned())
        .or_insert_with(|| BiometricsUpsertRow {
            day: day.to_owned(),
            source: Some("garmin_personal".to_owned()),
            ..Default::default()
        })
}

/// Fetch and merge Garmin wellness metrics (daily summary, HRV, sleep, body battery, weight).
/// Skips `bodyBattery/reports/daily` when v2 `dailysummaries` already supplied `body_battery_high`.
pub async fn fetch_garmin_daily_biometrics(
    rt: &dyn Runtime,
    access_token: &str,
    start_day: &str,
    end_day: &str,
) -> Result<Vec<BiometricsUpsertRow>, GarminClientError> {
    let mut by_day: BTreeMap<String, BiometricsUpsertRow> = BTreeMap::new();
    let get_day = bio_day;

    // 1. v2 Daily Summaries (handles nested objects & legacy flat fields)
    let summary_url = format!(
        "{GARMIN_PERSONAL_API_BASE}/usersummary-service/v2/dailysummaries?startDate={}&endDate={}",
        pct_encode(start_day),
        pct_encode(end_day)
    );
    let summary_val = garmin_get_json(rt, access_token, summary_url).await?;
    let summary_items: &[Value] = if let Some(arr) = summary_val.as_array() {
        arr
    } else if let Some(arr) = summary_val.get("data").and_then(|v| v.as_array()) {
        arr
    } else if let Some(arr) = summary_val.get("summaries").and_then(|v| v.as_array()) {
        arr
    } else {
        &[]
    };
    for row in summary_items {
        let Some(day) = extract_day(row.get("calendarDate")) else {
            continue;
        };
        let rhr = row
            .get("restingHeartRate")
            .or_else(|| row.get("heartRate").and_then(|hr| hr.get("restingValue")))
            .and_then(val_as_pos_i64);
        let steps = row
            .get("totalSteps")
            .or_else(|| row.get("movement").and_then(|m| m.get("steps")))
            .and_then(val_as_nonneg_i64);
        let stress = row
            .get("averageStressLevel")
            .or_else(|| row.get("stress").and_then(|s| s.get("avgLevel")))
            .and_then(val_as_nonneg_i64);
        let bb_high = row
            .get("bodyBatteryHighestValue")
            .or_else(|| row.get("bodyBattery").and_then(|b| b.get("maxValue")))
            .and_then(val_as_nonneg_i64);
        let bb_low = row
            .get("bodyBatteryLowestValue")
            .or_else(|| row.get("bodyBattery").and_then(|b| b.get("minValue")))
            .and_then(val_as_nonneg_i64);
        let bb_charged = row
            .get("bodyBatteryChargedValue")
            .or_else(|| row.get("bodyBattery").and_then(|b| b.get("chargedValue")))
            .and_then(val_as_nonneg_i64);
        let spo2 = row
            .get("averageSpo2")
            .or_else(|| row.get("spo2").and_then(|s| s.get("avgValue")))
            .and_then(val_as_pos_f64);

        let entry = get_day(&mut by_day, &day);
        if rhr.is_some() {
            entry.resting_hr_bpm = rhr;
        }
        if steps.is_some() {
            entry.steps = steps;
        }
        if stress.is_some() {
            entry.stress_avg = stress;
        }
        if bb_high.is_some() {
            entry.body_battery_high = bb_high;
        }
        if bb_low.is_some() {
            entry.body_battery_low = bb_low;
        }
        if bb_charged.is_some() {
            entry.body_battery_charged = bb_charged;
        }
        if spo2.is_some() {
            entry.spo2_avg = spo2;
        }
    }

    // 2. HRV Daily
    let hrv_url = format!(
        "{GARMIN_PERSONAL_API_BASE}/hrv-service/hrv/daily/{}/{}",
        pct_encode(start_day),
        pct_encode(end_day)
    );
    if let Ok(hrv_val) = garmin_get_json_or_rethrow_429(rt, access_token, hrv_url).await? {
        let items: &[Value] =
            if let Some(arr) = hrv_val.get("hrvSummaries").and_then(|v| v.as_array()) {
                arr
            } else if let Some(arr) = hrv_val.as_array() {
                arr
            } else {
                &[]
            };
        for item in items {
            let Some(day) = extract_day(item.get("calendarDate")) else {
                continue;
            };
            let rmssd = item.get("lastNightAvg").and_then(val_as_pos_f64);
            let status = item
                .get("status")
                .and_then(|v| v.as_str())
                .map(|s| s.to_ascii_lowercase());
            let entry = get_day(&mut by_day, &day);
            if rmssd.is_some() {
                entry.hrv_rmssd_ms = rmssd;
            }
            if status.is_some() {
                entry.hrv_status = status;
            }
        }
    }

    // 3. Sleep Daily
    let sleep_url = format!(
        "{GARMIN_PERSONAL_API_BASE}/sleep-service/sleep/dailySleepSummariesByDate?startDate={}&endDate={}",
        pct_encode(start_day),
        pct_encode(end_day)
    );
    if let Ok(sleep_val) = garmin_get_json_or_rethrow_429(rt, access_token, sleep_url).await? {
        let owned_single: Vec<Value>;
        let items: &[Value] = if let Some(arr) = sleep_val.as_array() {
            arr
        } else if let Some(arr) = sleep_val.get("data").and_then(|v| v.as_array()) {
            arr
        } else if let Some(dto) = sleep_val.get("dailySleepDTO") {
            owned_single = vec![dto.clone()];
            &owned_single
        } else {
            &[]
        };
        for s in items {
            let Some(day) = extract_day(s.get("calendarDate")) else {
                continue;
            };
            let total_s = s.get("sleepTimeSeconds").and_then(val_as_nonneg_i64);
            let deep_s = s.get("deepSleepSeconds").and_then(val_as_nonneg_i64);
            let rem_s = s.get("remSleepSeconds").and_then(val_as_nonneg_i64);
            let light_s = s.get("lightSleepSeconds").and_then(val_as_nonneg_i64);
            let awake_s = s.get("awakeSleepSeconds").and_then(val_as_nonneg_i64);
            let score = s
                .get("sleepScores")
                .and_then(|sc| sc.get("overall"))
                .and_then(|o| o.get("value"))
                .or_else(|| s.get("sleepScore"))
                .and_then(val_as_nonneg_i64);
            let entry = get_day(&mut by_day, &day);
            if total_s.is_some() {
                entry.sleep_duration_s = total_s;
            }
            if deep_s.is_some() {
                entry.sleep_deep_s = deep_s;
            }
            if rem_s.is_some() {
                entry.sleep_rem_s = rem_s;
            }
            if light_s.is_some() {
                entry.sleep_light_s = light_s;
            }
            if awake_s.is_some() {
                entry.sleep_awake_s = awake_s;
            }
            if score.is_some() {
                entry.sleep_score = score;
            }
        }
    }

    // 4. Body Battery fallback (only for days missing one or more fields)
    let needs_body_battery_fallback = by_day.is_empty()
        || by_day.values().any(|row| {
            row.body_battery_high.is_none()
                || row.body_battery_low.is_none()
                || row.body_battery_charged.is_none()
        });
    if needs_body_battery_fallback {
        let bb_url = format!(
            "{GARMIN_PERSONAL_API_BASE}/wellness-service/wellness/bodyBattery/reports/daily?startDate={}&endDate={}",
            pct_encode(start_day),
            pct_encode(end_day)
        );
        if let Ok(bb_val) = garmin_get_json_or_rethrow_429(rt, access_token, bb_url).await? {
            let items: &[Value] = bb_val.as_array().map(Vec::as_slice).unwrap_or(&[]);
            for b in items {
                let Some(day) = extract_day(b.get("date").or_else(|| b.get("calendarDate"))) else {
                    continue;
                };
                let charged = b.get("charged").and_then(val_as_nonneg_i64);
                let mut high: Option<i64> = None;
                let mut low: Option<i64> = None;
                if let Some(arr) = b.get("bodyBatteryValuesArray").and_then(|v| v.as_array()) {
                    for pair in arr {
                        if let Some(lvl) = pair
                            .as_array()
                            .and_then(|p| p.get(1))
                            .and_then(val_as_nonneg_i64)
                        {
                            high = Some(high.map_or(lvl, |m| m.max(lvl)));
                            low = Some(low.map_or(lvl, |m| m.min(lvl)));
                        }
                    }
                }
                let entry = get_day(&mut by_day, &day);
                if entry.body_battery_high.is_none() && high.is_some() {
                    entry.body_battery_high = high;
                }
                if entry.body_battery_low.is_none() && low.is_some() {
                    entry.body_battery_low = low;
                }
                if entry.body_battery_charged.is_none() && charged.is_some() {
                    entry.body_battery_charged = charged;
                }
            }
        }
    }

    // 5. Weight range
    let weight_url = format!(
        "{GARMIN_PERSONAL_API_BASE}/weight-service/weight/range/{}/{}?includeAll=true",
        pct_encode(start_day),
        pct_encode(end_day)
    );
    if let Ok(w_val) = garmin_get_json_or_rethrow_429(rt, access_token, weight_url).await? {
        let items: &[Value] = w_val
            .get("dailyWeightSummaries")
            .and_then(|v| v.as_array())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        for w in items {
            let Some(day) = extract_day(w.get("summaryDate")) else {
                continue;
            };
            let grams = w
                .get("latestWeight")
                .and_then(|lw| lw.get("weight"))
                .or_else(|| w.get("weight"))
                .and_then(val_as_f64);
            if let Some(g) = grams.filter(|&g| g > 0.0) {
                let kg = if g > 500.0 {
                    to_fixed_dp(g / 1000.0, 2)
                } else {
                    to_fixed_dp(g, 2)
                };
                get_day(&mut by_day, &day).weight_kg = Some(kg);
            }
        }
    }

    Ok(by_day
        .into_values()
        .filter(biometrics_input_has_any_value)
        .collect())
}

async fn garmin_get_json_or_rethrow_429(
    rt: &dyn Runtime,
    access_token: &str,
    url: String,
) -> Result<Result<Value, ()>, GarminClientError> {
    match garmin_get_json(rt, access_token, url).await {
        Ok(v) => Ok(Ok(v)),
        Err(err @ GarminClientError::RateLimited { .. }) => Err(err),
        Err(err @ GarminClientError::AuthFailed(_)) => Err(err),
        Err(_) => Ok(Err(())),
    }
}

fn biometrics_input_has_any_value(row: &BiometricsUpsertRow) -> bool {
    row.hrv_rmssd_ms.is_some()
        || row.resting_hr_bpm.is_some()
        || row.sleep_duration_s.is_some()
        || row.sleep_deep_s.is_some()
        || row.sleep_rem_s.is_some()
        || row.sleep_light_s.is_some()
        || row.sleep_awake_s.is_some()
        || row.sleep_score.is_some()
        || row.body_battery_high.is_some()
        || row.body_battery_low.is_some()
        || row.body_battery_charged.is_some()
        || row.stress_avg.is_some()
        || row.steps.is_some()
        || row.spo2_avg.is_some()
        || row.weight_kg.is_some()
        || row.cycle_phase.is_some()
}

fn extract_day(val: Option<&Value>) -> Option<String> {
    let raw = val?.as_str()?;
    let slice = raw.get(0..10)?;
    if crate::runtime::is_valid_day(slice) {
        Some(slice.to_owned())
    } else {
        None
    }
}

fn val_as_f64(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite())
}

fn val_as_nonneg_f64(v: &Value) -> Option<f64> {
    val_as_f64(v).filter(|&f| f >= 0.0)
}

fn val_as_pos_f64(v: &Value) -> Option<f64> {
    val_as_f64(v).filter(|&f| f > 0.0)
}

fn val_as_i64(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| {
        v.as_f64()
            .filter(|f| f.is_finite())
            .map(|f| f.round() as i64)
    })
}

fn val_as_nonneg_i64(v: &Value) -> Option<i64> {
    val_as_i64(v).filter(|&i| i >= 0)
}

fn val_as_pos_i64(v: &Value) -> Option<i64> {
    val_as_i64(v).filter(|&i| i > 0)
}

fn val_as_pos_u16(v: &Value) -> Option<u16> {
    val_as_pos_i64(v).and_then(|i| u16::try_from(i).ok())
}
