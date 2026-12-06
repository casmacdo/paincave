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
