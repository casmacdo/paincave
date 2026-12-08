use chrono::{DateTime, Utc};

use crate::engine::recovery::ActiveWorkoutMeta;
use crate::physiology::{RideMetricsResult, compute_ride_metrics};
use crate::protocol::{FlattenedStep, RideUploadSummary, TelemetrySample};

#[allow(clippy::too_many_arguments)]
pub(super) fn build_ride_summary_with_metrics(
    ride_uuid: Option<&str>,
    started_at: Option<DateTime<Utc>>,
    elapsed_s: u32,
    meta: &ActiveWorkoutMeta,
    steps: &[FlattenedStep],
    samples: &[TelemetrySample],
    name_override: Option<String>,
    rpe: Option<u8>,
    feel: Option<u8>,
    notes: Option<String>,
    upload_strava: Option<bool>,
) -> Option<(RideUploadSummary, RideMetricsResult)> {
    let uuid = ride_uuid?.to_string();
    let started = started_at?;
    if samples.is_empty() && elapsed_s == 0 {
        return None;
    }
    let metrics = compute_ride_metrics(
        samples,
        meta.ftp_watts,
        meta.lthr_bpm,
        meta.hrmax_bpm,
        meta.weight_kg,
        Some(steps),
    );
    let (distance_m, elevation_gain_m, elevation_loss_m) =
        compute_sample_distance_and_elevation(samples);
    let title = name_override
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(200).collect())
        .unwrap_or_else(|| meta.name.clone());

    let summary = RideUploadSummary {
        ride_uuid: uuid,
        name: title,
        source: "indoor_bridge".to_string(),
        workout_id: meta.workout_id.clone(),
        planned_session_id: meta.planned_session_id.clone(),
        started_at: started.to_rfc3339(),
        ride_day: started.format("%Y-%m-%d").to_string(),
        duration_s: metrics.duration_s,
        elapsed_s: metrics.elapsed_s,
        work_kj: metrics.work_kj,
        distance_m,
        elevation_gain_m,
        elevation_loss_m,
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
        power_zones: metrics.power_zones.clone(),
        hr_zones: metrics.hr_zones.clone(),
        quality_flags: metrics.quality_flags.clone(),
        ftp_snapshot: meta.ftp_watts,
        lthr_snapshot: meta.lthr_bpm,
        hrmax_snapshot: meta.hrmax_bpm,
        weight_kg_snapshot: meta.weight_kg,
        rpe,
        feel,
        notes: notes.unwrap_or_default(),
        upload_strava,
        intervals: metrics.intervals.clone(),
        peaks: metrics.peaks.clone(),
    };

    Some((summary, metrics))
}

pub(super) fn compute_sample_distance_and_elevation(
    samples: &[TelemetrySample],
) -> (Option<f64>, Option<f64>, Option<f64>) {
    let mut cumulative_distance_m = 0.0_f64;
    let mut synthetic_distance_m: Option<f64> = None;
    let mut prev_elevation_m: Option<f64> = None;
    let mut total_ascent_m = 0.0_f64;
    let mut total_descent_m = 0.0_f64;
    let mut saw_elevation = false;

    for sample in samples {
        if sample.synthetic_route {
            if let Some(d) = sample.distance_m.filter(|d| d.is_finite() && *d >= 0.0) {
                synthetic_distance_m = Some(d);
            }
        } else if let Some(speed_kph) = sample.speed_kph.filter(|k| k.is_finite() && *k > 0.0) {
            cumulative_distance_m += speed_kph / 3.6;
        }
        if let Some(elev) = sample.elevation_m.filter(|e| e.is_finite()) {
            saw_elevation = true;
            if let Some(prev) = prev_elevation_m {
                let delta = elev - prev;
                if delta > 0.0 {
                    total_ascent_m += delta;
                } else if delta < 0.0 {
                    total_descent_m += -delta;
                }
            }
            prev_elevation_m = Some(elev);
        }
    }

    let distance_m = synthetic_distance_m
        .or_else(|| (cumulative_distance_m > 0.0).then_some(cumulative_distance_m))
        .map(|d| (d * 10.0).round() / 10.0);
    let gain_m = saw_elevation.then(|| (total_ascent_m * 10.0).round() / 10.0);
    let loss_m = saw_elevation.then(|| (total_descent_m * 10.0).round() / 10.0);
    (distance_m, gain_m, loss_m)
}
