//! `/api/import/*` endpoints for multi-year archive batch ingestion and PMC rebuild.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::json;

use crate::auth::require_importer_or_ui_auth;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, local_day, row_str, today_utc_day,
};
use crate::services::pmc_store::{find_earliest_ride_day, recompute_pmc_from_day};
use crate::services::rides_service::{
    ActivityLapInput, BiometricsUpsertRow, IngestRideOptions, ingest_ride_with_tss_source,
    upsert_daily_biometrics_batch, validate_biometrics_rows,
};
use paincave_core::import::NormalizedArchiveBatchItem;

/// Aggregate decoded FIT payload cap per batch request.
const MAX_BATCH_FIT_BYTES: usize = 24 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct BatchActivityInput {
    #[serde(flatten)]
    item: NormalizedArchiveBatchItem,
    fit_base64: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BatchImportBody {
    #[serde(default)]
    activities: Vec<BatchActivityInput>,
    #[serde(default)]
    biometrics: Vec<BiometricsUpsertRow>,
    #[allow(dead_code)]
    source: Option<String>,
}

/// Dispatch all `/api/import/*` routes.
pub async fn handle_import_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_importer_or_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let path = req.path();
    match (req.method, path.as_str()) {
        (HttpMethod::Post, "/api/import/batch") => batch_import(rt, &auth.user_id, req).await,
        (HttpMethod::Post, "/api/import/rebuild-pmc") => rebuild_pmc(rt, &auth.user_id).await,
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn batch_import(rt: &dyn Runtime, user_id: &str, req: &AppRequest) -> AppResponse {
    let body: BatchImportBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if body.activities.len() > 50 {
        return AppResponse::error(400, "Maximum 50 activities per import batch");
    }
    if body.biometrics.len() > 120 {
        return AppResponse::error(400, "Maximum 120 biometric rows per import batch");
    }

    if let Err(e) = validate_biometrics_rows(&body.biometrics) {
        return AppResponse::error(400, e);
    }

    // Validate and decode every item before writing anything.
    let activity_count = body.activities.len();
    let mut prepared = Vec::with_capacity(body.activities.len());
    let mut total_fit_bytes = 0usize;
    for (idx, wrapper) in body.activities.into_iter().enumerate() {
        let item = wrapper.item;
        let external_id = item.external_id.clone();
        let label = format!("activities[{idx}] (external_id: {})", item.external_id);
        if item.external_id.trim().is_empty() {
            return AppResponse::error(400, format!("activities[{idx}]: external_id is required"));
        }
        if let Err(e) = item.summary.validate() {
            return AppResponse::error(400, format!("{label}: {e}"));
        }
        let fit_bytes = match wrapper.fit_base64.as_deref().map(str::trim) {
            Some(b64) if !b64.is_empty() => {
                if total_fit_bytes.saturating_add(b64.len() / 4 * 3) > MAX_BATCH_FIT_BYTES {
                    return AppResponse::error(
                        413,
                        format!(
                            "{label}: decoded FIT data exceeds the {} MiB per-batch limit",
                            MAX_BATCH_FIT_BYTES / (1024 * 1024)
                        ),
                    );
                }
                match STANDARD.decode(b64) {
                    Ok(bytes) => {
                        total_fit_bytes = total_fit_bytes.saturating_add(bytes.len());
                        if total_fit_bytes > MAX_BATCH_FIT_BYTES {
                            return AppResponse::error(
                                413,
                                format!(
                                    "{label}: decoded FIT data exceeds the {} MiB per-batch limit",
                                    MAX_BATCH_FIT_BYTES / (1024 * 1024)
                                ),
                            );
                        }
                        Some(bytes)
                    }
                    Err(_) => {
                        return AppResponse::error(
                            400,
                            format!("{label}: fit_base64 is not valid base64"),
                        );
                    }
                }
            }
            _ => None,
        };
        let ext_provider = serde_json::to_value(item.external_provider)
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "strava_archive".to_owned());
        let laps: Vec<ActivityLapInput> = item
            .laps
            .into_iter()
            .map(|l| ActivityLapInput {
                lap_index: l.lap_index,
                duration_s: l.duration_s,
                distance_m: l.distance_m,
                avg_pace_s_per_km: l.avg_pace_s_per_km,
                gap_s_per_km: l.gap_s_per_km,
                avg_power: l.avg_power,
                avg_hr: l.avg_hr,
                max_hr: l.max_hr,
                avg_cadence: l.avg_cadence,
                elevation_gain_m: l.elevation_gain_m,
                elevation_loss_m: l.elevation_loss_m,
            })
            .collect();

        let opts = IngestRideOptions {
            user_id: user_id.to_owned(),
            fit_bytes,
            skip_pmc_recompute: true,
            sport: Some(item.sport.as_str().to_owned()),
            sub_sport: item.sub_sport,
            external_provider: Some(ext_provider),
            external_id: Some(item.external_id),
            distance_m: item.distance_m,
            elevation_gain_m: item.elevation_gain_m,
            elevation_loss_m: item.elevation_loss_m,
            avg_pace_s_per_km: item.avg_pace_s_per_km,
            gap_s_per_km: item.gap_s_per_km,
            pa_hr_decoupling: item.pa_hr_decoupling,
            running_dynamics_json: None,
            threshold_pace_snapshot: item.threshold_pace_snapshot,
            laps,
        };
        prepared.push((idx, external_id, item.summary, opts, item.tss_source));
    }

    let mut imported = 0usize;
    let mut skipped = 0usize;
    let mut failed: Vec<serde_json::Value> = Vec::new();
    for (idx, external_id, summary, opts, tss_source) in prepared {
        match ingest_ride_with_tss_source(rt, &summary, opts, tss_source.as_deref()).await {
            Ok(res) if res.idempotent => skipped += 1,
            Ok(_) => imported += 1,
            Err(e) => failed.push(json!({
                "index": idx,
                "external_id": external_id,
                "error": e,
            })),
        }
    }

    let (biometrics_upserted, biometrics_failed) =
        match upsert_daily_biometrics_batch(rt, user_id, &body.biometrics).await {
            Ok(cnt) => (cnt, None),
            Err(e) => (
                0,
                Some(json!({
                    "index": activity_count,
                    "external_id": "biometrics",
                    "error": e,
                })),
            ),
        };
    if let Some(failure) = biometrics_failed {
        failed.push(failure);
    }

    let status = if failed.is_empty() { 200 } else { 207 };

    AppResponse::json(
        status,
        &json!({
            "ok": failed.is_empty(),
            "imported": imported,
            "skipped": skipped,
            "biometrics_upserted": biometrics_upserted,
            "failed": failed,
        }),
    )
}

async fn rebuild_pmc(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    let earliest_day = match find_earliest_ride_day(rt, user_id).await {
        Ok(Some(d)) => d,
        Ok(None) => match rt
            .db_first(
                "SELECT timezone FROM athlete_profile WHERE user_id = ?",
                &[SqlVal::from(user_id)],
            )
            .await
        {
            Ok(Some(row)) => local_day(rt, row_str(&row, "timezone").as_str()),
            _ => today_utc_day(rt),
        },
        Err(e) => return AppResponse::error(500, e),
    };
    match recompute_pmc_from_day(rt, user_id, &earliest_day).await {
        Ok(points) => AppResponse::json(
            200,
            &json!({
                "ok": true,
                "days_computed": points.len(),
                "earliest_day": earliest_day,
            }),
        ),
        Err(e) => AppResponse::error(500, e),
    }
}
