//! `/api/import/*` endpoints for multi-year archive batch ingestion and PMC rebuild.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::json;

use crate::auth::require_importer_or_ui_auth;
use crate::runtime::{AppRequest, AppResponse, HttpMethod, Runtime, today_utc_day};
use crate::services::pmc_store::{find_earliest_ride_day, recompute_pmc_from_day};
use crate::services::rides_service::{
    ActivityLapInput, BiometricsUpsertRow, IngestRideOptions, ingest_ride,
    upsert_daily_biometrics_batch,
};
use paincave_core::import::NormalizedArchiveBatchItem;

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

    let mut imported = 0usize;
    let mut skipped = 0usize;

    for wrapper in body.activities {
        let item = wrapper.item;
        let fit_bytes = match wrapper.fit_base64 {
            Some(ref b64) if !b64.trim().is_empty() => STANDARD.decode(b64.trim()).ok(),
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

        match ingest_ride(rt, &item.summary, opts).await {
            Ok(res) if res.idempotent => skipped += 1,
            Ok(_) => imported += 1,
            Err(e) => return AppResponse::error(400, e),
        }
    }

    let biometrics_upserted =
        match upsert_daily_biometrics_batch(rt, user_id, &body.biometrics).await {
            Ok(cnt) => cnt,
            Err(e) => return AppResponse::error(500, e),
        };

    AppResponse::json(
        200,
        &json!({
            "ok": true,
            "imported": imported,
            "skipped": skipped,
            "biometrics_upserted": biometrics_upserted,
        }),
    )
}

async fn rebuild_pmc(rt: &dyn Runtime, user_id: &str) -> AppResponse {
    let earliest_day = match find_earliest_ride_day(rt, user_id).await {
        Ok(Some(d)) => d,
        Ok(None) => today_utc_day(rt),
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
