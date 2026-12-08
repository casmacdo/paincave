//! Shared helpers and top-level page modules for PainCave web UI.

#[cfg(target_arch = "wasm32")]
pub mod analytics;
#[cfg(target_arch = "wasm32")]
pub mod calendar;
#[cfg(target_arch = "wasm32")]
pub mod measurements;
#[cfg(target_arch = "wasm32")]
pub mod overview;
#[cfg(target_arch = "wasm32")]
pub mod ride;
#[cfg(target_arch = "wasm32")]
pub mod routes;
#[cfg(target_arch = "wasm32")]
pub mod settings;
#[cfg(target_arch = "wasm32")]
pub mod trainer_workspace;
#[cfg(target_arch = "wasm32")]
pub mod workouts;
pub mod workouts_editor;

#[cfg(target_arch = "wasm32")]
pub mod shared {
    use chrono::Utc;
    use js_sys::Uint8Array;
    use leptos::prelude::*;
    use paincave_core::crypto::generate_uuid_v4;
    use paincave_core::fit::{NormalizedFitSport, parse_fit_records, unwrap_fit_zip_bytes_checked};
    use paincave_core::physiology::compute_ride_metrics;
    use paincave_core::protocol::{BridgeCommand, RideUploadSummary};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::File;

    use crate::api::AthleteThreshold;
    use crate::api::client::{get_default_route, get_flattened_workout, upload_ride_multipart};
    use crate::bridge_client::wasm::BridgeHandle;
    use crate::i18n::{Locale, tr};
    use crate::state_helpers::{AppRoute, local_today_naive};

    /// Read a browser `File` into bytes cleanly without `FileReader` callbacks.
    pub async fn read_file_bytes(file: &File) -> Result<Vec<u8>, String> {
        let ab_val = JsFuture::from(file.array_buffer())
            .await
            .map_err(|_| "Failed to read file bytes".to_owned())?;
        let arr = Uint8Array::new(&ab_val);
        let mut buf = vec![0_u8; arr.length() as usize];
        arr.copy_to(&mut buf);
        Ok(buf)
    }

    /// Parse a local `.fit` or `.zip` archive in WASM and upload summary + `.fit` to the Worker.
    pub async fn parse_and_upload_fit_file(
        file: &File,
        thresholds: Option<&AthleteThreshold>,
        locale: Locale,
    ) -> Result<String, String> {
        let raw_bytes = read_file_bytes(file).await?;
        let fit_bytes = unwrap_fit_zip_bytes_checked(&raw_bytes)?;
        let parsed = parse_fit_records(&fit_bytes)?;
        let ftp = thresholds.and_then(|t| t.ftp_watts).unwrap_or(250).max(50);
        let lthr = thresholds.and_then(|t| t.lthr_bpm);
        let hrmax = thresholds.and_then(|t| t.hrmax_bpm);
        let weight = thresholds.and_then(|t| t.weight_kg);

        let metrics = compute_ride_metrics(&parsed.samples, ftp, lthr, hrmax, weight, None);
        let ride_uuid = generate_uuid_v4();
        let started_at = parsed
            .start_time_iso
            .clone()
            .unwrap_or_else(|| Utc::now().to_rfc3339());
        let ride_day = started_at
            .get(..10)
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| local_today_naive().format("%Y-%m-%d").to_string());

        let base_name = file.name();
        let stem = base_name
            .trim_end_matches(".zip")
            .trim_end_matches(".fit")
            .trim_end_matches(".FIT")
            .trim();
        let fallback_label = match parsed.sport {
            NormalizedFitSport::Running => tr(locale, "activity.outdoor_run"),
            NormalizedFitSport::Strength => tr(locale, "activity.outdoor_strength"),
            NormalizedFitSport::Mobility => tr(locale, "activity.outdoor_mobility"),
            _ => tr(locale, "activity.outdoor_ride"),
        };
        let display_name = if stem.is_empty() {
            format!("{fallback_label} ({ride_day})")
        } else {
            stem.to_owned()
        };

        let summary = RideUploadSummary {
            ride_uuid: ride_uuid.clone(),
            name: display_name,
            source: "manual_fit".to_owned(),
            workout_id: None,
            planned_session_id: None,
            started_at,
            ride_day,
            duration_s: metrics
                .duration_s
                .max(parsed.total_timer_time_s.unwrap_or(1)),
            elapsed_s: metrics
                .elapsed_s
                .max(parsed.total_elapsed_time_s.unwrap_or(1)),
            work_kj: metrics.work_kj,
            distance_m: parsed.total_distance_m,
            elevation_gain_m: parsed.total_ascent_m,
            elevation_loss_m: parsed.total_descent_m,
            avg_power: metrics.avg_power,
            np_watts: metrics.np_watts,
            intensity_factor: metrics.intensity_factor,
            tss: metrics.tss,
            variability_index: metrics.variability_index,
            avg_hr: metrics.avg_hr,
            max_hr: metrics.max_hr,
            efficiency_factor: metrics.efficiency_factor,
            pw_hr_decoupling: metrics.pw_hr_decoupling,
            hrr_60s: metrics.hrr_60s,
            time_gt_90_hrmax_s: metrics.time_gt_90_hrmax_s,
            avg_cadence: metrics.avg_cadence,
            compliance_pct: metrics.compliance_pct,
            power_zones: metrics.power_zones,
            hr_zones: metrics.hr_zones,
            quality_flags: metrics.quality_flags,
            ftp_snapshot: ftp,
            lthr_snapshot: lthr,
            hrmax_snapshot: hrmax,
            weight_kg_snapshot: weight,
            rpe: None,
            feel: None,
            notes: String::new(),
            upload_strava: None,
            intervals: metrics.intervals,
            peaks: metrics.peaks,
        };

        let resp = upload_ride_multipart(&summary, &fit_bytes).await?;
        Ok(resp.ride_uuid)
    }

    /// Fetch flattened steps from Worker, queue/send `LoadWorkout` to bridge, and open Live Ride.
    pub async fn launch_workout_on_trainer(
        workout_id: String,
        planned_session_id: Option<String>,
        locale: Locale,
        bridge: BridgeHandle,
        on_navigate: Callback<AppRoute>,
    ) -> Result<(), String> {
        if bridge.snapshot.get_untracked().has_active_ride() {
            return Err(tr(locale, "ride.active_ride_guard").to_owned());
        }
        let flat = get_flattened_workout(&workout_id).await?;
        let default_route = get_default_route().await.ok().map(|det| {
            let mut payload = det.route.to_route_payload(det.points, false, 100);
            payload.loop_route = true;
            payload
        });
        bridge.send(BridgeCommand::LoadWorkout {
            workout_id: Some(flat.workout_id),
            planned_session_id,
            name: flat.name,
            ftp_watts: flat.ftp_watts,
            lthr_bpm: flat.lthr_bpm,
            hrmax_bpm: flat.hrmax_bpm,
            weight_kg: flat.weight_kg,
            steps: flat.steps,
            route: default_route,
        });
        on_navigate.run(AppRoute::TrainerRide);
        Ok(())
    }
}
