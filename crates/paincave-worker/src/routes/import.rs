//! `/api/import/*` endpoints for multi-year archive batch ingestion and PMC rebuild.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::json;

use crate::auth::require_importer_or_ui_auth;
use crate::runtime::{AppRequest, AppResponse, HttpMethod, Runtime, SqlVal};
use crate::services::ServiceError;
use crate::services::pmc_store::{
    athlete_local_today, find_earliest_ride_day, recompute_pmc_from_day,
};
use crate::services::rides_service::{
    ActivityLapInput, BiometricsUpsertRow, IngestRideOptions, ingest_ride_with_tss_source,
    upsert_daily_biometrics_batch, validate_biometrics_rows,
};
use paincave_core::import::NormalizedArchiveBatchItem;

/// Aggregate decoded FIT payload cap per batch request.
const MAX_BATCH_FIT_BYTES: usize = 24 * 1024 * 1024;
const MAX_LAPS_PER_ACTIVITY: usize = 500;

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
}

fn validate_opt_nonneg(val: Option<f64>, field: &str) -> Result<(), String> {
    if let Some(v) = val
        && (!v.is_finite() || v < 0.0)
    {
        return Err(format!("{field} must be a finite non-negative number"));
    }
    Ok(())
}

fn validate_opt_finite(val: Option<f64>, field: &str) -> Result<(), String> {
    if let Some(v) = val
        && !v.is_finite()
    {
        return Err(format!("{field} must be a finite number"));
    }
    Ok(())
}

/// Validate standard base64 and return its exact decoded byte length without allocating a buffer.
fn validate_base64_decoded_len(b64: &str) -> Result<usize, ()> {
    let bytes = b64.as_bytes();
    if bytes.is_empty() {
        return Ok(0);
    }
    let (chunks, remainder) = bytes.as_chunks::<4>();
    if !remainder.is_empty() {
        return Err(());
    }
    let mut total = 0usize;
    let mut out = [0u8; 3];
    let last_idx = chunks.len().saturating_sub(1);
    for (idx, chunk) in chunks.iter().enumerate() {
        if idx < last_idx && chunk.contains(&b'=') {
            return Err(());
        }
        let written = STANDARD.decode_slice(chunk, &mut out).map_err(|_| ())?;
        total = total.saturating_add(written);
    }
    Ok(total)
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

    // Validate every item upfront before writing anything, keeping FIT payloads encoded
    // until each activity is ingested so peak memory stays bounded to one FIT at a time.
    let activity_count = body.activities.len();
    let mut prepared = Vec::with_capacity(activity_count);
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
        if item.laps.len() > MAX_LAPS_PER_ACTIVITY {
            return AppResponse::error(
                400,
                format!("{label}: maximum {MAX_LAPS_PER_ACTIVITY} laps per activity"),
            );
        }
        for check in [
            validate_opt_nonneg(item.distance_m, "distance_m"),
            validate_opt_nonneg(item.elevation_gain_m, "elevation_gain_m"),
            validate_opt_nonneg(item.elevation_loss_m, "elevation_loss_m"),
            validate_opt_nonneg(item.avg_pace_s_per_km, "avg_pace_s_per_km"),
            validate_opt_nonneg(item.gap_s_per_km, "gap_s_per_km"),
            validate_opt_nonneg(item.threshold_pace_snapshot, "threshold_pace_snapshot"),
            validate_opt_finite(item.pa_hr_decoupling, "pa_hr_decoupling"),
        ] {
            if let Err(e) = check {
                return AppResponse::error(400, format!("{label}: {e}"));
            }
        }
        for (lap_idx, lap) in item.laps.iter().enumerate() {
            for check in [
                validate_opt_nonneg(lap.distance_m, "distance_m"),
                validate_opt_nonneg(lap.elevation_gain_m, "elevation_gain_m"),
                validate_opt_nonneg(lap.elevation_loss_m, "elevation_loss_m"),
                validate_opt_nonneg(lap.avg_pace_s_per_km, "avg_pace_s_per_km"),
                validate_opt_nonneg(lap.gap_s_per_km, "gap_s_per_km"),
            ] {
                if let Err(e) = check {
                    return AppResponse::error(400, format!("{label}.laps[{lap_idx}]: {e}"));
                }
            }
        }

        let fit_base64 = wrapper
            .fit_base64
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        if let Some(ref b64) = fit_base64 {
            match validate_base64_decoded_len(b64) {
                Ok(decoded_len) => {
                    total_fit_bytes = total_fit_bytes.saturating_add(decoded_len);
                    if total_fit_bytes > MAX_BATCH_FIT_BYTES {
                        return AppResponse::error(
                            413,
                            format!(
                                "{label}: decoded FIT data exceeds the {} MiB per-batch limit",
                                MAX_BATCH_FIT_BYTES / (1024 * 1024)
                            ),
                        );
                    }
                }
                Err(()) => {
                    return AppResponse::error(
                        400,
                        format!("{label}: fit_base64 is not valid base64"),
                    );
                }
            }
        }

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
            fit_bytes: None,
            skip_pmc_recompute: true,
            has_strava_override: None,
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
        prepared.push((
            idx,
            external_id,
            item.summary,
            opts,
            fit_base64,
            item.tss_source,
        ));
    }

    let has_strava = match rt
        .db_first(
            "SELECT user_id FROM provider_connections WHERE user_id = ? AND provider = 'strava'",
            &[SqlVal::from(user_id)],
        )
        .await
    {
        Ok(row) => row.is_some(),
        Err(e) => return AppResponse::error(500, e),
    };

    let mut imported = 0usize;
    let mut skipped = 0usize;
    let mut failed: Vec<serde_json::Value> = Vec::new();
    for (idx, external_id, summary, mut opts, fit_base64, tss_source) in prepared {
        opts.has_strava_override = Some(has_strava);
        if let Some(b64) = fit_base64 {
            match STANDARD.decode(&b64) {
                Ok(bytes) => opts.fit_bytes = Some(bytes),
                Err(_) => {
                    failed.push(json!({
                        "index": idx,
                        "external_id": external_id,
                        "error": "fit_base64 is not valid base64",
                    }));
                    continue;
                }
            }
        }
        match ingest_ride_with_tss_source(rt, &summary, opts, tss_source.as_deref()).await {
            Ok(res) if res.idempotent => skipped += 1,
            Ok(_) => imported += 1,
            Err(e) => {
                if matches!(e, ServiceError::Internal(_)) {
                    rt.log_json(
                        "error",
                        "Batch import activity ingest failed",
                        json!({
                            "index": idx,
                            "external_id": external_id,
                            "error": e.detail(),
                        }),
                    );
                }
                failed.push(json!({
                    "index": idx,
                    "external_id": external_id,
                    "error": e.public_message(),
                }));
            }
        }
    }

    let (biometrics_upserted, biometrics_failed) =
        match upsert_daily_biometrics_batch(rt, user_id, &body.biometrics).await {
            Ok(cnt) => (cnt, None),
            Err(e) => {
                rt.log_json(
                    "error",
                    "Batch import biometrics upsert failed",
                    json!({ "error": e }),
                );
                (
                    0,
                    Some(json!({
                        "index": activity_count,
                        "external_id": "biometrics",
                        "error": "Internal server error",
                    })),
                )
            }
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
        Ok(None) => athlete_local_today(rt, user_id).await,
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
