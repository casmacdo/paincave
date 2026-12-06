This file is a merged representation of a subset of the codebase, containing specifically included files, combined into a single document by Repomix.

<file_summary>
This section contains a summary of this file.

<purpose>
This file contains a packed representation of a subset of the repository's contents that is considered the most important context.
It is designed to be easily consumable by AI systems for analysis, code review,
or other automated processes.
</purpose>

<file_format>
The content is organized as follows:
1. This summary section
2. Repository information
3. Directory structure
4. Repository files (if enabled)
5. Multiple file entries, each consisting of:
  - File path as an attribute
  - Full contents of the file
</file_format>

<usage_guidelines>
- This file should be treated as read-only. Any changes should be made to the
  original repository files, not this packed version.
- When processing this file, use the file path to distinguish
  between different files in the repository.
- Be aware that this file may contain sensitive information. Handle it with
  the same level of security as you would the original repository.
</usage_guidelines>

<notes>
- Some files may have been excluded based on .gitignore rules and Repomix's configuration
- Binary files are not included in this packed representation. Please refer to the Repository Structure section for a complete list of file paths, including binary files
- Only files matching these patterns are included: crates/paincave-worker/src/routes/athlete.rs, crates/paincave-worker/src/routes/calendar.rs, crates/paincave-worker/src/routes/fitness.rs, crates/paincave-worker/src/routes/rides.rs, crates/paincave-worker/src/routes/routes_api.rs, crates/paincave-worker/src/routes/strava.rs, crates/paincave-worker/src/routes/workouts.rs, crates/paincave-worker/src/services/fitness_service.rs, crates/paincave-worker/src/services/garmin_client.rs, crates/paincave-worker/src/services/garmin_sync.rs, crates/paincave-worker/src/services/pmc_store.rs, crates/paincave-worker/src/services/strava_client.rs
- Files matching patterns in .gitignore are excluded
- Files matching default ignore patterns are excluded
- Files are sorted by Git change count (files with more changes are at the bottom)
</notes>

</file_summary>

<directory_structure>
crates/
  paincave-worker/
    src/
      routes/
        athlete.rs
        calendar.rs
        fitness.rs
        rides.rs
        routes_api.rs
        strava.rs
        workouts.rs
      services/
        fitness_service.rs
        garmin_client.rs
        garmin_sync.rs
        pmc_store.rs
        strava_client.rs
</directory_structure>

<files>
This section contains the contents of the repository's files.

<file path="crates/paincave-worker/src/services/garmin_client.rs">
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

/// Structured error so HTTP 429 rate limits propagate cleanly to routes and D1 status.
#[derive(Debug, Clone)]
pub enum GarminClientError {
    RateLimited {
        message: String,
        retry_after_s: Option<u64>,
    },
    AuthFailed(String),
    Other(String),
}

impl GarminClientError {
    /// Human-readable message for logs and API error payloads.
    pub fn message(&self) -> &str {
        match self {
            Self::RateLimited { message, .. }
            | Self::AuthFailed(message)
            | Self::Other(message) => message,
        }
    }

    /// True if Garmin returned HTTP 429 Too Many Requests.
    pub fn is_rate_limited(&self) -> bool {
        matches!(self, Self::RateLimited { .. })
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
    let encrypted = encrypt_provider_secret(rt, trimmed).map_err(GarminClientError::Other)?;

    let (jwt, exp) = exchange_garmin_personal_token(rt, trimmed).await?;
    let encrypted_jwt = encrypt_provider_secret(rt, &jwt).map_err(GarminClientError::Other)?;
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
    .map_err(GarminClientError::Other)?;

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
            resp.text()
        )));
    }
    if !resp.is_ok() {
        return Err(GarminClientError::Other(format!(
            "Garmin token exchange failed ({}): {}",
            resp.status,
            resp.text()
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
        .map_err(GarminClientError::Other)?
        .ok_or_else(|| {
            GarminClientError::AuthFailed("Garmin Personal API is not connected".to_owned())
        })?;

    let cached_raw = row_opt_str(&row, "access_token").unwrap_or_default();
    let cached_exp = row_opt_i64(&row, "expires_at").unwrap_or(0);
    let now_s = now_unix_s(rt);
    if !cached_raw.is_empty()
        && cached_exp > now_s + 120
        && let Ok(cached_tok) = decrypt_provider_secret(rt, &cached_raw)
        && !cached_tok.is_empty()
    {
        return Ok(cached_tok);
    }

    let encrypted = row_opt_str(&row, "credentials_encrypted").ok_or_else(|| {
        GarminClientError::AuthFailed("Garmin Personal API credentials missing".to_owned())
    })?;
    let raw_key = decrypt_provider_secret(rt, &encrypted).map_err(GarminClientError::Other)?;

    let (fresh_tok, fresh_exp) = exchange_garmin_personal_token(rt, &raw_key).await?;
    let encrypted_jwt =
        encrypt_provider_secret(rt, &fresh_tok).map_err(GarminClientError::Other)?;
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
    .map_err(GarminClientError::Other)?;

    Ok(fresh_tok)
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
            resp.text()
        )));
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
        let activity_name = item
            .get("activityName")
            .and_then(|v| v.as_str())
            .unwrap_or("Garmin Activity")
            .to_owned();
        let type_key = item
            .get("activityType")
            .and_then(|at| at.get("typeKey"))
            .and_then(|v| v.as_str())
            .unwrap_or("other")
            .to_owned();
        let start_time_gmt = item
            .get("startTimeGMT")
            .or_else(|| item.get("startTimeLocal"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let duration_s = item.get("duration").and_then(val_as_f64).unwrap_or(0.0);
        let distance_m = item.get("distance").and_then(val_as_f64);
        let elevation_gain_m = item.get("elevationGain").and_then(val_as_f64);
        let avg_hr = item.get("averageHR").and_then(val_as_u16);
        let max_hr = item.get("maxHR").and_then(val_as_u16);
        let avg_cadence = item
            .get("averageRunningCadenceInStepsPerMinute")
            .or_else(|| item.get("averageBikingCadenceInRevPerMinute"))
            .and_then(val_as_u16);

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
    if !resp.is_ok() {
        return Err(GarminClientError::Other(format!(
            "Garmin FIT download failed ({}): {}",
            resp.status,
            resp.text()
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
    let mut got_v2_body_battery = false;
    for row in summary_items {
        let Some(day) = extract_day(row.get("calendarDate")) else {
            continue;
        };
        let rhr = row
            .get("restingHeartRate")
            .or_else(|| row.get("heartRate").and_then(|hr| hr.get("restingValue")))
            .and_then(val_as_i64);
        let steps = row
            .get("totalSteps")
            .or_else(|| row.get("movement").and_then(|m| m.get("steps")))
            .and_then(val_as_i64);
        let stress = row
            .get("averageStressLevel")
            .or_else(|| row.get("stress").and_then(|s| s.get("avgLevel")))
            .and_then(val_as_i64);
        let bb_high = row
            .get("bodyBatteryHighestValue")
            .or_else(|| row.get("bodyBattery").and_then(|b| b.get("maxValue")))
            .and_then(val_as_i64);
        let bb_low = row
            .get("bodyBatteryLowestValue")
            .or_else(|| row.get("bodyBattery").and_then(|b| b.get("minValue")))
            .and_then(val_as_i64);
        let bb_charged = row
            .get("bodyBatteryChargedValue")
            .or_else(|| row.get("bodyBattery").and_then(|b| b.get("chargedValue")))
            .and_then(val_as_i64);
        let spo2 = row
            .get("averageSpo2")
            .or_else(|| row.get("spo2").and_then(|s| s.get("avgValue")))
            .and_then(val_as_f64);

        if row
            .get("bodyBattery")
            .and_then(|b| b.get("maxValue"))
            .and_then(val_as_i64)
            .is_some()
        {
            got_v2_body_battery = true;
        }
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
            let rmssd = item
                .get("lastNightAvg")
                .or_else(|| item.get("weeklyAvg"))
                .and_then(val_as_f64);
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
            let total_s = s.get("sleepTimeSeconds").and_then(val_as_i64);
            let deep_s = s.get("deepSleepSeconds").and_then(val_as_i64);
            let rem_s = s.get("remSleepSeconds").and_then(val_as_i64);
            let light_s = s.get("lightSleepSeconds").and_then(val_as_i64);
            let awake_s = s.get("awakeSleepSeconds").and_then(val_as_i64);
            let score = s
                .get("sleepScores")
                .and_then(|sc| sc.get("overall"))
                .and_then(|o| o.get("value"))
                .or_else(|| s.get("sleepScore"))
                .and_then(val_as_i64);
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

    // 4. Body Battery fallback (skipped when v2 dailysummaries already supplied bodyBattery)
    if !got_v2_body_battery {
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
                let charged = b.get("charged").and_then(val_as_i64);
                let mut high: Option<i64> = None;
                let mut low: Option<i64> = None;
                if let Some(arr) = b.get("bodyBatteryValuesArray").and_then(|v| v.as_array()) {
                    for pair in arr {
                        if let Some(lvl) =
                            pair.as_array().and_then(|p| p.get(1)).and_then(val_as_i64)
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

fn val_as_i64(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| {
        v.as_f64()
            .filter(|f| f.is_finite())
            .map(|f| f.round() as i64)
    })
}

fn val_as_u16(v: &Value) -> Option<u16> {
    val_as_i64(v).and_then(|i| u16::try_from(i.max(0)).ok())
}
</file>

<file path="crates/paincave-worker/src/routes/athlete.rs">
//! `/api/athlete/*` routes: profile, dated thresholds, training blocks, and coaching notes.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::require_ui_auth;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, is_valid_day, normalize_timezone_name,
    now_iso_utc, pct_decode, row_bool, row_opt_f64, row_opt_i64, row_opt_str, row_str,
};
use crate::services::pmc_store::{
    format_block_row, get_effective_thresholds, get_or_create_profile,
};

#[derive(Debug, Deserialize)]
struct UpdateProfileBody {
    display_name: Option<String>,
    timezone: Option<String>,
    units: Option<String>,
    primary_sports: Option<Vec<String>>,
    features: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct CreateThresholdBody {
    effective_from: String,
    ftp_watts: Option<i64>,
    threshold_pace_s_per_km: Option<f64>,
    lthr_bpm: Option<i64>,
    hrmax_bpm: Option<i64>,
    hrrest_bpm: Option<i64>,
    cp_watts: Option<i64>,
    w_prime_j: Option<i64>,
    weight_kg: Option<f64>,
    notes: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpsertBlockBody {
    name: String,
    sport: Option<String>,
    goal_event: Option<String>,
    target_date: Option<String>,
    phase: String,
    start_date: String,
    end_date: Option<String>,
    weekly_hours_target: f64,
    constraints: Option<Value>,
    active: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct CreateNoteBody {
    category: String,
    sport: Option<String>,
    content: String,
}

/// Dispatch all `/api/athlete/*` routes.
pub async fn handle_athlete_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let uid = &auth.user_id;
    let path = req.path();

    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/athlete/profile") => get_profile(rt, uid).await,
        (HttpMethod::Put, "/api/athlete/profile") => put_profile(rt, uid, req).await,
        (HttpMethod::Get, "/api/athlete/thresholds") => list_thresholds(rt, uid).await,
        (HttpMethod::Post, "/api/athlete/thresholds") => create_threshold(rt, uid, req).await,
        (HttpMethod::Delete, p) if p.starts_with("/api/athlete/thresholds/") => {
            let id = p.strip_prefix("/api/athlete/thresholds/").unwrap_or("");
            delete_threshold(rt, uid, &pct_decode(id)).await
        }
        (HttpMethod::Get, "/api/athlete/blocks") => list_blocks(rt, uid).await,
        (HttpMethod::Post, "/api/athlete/blocks") => create_block(rt, uid, req).await,
        (HttpMethod::Put, p) if p.starts_with("/api/athlete/blocks/") => {
            let id = p.strip_prefix("/api/athlete/blocks/").unwrap_or("");
            update_block(rt, uid, &pct_decode(id), req).await
        }
        (HttpMethod::Get, "/api/athlete/notes") => list_notes(rt, uid, req).await,
        (HttpMethod::Post, "/api/athlete/notes") => create_note(rt, uid, req).await,
        (HttpMethod::Delete, p) if p.starts_with("/api/athlete/notes/") => {
            let id = p.strip_prefix("/api/athlete/notes/").unwrap_or("");
            archive_note(rt, uid, &pct_decode(id)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn get_profile(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    let profile = match get_or_create_profile(rt, user_id).await {
        Ok(p) => p,
        Err(e) => return AppResponse::error(500, e),
    };
    let latest_thresholds = match get_effective_thresholds(rt, user_id, None).await {
        Ok(t) => t,
        Err(e) => return AppResponse::error(500, e),
    };
    AppResponse::json(
        200,
        &json!({
            "profile": profile,
            "latest_thresholds": latest_thresholds,
        }),
    )
}

async fn put_profile(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: UpdateProfileBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(e) = get_or_create_profile(rt, user_id).await {
        return AppResponse::error(500, e);
    }

    let current = match rt
        .db_first(
            "SELECT * FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Profile not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let display_name = body
        .display_name
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| row_str(&current, "display_name"));
    let timezone = match body.timezone {
        Some(value) => match normalize_timezone_name(&value) {
            Some(tz) => tz,
            None => {
                return AppResponse::error(400, "timezone must be a valid IANA timezone name");
            }
        },
        None => row_str(&current, "timezone"),
    };
    let units = body.units.unwrap_or_else(|| row_str(&current, "units"));
    if units != "metric" && units != "imperial" {
        return AppResponse::error(400, "units must be metric or imperial");
    }

    let sports_json = match body.primary_sports {
        Some(list) => serde_json::to_string(&list).unwrap_or_else(|_| r#"["cycling"]"#.to_owned()),
        None => row_str(&current, "primary_sports_json"),
    };
    let features_json = match body.features {
        Some(val) => {
            serde_json::to_string(&val).unwrap_or_else(|_| r#"{"indoor_trainer":true}"#.to_owned())
        }
        None => row_str(&current, "features_json"),
    };
    let now = now_iso_utc(rt);

    if let Err(e) = rt
        .db_run(
            "UPDATE athlete_profile
             SET display_name = ?, timezone = ?, units = ?, primary_sports_json = ?, features_json = ?, updated_at = ?
             WHERE user_id = ?",
            &[
                SqlVal::from(display_name),
                SqlVal::from(timezone),
                SqlVal::from(units),
                SqlVal::from(sports_json),
                SqlVal::from(features_json),
                SqlVal::from(now),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    get_profile(rt, user_id).await
}

async fn list_thresholds(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    match rt
        .db_all(
            "SELECT * FROM athlete_thresholds WHERE user_id = ? ORDER BY effective_from DESC, created_at DESC",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(rows) => {
            let formatted: Vec<Value> = rows
                .iter()
                .map(|r| {
                    json!({
                        "id": row_str(r, "id"),
                        "effective_from": row_str(r, "effective_from"),
                        "ftp_watts": row_opt_i64(r, "ftp_watts"),
                        "threshold_pace_s_per_km": row_opt_f64(r, "threshold_pace_s_per_km"),
                        "lthr_bpm": row_opt_i64(r, "lthr_bpm"),
                        "hrmax_bpm": row_opt_i64(r, "hrmax_bpm"),
                        "hrrest_bpm": row_opt_i64(r, "hrrest_bpm"),
                        "cp_watts": row_opt_i64(r, "cp_watts"),
                        "w_prime_j": row_opt_i64(r, "w_prime_j"),
                        "weight_kg": row_opt_f64(r, "weight_kg"),
                        "notes": row_opt_str(r, "notes"),
                        "created_at": row_str(r, "created_at"),
                    })
                })
                .collect();
            AppResponse::json(200, &json!({ "thresholds": formatted }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn create_threshold(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: CreateThresholdBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if !is_valid_day(&body.effective_from) {
        return AppResponse::error(400, "effective_from must be YYYY-MM-DD");
    }
    if let Some(ftp) = body.ftp_watts
        && !(50..=600).contains(&ftp)
    {
        return AppResponse::error(400, "ftp_watts must be between 50 and 600");
    }
    if let Some(pace) = body.threshold_pace_s_per_km
        && !(120.0..=900.0).contains(&pace)
    {
        return AppResponse::error(400, "threshold_pace_s_per_km must be between 120 and 900");
    }
    if let Some(w) = body.weight_kg
        && !(35.0..=200.0).contains(&w)
    {
        return AppResponse::error(400, "weight_kg must be between 35 and 200");
    }

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    if let Err(e) = rt
        .db_run(
            "INSERT INTO athlete_thresholds (
               id, user_id, effective_from, ftp_watts, threshold_pace_s_per_km,
               lthr_bpm, hrmax_bpm, hrrest_bpm, cp_watts, w_prime_j, weight_kg, notes, created_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(body.effective_from.as_str()),
                SqlVal::from(body.ftp_watts),
                SqlVal::from(body.threshold_pace_s_per_km),
                SqlVal::from(body.lthr_bpm),
                SqlVal::from(body.hrmax_bpm),
                SqlVal::from(body.hrrest_bpm),
                SqlVal::from(body.cp_watts),
                SqlVal::from(body.w_prime_j),
                SqlVal::from(body.weight_kg),
                SqlVal::from(body.notes.as_deref()),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(400, e);
    }

    let row = match rt
        .db_first(
            "SELECT * FROM athlete_thresholds WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(500, "Threshold missing after insert"),
        Err(e) => return AppResponse::error(500, e),
    };
    AppResponse::json(201, &json!({ "threshold": row }))
}

async fn delete_threshold(rt: &dyn Runtime, user_id: &str, threshold_id: &str) -> AppResponse {
    if threshold_id.trim().is_empty() {
        return AppResponse::error(400, "Threshold id is required");
    }
    match rt
        .db_run(
            "DELETE FROM athlete_thresholds WHERE id = ? AND user_id = ?",
            &[SqlVal::from(threshold_id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(meta) if meta.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Threshold not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn list_blocks(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    match rt
        .db_all(
            "SELECT * FROM training_blocks WHERE user_id = ? ORDER BY active DESC, start_date DESC",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(rows) => {
            let blocks: Vec<Value> = rows.iter().map(format_block_row).collect();
            AppResponse::json(200, &json!({ "blocks": blocks }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

fn validate_block_body(body: &UpsertBlockBody) -> Result<(), String> {
    if body.name.trim().is_empty() {
        return Err("Block name is required".to_owned());
    }
    if !matches!(
        body.phase.as_str(),
        "base" | "build" | "peak" | "taper" | "recovery"
    ) {
        return Err("Invalid training block phase".to_owned());
    }
    if !is_valid_day(&body.start_date) {
        return Err("start_date must be YYYY-MM-DD".to_owned());
    }
    if let Some(ref end_d) = body.end_date
        && !end_d.is_empty()
        && !is_valid_day(end_d)
    {
        return Err("end_date must be YYYY-MM-DD".to_owned());
    }
    if let Some(ref end_d) = body.end_date
        && !end_d.is_empty()
        && body.start_date > *end_d
    {
        return Err("start_date must be on or before end_date".to_owned());
    }
    if let Some(ref sport) = body.sport
        && !matches!(
            sport.as_str(),
            "cycling" | "running" | "strength" | "mobility" | "other"
        )
    {
        return Err(format!("INVALID_REQUEST: unknown sport '{sport}'"));
    }
    if let Some(ref target) = body.target_date
        && !is_valid_day(target)
    {
        return Err("target_date must be YYYY-MM-DD".to_owned());
    }
    if !(body.weekly_hours_target > 0.0 && body.weekly_hours_target <= 35.0) {
        return Err("weekly_hours_target must be > 0 and <= 35".to_owned());
    }
    if let Some(constraints) = body.constraints.as_ref()
        && let Some(obj) = constraints.as_object()
    {
        let allowed = [
            "mon",
            "tue",
            "wed",
            "thu",
            "fri",
            "sat",
            "sun",
            "mon_max_min",
            "tue_max_min",
            "wed_max_min",
            "thu_max_min",
            "fri_max_min",
            "sat_max_min",
            "sun_max_min",
        ];
        for (key, value) in obj {
            if !allowed.contains(&key.as_str()) {
                return Err(format!("unknown training block constraint field '{key}'"));
            }
            if key.ends_with("_max_min") {
                let Some(n) = value.as_i64() else {
                    return Err(format!("constraint '{key}' must be an integer"));
                };
                if !(0..=1440).contains(&n) {
                    return Err(format!("constraint '{key}' must be within 0..=1440"));
                }
            } else if value.as_str().is_none_or(|v| v != "rest" && v != "train") {
                return Err(format!("constraint '{key}' must be 'rest' or 'train'"));
            }
        }
    } else if let Some(constraints) = body.constraints.as_ref()
        && !constraints.is_object()
    {
        return Err("constraints must be an object".to_owned());
    }
    Ok(())
}

async fn create_block(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: UpsertBlockBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(e) = validate_block_body(&body) {
        return AppResponse::error(400, e);
    }
    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    let constraints_json = body
        .constraints
        .as_ref()
        .and_then(|v| serde_json::to_string(v).ok())
        .unwrap_or_else(|| "{}".to_owned());
    let active = body.active.unwrap_or(true);

    if let Err(e) = rt
        .db_run(
            "INSERT INTO training_blocks (
               id, user_id, name, sport, goal_event, target_date, phase,
               start_date, end_date, weekly_hours_target, constraints_json, active, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(body.name.trim()),
                SqlVal::from(body.sport.as_deref()),
                SqlVal::from(body.goal_event.as_deref()),
                SqlVal::from(body.target_date.as_deref()),
                SqlVal::from(body.phase.as_str()),
                SqlVal::from(body.start_date.as_str()),
                SqlVal::from(body.end_date.as_deref()),
                SqlVal::from(body.weekly_hours_target),
                SqlVal::from(constraints_json),
                SqlVal::from(active),
                SqlVal::from(now.as_str()),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    match rt
        .db_first(
            "SELECT * FROM training_blocks WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(201, &json!({ "block": format_block_row(&r) })),
        _ => AppResponse::error(500, "Block missing after insert"),
    }
}

async fn update_block(
    rt: &dyn Runtime,
    user_id: &str,
    block_id: &str,
    req: &AppRequest,
) -> AppResponse {
    let body: UpsertBlockBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if let Err(e) = validate_block_body(&body) {
        return AppResponse::error(400, e);
    }
    let now = now_iso_utc(rt);
    let constraints_json = body
        .constraints
        .as_ref()
        .and_then(|v| serde_json::to_string(v).ok())
        .unwrap_or_else(|| "{}".to_owned());
    let active = body.active.unwrap_or(true);

    match rt
        .db_run(
            "UPDATE training_blocks
             SET name = ?, sport = ?, goal_event = ?, target_date = ?, phase = ?,
                 start_date = ?, end_date = ?, weekly_hours_target = ?,
                 constraints_json = ?, active = ?, updated_at = ?
             WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(body.name.trim()),
                SqlVal::from(body.sport.as_deref()),
                SqlVal::from(body.goal_event.as_deref()),
                SqlVal::from(body.target_date.as_deref()),
                SqlVal::from(body.phase.as_str()),
                SqlVal::from(body.start_date.as_str()),
                SqlVal::from(body.end_date.as_deref()),
                SqlVal::from(body.weekly_hours_target),
                SqlVal::from(constraints_json),
                SqlVal::from(active),
                SqlVal::from(now),
                SqlVal::from(block_id),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        Ok(m) if m.changes == 0 => return AppResponse::error(404, "Training block not found"),
        Err(e) => return AppResponse::error(500, e),
        Ok(_) => {}
    }

    match rt
        .db_first(
            "SELECT * FROM training_blocks WHERE id = ? AND user_id = ?",
            &[SqlVal::from(block_id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(200, &json!({ "block": format_block_row(&r) })),
        _ => AppResponse::error(404, "Training block not found"),
    }
}

async fn list_notes(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let include_archived = req.query_param("archived").as_deref() == Some("1");
    let sql = if include_archived {
        "SELECT * FROM coaching_notes WHERE user_id = ? ORDER BY active DESC, created_at DESC"
    } else {
        "SELECT * FROM coaching_notes WHERE user_id = ? AND active = 1 ORDER BY created_at DESC"
    };
    match rt.db_all(sql, &[SqlVal::from(user_id)]).await {
        Ok(rows) => {
            let notes: Vec<Value> = rows
                .iter()
                .map(|r| {
                    json!({
                        "id": row_str(r, "id"),
                        "category": row_str(r, "category"),
                        "sport": row_opt_str(r, "sport"),
                        "content": row_str(r, "content"),
                        "active": row_bool(r, "active"),
                        "created_at": row_str(r, "created_at"),
                        "updated_at": row_str(r, "updated_at"),
                    })
                })
                .collect();
            AppResponse::json(200, &json!({ "notes": notes }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn create_note(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: CreateNoteBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if !matches!(
        body.category.as_str(),
        "injury" | "preference" | "response" | "equipment" | "schedule" | "health" | "general"
    ) {
        return AppResponse::error(400, "Invalid coaching note category");
    }
    let content = body.content.trim();
    if content.is_empty() || content.chars().count() > 1000 {
        return AppResponse::error(400, "Note content must be 1..=1000 characters");
    }
    if let Some(ref s) = body.sport
        && !matches!(
            s.as_str(),
            "cycling" | "running" | "strength" | "mobility" | "other"
        )
    {
        return AppResponse::error(400, "Invalid sport tag");
    }

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    if let Err(e) = rt
        .db_run(
            "INSERT INTO coaching_notes (id, user_id, category, sport, content, active, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, 1, ?, ?)",
            &[
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(body.category.as_str()),
                SqlVal::from(body.sport.as_deref()),
                SqlVal::from(content),
                SqlVal::from(now.as_str()),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    match rt
        .db_first(
            "SELECT * FROM coaching_notes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(
            201,
            &json!({
                "note": {
                    "id": row_str(&r, "id"),
                    "category": row_str(&r, "category"),
                    "sport": row_opt_str(&r, "sport"),
                    "content": row_str(&r, "content"),
                    "active": row_bool(&r, "active"),
                    "created_at": row_str(&r, "created_at"),
                    "updated_at": row_str(&r, "updated_at"),
                }
            }),
        ),
        _ => AppResponse::error(500, "Note missing after insert"),
    }
}

async fn archive_note(rt: &dyn Runtime, user_id: &str, note_id: &str) -> AppResponse {
    let now = now_iso_utc(rt);
    match rt
        .db_run(
            "UPDATE coaching_notes SET active = 0, updated_at = ? WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(now),
                SqlVal::from(note_id),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        Ok(m) if m.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Note not found"),
        Err(e) => AppResponse::error(500, e),
    }
}
</file>

<file path="crates/paincave-worker/src/routes/calendar.rs">
//! `/api/calendar/*` routes: calendar view and planned session scheduling/rescheduling/deleting.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::require_ui_auth;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, is_valid_day, now_iso_utc, pct_decode,
    row_i64, row_opt_f64, row_opt_str, row_str,
};
use crate::services::rides_service::format_ride_row;
use crate::services::workouts_service::{ScheduleExclusion, check_schedule_warnings_excluding};

#[derive(Debug, Deserialize)]
struct ScheduleSessionBody {
    scheduled_date: String,
    workout_id: String,
    coach_rationale: Option<String>,
    replace_existing: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct PatchSessionBody {
    scheduled_date: Option<String>,
    status: Option<String>,
    coach_rationale: Option<String>,
}

/// Dispatch all `/api/calendar/*` routes.
pub async fn handle_calendar_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let uid = &auth.user_id;
    let path = req.path();

    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/calendar") => get_calendar(rt, uid, req).await,
        (HttpMethod::Post, "/api/calendar/sessions") => schedule_session(rt, uid, req).await,
        (HttpMethod::Patch, p) if p.starts_with("/api/calendar/sessions/") => {
            let id = p.strip_prefix("/api/calendar/sessions/").unwrap_or("");
            patch_session(rt, uid, &pct_decode(id), req).await
        }
        (HttpMethod::Delete, p) if p.starts_with("/api/calendar/sessions/") => {
            let id = p.strip_prefix("/api/calendar/sessions/").unwrap_or("");
            delete_session(rt, uid, &pct_decode(id)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn get_calendar(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let start = req.query_param("start").unwrap_or_default();
    let end = req.query_param("end").unwrap_or_default();
    if !is_valid_day(&start) || !is_valid_day(&end) {
        return AppResponse::error(
            400,
            "start and end query parameters must be valid YYYY-MM-DD",
        );
    }
    if start > end {
        return AppResponse::error(400, "start_date must be on or before end_date");
    }

    let planned = match rt
        .db_all(
            "SELECT ps.*, w.name AS workout_name, w.sport AS workout_sport, w.category AS workout_category,
                    w.duration_s AS workout_duration_s, w.predicted_tss AS workout_predicted_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id
             WHERE ps.user_id = ? AND ps.scheduled_date >= ? AND ps.scheduled_date <= ?
             ORDER BY ps.scheduled_date ASC, ps.created_at ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(start.as_str()),
                SqlVal::from(end.as_str()),
            ],
        )
        .await
    {
        Ok(rows) => rows
            .into_iter()
            .map(|r| {
                json!({
                    "id": row_str(&r, "id"),
                    "user_id": row_str(&r, "user_id"),
                    "scheduled_date": row_str(&r, "scheduled_date"),
                    "workout_id": row_str(&r, "workout_id"),
                    "status": row_str(&r, "status"),
                    "coach_rationale": row_str(&r, "coach_rationale"),
                    "completed_ride_uuid": row_opt_str(&r, "completed_ride_uuid"),
                    "created_at": row_str(&r, "created_at"),
                    "updated_at": row_str(&r, "updated_at"),
                    "workout_name": row_str(&r, "workout_name"),
                    "workout_sport": row_str(&r, "workout_sport"),
                    "workout_category": row_str(&r, "workout_category"),
                    "workout_duration_s": row_i64(&r, "workout_duration_s"),
                    "workout_predicted_tss": row_opt_f64(&r, "workout_predicted_tss"),
                })
            })
            .collect::<Vec<Value>>(),
        Err(e) => return AppResponse::error(500, e),
    };

    let rides = match rt
        .db_all(
            "SELECT * FROM rides WHERE user_id = ? AND ride_day >= ? AND ride_day <= ? ORDER BY started_at ASC",
            &[SqlVal::from(user_id), SqlVal::from(start), SqlVal::from(end)],
        )
        .await
    {
        Ok(rows) => rows.iter().map(format_ride_row).collect::<Vec<Value>>(),
        Err(e) => return AppResponse::error(500, e),
    };

    AppResponse::json(
        200,
        &json!({
            "planned_sessions": planned,
            "completed_rides": rides,
        }),
    )
}

async fn schedule_session(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: ScheduleSessionBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if !is_valid_day(&body.scheduled_date) {
        return AppResponse::error(400, "scheduled_date must be YYYY-MM-DD");
    }

    let workout = match rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[
                SqlVal::from(body.workout_id.as_str()),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        Ok(Some(w)) => w,
        Ok(None) => return AppResponse::error(404, "Workout not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let replace = body.replace_existing.unwrap_or(false);
    if !replace
        && rt
            .db_first(
                "SELECT id FROM planned_sessions
                 WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'",
                &[
                    SqlVal::from(user_id),
                    SqlVal::from(body.scheduled_date.as_str()),
                ],
            )
            .await
            .ok()
            .flatten()
            .is_some()
    {
        return AppResponse::error(
            409,
            "A planned session already exists on this date; pass replace_existing=true to overwrite",
        );
    }

    let exclusion = if replace {
        ScheduleExclusion::PlannedOnDate(&body.scheduled_date)
    } else {
        ScheduleExclusion::None
    };
    let warnings = match check_schedule_warnings_excluding(
        rt,
        user_id,
        &body.scheduled_date,
        &workout,
        exclusion,
    )
    .await
    {
        Ok(w) => w,
        Err(e) => return AppResponse::error(500, e),
    };

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    let rationale = body.coach_rationale.as_deref().unwrap_or("");
    let insert_sql = "INSERT INTO planned_sessions (
               id, user_id, scheduled_date, workout_id, status, coach_rationale, created_at, updated_at
             ) VALUES (?, ?, ?, ?, 'planned', ?, ?, ?)";
    let insert_params = vec![
        SqlVal::from(id.as_str()),
        SqlVal::from(user_id),
        SqlVal::from(body.scheduled_date.as_str()),
        SqlVal::from(body.workout_id.as_str()),
        SqlVal::from(rationale),
        SqlVal::from(now.as_str()),
        SqlVal::from(now),
    ];

    let write_res = if replace {
        rt.db_batch(vec![
            (
                "DELETE FROM planned_sessions WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'".to_owned(),
                vec![
                    SqlVal::from(user_id),
                    SqlVal::from(body.scheduled_date.as_str()),
                ],
            ),
            (insert_sql.to_owned(), insert_params),
        ])
        .await
    } else {
        rt.db_run(insert_sql, &insert_params).await.map(|_| ())
    };
    if let Err(e) = write_res {
        return AppResponse::error(500, e);
    }

    match rt
        .db_first(
            "SELECT ps.*, w.name AS workout_name, w.sport AS workout_sport
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id
             WHERE ps.id = ? AND ps.user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => AppResponse::json(201, &json!({ "session": row, "warnings": warnings })),
        _ => AppResponse::error(500, "Session missing after insert"),
    }
}

async fn patch_session(rt: &dyn Runtime, user_id: &str, id: &str, req: &AppRequest) -> AppResponse {
    let body: PatchSessionBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    let Some(existing) = rt
        .db_first(
            "SELECT * FROM planned_sessions WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Planned session not found");
    };

    let scheduled_date = match body.scheduled_date {
        Some(ref d) => {
            if !is_valid_day(d) {
                return AppResponse::error(400, "scheduled_date must be YYYY-MM-DD");
            }
            d.clone()
        }
        None => row_str(&existing, "scheduled_date"),
    };
    let status = match body.status {
        Some(ref s) => {
            if !matches!(s.as_str(), "planned" | "completed" | "skipped") {
                return AppResponse::error(400, "status must be planned, completed, or skipped");
            }
            s.clone()
        }
        None => row_str(&existing, "status"),
    };
    let rationale = body
        .coach_rationale
        .unwrap_or_else(|| row_str(&existing, "coach_rationale"));
    let now = now_iso_utc(rt);

    if let Err(e) = rt
        .db_run(
            "UPDATE planned_sessions SET scheduled_date = ?, status = ?, coach_rationale = ?, updated_at = ? WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(scheduled_date),
                SqlVal::from(status),
                SqlVal::from(rationale),
                SqlVal::from(now),
                SqlVal::from(id),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    match rt
        .db_first(
            "SELECT * FROM planned_sessions WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => AppResponse::json(200, &json!({ "session": row })),
        _ => AppResponse::error(404, "Planned session not found"),
    }
}

async fn delete_session(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    match rt
        .db_run(
            "DELETE FROM planned_sessions WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(m) if m.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Planned session not found"),
        Err(e) => AppResponse::error(500, e),
    }
}
</file>

<file path="crates/paincave-worker/src/routes/fitness.rs">
//! `/api/fitness/*` routes: PMC + MMP + CP overview and 7d/60d biometrics history.

use serde::Deserialize;

use crate::auth::require_ui_auth;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, is_valid_day, local_day, row_str,
    today_utc_day,
};
use crate::services::fitness_service::{get_biometrics_history, get_fitness_overview};
use crate::services::rides_service::{BiometricsUpsertRow, upsert_daily_biometrics_batch};

#[derive(Debug, Deserialize)]
struct PolarHrvBody {
    #[serde(default)]
    day: Option<String>,
    hrv_rmssd_ms: f64,
    average_hr_bpm: Option<i64>,
    rr_count: u32,
    duration_s: u32,
}

/// Dispatch all `/api/fitness/*` routes.
pub async fn handle_fitness_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let path = req.path();
    let days = req.query_param("days").and_then(|s| s.parse::<i64>().ok());

    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/fitness/overview") => {
            match get_fitness_overview(rt, &auth.user_id, days.unwrap_or(42)).await {
                Ok(data) => AppResponse::json(200, &data),
                Err(e) => AppResponse::error(500, e),
            }
        }
        (HttpMethod::Get, "/api/fitness/biometrics") => {
            match get_biometrics_history(rt, &auth.user_id, days.unwrap_or(30)).await {
                Ok(data) => AppResponse::json(200, &data),
                Err(e) => AppResponse::error(500, e),
            }
        }
        (HttpMethod::Post, "/api/fitness/biometrics/polar") => {
            let body: PolarHrvBody = match req.json() {
                Ok(body) => body,
                Err(error) => return AppResponse::error(400, error),
            };
            if !body.hrv_rmssd_ms.is_finite() || !(10.0..=300.0).contains(&body.hrv_rmssd_ms) {
                return AppResponse::error(400, "hrv_rmssd_ms must be finite and within 10..=300");
            }
            if !(60..=900).contains(&body.duration_s) || body.rr_count < 120 {
                return AppResponse::error(
                    400,
                    "duration_s must be within 60..=900 and rr_count must be at least 120",
                );
            }
            if let Some(hr) = body.average_hr_bpm
                && !(25..=255).contains(&hr)
            {
                return AppResponse::error(400, "average_hr_bpm must be within 25..=255");
            }
            let day = match body.day.as_deref() {
                Some(day) if is_valid_day(day) => day.to_owned(),
                Some(_) => {
                    return AppResponse::error(400, "day must use YYYY-MM-DD");
                }
                None => match rt
                    .db_first(
                        "SELECT timezone FROM athlete_profile WHERE user_id = ?",
                        &[SqlVal::from(auth.user_id.as_str())],
                    )
                    .await
                {
                    Ok(Some(row)) => local_day(rt, row_str(&row, "timezone").as_str()),
                    _ => today_utc_day(rt),
                },
            };
            let raw_json = serde_json::json!({
                "sensor": "polar_h10",
                "duration_s": body.duration_s,
                "rr_count": body.rr_count,
                "average_hr_bpm": body.average_hr_bpm,
            })
            .to_string();
            let rows = vec![BiometricsUpsertRow {
                day,
                hrv_rmssd_ms: Some(body.hrv_rmssd_ms),
                hrv_status: Some("polar_resting".to_owned()),
                resting_hr_bpm: body.average_hr_bpm,
                raw_json: Some(raw_json),
                source: Some("polar_h10".to_owned()),
                ..BiometricsUpsertRow::default()
            }];
            match upsert_daily_biometrics_batch(rt, &auth.user_id, &rows).await {
                Ok(upserted) => AppResponse::json(
                    200,
                    &serde_json::json!({ "ok": true, "upserted": upserted }),
                ),
                Err(error) => AppResponse::error(500, error),
            }
        }
        _ => AppResponse::error(404, "Not found"),
    }
}
</file>

<file path="crates/paincave-worker/src/routes/routes_api.rs">
//! `/api/routes/*` endpoints (UI-only SIM route presets, GPX upload, FIT GPS extraction, route editing, and default loop).

use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::require_ui_auth;
use crate::multipart::parse_multipart;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, R2PutMeta, Runtime, SqlRow, SqlVal, now_iso_utc,
    pct_decode, row_f64, row_i64, row_opt_str, row_str,
};
use paincave_core::fit::{parse_fit_records, unwrap_fit_zip_bytes_checked};
use paincave_core::protocol::RoutePoint;
use paincave_core::routes::{
    AnalyzedRoute, BuiltInRoutePreset, analyze_route_points, built_in_route_presets,
    extract_route_from_samples, get_built_in_route_preset, mont_royal_circuit_preset,
    parse_gpx_route, trim_route_points,
};

#[derive(Debug, Deserialize)]
struct GpxJsonBody {
    name: Option<String>,
    gpx_xml: String,
}

#[derive(Debug, Deserialize)]
struct UpdateRouteBody {
    name: Option<String>,
    loop_route: Option<bool>,
    trim_start_idx: Option<usize>,
    trim_end_idx: Option<usize>,
    save_as_copy: Option<bool>,
    set_default: Option<bool>,
}

const DEFAULT_FALLBACK_PRESET_ID: &str = "preset-mont-royal-loop";

/// Dispatch all `/api/routes/*` endpoints.
pub async fn handle_route_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let uid = &auth.user_id;
    let path = req.path();

    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/routes") => list_routes(rt, uid).await,
        (HttpMethod::Get, "/api/routes/default") => get_default_route(rt, uid).await,
        (HttpMethod::Post, "/api/routes/gpx") => import_gpx_route(rt, uid, req).await,
        (HttpMethod::Post, p) if p.starts_with("/api/routes/from-ride/") => {
            let uuid = p.strip_prefix("/api/routes/from-ride/").unwrap_or("");
            extract_from_ride(rt, uid, &pct_decode(uuid)).await
        }
        (HttpMethod::Post, p) if p.starts_with("/api/routes/") && p.ends_with("/default") => {
            let id = p
                .strip_prefix("/api/routes/")
                .and_then(|s| s.strip_suffix("/default"))
                .unwrap_or("");
            set_default_route(rt, uid, &pct_decode(id)).await
        }
        (HttpMethod::Patch, p) if p.starts_with("/api/routes/") => {
            let id = p.strip_prefix("/api/routes/").unwrap_or("");
            update_route(rt, uid, &pct_decode(id), req).await
        }
        (HttpMethod::Get, p) if p.starts_with("/api/routes/") => {
            let id = p.strip_prefix("/api/routes/").unwrap_or("");
            get_route(rt, uid, &pct_decode(id)).await
        }
        (HttpMethod::Delete, p) if p.starts_with("/api/routes/") => {
            let id = p.strip_prefix("/api/routes/").unwrap_or("");
            delete_route(rt, uid, &pct_decode(id)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

fn all_presets() -> Vec<BuiltInRoutePreset> {
    let mut presets = vec![mont_royal_circuit_preset()];
    presets.extend(built_in_route_presets());
    presets
}

fn format_preset_summary(preset: &BuiltInRoutePreset, default_route_id: &str) -> Value {
    json!({
        "id": preset.id,
        "name": preset.name,
        "description": preset.description,
        "source": "preset",
        "is_preset": true,
        "distance_m": preset.distance_m,
        "total_ascent_m": preset.total_ascent_m,
        "total_descent_m": preset.total_descent_m,
        "max_grade_pct": preset.max_grade_pct,
        "loop_route": preset.loop_route,
        "is_default": preset.id == default_route_id,
        "point_count": preset.points.len(),
    })
}

fn format_user_route_summary(r: &SqlRow, default_route_id: &str) -> Value {
    let id = row_str(r, "id");
    let loop_route = r
        .get("loop_route")
        .map(|_| row_i64(r, "loop_route") != 0)
        .unwrap_or(true);
    json!({
        "id": id,
        "user_id": row_str(r, "user_id"),
        "name": row_str(r, "name"),
        "source": row_str(r, "source"),
        "is_preset": false,
        "distance_m": row_f64(r, "distance_m"),
        "total_ascent_m": row_f64(r, "total_ascent_m"),
        "max_grade_pct": row_f64(r, "max_grade_pct"),
        "loop_route": loop_route,
        "is_default": id == default_route_id,
        "point_count": row_i64(r, "point_count"),
        "created_at": row_str(r, "created_at"),
    })
}

async fn resolve_default_route_id(rt: &dyn Runtime, user_id: &str, user_rows: &[SqlRow]) -> String {
    if let Ok(Some(prof)) = rt
        .db_first(
            "SELECT default_route_id FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await
        && let Some(configured) = row_opt_str(&prof, "default_route_id")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    {
        let valid = get_built_in_route_preset(&configured).is_some()
            || user_rows
                .iter()
                .any(|r| row_str(r, "id") == configured.as_str());
        if valid {
            return configured;
        }
    }

    if let Some(custom) = user_rows
        .iter()
        .find(|r| row_f64(r, "distance_m") >= 5000.0)
    {
        return row_str(custom, "id");
    }

    DEFAULT_FALLBACK_PRESET_ID.to_owned()
}

async fn load_user_route_rows(rt: &dyn Runtime, user_id: &str) -> Result<Vec<SqlRow>, String> {
    rt.db_all(
        "SELECT * FROM routes WHERE user_id = ? ORDER BY created_at DESC",
        &[SqlVal::from(user_id)],
    )
    .await
}

async fn list_routes(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    let rows = match load_user_route_rows(rt, user_id).await {
        Ok(r) => r,
        Err(e) => return AppResponse::error(500, e),
    };
    let default_id = resolve_default_route_id(rt, user_id, &rows).await;

    let mut routes: Vec<Value> = rows
        .iter()
        .map(|r| format_user_route_summary(r, &default_id))
        .collect();
    for preset in all_presets() {
        routes.push(format_preset_summary(&preset, &default_id));
    }

    AppResponse::json(200, &json!({ "routes": routes }))
}

async fn get_default_route(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    let rows = match load_user_route_rows(rt, user_id).await {
        Ok(r) => r,
        Err(e) => return AppResponse::error(500, e),
    };
    let default_id = resolve_default_route_id(rt, user_id, &rows).await;
    get_route_with_default(rt, user_id, &default_id, &default_id).await
}

async fn get_route(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    let rows = match load_user_route_rows(rt, user_id).await {
        Ok(r) => r,
        Err(e) => return AppResponse::error(500, e),
    };
    let default_id = resolve_default_route_id(rt, user_id, &rows).await;
    get_route_with_default(rt, user_id, id, &default_id).await
}

async fn get_route_with_default(
    rt: &dyn Runtime,
    user_id: &str,
    id: &str,
    default_id: &str,
) -> AppResponse {
    if let Some(preset) = get_built_in_route_preset(id) {
        return AppResponse::json(
            200,
            &json!({
                "route": format_preset_summary(&preset, default_id),
                "points": preset.points,
            }),
        );
    }

    let Some(row) = rt
        .db_first(
            "SELECT * FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Route not found");
    };

    let key = row_str(&row, "r2_route_key");
    let Some(raw) = rt.r2_get(&key).await.ok().flatten() else {
        return AppResponse::error(404, "Route geometry missing from storage");
    };
    let parsed: Value = serde_json::from_slice(&raw).unwrap_or_else(|_| json!({ "points": [] }));
    let points = parsed.get("points").cloned().unwrap_or_else(|| json!([]));

    AppResponse::json(
        200,
        &json!({
            "route": format_user_route_summary(&row, default_id),
            "points": points,
        }),
    )
}

async fn load_route_points_for_edit(
    rt: &dyn Runtime,
    user_id: &str,
    id: &str,
) -> Result<(bool, Option<SqlRow>, Vec<RoutePoint>, String, bool), AppResponse> {
    if let Some(preset) = get_built_in_route_preset(id) {
        return Ok((true, None, preset.points, preset.name, preset.loop_route));
    }

    let Some(row) = rt
        .db_first(
            "SELECT * FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
        .ok()
        .flatten()
    else {
        return Err(AppResponse::error(404, "Route not found"));
    };

    let key = row_str(&row, "r2_route_key");
    let Some(raw) = rt.r2_get(&key).await.ok().flatten() else {
        return Err(AppResponse::error(
            404,
            "Route geometry missing from storage",
        ));
    };
    let parsed: Value = serde_json::from_slice(&raw).unwrap_or_else(|_| json!({ "points": [] }));
    let points: Vec<RoutePoint> = parsed
        .get("points")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let name = row_str(&row, "name");
    let loop_route = row
        .get("loop_route")
        .map(|_| row_i64(&row, "loop_route") != 0)
        .unwrap_or(true);
    Ok((false, Some(row), points, name, loop_route))
}

async fn persist_user_route(
    rt: &dyn Runtime,
    user_id: &str,
    source: &str,
    analyzed: &AnalyzedRoute,
    override_name: Option<&str>,
    loop_route: bool,
    default_route_id: Option<&str>,
) -> Result<(Value, Value, String), String> {
    let id = paincave_core::crypto::generate_uuid_v4();
    let r2_key = format!("users/{user_id}/routes/{id}.json");
    let name = override_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&analyzed.name);
    let now = now_iso_utc(rt);

    let payload_bytes = serde_json::to_vec(&json!({ "points": analyzed.points }))
        .map_err(|e| format!("Failed to serialize route points: {e}"))?;
    rt.r2_put(
        &r2_key,
        payload_bytes,
        R2PutMeta {
            content_type: Some("application/json".to_owned()),
            custom: vec![
                ("user_id".to_owned(), user_id.to_owned()),
                ("route_id".to_owned(), id.clone()),
            ],
        },
    )
    .await?;

    rt.db_run(
        "INSERT INTO routes (
           id, user_id, name, source, distance_m, total_ascent_m, max_grade_pct,
           point_count, loop_route, r2_route_key, created_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            SqlVal::from(id.as_str()),
            SqlVal::from(user_id),
            SqlVal::from(name),
            SqlVal::from(source),
            SqlVal::from(analyzed.distance_m),
            SqlVal::from(analyzed.total_ascent_m),
            SqlVal::from(analyzed.max_grade_pct),
            SqlVal::from(analyzed.points.len()),
            SqlVal::from(loop_route),
            SqlVal::from(r2_key),
            SqlVal::from(now),
        ],
    )
    .await?;

    let row = rt
        .db_first(
            "SELECT * FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Route missing after insert".to_owned())?;

    let points_val = serde_json::to_value(&analyzed.points).unwrap_or_else(|_| json!([]));
    let resolved_def = default_route_id.unwrap_or("");
    Ok((
        format_user_route_summary(&row, resolved_def),
        points_val,
        id,
    ))
}

async fn update_route(rt: &dyn Runtime, user_id: &str, id: &str, req: &AppRequest) -> AppResponse {
    let body: UpdateRouteBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };

    let (is_preset, row_opt, points, cur_name, cur_loop) =
        match load_route_points_for_edit(rt, user_id, id).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };

    let save_as_copy = body.save_as_copy.unwrap_or(false);
    if is_preset && !save_as_copy {
        return AppResponse::error(
            400,
            "Built-in presets cannot be edited in place; save as a copy instead",
        );
    }

    let next_name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(140).collect::<String>())
        .unwrap_or_else(|| {
            if save_as_copy {
                format!("{cur_name} (Edit)").chars().take(140).collect()
            } else {
                cur_name.clone()
            }
        });
    let next_loop = body.loop_route.unwrap_or(cur_loop);
    let wants_trim = body.trim_start_idx.is_some() || body.trim_end_idx.is_some();

    let analyzed_opt = if wants_trim {
        let start_idx = body.trim_start_idx.unwrap_or(0);
        let end_idx = body
            .trim_end_idx
            .unwrap_or_else(|| points.len().saturating_sub(1));
        match trim_route_points(&points, start_idx, end_idx, &next_name) {
            Ok(a) => Some(a),
            Err(e) => return AppResponse::error(400, e),
        }
    } else if save_as_copy {
        match analyze_route_points(&points, &next_name, 900) {
            Ok(a) => Some(a),
            Err(e) => return AppResponse::error(400, e),
        }
    } else {
        None
    };

    if save_as_copy {
        let Some(ref analyzed) = analyzed_opt else {
            return AppResponse::error(400, "Route copy requires valid points");
        };
        let source = row_opt
            .as_ref()
            .map(|r| row_str(r, "source"))
            .unwrap_or_else(|| "gpx".to_owned());
        let persist_source = if source == "preset" {
            "gpx"
        } else {
            source.as_str()
        };
        let set_default = body.set_default.unwrap_or(false);
        let (_, points_val, new_id) = match persist_user_route(
            rt,
            user_id,
            persist_source,
            analyzed,
            Some(&next_name),
            next_loop,
            None,
        )
        .await
        {
            Ok(res) => res,
            Err(e) => return AppResponse::error(500, e),
        };
        if set_default {
            let _ = rt
                .db_run(
                    "UPDATE athlete_profile SET default_route_id = ? WHERE user_id = ?",
                    &[SqlVal::from(new_id.as_str()), SqlVal::from(user_id)],
                )
                .await;
        }
        let rows = load_user_route_rows(rt, user_id).await.unwrap_or_default();
        let default_id = resolve_default_route_id(rt, user_id, &rows).await;
        let row = rt
            .db_first(
                "SELECT * FROM routes WHERE id = ? AND user_id = ?",
                &[SqlVal::from(new_id.as_str()), SqlVal::from(user_id)],
            )
            .await
            .ok()
            .flatten();
        let route_val = row
            .as_ref()
            .map(|r| format_user_route_summary(r, &default_id))
            .unwrap_or_else(|| json!({ "id": new_id, "name": next_name }));
        return AppResponse::json(201, &json!({ "route": route_val, "points": points_val }));
    }

    let Some(row) = row_opt else {
        return AppResponse::error(404, "Route not found");
    };
    let r2_key = row_str(&row, "r2_route_key");

    if let Some(ref analyzed) = analyzed_opt {
        let payload_bytes = match serde_json::to_vec(&json!({ "points": analyzed.points })) {
            Ok(b) => b,
            Err(e) => return AppResponse::error(500, e.to_string()),
        };
        if let Err(e) = rt
            .r2_put(
                &r2_key,
                payload_bytes,
                R2PutMeta {
                    content_type: Some("application/json".to_owned()),
                    custom: vec![
                        ("user_id".to_owned(), user_id.to_owned()),
                        ("route_id".to_owned(), id.to_owned()),
                    ],
                },
            )
            .await
        {
            return AppResponse::error(500, e);
        }
        if let Err(e) = rt
            .db_run(
                "UPDATE routes
                 SET name = ?, loop_route = ?, distance_m = ?, total_ascent_m = ?, max_grade_pct = ?, point_count = ?
                 WHERE id = ? AND user_id = ?",
                &[
                    SqlVal::from(next_name.as_str()),
                    SqlVal::from(next_loop),
                    SqlVal::from(analyzed.distance_m),
                    SqlVal::from(analyzed.total_ascent_m),
                    SqlVal::from(analyzed.max_grade_pct),
                    SqlVal::from(analyzed.points.len()),
                    SqlVal::from(id),
                    SqlVal::from(user_id),
                ],
            )
            .await
        {
            return AppResponse::error(500, e);
        }
    } else if let Err(e) = rt
        .db_run(
            "UPDATE routes SET name = ?, loop_route = ? WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(next_name.as_str()),
                SqlVal::from(next_loop),
                SqlVal::from(id),
                SqlVal::from(user_id),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    if body.set_default == Some(true) {
        let _ = rt
            .db_run(
                "UPDATE athlete_profile SET default_route_id = ? WHERE user_id = ?",
                &[SqlVal::from(id), SqlVal::from(user_id)],
            )
            .await;
    }

    get_route(rt, user_id, id).await
}

async fn set_default_route(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    let valid = if get_built_in_route_preset(id).is_some() {
        true
    } else {
        rt.db_first(
            "SELECT id FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
        .ok()
        .flatten()
        .is_some()
    };
    if !valid {
        return AppResponse::error(404, "Route not found");
    }

    if let Err(e) = rt
        .db_run(
            "UPDATE athlete_profile SET default_route_id = ? WHERE user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    AppResponse::json(200, &json!({ "ok": true, "default_route_id": id }))
}

async fn import_gpx_route(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let ct = req.header("Content-Type").unwrap_or("");
    let (name_override, gpx_xml): (Option<String>, String) =
        if ct.to_ascii_lowercase().contains("multipart/form-data") {
            let parts = match parse_multipart(ct, &req.body) {
                Ok(p) => p,
                Err(e) => return AppResponse::error(400, e),
            };
            let name = parts
                .iter()
                .find(|p| p.name == "name")
                .map(|p| String::from_utf8_lossy(&p.data).into_owned());
            let Some(file_part) = parts.iter().find(|p| p.name == "file") else {
                return AppResponse::error(400, "Missing multipart file field");
            };
            if file_part.data.len() > 5 * 1024 * 1024 {
                return AppResponse::error(400, "GPX file exceeds 5MB limit");
            }
            (name, String::from_utf8_lossy(&file_part.data).into_owned())
        } else {
            let body: GpxJsonBody = match req.json() {
                Ok(b) => b,
                Err(e) => return AppResponse::error(400, e),
            };
            if body.gpx_xml.len() > 5 * 1024 * 1024 {
                return AppResponse::error(400, "GPX payload exceeds 5MB limit");
            }
            (body.name, body.gpx_xml)
        };

    let fallback_name = name_override
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Imported Route");
    let analyzed = match parse_gpx_route(&gpx_xml, fallback_name) {
        Ok(a) => a,
        Err(e) => return AppResponse::error(400, e),
    };

    match persist_user_route(
        rt,
        user_id,
        "gpx",
        &analyzed,
        name_override.as_deref(),
        true,
        None,
    )
    .await
    {
        Ok((route, points, _)) => {
            AppResponse::json(201, &json!({ "route": route, "points": points }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn extract_from_ride(rt: &dyn Runtime, user_id: &str, ride_uuid: &str) -> AppResponse {
    let Some(ride) = rt
        .db_first(
            "SELECT name, r2_fit_key FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(user_id)],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Ride not found");
    };
    let r2_key = row_str(&ride, "r2_fit_key");
    let Some(raw) = rt.r2_get(&r2_key).await.ok().flatten() else {
        return AppResponse::error(404, "FIT file missing from storage");
    };
    let fit_bytes = match unwrap_fit_zip_bytes_checked(&raw) {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, format!("Invalid FIT archive: {e}")),
    };
    let parsed = match parse_fit_records(&fit_bytes) {
        Ok(p) => p,
        Err(e) => return AppResponse::error(400, e),
    };

    let route_name = format!("{} Route", row_str(&ride, "name"));
    let analyzed = match extract_route_from_samples(&parsed.samples, &route_name) {
        Ok(a) => a,
        Err(e) => return AppResponse::error(400, e),
    };

    match persist_user_route(rt, user_id, "fit_extract", &analyzed, None, true, None).await {
        Ok((route, points, _)) => {
            AppResponse::json(201, &json!({ "route": route, "points": points }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn delete_route(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    if get_built_in_route_preset(id).is_some() {
        return AppResponse::error(400, "Built-in route presets cannot be deleted");
    }
    let Some(row) = rt
        .db_first(
            "SELECT r2_route_key FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Route not found");
    };

    let r2_key = row_str(&row, "r2_route_key");
    let _ = rt.r2_delete(&r2_key).await;
    let _ = rt
        .db_run(
            "UPDATE athlete_profile SET default_route_id = NULL WHERE user_id = ? AND default_route_id = ?",
            &[SqlVal::from(user_id), SqlVal::from(id)],
        )
        .await;
    match rt
        .db_run(
            "DELETE FROM routes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(_) => AppResponse::json(200, &json!({ "ok": true })),
        Err(e) => AppResponse::error(500, e),
    }
}
</file>

<file path="crates/paincave-worker/src/routes/strava.rs">
//! `/api/strava/*` endpoints: connection status, OAuth connect, CSRF callback, and manual retry.

use serde_json::json;

use crate::auth::{
    clear_cookie_header, get_better_auth_session_user, is_https_request, require_bridge_or_ui_auth,
    require_ui_auth, timing_safe_compare,
};
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, now_iso_utc, now_unix_s, pct_decode,
    row_opt_i64, row_opt_str, row_str,
};
use crate::services::strava_client::{
    build_strava_authorize_url, exchange_strava_code, is_strava_configured, upload_fit_to_strava,
};

const STRAVA_STATE_TTL_SECS: i64 = 600;
const STRAVA_STATE_COOKIE_HTTPS: &str = "__Secure-paincave_strava_state";
const STRAVA_STATE_COOKIE_HTTP: &str = "paincave_strava_state";

/// Dispatch all `/api/strava/*` routes.
pub async fn handle_strava_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let path = req.path();
    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/strava/status") => strava_status(rt, req).await,
        (HttpMethod::Get, "/api/strava/connect") => strava_connect(rt, req).await,
        (HttpMethod::Get, "/api/strava/callback") => strava_callback(rt, req).await,
        (HttpMethod::Post, p) if p.starts_with("/api/strava/retry/") => {
            let uuid = p.strip_prefix("/api/strava/retry/").unwrap_or("");
            strava_retry(rt, req, &pct_decode(uuid)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn strava_status(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let configured = is_strava_configured(rt);
    let conn = rt
        .db_first(
            "SELECT external_athlete_id, scope, expires_at
             FROM provider_connections WHERE user_id = ? AND provider = 'strava'",
            &[SqlVal::from(auth.user_id)],
        )
        .await
        .ok()
        .flatten();

    match conn {
        Some(r) => AppResponse::json(
            200,
            &json!({
                "configured": configured,
                "connected": true,
                "athlete_external_id": row_opt_str(&r, "external_athlete_id"),
                "scope": row_opt_str(&r, "scope"),
                "expires_at": row_opt_i64(&r, "expires_at"),
            }),
        ),
        None => AppResponse::json(
            200,
            &json!({
                "configured": configured,
                "connected": false,
                "athlete_external_id": null,
                "scope": null,
                "expires_at": null,
            }),
        ),
    }
}

async fn strava_connect(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_bridge_or_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    if !is_strava_configured(rt) {
        return AppResponse::error(503, "Strava OAuth is not configured");
    }

    let raw_state = paincave_core::crypto::generate_secure_token_hex(24);
    let state_hash = paincave_core::crypto::sha256_hex(raw_state.as_bytes());
    let expires_at = now_unix_s(rt) + STRAVA_STATE_TTL_SECS;
    let now = now_iso_utc(rt);

    if let Err(e) = rt
        .db_run(
            "INSERT INTO oauth_states (state_hash, user_id, provider, expires_at, created_at)
             VALUES (?, ?, 'strava', ?, ?)",
            &[
                SqlVal::from(state_hash.as_str()),
                SqlVal::from(auth.user_id),
                SqlVal::from(expires_at),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    let authorize_url = match build_strava_authorize_url(rt, req, &raw_state) {
        Ok(u) => u,
        Err(e) => return AppResponse::error(500, e),
    };

    let is_https = is_https_request(rt, req);
    let state_cookie_val = format!(
        "{}={}; Path=/api/strava/callback; HttpOnly; SameSite=Lax; Max-Age={STRAVA_STATE_TTL_SECS}{}",
        if is_https {
            STRAVA_STATE_COOKIE_HTTPS
        } else {
            STRAVA_STATE_COOKIE_HTTP
        },
        state_hash,
        if is_https { "; Secure" } else { "" },
    );

    if req.query_param("mode").as_deref() == Some("json") {
        return AppResponse::json(200, &json!({ "authorize_url": authorize_url }))
            .append_header("Set-Cookie", state_cookie_val);
    }

    AppResponse::redirect(authorize_url).append_header("Set-Cookie", state_cookie_val)
}

fn with_cleared_strava_state_cookie(
    resp: AppResponse,
    rt: &dyn Runtime,
    req: &AppRequest,
) -> AppResponse {
    let is_https = is_https_request(rt, req);
    resp.append_header(
        "Set-Cookie",
        clear_cookie_header(STRAVA_STATE_COOKIE_HTTPS, true),
    )
    .append_header(
        "Set-Cookie",
        clear_cookie_header(STRAVA_STATE_COOKIE_HTTP, is_https),
    )
}

async fn strava_callback(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if let Some(err) = req.query_param("error") {
        return with_cleared_strava_state_cookie(
            AppResponse::error(400, format!("Strava authorization denied: {err}")),
            rt,
            req,
        );
    }
    let state = req.query_param("state").unwrap_or_default();
    let code = req.query_param("code").unwrap_or_default();
    if state.is_empty() || code.is_empty() {
        return with_cleared_strava_state_cookie(
            AppResponse::error(400, "Missing state or code"),
            rt,
            req,
        );
    }
    let Some((session_user, _)) = get_better_auth_session_user(rt, req).await.ok().flatten() else {
        return with_cleared_strava_state_cookie(
            AppResponse::error(401, "Unauthorized: sign in before connecting Strava"),
            rt,
            req,
        );
    };
    if !is_strava_configured(rt) {
        return with_cleared_strava_state_cookie(
            AppResponse::error(503, "Strava OAuth is not configured"),
            rt,
            req,
        );
    }

    let is_https = is_https_request(rt, req);
    let cookie_state_hash = if is_https {
        req.cookie(STRAVA_STATE_COOKIE_HTTPS)
    } else {
        req.cookie(STRAVA_STATE_COOKIE_HTTP)
            .or_else(|| req.cookie(STRAVA_STATE_COOKIE_HTTPS))
    }
    .unwrap_or_default();

    let state_hash = paincave_core::crypto::sha256_hex(state.as_bytes());
    if !timing_safe_compare(&cookie_state_hash, &state_hash) {
        return with_cleared_strava_state_cookie(
            AppResponse::error(400, "Missing or mismatched OAuth state cookie"),
            rt,
            req,
        );
    }

    let Some(row) = rt
        .db_first(
            "SELECT user_id, expires_at FROM oauth_states WHERE state_hash = ? AND provider = 'strava'",
            &[SqlVal::from(state_hash.as_str())],
        )
        .await
        .ok()
        .flatten()
    else {
        return with_cleared_strava_state_cookie(
            AppResponse::error(400, "Invalid or already consumed OAuth state"),
            rt,
            req,
        );
    };

    let deleted = rt
        .db_run(
            "DELETE FROM oauth_states WHERE state_hash = ? AND provider = 'strava'",
            &[SqlVal::from(state_hash)],
        )
        .await;
    if !matches!(deleted, Ok(meta) if meta.changes == 1) {
        return with_cleared_strava_state_cookie(
            AppResponse::error(400, "Invalid or already consumed OAuth state"),
            rt,
            req,
        );
    }

    let expires_at = row_opt_i64(&row, "expires_at").unwrap_or(0);
    if expires_at < now_unix_s(rt) {
        return with_cleared_strava_state_cookie(
            AppResponse::error(400, "OAuth state expired"),
            rt,
            req,
        );
    }

    let user_id = row_str(&row, "user_id");
    if user_id != session_user.id {
        return with_cleared_strava_state_cookie(
            AppResponse::error(403, "OAuth session user mismatch"),
            rt,
            req,
        );
    }

    let resp = match exchange_strava_code(rt, &user_id, &code).await {
        Ok(()) => AppResponse::redirect("/#settings"),
        Err(e) => AppResponse::error(502, e),
    };
    with_cleared_strava_state_cookie(resp, rt, req)
}

async fn strava_retry(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_bridge_or_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match upload_fit_to_strava(rt, &auth.user_id, ride_uuid).await {
        Ok(Some(res)) => AppResponse::json(200, &res),
        Ok(None) => AppResponse::error(404, "Ride not found"),
        Err(e) => AppResponse::error(500, e),
    }
}
</file>

<file path="crates/paincave-worker/src/routes/workouts.rs">
//! `/api/workouts/*` routes: library CRUD, guardrail validation, `.zwo`/`.erg`/`.fit` exports, and flattened steps.

use serde_json::{Value, json};

use crate::auth::require_ui_auth;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, now_iso_utc, pct_decode, row_str,
};
use crate::services::pmc_store::{
    DEFAULT_FTP_WATTS, DEFAULT_THRESHOLD_PACE_S_PER_KM, get_effective_thresholds,
};
use crate::services::workouts_service::{
    create_workout_record, format_workout_row, update_workout_record,
};
use paincave_core::fit::{EncodeFitWorkoutOptions, encode_workout_to_fit};
use paincave_core::workout::{AnyWorkoutSpec, flatten_workout, to_erg_text, to_zwo_xml};

/// Dispatch all `/api/workouts/*` routes.
pub async fn handle_workout_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let uid = &auth.user_id;
    let path = req.path();

    if req.method == HttpMethod::Get && path == "/api/workouts" {
        return list_workouts(rt, uid, req).await;
    }
    if req.method == HttpMethod::Post && path == "/api/workouts" {
        return create_workout(rt, uid, req).await;
    }

    let Some(rest) = path.strip_prefix("/api/workouts/") else {
        return AppResponse::error(404, "Not found");
    };

    if let Some(id) = rest.strip_suffix("/export.zwo") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        return export_workout(rt, uid, &pct_decode(id), "zwo").await;
    }
    if let Some(id) = rest.strip_suffix("/export.erg") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        return export_workout(rt, uid, &pct_decode(id), "erg").await;
    }
    if let Some(id) = rest.strip_suffix("/export.fit") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        return export_workout(rt, uid, &pct_decode(id), "fit").await;
    }
    if let Some(id) = rest.strip_suffix("/export") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        let fmt = req
            .query_param("format")
            .unwrap_or_else(|| "fit".to_owned());
        return export_workout(rt, uid, &pct_decode(id), &fmt).await;
    }
    if let Some(id) = rest.strip_suffix("/flattened") {
        if req.method != HttpMethod::Get {
            return AppResponse::error(405, "Method not allowed");
        }
        return flattened_workout(rt, uid, &pct_decode(id)).await;
    }

    if !rest.contains('/') {
        let wid = pct_decode(rest);
        return match req.method {
            HttpMethod::Get => get_workout(rt, uid, &wid).await,
            HttpMethod::Put => update_workout(rt, uid, &wid, req).await,
            HttpMethod::Delete => archive_workout(rt, uid, &wid).await,
            _ => AppResponse::error(405, "Method not allowed"),
        };
    }

    AppResponse::error(404, "Not found")
}

async fn list_workouts(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let sport = req.query_param("sport").filter(|s| !s.trim().is_empty());
    let category = req.query_param("category").filter(|s| !s.trim().is_empty());
    let q = req.query_param("q").filter(|s| !s.trim().is_empty());

    let mut sql = "SELECT * FROM workouts WHERE user_id = ? AND archived = 0".to_owned();
    let mut params = vec![SqlVal::from(user_id)];
    if let Some(ref s) = sport {
        sql.push_str(" AND sport = ?");
        params.push(SqlVal::from(s.as_str()));
    }
    if let Some(ref c) = category {
        sql.push_str(" AND category = ?");
        params.push(SqlVal::from(c.as_str()));
    }
    if let Some(ref query) = q {
        sql.push_str(" AND (lower(name) LIKE ? OR lower(description) LIKE ?)");
        let pat = format!("%{}%", query.trim().to_ascii_lowercase());
        params.push(SqlVal::from(pat.clone()));
        params.push(SqlVal::from(pat));
    }
    sql.push_str(" ORDER BY updated_at DESC");

    match rt.db_all(&sql, &params).await {
        Ok(rows) => {
            let formatted: Vec<Value> = rows.iter().map(format_workout_row).collect();
            AppResponse::json(200, &json!({ "workouts": formatted }))
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn get_workout(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    match rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(200, &json!({ "workout": format_workout_row(&r) })),
        Ok(None) => AppResponse::error(404, "Workout not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn create_workout(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let raw: Value = match req.json() {
        Ok(v) => v,
        Err(e) => return AppResponse::error(400, e),
    };
    let created_by = match req.query_param("source").as_deref() {
        Some("import") => "import",
        _ => "user",
    };

    match create_workout_record(rt, user_id, raw, created_by).await {
        Ok((workout, predicted, warnings)) => AppResponse::json(
            201,
            &json!({
                "workout": workout,
                "predicted": predicted,
                "warnings": warnings,
            }),
        ),
        Err(msg) => AppResponse::error(400, msg),
    }
}

async fn update_workout(
    rt: &dyn Runtime,
    user_id: &str,
    id: &str,
    req: &AppRequest,
) -> AppResponse {
    let raw: Value = match req.json() {
        Ok(v) => v,
        Err(e) => return AppResponse::error(400, e),
    };
    match update_workout_record(rt, user_id, id, raw).await {
        Ok(Some((workout, predicted, warnings))) => AppResponse::json(
            200,
            &json!({
                "workout": workout,
                "predicted": predicted,
                "warnings": warnings,
            }),
        ),
        Ok(None) => AppResponse::error(404, "Workout not found"),
        Err(msg) => AppResponse::error(400, msg),
    }
}

async fn archive_workout(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    let now = now_iso_utc(rt);
    match rt
        .db_run(
            "UPDATE workouts SET archived = 1, updated_at = ? WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(now), SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(m) if m.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Workout not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn export_workout(rt: &dyn Runtime, user_id: &str, id: &str, format: &str) -> AppResponse {
    let fmt = format.to_ascii_lowercase();
    if !matches!(fmt.as_str(), "fit" | "zwo" | "erg") {
        return AppResponse::error(400, "Export format must be fit, zwo, or erg");
    }
    let row = match rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Workout not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let spec: AnyWorkoutSpec = match serde_json::from_str(&row_str(&row, "spec_json")) {
        Ok(s) => s,
        Err(e) => return AppResponse::error(500, format!("Corrupt workout spec: {e}")),
    };
    let thresholds = match get_effective_thresholds(rt, user_id, None).await {
        Ok(t) => t.unwrap_or_default(),
        Err(e) => return AppResponse::error(500, e),
    };
    let ftp_watts = thresholds
        .ftp_watts
        .unwrap_or(DEFAULT_FTP_WATTS)
        .clamp(50, 600) as u16;
    let threshold_pace = thresholds
        .threshold_pace_s_per_km
        .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);
    let safe_name = sanitize_filename(spec.name());

    match fmt.as_str() {
        "zwo" => match spec {
            AnyWorkoutSpec::Cycling(bike) => match to_zwo_xml(&bike, ftp_watts) {
                Ok(xml) => {
                    AppResponse::bytes(200, "application/xml; charset=utf-8", xml.into_bytes())
                        .set_header(
                            "Content-Disposition",
                            format!("attachment; filename=\"{safe_name}.zwo\""),
                        )
                }
                Err(e) => AppResponse::error(400, e),
            },
            _ => AppResponse::error(400, "ZWO export is only supported for cycling workouts"),
        },
        "erg" => match spec {
            AnyWorkoutSpec::Cycling(bike) => match to_erg_text(&bike, ftp_watts) {
                Ok(erg) => AppResponse::bytes(200, "text/plain; charset=utf-8", erg.into_bytes())
                    .set_header(
                        "Content-Disposition",
                        format!("attachment; filename=\"{safe_name}.erg\""),
                    ),
                Err(e) => AppResponse::error(400, e),
            },
            _ => AppResponse::error(400, "ERG export is only supported for cycling workouts"),
        },
        "fit" => {
            let bytes = encode_workout_to_fit(
                &spec,
                &EncodeFitWorkoutOptions {
                    ftp_watts: Some(ftp_watts),
                    threshold_pace_s_per_km: Some(threshold_pace),
                    created_at_iso: Some(now_iso_utc(rt)),
                },
            );
            AppResponse::bytes(200, "application/vnd.ant.fit", bytes).set_header(
                "Content-Disposition",
                format!("attachment; filename=\"{safe_name}.fit\""),
            )
        }
        _ => AppResponse::error(400, "Unsupported format"),
    }
}

async fn flattened_workout(rt: &dyn Runtime, user_id: &str, id: &str) -> AppResponse {
    let row = match rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Workout not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let spec: AnyWorkoutSpec = match serde_json::from_str(&row_str(&row, "spec_json")) {
        Ok(s) => s,
        Err(e) => return AppResponse::error(500, format!("Corrupt workout spec: {e}")),
    };
    let thresholds = match get_effective_thresholds(rt, user_id, None).await {
        Ok(t) => t.unwrap_or_default(),
        Err(e) => return AppResponse::error(500, e),
    };
    let ftp_watts = thresholds
        .ftp_watts
        .unwrap_or(DEFAULT_FTP_WATTS)
        .clamp(50, 600) as u16;
    let threshold_pace = thresholds
        .threshold_pace_s_per_km
        .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);

    let steps: Value = match &spec {
        AnyWorkoutSpec::Cycling(bike) => match flatten_workout(bike, ftp_watts) {
            Ok(s) => json!(s),
            Err(e) => return AppResponse::error(400, e),
        },
        AnyWorkoutSpec::Running(run) => {
            match paincave_core::workout::flatten_run_workout(run, threshold_pace) {
                Ok(s) => json!(s),
                Err(e) => return AppResponse::error(400, e),
            }
        }
        AnyWorkoutSpec::Strength(_) => json!([]),
    };

    AppResponse::json(
        200,
        &json!({
            "workout_id": id,
            "name": spec.name(),
            "sport": row_str(&row, "sport"),
            "ftp_watts": ftp_watts,
            "lthr_bpm": thresholds.lthr_bpm,
            "hrmax_bpm": thresholds.hrmax_bpm,
            "weight_kg": thresholds.weight_kg,
            "steps": steps,
        }),
    )
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "workout".to_owned()
    } else {
        trimmed.to_owned()
    }
}
</file>

<file path="crates/paincave-worker/src/services/garmin_sync.rs">
//! Orchestrated Garmin Personal API multi-sport activity & wellness sync.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::runtime::{
    Runtime, SqlVal, is_valid_day, local_day, now_iso_utc, row_opt_str, row_str, shift_day,
    today_utc_day,
};
use crate::services::garmin_client::{
    GarminClientError, download_garmin_activity_fit, fetch_garmin_activities,
    fetch_garmin_daily_biometrics, get_valid_garmin_access_token,
};
use crate::services::pmc_store::{
    DEFAULT_FTP_WATTS, DEFAULT_THRESHOLD_PACE_S_PER_KM, get_effective_thresholds,
    recompute_pmc_from_day,
};
use crate::services::rides_service::{
    ActivityLapInput, IngestRideOptions, ingest_ride, upsert_daily_biometrics_batch,
};
use paincave_core::fit::{NormalizedFitSport, parse_fit_records};
use paincave_core::import::archive::map_archive_sport_name;
use paincave_core::physiology::{
    RunningMetricsOptions, RunningThresholds, compute_ride_metrics, compute_running_metrics,
    js_round, to_fixed_dp,
};
use paincave_core::protocol::{PowerZoneSeconds, QualityFlags, RideUploadSummary, TelemetrySample};

/// Options passed to `sync_garmin_user`.
#[derive(Debug, Clone, Default)]
pub struct GarminSyncOptions {
    pub days: Option<i64>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub skip_pmc_recompute: bool,
    pub max_activities: Option<usize>,
    pub include_biometrics: Option<bool>,
}

/// Summary outcome returned by `sync_garmin_user` and `POST /api/garmin/sync`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GarminSyncResult {
    pub ok: bool,
    pub start_date: String,
    pub end_date: String,
    pub activities_found: usize,
    pub activities_imported: usize,
    pub activities_skipped: usize,
    pub has_more: bool,
    pub remaining_activities: usize,
    pub biometrics_upserted: usize,
    pub pmc_recomputed_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip)]
    pub rate_limited: bool,
}

/// Split `[start_day .. end_day]` into inclusive chunks of at most `chunk_days` days.
pub fn split_date_range_chunks(
    start_day: &str,
    end_day: &str,
    chunk_days: i64,
) -> Vec<(String, String)> {
    let span = chunk_days.max(1);
    let mut chunks = Vec::new();
    let mut cursor = start_day.to_owned();
    while cursor.as_str() <= end_day {
        let candidate_end = shift_day(&cursor, span - 1).unwrap_or_else(|| end_day.to_owned());
        let chunk_end = if candidate_end.as_str() > end_day {
            end_day.to_owned()
        } else {
            candidate_end
        };
        chunks.push((cursor.clone(), chunk_end.clone()));
        let Some(next) = shift_day(&chunk_end, 1) else {
            break;
        };
        cursor = next;
    }
    chunks
}

/// Execute an idempotent incremental or range sync for `user_id`'s Garmin Personal connection.
pub async fn sync_garmin_user(
    rt: &dyn Runtime,
    user_id: &str,
    opts: GarminSyncOptions,
) -> Result<GarminSyncResult, String> {
    let conn_row = rt
        .db_first(
            "SELECT last_sync_at FROM provider_connections WHERE user_id = ? AND provider = 'garmin_personal'",
            &[SqlVal::from(user_id)],
        )
        .await?;
    let Some(conn) = conn_row else {
        return Err("Garmin Personal API is not connected".to_owned());
    };
    let had_prior_sync = row_opt_str(&conn, "last_sync_at").is_some();

    let today = match rt
        .db_first(
            "SELECT timezone FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => local_day(rt, row_str(&row, "timezone").as_str()),
        _ => today_utc_day(rt),
    };
    let (start_day, end_day, default_cap) = match (&opts.start_date, &opts.end_date) {
        (Some(s), Some(e)) if is_valid_day(s) && is_valid_day(e) && s.as_str() <= e.as_str() => {
            (s.clone(), e.clone(), 8usize)
        }
        (Some(_), _) | (_, Some(_)) => {
            return Err(
                "Invalid start_date or end_date (expected YYYY-MM-DD with start_date <= end_date)"
                    .to_owned(),
            );
        }
        (None, None) => {
            let lookback = opts
                .days
                .map(|d| d.clamp(1, 31))
                .unwrap_or(if had_prior_sync { 3 } else { 14 });
            let start = shift_day(&today, -(lookback - 1)).unwrap_or_else(|| today.clone());
            (start, today.clone(), 20usize)
        }
    };

    let cap = opts.max_activities.unwrap_or(default_cap).clamp(1, 50);
    let include_biometrics = opts.include_biometrics.unwrap_or(true);

    let access_token = match get_valid_garmin_access_token(rt, user_id).await {
        Ok(tok) => tok,
        Err(err) => {
            return Ok(build_error_result(rt, user_id, &start_day, &end_day, err).await);
        }
    };

    let chunks = split_date_range_chunks(&start_day, &end_day, 28);
    let mut all_activities = Vec::new();
    for (c_start, c_end) in &chunks {
        match fetch_garmin_activities(rt, &access_token, c_start, c_end).await {
            Ok(mut list) => all_activities.append(&mut list),
            Err(err) => {
                return Ok(build_error_result(rt, user_id, &start_day, &end_day, err).await);
            }
        }
    }

    let existing_rows = rt
        .db_all(
            "SELECT external_id FROM rides
             WHERE user_id = ? AND external_provider = 'garmin_personal' AND external_id IS NOT NULL",
            &[SqlVal::from(user_id)],
        )
        .await?;
    let existing_ids: HashSet<String> = existing_rows
        .iter()
        .map(|r| row_str(r, "external_id"))
        .collect();

    let mut activities_skipped = 0usize;
    let mut new_candidates = Vec::new();
    for act in all_activities {
        if existing_ids.contains(&act.activity_id) {
            activities_skipped += 1;
        } else {
            new_candidates.push(act);
        }
    }

    let activities_found = activities_skipped + new_candidates.len();
    let total_new = new_candidates.len();
    let has_more = total_new > cap;
    let remaining_activities = total_new.saturating_sub(cap);
    let to_import: Vec<_> = new_candidates.into_iter().take(cap).collect();

    let mut imported_count = 0usize;
    let mut earliest_imported_day: Option<String> = None;

    for act in to_import {
        let fit_bytes =
            match download_garmin_activity_fit(rt, &access_token, &act.activity_id).await {
                Ok(b) => b,
                Err(err) => {
                    if let Some(ref earliest) = earliest_imported_day
                        && !opts.skip_pmc_recompute
                    {
                        let _ = recompute_pmc_from_day(rt, user_id, earliest).await;
                    }
                    return Ok(GarminSyncResult {
                        activities_imported: imported_count,
                        activities_skipped,
                        activities_found,
                        has_more,
                        remaining_activities,
                        pmc_recomputed_from: earliest_imported_day,
                        ..build_error_result(rt, user_id, &start_day, &end_day, err).await
                    });
                }
            };

        let parsed = parse_fit_records(&fit_bytes).ok();
        let sport = match parsed.as_ref().map(|p| p.sport) {
            Some(NormalizedFitSport::Running) => "running",
            Some(NormalizedFitSport::Cycling) => "cycling",
            Some(NormalizedFitSport::Strength) => "strength",
            _ => {
                let (mapped, _) = map_archive_sport_name(&act.type_key);
                mapped.as_str()
            }
        };

        let (started_at, ride_day) = normalize_garmin_start_iso(
            parsed.as_ref().and_then(|p| p.start_time_iso.as_deref()),
            &act.start_time_gmt,
            &today,
        );
        let thresholds = get_effective_thresholds(rt, user_id, Some(&ride_day))
            .await?
            .unwrap_or_default();
        let ftp = thresholds
            .ftp_watts
            .unwrap_or(DEFAULT_FTP_WATTS)
            .clamp(50, 600) as u16;
        let threshold_pace = thresholds
            .threshold_pace_s_per_km
            .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);
        let lthr = thresholds.lthr_bpm.map(|v| v.clamp(100, 230) as u16);
        let hrmax = thresholds.hrmax_bpm.map(|v| v.clamp(120, 240) as u16);
        let weight_kg = thresholds.weight_kg;

        let telemetry: &[TelemetrySample] =
            parsed.as_ref().map(|p| p.samples.as_slice()).unwrap_or(&[]);

        let (summary, ingest_opts) = build_garmin_ingest_payload(
            user_id,
            &act,
            sport,
            &started_at,
            &ride_day,
            ftp,
            threshold_pace,
            lthr,
            hrmax,
            weight_kg,
            fit_bytes,
            parsed.as_ref(),
            telemetry,
        );

        let res = ingest_ride(rt, &summary, ingest_opts).await?;
        if !res.idempotent {
            imported_count += 1;
            let update_earliest = earliest_imported_day
                .as_ref()
                .map(|cur| ride_day.as_str() < cur.as_str())
                .unwrap_or(true);
            if update_earliest {
                earliest_imported_day = Some(ride_day);
            }
        }
    }

    let mut bio_count = 0usize;
    if include_biometrics {
        let mut all_bio = Vec::new();
        for (c_start, c_end) in &chunks {
            match fetch_garmin_daily_biometrics(rt, &access_token, c_start, c_end).await {
                Ok(mut rows) => all_bio.append(&mut rows),
                Err(err) => {
                    return Ok(GarminSyncResult {
                        activities_imported: imported_count,
                        activities_skipped,
                        activities_found,
                        has_more,
                        remaining_activities,
                        biometrics_upserted: bio_count,
                        pmc_recomputed_from: earliest_imported_day,
                        ..build_error_result(rt, user_id, &start_day, &end_day, err).await
                    });
                }
            }
        }
        bio_count = upsert_daily_biometrics_batch(rt, user_id, &all_bio).await?;
    }

    let mut pmc_recomputed_from = None;
    if !opts.skip_pmc_recompute
        && let Some(ref earliest) = earliest_imported_day
    {
        recompute_pmc_from_day(rt, user_id, earliest).await?;
        pmc_recomputed_from = Some(earliest.clone());
    }

    let now = now_iso_utc(rt);
    rt.db_run(
        "UPDATE provider_connections
         SET last_sync_at = ?, last_error = NULL, updated_at = ?
         WHERE user_id = ? AND provider = 'garmin_personal'",
        &[
            SqlVal::from(now.as_str()),
            SqlVal::from(now),
            SqlVal::from(user_id),
        ],
    )
    .await?;

    Ok(GarminSyncResult {
        ok: true,
        start_date: start_day,
        end_date: end_day,
        activities_found,
        activities_imported: imported_count,
        activities_skipped,
        has_more,
        remaining_activities,
        biometrics_upserted: bio_count,
        pmc_recomputed_from,
        error: None,
        rate_limited: false,
    })
}

async fn build_error_result(
    rt: &dyn Runtime,
    user_id: &str,
    start_day: &str,
    end_day: &str,
    err: GarminClientError,
) -> GarminSyncResult {
    let msg = err.message().to_owned();
    let now = now_iso_utc(rt);
    let _ = rt
        .db_run(
            "UPDATE provider_connections
             SET last_error = ?, updated_at = ?
             WHERE user_id = ? AND provider = 'garmin_personal'",
            &[
                SqlVal::from(msg.as_str()),
                SqlVal::from(now),
                SqlVal::from(user_id),
            ],
        )
        .await;
    GarminSyncResult {
        ok: false,
        start_date: start_day.to_owned(),
        end_date: end_day.to_owned(),
        activities_found: 0,
        activities_imported: 0,
        activities_skipped: 0,
        has_more: false,
        remaining_activities: 0,
        biometrics_upserted: 0,
        pmc_recomputed_from: None,
        error: Some(msg),
        rate_limited: err.is_rate_limited(),
    }
}

fn normalize_garmin_start_iso(
    fit_iso: Option<&str>,
    gmt_str: &str,
    fallback_day: &str,
) -> (String, String) {
    let candidate = if !gmt_str.trim().is_empty() {
        let s = gmt_str.trim();
        if s.contains('T') {
            if s.ends_with('Z') {
                s.to_owned()
            } else {
                format!("{s}Z")
            }
        } else if s.len() >= 19 {
            format!("{}T{}Z", &s[0..10], &s[11..19])
        } else if is_valid_day(s) {
            format!("{s}T12:00:00Z")
        } else {
            fit_iso.unwrap_or("").to_owned()
        }
    } else {
        fit_iso.unwrap_or("").to_owned()
    };

    if candidate.len() >= 10 && is_valid_day(&candidate[0..10]) {
        let day = candidate[0..10].to_owned();
        (candidate, day)
    } else {
        (format!("{fallback_day}T12:00:00Z"), fallback_day.to_owned())
    }
}

#[allow(clippy::too_many_arguments)]
fn build_garmin_ingest_payload(
    user_id: &str,
    act: &crate::services::garmin_client::GarminActivitySummary,
    sport: &str,
    started_at: &str,
    ride_day: &str,
    ftp: u16,
    threshold_pace: f64,
    lthr: Option<u16>,
    hrmax: Option<u16>,
    weight_kg: Option<f64>,
    fit_bytes: Vec<u8>,
    parsed: Option<&paincave_core::fit::ParsedFitRide>,
    telemetry: &[TelemetrySample],
) -> (RideUploadSummary, IngestRideOptions) {
    let ride_uuid = paincave_core::crypto::generate_uuid_v4();
    let mut laps: Vec<ActivityLapInput> = parsed
        .map(|p| {
            p.laps
                .iter()
                .map(|l| ActivityLapInput {
                    lap_index: l.lap_index,
                    duration_s: l.duration_s,
                    distance_m: l.distance_m,
                    avg_pace_s_per_km: l.avg_pace_s_per_km,
                    gap_s_per_km: None,
                    avg_power: l.avg_power,
                    avg_hr: l.avg_hr,
                    max_hr: l.max_hr,
                    avg_cadence: l.avg_cadence,
                    elevation_gain_m: l.elevation_gain_m,
                    elevation_loss_m: l.elevation_loss_m,
                })
                .collect()
        })
        .unwrap_or_default();

    let duration_s = parsed
        .and_then(|p| p.total_timer_time_s)
        .filter(|&d| d > 0)
        .unwrap_or_else(|| js_round(act.duration_s.max(1.0)) as u32);
    let elapsed_s = parsed
        .and_then(|p| p.total_elapsed_time_s)
        .filter(|&e| e >= duration_s)
        .unwrap_or(duration_s);
    let distance_m = parsed.and_then(|p| p.total_distance_m).or(act.distance_m);
    let elevation_gain_m = parsed
        .and_then(|p| p.total_ascent_m)
        .or(act.elevation_gain_m);
    let elevation_loss_m = parsed.and_then(|p| p.total_descent_m);

    if sport == "running" {
        let rm = if !telemetry.is_empty() || !laps.is_empty() {
            Some(compute_running_metrics(
                telemetry,
                &RunningThresholds {
                    threshold_pace_s_per_km: Some(threshold_pace),
                    lthr_bpm: lthr,
                    hrmax_bpm: hrmax,
                    hrrest_bpm: None,
                },
                &RunningMetricsOptions {
                    session_distance_m: distance_m,
                    session_duration_s: Some(duration_s),
                    session_elapsed_s: Some(elapsed_s),
                    session_ascent_m: elevation_gain_m,
                    session_descent_m: elevation_loss_m,
                    fit_laps: parsed.map(|p| p.laps.as_slice()),
                },
            ))
        } else {
            None
        };

        if let Some(rm) = rm.as_ref() {
            for lap in &mut laps {
                if let Some(computed) = rm
                    .laps
                    .iter()
                    .find(|candidate| candidate.lap_index == lap.lap_index)
                {
                    lap.gap_s_per_km = computed.gap_s_per_km;
                    lap.avg_cadence = computed.avg_cadence;
                }
            }
        }

        let avg_pace = rm.as_ref().and_then(|m| m.avg_pace_s_per_km).or_else(|| {
            distance_m
                .filter(|&d| d > 50.0)
                .map(|d| to_fixed_dp(f64::from(duration_s) / (d / 1000.0), 1))
        });
        let gap = rm.as_ref().and_then(|m| m.gap_s_per_km).or(avg_pace);
        let tss = rm.as_ref().map(|m| m.tss).unwrap_or_else(|| {
            let ratio = avg_pace
                .filter(|&p| p > 0.0)
                .map(|p| (threshold_pace / p).clamp(0.4, 1.35))
                .unwrap_or(0.75);
            to_fixed_dp((f64::from(duration_s) / 3600.0) * ratio * ratio * 100.0, 1)
        });
        let intensity_factor = gap
            .filter(|&p| p > 0.0 && threshold_pace > 0.0)
            .map(|p| to_fixed_dp((threshold_pace / p).min(1.5), 3));
        let time_gt_90_hrmax_s = hrmax.map_or(0, |hm| {
            let thresh = f64::from(hm) * 0.90;
            telemetry
                .iter()
                .filter(|s| s.hr_bpm.is_some_and(|hr| f64::from(hr) > thresh))
                .count() as u32
        });

        let summary = RideUploadSummary {
            ride_uuid,
            name: act.activity_name.clone(),
            source: "external_sync".to_owned(),
            workout_id: None,
            planned_session_id: None,
            started_at: started_at.to_owned(),
            ride_day: ride_day.to_owned(),
            duration_s,
            elapsed_s,
            work_kj: 0.0,
            distance_m: None,
            elevation_gain_m: None,
            elevation_loss_m: None,
            avg_power: None,
            np_watts: None,
            intensity_factor,
            tss,
            variability_index: None,
            avg_hr: rm.as_ref().and_then(|m| m.avg_hr).or(act.avg_hr),
            max_hr: rm.as_ref().and_then(|m| m.max_hr).or(act.max_hr),
            efficiency_factor: None,
            pw_hr_decoupling: None,
            hrr_60s: None,
            time_gt_90_hrmax_s,
            avg_cadence: rm
                .as_ref()
                .and_then(|m| m.avg_cadence_spm)
                .or(act.avg_cadence),
            compliance_pct: None,
            power_zones: PowerZoneSeconds::default(),
            hr_zones: rm.as_ref().map(|m| m.hr_zones.clone()).unwrap_or_default(),
            quality_flags: QualityFlags::default(),
            ftp_snapshot: ftp,
            lthr_snapshot: lthr,
            hrmax_snapshot: hrmax,
            weight_kg_snapshot: weight_kg,
            rpe: None,
            feel: None,
            notes: String::new(),
            upload_strava: None,
            intervals: Vec::new(),
            peaks: Vec::new(),
        };
        let opts = IngestRideOptions {
            user_id: user_id.to_owned(),
            fit_bytes: Some(fit_bytes),
            skip_pmc_recompute: true,
            sport: Some("running".to_owned()),
            sub_sport: parsed.and_then(|p| {
                p.sub_sport_name
                    .clone()
                    .or_else(|| p.sub_sport.map(|s| s.to_string()))
            }),
            external_provider: Some("garmin_personal".to_owned()),
            external_id: Some(act.activity_id.clone()),
            distance_m: rm.as_ref().map(|m| m.distance_m).or(distance_m),
            elevation_gain_m: rm.as_ref().map(|m| m.elevation_gain_m).or(elevation_gain_m),
            elevation_loss_m: rm.as_ref().map(|m| m.elevation_loss_m).or(elevation_loss_m),
            avg_pace_s_per_km: avg_pace,
            gap_s_per_km: gap,
            pa_hr_decoupling: rm.as_ref().and_then(|m| m.pa_hr_decoupling),
            running_dynamics_json: None,
            threshold_pace_snapshot: Some(threshold_pace),
            laps,
        };
        return (summary, opts);
    }

    // Cycling / strength / other
    let cm = if !telemetry.is_empty() {
        Some(compute_ride_metrics(
            telemetry, ftp, lthr, hrmax, weight_kg, None,
        ))
    } else {
        None
    };

    let tss = cm
        .as_ref()
        .map(|m| m.tss)
        .filter(|&t| t > 0.0)
        .unwrap_or_else(|| to_fixed_dp((f64::from(duration_s) / 3600.0) * 40.0, 1));

    let summary = RideUploadSummary {
        ride_uuid,
        name: act.activity_name.clone(),
        source: "external_sync".to_owned(),
        workout_id: None,
        planned_session_id: None,
        started_at: started_at.to_owned(),
        ride_day: ride_day.to_owned(),
        duration_s,
        elapsed_s,
        work_kj: cm.as_ref().map_or(0.0, |m| m.work_kj),
        distance_m: None,
        elevation_gain_m: None,
        elevation_loss_m: None,
        avg_power: cm.as_ref().and_then(|m| m.avg_power),
        np_watts: cm.as_ref().and_then(|m| m.np_watts),
        intensity_factor: cm.as_ref().and_then(|m| m.intensity_factor),
        tss,
        variability_index: cm.as_ref().and_then(|m| m.variability_index),
        avg_hr: cm.as_ref().and_then(|m| m.avg_hr).or(act.avg_hr),
        max_hr: cm.as_ref().and_then(|m| m.max_hr).or(act.max_hr),
        efficiency_factor: cm.as_ref().and_then(|m| m.efficiency_factor),
        pw_hr_decoupling: cm.as_ref().and_then(|m| m.pw_hr_decoupling),
        hrr_60s: cm.as_ref().and_then(|m| m.hrr_60s),
        time_gt_90_hrmax_s: cm.as_ref().map_or(0, |m| m.time_gt_90_hrmax_s),
        avg_cadence: cm.as_ref().and_then(|m| m.avg_cadence).or(act.avg_cadence),
        compliance_pct: None,
        power_zones: cm
            .as_ref()
            .map(|m| m.power_zones.clone())
            .unwrap_or_default(),
        hr_zones: cm.as_ref().map(|m| m.hr_zones.clone()).unwrap_or_default(),
        quality_flags: cm
            .as_ref()
            .map(|m| m.quality_flags.clone())
            .unwrap_or_default(),
        ftp_snapshot: ftp,
        lthr_snapshot: lthr,
        hrmax_snapshot: hrmax,
        weight_kg_snapshot: weight_kg,
        rpe: None,
        feel: None,
        notes: String::new(),
        upload_strava: None,
        intervals: Vec::new(),
        peaks: cm.map(|m| m.peaks).unwrap_or_default(),
    };
    let opts = IngestRideOptions {
        user_id: user_id.to_owned(),
        fit_bytes: Some(fit_bytes),
        skip_pmc_recompute: true,
        sport: Some(sport.to_owned()),
        sub_sport: parsed.and_then(|p| {
            p.sub_sport_name
                .clone()
                .or_else(|| p.sub_sport.map(|s| s.to_string()))
        }),
        external_provider: Some("garmin_personal".to_owned()),
        external_id: Some(act.activity_id.clone()),
        distance_m,
        elevation_gain_m,
        elevation_loss_m,
        avg_pace_s_per_km: None,
        gap_s_per_km: None,
        pa_hr_decoupling: None,
        running_dynamics_json: None,
        threshold_pace_snapshot: None,
        laps,
    };
    (summary, opts)
}

/// Hourly cron sweep iterating all connected Garmin Personal accounts.
pub async fn sync_all_connected_garmin_users(rt: &dyn Runtime) -> Result<(), String> {
    let rows = rt
        .db_all(
            "SELECT user_id FROM provider_connections WHERE provider = 'garmin_personal'",
            &[],
        )
        .await?;
    for r in &rows {
        let uid = row_str(r, "user_id");
        let _ = sync_garmin_user(
            rt,
            &uid,
            GarminSyncOptions {
                days: Some(3),
                ..Default::default()
            },
        )
        .await;
    }
    Ok(())
}
</file>

<file path="crates/paincave-worker/src/services/pmc_store.rs">
//! Athlete profile, dated thresholds, coaching notes, training blocks, and PMC persistence.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::ensure_athlete_profile;
use crate::runtime::{
    Runtime, SqlRow, SqlVal, iso_week_bounds, local_day, now_iso_utc, parse_json_or, row_bool,
    row_f64, row_i64, row_opt_f64, row_opt_i64, row_opt_str, row_str, shift_day, today_utc_day,
};
use paincave_core::physiology::{DailyPmcOptions, DailyPmcPoint, DailyTssInput, compute_daily_pmc};

/// Default threshold fallbacks when the athlete has not recorded any threshold snapshot yet.
pub const DEFAULT_FTP_WATTS: i64 = 250;
pub const DEFAULT_THRESHOLD_PACE_S_PER_KM: f64 = 270.0;

async fn athlete_local_today(rt: &dyn Runtime, user_id: &str) -> String {
    match rt
        .db_first(
            "SELECT timezone FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => local_day(rt, row_str(&row, "timezone").as_str()),
        _ => today_utc_day(rt),
    }
}

/// Serialized threshold snapshot returned across API routes and MCP tools.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThresholdSnapshot {
    pub id: Option<String>,
    pub effective_from: Option<String>,
    pub ftp_watts: Option<i64>,
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<i64>,
    pub hrmax_bpm: Option<i64>,
    pub hrrest_bpm: Option<i64>,
    pub cp_watts: Option<i64>,
    pub w_prime_j: Option<i64>,
    pub weight_kg: Option<f64>,
    pub notes: Option<String>,
    pub created_at: Option<String>,
}

impl Default for ThresholdSnapshot {
    fn default() -> Self {
        Self {
            id: None,
            effective_from: None,
            ftp_watts: Some(DEFAULT_FTP_WATTS),
            threshold_pace_s_per_km: Some(DEFAULT_THRESHOLD_PACE_S_PER_KM),
            lthr_bpm: Some(170),
            hrmax_bpm: Some(190),
            hrrest_bpm: Some(50),
            cp_watts: None,
            w_prime_j: None,
            weight_kg: Some(70.0),
            notes: None,
            created_at: None,
        }
    }
}

/// Convert a DB `athlete_profile` row into its API JSON representation with parsed `primary_sports` and `features`.
pub fn format_profile_row(row: &SqlRow) -> Value {
    let primary_sports: Vec<String> = parse_json_or(
        row_opt_str(row, "primary_sports_json").as_deref(),
        vec!["cycling".to_owned()],
    );
    let features: Value = parse_json_or(
        row_opt_str(row, "features_json").as_deref(),
        json!({ "indoor_trainer": true }),
    );
    json!({
        "user_id": row_str(row, "user_id"),
        "display_name": row_str(row, "display_name"),
        "timezone": row_str(row, "timezone"),
        "units": row_str(row, "units"),
        "primary_sports": primary_sports,
        "features": features,
        "created_at": row_str(row, "created_at"),
        "updated_at": row_str(row, "updated_at"),
    })
}

/// Fetch (or auto-create) the athlete profile for `user_id`.
pub async fn get_or_create_profile(rt: &dyn Runtime, user_id: &str) -> Result<Value, String> {
    let is_owner = user_id == crate::auth::DEFAULT_OWNER_USER_ID
        || crate::auth::resolve_primary_owner_user_id(rt)
            .await
            .map(|id| id == user_id)
            .unwrap_or(false);
    ensure_athlete_profile(rt, user_id, "Athlete", is_owner).await?;
    let row = rt
        .db_first(
            "SELECT user_id, display_name, timezone, units, primary_sports_json, features_json, created_at, updated_at
             FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| "Athlete profile missing after initialization".to_owned())?;
    Ok(format_profile_row(&row))
}

/// Resolve the most recent `athlete_thresholds` snapshot effective on or before `on_day`.
pub async fn get_effective_thresholds(
    rt: &dyn Runtime,
    user_id: &str,
    on_day: Option<&str>,
) -> Result<Option<ThresholdSnapshot>, String> {
    let row = match on_day {
        Some(day) => {
            rt.db_first(
                "SELECT id, effective_from, ftp_watts, threshold_pace_s_per_km, lthr_bpm, hrmax_bpm, hrrest_bpm, cp_watts, w_prime_j, weight_kg, notes, created_at
                 FROM athlete_thresholds
                 WHERE user_id = ? AND effective_from <= ?
                 ORDER BY effective_from DESC, created_at DESC LIMIT 1",
                &[SqlVal::from(user_id), SqlVal::from(day)],
            )
            .await?
        }
        None => {
            rt.db_first(
                "SELECT id, effective_from, ftp_watts, threshold_pace_s_per_km, lthr_bpm, hrmax_bpm, hrrest_bpm, cp_watts, w_prime_j, weight_kg, notes, created_at
                 FROM athlete_thresholds
                 WHERE user_id = ?
                 ORDER BY effective_from DESC, created_at DESC LIMIT 1",
                &[SqlVal::from(user_id)],
            )
            .await?
        }
    };

    Ok(row.map(|r| threshold_from_row(&r)))
}

fn threshold_from_row(r: &SqlRow) -> ThresholdSnapshot {
    ThresholdSnapshot {
        id: row_opt_str(r, "id"),
        effective_from: row_opt_str(r, "effective_from"),
        ftp_watts: row_opt_i64(r, "ftp_watts"),
        threshold_pace_s_per_km: row_opt_f64(r, "threshold_pace_s_per_km"),
        lthr_bpm: row_opt_i64(r, "lthr_bpm"),
        hrmax_bpm: row_opt_i64(r, "hrmax_bpm"),
        hrrest_bpm: row_opt_i64(r, "hrrest_bpm"),
        cp_watts: row_opt_i64(r, "cp_watts"),
        w_prime_j: row_opt_i64(r, "w_prime_j"),
        weight_kg: row_opt_f64(r, "weight_kg"),
        notes: row_opt_str(r, "notes"),
        created_at: row_opt_str(r, "created_at"),
    }
}

/// Fetch active training blocks with parsed `constraints` JSON objects.
pub async fn list_active_training_blocks(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<Vec<Value>, String> {
    let rows = rt
        .db_all(
            "SELECT id, user_id, name, sport, goal_event, target_date, phase, start_date, end_date, weekly_hours_target, constraints_json, active, created_at, updated_at
             FROM training_blocks
             WHERE user_id = ? AND active = 1
             ORDER BY start_date DESC, created_at DESC",
            &[SqlVal::from(user_id)],
        )
        .await?;
    Ok(rows.iter().map(format_block_row).collect())
}

/// Convert a DB `training_blocks` row into API JSON with parsed `constraints`.
pub fn format_block_row(r: &SqlRow) -> Value {
    let constraints: Value =
        parse_json_or(row_opt_str(r, "constraints_json").as_deref(), json!({}));
    json!({
        "id": row_str(r, "id"),
        "user_id": row_str(r, "user_id"),
        "name": row_str(r, "name"),
        "sport": row_opt_str(r, "sport"),
        "goal_event": row_opt_str(r, "goal_event"),
        "target_date": row_opt_str(r, "target_date"),
        "phase": row_str(r, "phase"),
        "start_date": row_str(r, "start_date"),
        "end_date": row_opt_str(r, "end_date"),
        "weekly_hours_target": row_f64(r, "weekly_hours_target"),
        "constraints": constraints,
        "active": row_bool(r, "active"),
        "created_at": row_str(r, "created_at"),
        "updated_at": row_str(r, "updated_at"),
    })
}

/// Fetch active (non-archived) coaching / memory notes for `user_id`.
pub async fn list_active_coaching_notes(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<Vec<Value>, String> {
    let rows = rt
        .db_all(
            "SELECT id, user_id, category, sport, content, active, created_at, updated_at
             FROM coaching_notes
             WHERE user_id = ? AND active = 1
             ORDER BY created_at DESC",
            &[SqlVal::from(user_id)],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|r| {
            json!({
                "id": row_str(r, "id"),
                "category": row_str(r, "category"),
                "sport": row_opt_str(r, "sport"),
                "content": row_str(r, "content"),
                "active": row_bool(r, "active"),
                "created_at": row_str(r, "created_at"),
                "updated_at": row_str(r, "updated_at"),
            })
        })
        .collect())
}

/// Recompute `daily_pmc` for `user_id` starting from `from_day` through `max(today, latest_ride_day)`.
/// Deletes stale trailing rows if rides were deleted so the series stays consistent.
pub async fn recompute_pmc_from_day(
    rt: &dyn Runtime,
    user_id: &str,
    from_day: &str,
) -> Result<Vec<DailyPmcPoint>, String> {
    let today = athlete_local_today(rt, user_id).await;

    let prior_day_row = rt
        .db_first(
            "SELECT day, ctl, atl
             FROM daily_pmc
             WHERE user_id = ? AND day < ?
             ORDER BY day DESC LIMIT 1",
            &[SqlVal::from(user_id), SqlVal::from(from_day)],
        )
        .await?;

    let (initial_ctl, initial_atl, start_day) = match prior_day_row {
        Some(ref r) => {
            let prior_day = row_str(r, "day");
            let next_after = shift_day(&prior_day, 1).unwrap_or_else(|| from_day.to_owned());
            let effective_start = if next_after.as_str() < from_day {
                next_after
            } else {
                from_day.to_owned()
            };
            (row_f64(r, "ctl"), row_f64(r, "atl"), effective_start)
        }
        None => (0.0, 0.0, from_day.to_owned()),
    };

    let win_start = shift_day(&start_day, -7).unwrap_or_else(|| start_day.clone());
    let win_end = shift_day(&start_day, -1).unwrap_or_else(|| start_day.clone());
    let win_rows = rt
        .db_all(
            "SELECT ctl FROM daily_pmc
             WHERE user_id = ? AND day >= ? AND day <= ?
             ORDER BY day ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(win_start),
                SqlVal::from(win_end),
            ],
        )
        .await?;
    let prior_ctl_window: Vec<f64> = win_rows.iter().map(|r| row_f64(r, "ctl")).collect();

    let agg_rows = rt
        .db_all(
            "SELECT ride_day AS day, COALESCE(SUM(tss), 0) AS total_tss
             FROM rides
             WHERE user_id = ? AND ride_day >= ?
             GROUP BY ride_day
             ORDER BY ride_day ASC",
            &[SqlVal::from(user_id), SqlVal::from(start_day.as_str())],
        )
        .await?;

    let inputs: Vec<DailyTssInput> = agg_rows
        .iter()
        .map(|r| DailyTssInput {
            day: row_str(r, "day"),
            total_tss: row_f64(r, "total_tss"),
        })
        .collect();

    let max_future_day = shift_day(&today, 365).unwrap_or_else(|| today.clone());
    let max_ride_day = inputs.last().map(|i| i.day.clone());
    let end_day = match max_ride_day {
        Some(ref d) if d.as_str() > today.as_str() => {
            if d.as_str() > max_future_day.as_str() {
                max_future_day.clone()
            } else {
                d.clone()
            }
        }
        _ => today.clone(),
    };

    let points = compute_daily_pmc(
        &inputs,
        Some(DailyPmcOptions {
            start_day: Some(start_day.clone()),
            end_day: Some(end_day.clone()),
            initial_ctl: Some(initial_ctl),
            initial_atl: Some(initial_atl),
            prior_ctl_window: Some(prior_ctl_window),
        }),
    )?;

    // Upsert points in batches of 200 (safe on D1 parameter limit) and prune days beyond end_day.
    let now = now_iso_utc(rt);
    for chunk in points.chunks(200) {
        let stmts: Vec<(String, Vec<SqlVal>)> = chunk
            .iter()
            .map(|p| {
                (
                    "INSERT INTO daily_pmc (user_id, day, total_tss, ctl, atl, tsb, ramp_rate_7d, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                     ON CONFLICT(user_id, day) DO UPDATE SET
                       total_tss = excluded.total_tss,
                       ctl = excluded.ctl,
                       atl = excluded.atl,
                       tsb = excluded.tsb,
                       ramp_rate_7d = excluded.ramp_rate_7d,
                       updated_at = excluded.updated_at"
                        .to_owned(),
                    vec![
                        SqlVal::from(user_id),
                        SqlVal::from(p.day.as_str()),
                        SqlVal::from(p.total_tss),
                        SqlVal::from(p.ctl),
                        SqlVal::from(p.atl),
                        SqlVal::from(p.tsb),
                        SqlVal::from(p.ramp_rate_7d),
                        SqlVal::from(now.as_str()),
                    ],
                )
            })
            .collect();
        rt.db_batch(stmts).await?;
    }

    rt.db_run(
        "DELETE FROM daily_pmc WHERE user_id = ? AND day > ?",
        &[SqlVal::from(user_id), SqlVal::from(end_day)],
    )
    .await?;

    Ok(points)
}

/// Project future CTL/ATL/TSB through `target_end_day` by incorporating planned sessions.
pub async fn project_pmc_with_planned_sessions(
    rt: &dyn Runtime,
    user_id: &str,
    target_end_day: &str,
) -> Result<Vec<DailyPmcPoint>, String> {
    let today = athlete_local_today(rt, user_id).await;
    let max_end_day = shift_day(&today, 365).unwrap_or_else(|| today.clone());
    let end_day = if target_end_day < today.as_str() {
        today.as_str()
    } else if target_end_day > max_end_day.as_str() {
        max_end_day.as_str()
    } else {
        target_end_day
    };

    let baseline = rt
        .db_first(
            "SELECT day, ctl, atl FROM daily_pmc WHERE user_id = ? AND day <= ? ORDER BY day DESC LIMIT 1",
            &[SqlVal::from(user_id), SqlVal::from(today.as_str())],
        )
        .await?;

    let (init_ctl, init_atl, start_day) = match baseline {
        Some(ref r) => {
            let bday = row_str(r, "day");
            let next_d = shift_day(&bday, 1).unwrap_or_else(|| today.clone());
            (row_f64(r, "ctl"), row_f64(r, "atl"), next_d)
        }
        None => (0.0, 0.0, today.clone()),
    };

    if start_day.as_str() > end_day {
        // Already computed through end_day; return matching slice from daily_pmc
        let rows = rt
            .db_all(
                "SELECT day, total_tss, ctl, atl, tsb, ramp_rate_7d
                 FROM daily_pmc
                 WHERE user_id = ? AND day >= ? AND day <= ?
                 ORDER BY day ASC",
                &[
                    SqlVal::from(user_id),
                    SqlVal::from(end_day),
                    SqlVal::from(end_day),
                ],
            )
            .await?;
        return Ok(rows
            .iter()
            .map(|r| DailyPmcPoint {
                day: row_str(r, "day"),
                total_tss: row_f64(r, "total_tss"),
                ctl: row_f64(r, "ctl"),
                atl: row_f64(r, "atl"),
                tsb: row_f64(r, "tsb"),
                ramp_rate_7d: row_f64(r, "ramp_rate_7d"),
            })
            .collect());
    }

    let win_start = shift_day(&start_day, -7).unwrap_or_else(|| start_day.clone());
    let win_end = shift_day(&start_day, -1).unwrap_or_else(|| start_day.clone());
    let win_rows = rt
        .db_all(
            "SELECT ctl FROM daily_pmc WHERE user_id = ? AND day >= ? AND day <= ? ORDER BY day ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(win_start),
                SqlVal::from(win_end),
            ],
        )
        .await?;
    let prior_ctl_window: Vec<f64> = win_rows.iter().map(|r| row_f64(r, "ctl")).collect();

    let planned_rows = rt
        .db_all(
            "SELECT ps.scheduled_date AS day, COALESCE(SUM(w.predicted_tss), 0) AS planned_tss
             FROM planned_sessions ps
             INNER JOIN workouts w ON w.id = ps.workout_id
             WHERE ps.user_id = ?
               AND ps.status = 'planned'
               AND ps.scheduled_date >= ?
               AND ps.scheduled_date <= ?
             GROUP BY ps.scheduled_date",
            &[
                SqlVal::from(user_id),
                SqlVal::from(start_day.as_str()),
                SqlVal::from(end_day),
            ],
        )
        .await?;

    let inputs: Vec<DailyTssInput> = planned_rows
        .iter()
        .map(|r| DailyTssInput {
            day: row_str(r, "day"),
            total_tss: row_f64(r, "planned_tss"),
        })
        .collect();

    compute_daily_pmc(
        &inputs,
        Some(DailyPmcOptions {
            start_day: Some(start_day),
            end_day: Some(end_day.to_owned()),
            initial_ctl: Some(init_ctl),
            initial_atl: Some(init_atl),
            prior_ctl_window: Some(prior_ctl_window),
        }),
    )
}

/// Fetch earliest recorded ride day for full multi-year PMC rebuilds.
pub async fn find_earliest_ride_day(
    rt: &dyn Runtime,
    user_id: &str,
) -> Result<Option<String>, String> {
    let row = rt
        .db_first(
            "SELECT MIN(ride_day) AS min_day FROM rides WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?;
    Ok(row.and_then(|r| row_opt_str(&r, "min_day")))
}

/// Compute ISO week `(mon, sun)` helper exposed for schedule/running guardrails.
pub fn week_bounds(day: &str) -> Option<(String, String)> {
    iso_week_bounds(day)
}

#[allow(dead_code)]
fn _unused_row_i64(r: &SqlRow, k: &str) -> i64 {
    row_i64(r, k)
}
</file>

<file path="crates/paincave-worker/src/services/strava_client.rs">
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
            resp.text()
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
    let enc_access = encrypt_provider_secret(rt, &tok.access_token)?;
    let enc_refresh = encrypt_provider_secret(rt, &tok.refresh_token)?;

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
        let plain_access = decrypt_provider_secret(rt, &stored_access)?;
        return Ok(Some(plain_access));
    }
    if stored_refresh.is_empty() {
        return Err("Strava refresh token missing".to_owned());
    }
    let refresh_token = decrypt_provider_secret(rt, &stored_refresh)?;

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
            resp.text()
        ));
    }

    let fresh: StravaTokenResponse = resp.json()?;
    let now = now_iso_utc(rt);
    let enc_access = encrypt_provider_secret(rt, &fresh.access_token)?;
    let enc_refresh = encrypt_provider_secret(rt, &fresh.refresh_token)?;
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

    if !resp.is_ok() {
        let err = format!("Strava upload error ({}): {}", resp.status, resp.text());
        record_strava_failure(rt, user_id, ride_uuid, &err).await;
        return Ok(Some(StravaUploadOutcome {
            ride_uuid: ride_uuid.to_owned(),
            status: "failed".to_owned(),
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

async fn record_strava_failure(rt: &dyn Runtime, user_id: &str, ride_uuid: &str, err: &str) {
    let now = now_iso_utc(rt);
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
</file>

<file path="crates/paincave-worker/src/services/fitness_service.rs">
//! Fitness overview (PMC, weekly rollups, MMP, CP/W') and daily biometrics readiness baselines.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::runtime::{
    Runtime, SqlRow, SqlVal, iso_week_bounds, local_day, row_f64, row_i64, row_opt_f64,
    row_opt_i64, row_opt_str, row_str, shift_day, today_utc_day,
};
use paincave_core::physiology::{estimate_critical_power, to_fixed_dp};

async fn athlete_local_today(rt: &dyn Runtime, user_id: &str) -> String {
    match rt
        .db_first(
            "SELECT timezone FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(Some(row)) => local_day(rt, row_str(&row, "timezone").as_str()),
        _ => today_utc_day(rt),
    }
}
use paincave_core::protocol::MmpPoint;

/// Compute the full `/api/fitness/overview` and MCP `get_fitness_overview` payload.
pub async fn get_fitness_overview(
    rt: &dyn Runtime,
    user_id: &str,
    days: i64,
) -> Result<Value, String> {
    let clamped_days = days.clamp(7, 365);
    let today = athlete_local_today(rt, user_id).await;
    let start_day = shift_day(&today, -(clamped_days - 1)).unwrap_or_else(|| today.clone());

    let pmc_rows = rt
        .db_all(
            "SELECT day, total_tss, ctl, atl, tsb, ramp_rate_7d
             FROM daily_pmc
             WHERE user_id = ? AND day >= ? AND day <= ?
             ORDER BY day ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(start_day.as_str()),
                SqlVal::from(today.as_str()),
            ],
        )
        .await?;

    let daily_pmc: Vec<Value> = pmc_rows
        .iter()
        .map(|r| {
            json!({
                "day": row_str(r, "day"),
                "total_tss": row_f64(r, "total_tss"),
                "ctl": row_f64(r, "ctl"),
                "atl": row_f64(r, "atl"),
                "tsb": row_f64(r, "tsb"),
                "ramp_rate_7d": row_f64(r, "ramp_rate_7d"),
            })
        })
        .collect();

    let current_pmc = if let Some(r) = pmc_rows.last() {
        json!({
            "day": row_str(r, "day"),
            "total_tss": row_f64(r, "total_tss"),
            "ctl": row_f64(r, "ctl"),
            "atl": row_f64(r, "atl"),
            "tsb": row_f64(r, "tsb"),
            "ramp_rate_7d": row_f64(r, "ramp_rate_7d"),
        })
    } else {
        let latest_pmc_row = rt
            .db_first(
                "SELECT day, total_tss, ctl, atl, tsb, ramp_rate_7d
                 FROM daily_pmc
                 WHERE user_id = ? AND day <= ?
                 ORDER BY day DESC LIMIT 1",
                &[SqlVal::from(user_id), SqlVal::from(today.as_str())],
            )
            .await?;
        match latest_pmc_row {
            Some(ref r) => json!({
                "day": row_str(r, "day"),
                "total_tss": row_f64(r, "total_tss"),
                "ctl": row_f64(r, "ctl"),
                "atl": row_f64(r, "atl"),
                "tsb": row_f64(r, "tsb"),
                "ramp_rate_7d": row_f64(r, "ramp_rate_7d"),
            }),
            None => json!({
                "day": today,
                "total_tss": 0.0,
                "ctl": 0.0,
                "atl": 0.0,
                "tsb": 0.0,
                "ramp_rate_7d": 0.0,
            }),
        }
    };

    // Weekly rollups grouped by ISO Monday start date (newest week first)
    let ride_rows = rt
        .db_all(
            "SELECT ride_day, duration_s, tss, work_kj, distance_m
             FROM rides
             WHERE user_id = ? AND ride_day >= ? AND ride_day <= ?
             ORDER BY ride_day DESC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(start_day.as_str()),
                SqlVal::from(today.as_str()),
            ],
        )
        .await?;

    #[derive(Default)]
    struct WeekAcc {
        rides: i64,
        duration_s: i64,
        tss: f64,
        work_kj: f64,
        distance_m: f64,
    }
    let mut by_week: BTreeMap<String, WeekAcc> = BTreeMap::new();
    for r in &ride_rows {
        let day = row_str(r, "ride_day");
        let week_start = iso_week_bounds(&day)
            .map(|(m, _)| m)
            .unwrap_or_else(|| day.clone());
        let entry = by_week.entry(week_start).or_default();
        entry.rides += 1;
        entry.duration_s += row_i64(r, "duration_s");
        entry.tss += row_f64(r, "tss");
        entry.work_kj += row_f64(r, "work_kj");
        entry.distance_m += row_opt_f64(r, "distance_m").unwrap_or(0.0);
    }
    let weekly_rollups: Vec<Value> = by_week
        .into_iter()
        .rev()
        .map(|(week_start, acc)| {
            json!({
                "week_start": week_start,
                "rides": acc.rides,
                "duration_s": acc.duration_s,
                "hours": to_fixed_dp(acc.duration_s as f64 / 3600.0, 2),
                "tss": to_fixed_dp(acc.tss, 1),
                "work_kj": to_fixed_dp(acc.work_kj, 1),
                "distance_m": to_fixed_dp(acc.distance_m, 1),
            })
        })
        .collect();

    let day_42 = shift_day(&today, -41).unwrap_or_else(|| today.clone());
    let day_90 = shift_day(&today, -89).unwrap_or_else(|| today.clone());

    let (mmp_42_points, mmp_90_points) = fetch_mmp_curves(rt, user_id, &day_42, &day_90).await?;
    let cp_estimate = estimate_critical_power(&mmp_42_points);

    Ok(json!({
        "current_pmc": current_pmc,
        "daily_pmc": daily_pmc,
        "weekly_rollups": weekly_rollups,
        "mmp_42d": mmp_42_points,
        "mmp_90d": mmp_90_points,
        "cp_estimate_42d": cp_estimate,
    }))
}

async fn fetch_mmp_curves(
    rt: &dyn Runtime,
    user_id: &str,
    day_42: &str,
    day_90: &str,
) -> Result<(Vec<MmpPoint>, Vec<MmpPoint>), String> {
    let rows = rt
        .db_all(
            "SELECT rp.duration_s,
                    MAX(CASE WHEN r.ride_day >= ? THEN rp.watts END) AS watts_42,
                    MAX(rp.watts) AS watts_90,
                    MAX(CASE WHEN r.ride_day >= ? THEN rp.w_per_kg END) AS w_per_kg_42,
                    MAX(rp.w_per_kg) AS w_per_kg_90
             FROM ride_peaks rp
             INNER JOIN rides r ON r.ride_uuid = rp.ride_uuid
             WHERE r.user_id = ? AND r.ride_day >= ?
             GROUP BY rp.duration_s
             ORDER BY rp.duration_s ASC",
            &[
                SqlVal::from(day_42),
                SqlVal::from(day_42),
                SqlVal::from(user_id),
                SqlVal::from(day_90),
            ],
        )
        .await?;

    let mut mmp_42 = Vec::new();
    let mut mmp_90 = Vec::new();
    for r in &rows {
        if let Some(watts) = row_opt_i64(r, "watts_42").filter(|&w| w > 0) {
            mmp_42.push(MmpPoint {
                duration_s: row_i64(r, "duration_s").max(0) as u32,
                watts: watts as u16,
                w_per_kg: row_opt_f64(r, "w_per_kg_42"),
            });
        }
        if let Some(watts) = row_opt_i64(r, "watts_90").filter(|&w| w > 0) {
            mmp_90.push(MmpPoint {
                duration_s: row_i64(r, "duration_s").max(0) as u32,
                watts: watts as u16,
                w_per_kg: row_opt_f64(r, "w_per_kg_90"),
            });
        }
    }
    Ok((mmp_42, mmp_90))
}

/// True when a `daily_biometrics` row contains at least one populated biometric metric
/// (filters out empty skeleton rows left behind by Garmin empty daily summaries).
pub fn has_any_biometric_value(r: &SqlRow) -> bool {
    row_opt_f64(r, "hrv_rmssd_ms").is_some()
        || row_opt_i64(r, "resting_hr_bpm").is_some()
        || row_opt_i64(r, "sleep_duration_s").is_some()
        || row_opt_i64(r, "sleep_deep_s").is_some()
        || row_opt_i64(r, "sleep_rem_s").is_some()
        || row_opt_i64(r, "sleep_light_s").is_some()
        || row_opt_i64(r, "sleep_awake_s").is_some()
        || row_opt_i64(r, "sleep_score").is_some()
        || row_opt_i64(r, "body_battery_high").is_some()
        || row_opt_i64(r, "body_battery_low").is_some()
        || row_opt_i64(r, "body_battery_charged").is_some()
        || row_opt_i64(r, "stress_avg").is_some()
        || row_opt_i64(r, "steps").is_some()
        || row_opt_f64(r, "spo2_avg").is_some()
        || row_opt_f64(r, "weight_kg").is_some()
        || row_opt_str(r, "cycle_phase").is_some()
}

/// Format a DB `daily_biometrics` row cleanly.
pub fn format_biometrics_row(r: &SqlRow) -> Value {
    let resting_hr = row_opt_i64(r, "resting_hr_bpm").filter(|&hr| (35..=110).contains(&hr));
    let rejected_resting_hr =
        row_opt_i64(r, "resting_hr_bpm").filter(|&hr| !(35..=110).contains(&hr));
    json!({
        "day": row_str(r, "day"),
        "hrv_rmssd_ms": row_opt_f64(r, "hrv_rmssd_ms"),
        "hrv_status": row_opt_str(r, "hrv_status"),
        "resting_hr_bpm": resting_hr,
        "resting_hr_rejected": rejected_resting_hr.is_some(),
        "sleep_duration_s": row_opt_i64(r, "sleep_duration_s"),
        "sleep_deep_s": row_opt_i64(r, "sleep_deep_s"),
        "sleep_rem_s": row_opt_i64(r, "sleep_rem_s"),
        "sleep_light_s": row_opt_i64(r, "sleep_light_s"),
        "sleep_awake_s": row_opt_i64(r, "sleep_awake_s"),
        "sleep_score": row_opt_i64(r, "sleep_score"),
        "body_battery_high": row_opt_i64(r, "body_battery_high"),
        "body_battery_low": row_opt_i64(r, "body_battery_low"),
        "body_battery_charged": row_opt_i64(r, "body_battery_charged"),
        "stress_avg": row_opt_i64(r, "stress_avg"),
        "steps": row_opt_i64(r, "steps"),
        "spo2_avg": row_opt_f64(r, "spo2_avg"),
        "weight_kg": row_opt_f64(r, "weight_kg"),
        "cycle_phase": row_opt_str(r, "cycle_phase"),
        "source": row_str(r, "source"),
    })
}

fn mean_opt(vals: impl Iterator<Item = f64>, decimals: i32) -> Option<f64> {
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for v in vals {
        sum += v;
        cnt += 1;
    }
    if cnt == 0 {
        None
    } else {
        Some(to_fixed_dp(sum / (cnt as f64), decimals))
    }
}

/// Compute 7-day vs 60-day readiness baseline from `daily_biometrics` (ignoring empty rows).
pub async fn compute_biometrics_baseline(rt: &dyn Runtime, user_id: &str) -> Result<Value, String> {
    let today = athlete_local_today(rt, user_id).await;
    let since_60d = shift_day(&today, -59).unwrap_or_else(|| today.clone());
    let since_7d = shift_day(&today, -6).unwrap_or_else(|| today.clone());

    let raw_rows = rt
        .db_all(
            "SELECT * FROM daily_biometrics
             WHERE user_id = ? AND day >= ? AND day <= ?
             ORDER BY day DESC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(since_60d),
                SqlVal::from(today),
            ],
        )
        .await?;

    let valid_rows: Vec<&SqlRow> = raw_rows
        .iter()
        .filter(|r| has_any_biometric_value(r))
        .collect();

    let latest = valid_rows.first().map(|r| format_biometrics_row(r));
    let recent_7d: Vec<&SqlRow> = valid_rows
        .iter()
        .copied()
        .filter(|r| row_str(r, "day").as_str() >= since_7d.as_str())
        .collect();
    let prior_rows: Vec<&SqlRow> = valid_rows
        .iter()
        .copied()
        .filter(|r| row_str(r, "day").as_str() < since_7d.as_str())
        .collect();
    let baseline_rows = if prior_rows.is_empty() {
        &valid_rows
    } else {
        &prior_rows
    };

    let hrv_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_f64(r, "hrv_rmssd_ms")),
        1,
    );
    let hrv_7d_n = recent_7d
        .iter()
        .filter(|r| row_opt_f64(r, "hrv_rmssd_ms").is_some())
        .count();
    let hrv_baseline_avg = mean_opt(
        baseline_rows
            .iter()
            .filter_map(|r| row_opt_f64(r, "hrv_rmssd_ms")),
        1,
    );
    let hrv_baseline_n = baseline_rows
        .iter()
        .filter(|r| row_opt_f64(r, "hrv_rmssd_ms").is_some())
        .count();
    let hrv_delta_pct = match (hrv_7d_avg, hrv_baseline_avg) {
        (Some(cur), Some(base)) if base > 0.0 => {
            Some(to_fixed_dp(((cur - base) / base) * 100.0, 1))
        }
        _ => None,
    };

    let resting_hr_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
            .filter(|&hr| (35..=110).contains(&hr))
            .map(|hr| hr as f64),
        1,
    );
    let resting_hr_7d_n = recent_7d
        .iter()
        .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
        .filter(|&hr| (35..=110).contains(&hr))
        .count();
    let resting_hr_baseline_avg = mean_opt(
        baseline_rows
            .iter()
            .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
            .filter(|&hr| (35..=110).contains(&hr))
            .map(|hr| hr as f64),
        1,
    );
    let resting_hr_baseline_n = baseline_rows
        .iter()
        .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
        .filter(|&hr| (35..=110).contains(&hr))
        .count();
    let resting_hr_rejected_n = valid_rows
        .iter()
        .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
        .filter(|&hr| !(35..=110).contains(&hr))
        .count();
    let sleep_hours_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_f64(r, "sleep_duration_s").map(|s| s / 3600.0)),
        2,
    );
    let sleep_score_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_f64(r, "sleep_score")),
        1,
    );
    let body_battery_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_f64(r, "body_battery_high")),
        1,
    );

    Ok(json!({
        "latest": latest,
        "biometrics_days_available": valid_rows.len(),
        "baseline_window_days": 60,
        "hrv_7d_n": hrv_7d_n,
        "hrv_baseline_n": hrv_baseline_n,
        "hrv_7d_avg": hrv_7d_avg,
        "hrv_baseline_avg": hrv_baseline_avg,
        "hrv_delta_pct": hrv_delta_pct,
        "resting_hr_7d_n": resting_hr_7d_n,
        "resting_hr_baseline_n": resting_hr_baseline_n,
        "resting_hr_rejected_n": resting_hr_rejected_n,
        "resting_hr_7d_avg": resting_hr_7d_avg,
        "resting_hr_baseline_avg": resting_hr_baseline_avg,
        "sleep_hours_7d_avg": sleep_hours_7d_avg,
        "sleep_score_7d_avg": sleep_score_7d_avg,
        "body_battery_7d_avg": body_battery_7d_avg,
    }))
}

/// Return daily biometrics rows over the last `days` alongside readiness summary.
pub async fn get_biometrics_history(
    rt: &dyn Runtime,
    user_id: &str,
    days: i64,
) -> Result<Value, String> {
    let clamped_days = days.clamp(7, 365);
    let today = athlete_local_today(rt, user_id).await;
    let since = shift_day(&today, -(clamped_days - 1)).unwrap_or_else(|| today.clone());

    let raw_rows = rt
        .db_all(
            "SELECT * FROM daily_biometrics
             WHERE user_id = ? AND day >= ? AND day <= ?
             ORDER BY day DESC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(since),
                SqlVal::from(today),
            ],
        )
        .await?;

    let biometrics: Vec<Value> = raw_rows
        .iter()
        .filter(|r| has_any_biometric_value(r))
        .map(format_biometrics_row)
        .collect();
    let mut summary = compute_biometrics_baseline(rt, user_id).await?;
    if let Some(obj) = summary.as_object_mut() {
        obj.insert(
            "rows_returned".to_owned(),
            serde_json::Value::from(biometrics.len()),
        );
        obj.insert(
            "biometrics_days_available".to_owned(),
            serde_json::Value::from(biometrics.len()),
        );
    }

    Ok(json!({
        "days": clamped_days,
        "summary": summary,
        "biometrics": biometrics,
    }))
}
</file>

<file path="crates/paincave-worker/src/routes/rides.rs">
//! `/api/rides/*` routes: multipart/JSON ingestion, listing, detail, R2 FIT download, and FIT timeseries.

use std::rc::Rc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::{require_bridge_or_ui_auth, require_ui_auth};
use crate::multipart::parse_multipart;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, now_iso_utc, pct_decode, row_f64,
    row_i64, row_opt_f64, row_opt_i64, row_str,
};
use crate::services::rides_service::{
    IngestRideOptions, delete_ride, format_interval_row, format_ride_row, ingest_ride,
};
use crate::services::strava_client::upload_fit_to_strava;
use paincave_core::fit::{downsample_records, parse_fit_records, unwrap_fit_zip_bytes_checked};
use paincave_core::protocol::RideUploadSummary;

#[derive(Debug, Deserialize)]
struct PatchRideBody {
    name: Option<String>,
    rpe: Option<Option<i64>>,
    feel: Option<Option<i64>>,
    notes: Option<String>,
    #[serde(default)]
    upload_strava: bool,
}

#[derive(Debug, Deserialize)]
struct JsonUploadWrapper {
    summary: RideUploadSummary,
    fit_base64: Option<String>,
}

/// Dispatch all `/api/rides/*` routes (takes `Rc<dyn Runtime>` to queue background Strava uploads).
pub async fn handle_ride_routes(rt: Rc<dyn Runtime>, req: &AppRequest) -> AppResponse {
    let path = req.path();
    match (req.method, path.as_str()) {
        (HttpMethod::Post, "/api/rides") => upload_ride(rt, req).await,
        (HttpMethod::Get, "/api/rides") => list_rides(rt.as_ref(), req).await,
        (HttpMethod::Get, p) if p.ends_with("/timeseries") => {
            let uuid = p
                .strip_prefix("/api/rides/")
                .and_then(|s| s.strip_suffix("/timeseries"))
                .unwrap_or("");
            ride_timeseries(rt.as_ref(), req, &pct_decode(uuid)).await
        }
        (HttpMethod::Get, p) if p.ends_with("/fit") => {
            let uuid = p
                .strip_prefix("/api/rides/")
                .and_then(|s| s.strip_suffix("/fit"))
                .unwrap_or("");
            download_fit(rt.as_ref(), req, &pct_decode(uuid)).await
        }
        (HttpMethod::Get, p)
            if p.starts_with("/api/rides/") && !p["/api/rides/".len()..].contains('/') =>
        {
            let uuid = &p["/api/rides/".len()..];
            get_ride_detail(rt.as_ref(), req, &pct_decode(uuid)).await
        }
        (HttpMethod::Patch, p)
            if p.starts_with("/api/rides/") && !p["/api/rides/".len()..].contains('/') =>
        {
            let uuid = &p["/api/rides/".len()..];
            patch_ride(rt, req, &pct_decode(uuid)).await
        }
        (HttpMethod::Delete, p)
            if p.starts_with("/api/rides/") && !p["/api/rides/".len()..].contains('/') =>
        {
            let uuid = &p["/api/rides/".len()..];
            remove_ride(rt.as_ref(), req, &pct_decode(uuid)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn upload_ride(rt: Rc<dyn Runtime>, req: &AppRequest) -> AppResponse {
    let auth = match require_bridge_or_ui_auth(rt.as_ref(), req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };

    let ct = req.header("Content-Type").unwrap_or("");
    let (summary, fit_bytes): (RideUploadSummary, Option<Vec<u8>>) = if ct
        .to_ascii_lowercase()
        .contains("multipart/form-data")
    {
        let parts = match parse_multipart(ct, &req.body) {
            Ok(p) => p,
            Err(e) => return AppResponse::error(400, e),
        };
        let Some(sum_part) = parts.iter().find(|p| p.name == "summary") else {
            return AppResponse::error(400, "Missing multipart summary field");
        };
        let sum: RideUploadSummary = match serde_json::from_slice(&sum_part.data) {
            Ok(s) => s,
            Err(e) => return AppResponse::error(400, format!("Invalid ride summary JSON: {e}")),
        };
        let fit = parts
            .into_iter()
            .find(|p| p.name == "fit")
            .map(|p| p.data)
            .filter(|b| !b.is_empty());
        (sum, fit)
    } else if let Ok(wrapper) = serde_json::from_slice::<JsonUploadWrapper>(&req.body) {
        let fit = match wrapper.fit_base64 {
            Some(b64) if !b64.is_empty() => match STANDARD.decode(b64.trim()) {
                Ok(b) => Some(b),
                Err(e) => return AppResponse::error(400, format!("Invalid fit_base64: {e}")),
            },
            _ => None,
        };
        (wrapper.summary, fit)
    } else {
        match serde_json::from_slice::<RideUploadSummary>(&req.body) {
            Ok(s) => (s, None),
            Err(e) => return AppResponse::error(400, format!("Invalid ride payload: {e}")),
        }
    };

    let mut res = match ingest_ride(
        rt.as_ref(),
        &summary,
        IngestRideOptions {
            user_id: auth.user_id.clone(),
            fit_bytes,
            distance_m: summary.distance_m,
            elevation_gain_m: summary.elevation_gain_m,
            elevation_loss_m: summary.elevation_loss_m,
            ..Default::default()
        },
    )
    .await
    {
        Ok(r) => r,
        Err(e) => {
            let status = if e.contains("another account") {
                409
            } else {
                400
            };
            return AppResponse::error(status, e);
        }
    };

    if res.strava_upload_status == "pending" {
        match summary.upload_strava {
            Some(true) if res.fit_bytes > 0 => {
                match upload_fit_to_strava(rt.as_ref(), &auth.user_id, &res.ride_uuid).await {
                    Ok(Some(outcome)) => {
                        res.strava_upload_status = outcome.status;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        rt.log_json(
                            "warn",
                            "Immediate Strava upload after ride ingest failed",
                            json!({ "ride_uuid": res.ride_uuid, "error": err }),
                        );
                        res.strava_upload_status = "failed".to_owned();
                    }
                }
            }
            Some(false) => {
                let now = now_iso_utc(rt.as_ref());
                if rt
                    .db_run(
                        "UPDATE rides SET strava_upload_status = 'skipped', updated_at = ?
                         WHERE ride_uuid = ? AND user_id = ?",
                        &[
                            SqlVal::from(now),
                            SqlVal::from(res.ride_uuid.as_str()),
                            SqlVal::from(auth.user_id.as_str()),
                        ],
                    )
                    .await
                    .is_ok()
                {
                    res.strava_upload_status = "skipped".to_owned();
                }
            }
            _ => {}
        }
    }

    let status = if res.idempotent { 200 } else { 201 };
    AppResponse::json(status, &res)
}

async fn list_rides(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let limit = req
        .query_param("limit")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(25)
        .clamp(1, 100);
    let offset = req
        .query_param("offset")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
        .clamp(0, 100_000);
    let source = req.query_param("source").filter(|s| !s.trim().is_empty());
    let sport = req.query_param("sport").filter(|s| !s.trim().is_empty());
    let q = req.query_param("q").filter(|s| !s.trim().is_empty());

    let mut sql = "SELECT * FROM rides WHERE user_id = ?".to_owned();
    let mut count_sql = "SELECT COUNT(*) AS count FROM rides WHERE user_id = ?".to_owned();
    let mut params = vec![SqlVal::from(auth.user_id.as_str())];
    let mut count_params = vec![SqlVal::from(auth.user_id.as_str())];
    if let Some(ref src) = source {
        sql.push_str(" AND source = ?");
        params.push(SqlVal::from(src.as_str()));
        count_sql.push_str(" AND source = ?");
        count_params.push(SqlVal::from(src.as_str()));
    }
    if let Some(ref sp) = sport {
        sql.push_str(" AND sport = ?");
        params.push(SqlVal::from(sp.as_str()));
        count_sql.push_str(" AND sport = ?");
        count_params.push(SqlVal::from(sp.as_str()));
    }
    if let Some(ref query) = q {
        let pat = format!("%{}%", query.trim().to_ascii_lowercase());
        sql.push_str(" AND (lower(name) LIKE ? OR lower(ride_day) LIKE ?)");
        params.push(SqlVal::from(pat.clone()));
        params.push(SqlVal::from(pat.clone()));
        count_sql.push_str(" AND (lower(name) LIKE ? OR lower(ride_day) LIKE ?)");
        count_params.push(SqlVal::from(pat.clone()));
        count_params.push(SqlVal::from(pat));
    }
    sql.push_str(" ORDER BY started_at DESC LIMIT ?");
    params.push(SqlVal::from(limit));
    sql.push_str(" OFFSET ?");
    params.push(SqlVal::from(offset));

    let total = match rt.db_first(&count_sql, &count_params).await {
        Ok(Some(row)) => row_i64(&row, "count").max(0) as usize,
        Ok(None) => 0,
        Err(e) => return AppResponse::error(500, e),
    };

    match rt.db_all(&sql, &params).await {
        Ok(rows) => {
            let rides: Vec<Value> = rows.iter().map(format_ride_row).collect();
            AppResponse::json(
                200,
                &json!({
                    "rides": rides,
                    "total": total,
                    "limit": limit,
                    "offset": offset,
                }),
            )
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn get_ride_detail(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let Some(ride) = rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Ride not found");
    };

    let intervals = rt
        .db_all(
            "SELECT * FROM ride_intervals WHERE ride_uuid = ? ORDER BY step_index ASC",
            &[SqlVal::from(ride_uuid)],
        )
        .await
        .unwrap_or_default()
        .iter()
        .map(format_interval_row)
        .collect::<Vec<Value>>();

    let peaks = rt
        .db_all(
            "SELECT duration_s, watts, w_per_kg FROM ride_peaks WHERE ride_uuid = ? ORDER BY duration_s ASC",
            &[SqlVal::from(ride_uuid)],
        )
        .await
        .unwrap_or_default()
        .iter()
        .map(|r| {
            json!({
                "duration_s": row_i64(r, "duration_s"),
                "watts": row_i64(r, "watts"),
                "w_per_kg": row_opt_f64(r, "w_per_kg"),
            })
        })
        .collect::<Vec<Value>>();

    let laps = rt
        .db_all(
            "SELECT lap_index, duration_s, distance_m, avg_pace_s_per_km, gap_s_per_km,
                    avg_power, avg_hr, max_hr, avg_cadence, elevation_gain_m, elevation_loss_m
             FROM activity_laps WHERE ride_uuid = ? AND user_id = ? ORDER BY lap_index ASC",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
        .unwrap_or_default()
        .iter()
        .map(|r| {
            json!({
                "lap_index": row_i64(r, "lap_index"),
                "duration_s": row_i64(r, "duration_s"),
                "distance_m": row_opt_f64(r, "distance_m"),
                "avg_pace_s_per_km": row_opt_f64(r, "avg_pace_s_per_km"),
                "gap_s_per_km": row_opt_f64(r, "gap_s_per_km"),
                "avg_power": row_opt_i64(r, "avg_power"),
                "avg_hr": row_opt_i64(r, "avg_hr"),
                "max_hr": row_opt_i64(r, "max_hr"),
                "avg_cadence": row_opt_i64(r, "avg_cadence"),
                "elevation_gain_m": row_opt_f64(r, "elevation_gain_m"),
                "elevation_loss_m": row_opt_f64(r, "elevation_loss_m"),
            })
        })
        .collect::<Vec<Value>>();

    AppResponse::json(
        200,
        &json!({
            "ride": format_ride_row(&ride),
            "intervals": intervals,
            "peaks": peaks,
            "laps": laps,
        }),
    )
}

async fn patch_ride(rt: Rc<dyn Runtime>, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt.as_ref(), req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let body: PatchRideBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    let Some(existing) = rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Ride not found");
    };

    let name = body
        .name
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| row_str(&existing, "name"));
    let rpe = match body.rpe {
        Some(Some(val)) => {
            if !(1..=10).contains(&val) {
                return AppResponse::error(400, "rpe must be between 1 and 10");
            }
            Some(val)
        }
        Some(None) => None,
        None => row_opt_i64(&existing, "rpe"),
    };
    let feel = match body.feel {
        Some(Some(val)) => {
            if !(1..=5).contains(&val) {
                return AppResponse::error(400, "feel must be between 1 and 5");
            }
            Some(val)
        }
        Some(None) => None,
        None => row_opt_i64(&existing, "feel"),
    };
    let notes = body.notes.unwrap_or_else(|| row_str(&existing, "notes"));
    let now = now_iso_utc(rt.as_ref());

    if let Err(e) = rt
        .db_run(
            "UPDATE rides SET name = ?, rpe = ?, feel = ?, notes = ?, updated_at = ?
             WHERE ride_uuid = ? AND user_id = ?",
            &[
                SqlVal::from(name),
                SqlVal::from(rpe),
                SqlVal::from(feel),
                SqlVal::from(notes),
                SqlVal::from(now),
                SqlVal::from(ride_uuid),
                SqlVal::from(auth.user_id.as_str()),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    if body.upload_strava
        && let Err(err) = upload_fit_to_strava(rt.as_ref(), &auth.user_id, ride_uuid).await
    {
        rt.log_json(
            "warn",
            "Strava upload requested after RPE save failed",
            json!({ "ride_uuid": ride_uuid, "error": err }),
        );
    }

    match rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(200, &json!({ "ride": format_ride_row(&r) })),
        _ => AppResponse::error(404, "Ride not found"),
    }
}

async fn remove_ride(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match delete_ride(rt, &auth.user_id, ride_uuid).await {
        Ok(true) => AppResponse::json(200, &json!({ "ok": true })),
        Ok(false) => AppResponse::error(404, "Ride not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn ride_timeseries(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let bucket_s = req
        .query_param("bucket_seconds")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(15)
        .clamp(1, 300);

    let Some(ride) = rt
        .db_first(
            "SELECT name, sport, r2_fit_key, fit_bytes FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Ride not found");
    };
    let r2_key = row_str(&ride, "r2_fit_key");
    let raw_opt = match rt.r2_get(&r2_key).await {
        Ok(b) => b,
        Err(e) => return AppResponse::error(500, e),
    };
    let Some(raw) = raw_opt.filter(|b| !b.is_empty()) else {
        return AppResponse::error(404, "FIT data not found for this activity");
    };
    let fit_bytes = match unwrap_fit_zip_bytes_checked(&raw) {
        Ok(b) => b,
        Err(e) => return AppResponse::error(422, format!("Invalid FIT archive: {e}")),
    };
    let parsed = match parse_fit_records(&fit_bytes) {
        Ok(p) => p,
        Err(e) => return AppResponse::error(422, format!("Failed to parse FIT records: {e}")),
    };
    let mut points = downsample_records(&parsed.samples, bucket_s);
    let sport = row_str(&ride, "sport");
    if matches!(sport.as_str(), "running" | "strength") {
        for point in &mut points {
            if let Some(cadence) = point.cadence_rpm.filter(|&c| c > 0 && c < 120) {
                point.cadence_rpm = Some(cadence.saturating_mul(2));
            }
        }
    }

    AppResponse::json(
        200,
        &json!({
            "ride_uuid": ride_uuid,
            "name": row_str(&ride, "name"),
            "bucket_seconds": bucket_s,
            "raw_samples": parsed.samples.len(),
            "points": points,
        }),
    )
}

async fn download_fit(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let Some(ride) = rt
        .db_first(
            "SELECT r2_fit_key FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
        .ok()
        .flatten()
    else {
        return AppResponse::error(404, "Ride not found");
    };
    let r2_key = row_str(&ride, "r2_fit_key");
    let Some(raw) = rt.r2_get(&r2_key).await.ok().flatten() else {
        return AppResponse::error(404, "FIT file not found in storage");
    };
    let bytes = match unwrap_fit_zip_bytes_checked(&raw) {
        Ok(b) => b,
        Err(e) => return AppResponse::error(422, format!("Invalid FIT archive: {e}")),
    };
    AppResponse::bytes(200, "application/vnd.ant.fit", bytes).set_header(
        "Content-Disposition",
        format!("attachment; filename=\"{ride_uuid}.fit\""),
    )
}

#[allow(dead_code)]
fn _unused_row_f64(r: &crate::runtime::SqlRow, k: &str) -> f64 {
    row_f64(r, k)
}
</file>

</files>
