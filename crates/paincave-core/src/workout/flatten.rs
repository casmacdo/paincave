use serde::{Deserialize, Serialize};

use crate::physiology::{compute_normalized_power, compute_power_zones, js_round, to_fixed_dp};
use crate::protocol::{FlattenedStep, PowerZoneSeconds, WorkoutStepMode};
use crate::workout::schema::{AtomicStep, WorkoutSpec, WorkoutStep};

pub const MAX_FLATTENED_STEPS: usize = 1_000;
const MAX_WORKOUT_DURATION_S: u32 = 86_400;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct WorkoutLoadPrediction {
    pub duration_s: u32,
    pub np_watts: u16,
    pub intensity_factor: f64,
    pub tss: f64,
    pub zone_seconds: PowerZoneSeconds,
}

fn round_watts(watts: f64) -> u16 {
    js_round(watts).max(0.0) as u16
}

fn default_label(step: &AtomicStep) -> &'static str {
    match step {
        AtomicStep::Steady(_) => "Steady",
        AtomicStep::Ramp(_) => "Ramp",
        AtomicStep::Slope(_) => "Slope",
        AtomicStep::FreeRide(_) => "Free Ride",
    }
}

fn flatten_atomic(
    step: &AtomicStep,
    ftp_watts: u16,
    step_index: usize,
    start_offset: u32,
    prefix_label: Option<&str>,
) -> FlattenedStep {
    let ftp_f = f64::from(ftp_watts);
    let base_label = step.label().unwrap_or_else(|| default_label(step));
    let label = match prefix_label {
        Some(prefix) => format!("{prefix} - {base_label}"),
        None => base_label.to_string(),
    };

    match step {
        AtomicStep::Steady(s) => {
            let watts = s
                .target_watts
                .unwrap_or_else(|| round_watts(s.target_ftp.unwrap_or(0.0) * ftp_f));
            FlattenedStep {
                step_index,
                label,
                start_offset_s: start_offset,
                duration_s: s.duration_s,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(watts),
                watts_end: Some(watts),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: s.cadence_rpm,
                text_cue: s.text_cue.clone(),
                is_work_interval: watts >= round_watts(0.76 * ftp_f),
            }
        }
        AtomicStep::Ramp(r) => {
            let start_w = r
                .start_watts
                .unwrap_or_else(|| round_watts(r.start_ftp.unwrap_or(0.0) * ftp_f));
            let end_w = r
                .end_watts
                .unwrap_or_else(|| round_watts(r.end_ftp.unwrap_or(0.0) * ftp_f));
            let avg_w = (f64::from(start_w) + f64::from(end_w)) / 2.0;
            FlattenedStep {
                step_index,
                label,
                start_offset_s: start_offset,
                duration_s: r.duration_s,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(start_w),
                watts_end: Some(end_w),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: r.cadence_rpm,
                text_cue: r.text_cue.clone(),
                is_work_interval: round_watts(avg_w) >= round_watts(0.76 * ftp_f),
            }
        }
        AtomicStep::Slope(s) => FlattenedStep {
            step_index,
            label,
            start_offset_s: start_offset,
            duration_s: s.duration_s,
            mode: WorkoutStepMode::Slope,
            watts_start: None,
            watts_end: None,
            grade_pct: Some(s.grade_pct),
            resistance_pct: None,
            cadence_rpm: s.cadence_rpm,
            text_cue: s.text_cue.clone(),
            is_work_interval: true,
        },
        AtomicStep::FreeRide(f) => FlattenedStep {
            step_index,
            label,
            start_offset_s: start_offset,
            duration_s: f.duration_s,
            mode: WorkoutStepMode::Resistance,
            watts_start: None,
            watts_end: None,
            grade_pct: None,
            resistance_pct: Some(f.resistance_pct.unwrap_or(20.0)),
            cadence_rpm: f.cadence_rpm,
            text_cue: f.text_cue.clone(),
            is_work_interval: true,
        },
    }
}

pub fn flatten_workout(spec: &WorkoutSpec, ftp_watts: u16) -> Result<Vec<FlattenedStep>, String> {
    if ftp_watts == 0 {
        return Err("ftpWatts must be a positive number".to_string());
    }
    let mut flattened = Vec::new();
    let mut offset = 0u32;

    for step in &spec.steps {
        match step {
            WorkoutStep::Repeat(rep) => {
                for r in 1..=rep.count {
                    let prefix = match &rep.label {
                        Some(lbl) => format!("{lbl} {r}/{}", rep.count),
                        None => format!("Rep {r}/{}", rep.count),
                    };
                    for inner in &rep.steps {
                        if flattened.len() >= MAX_FLATTENED_STEPS {
                            return Err(format!(
                                "Workout exceeds maximum flattened step limit ({MAX_FLATTENED_STEPS})"
                            ));
                        }
                        let flat = flatten_atomic(
                            inner,
                            ftp_watts,
                            flattened.len(),
                            offset,
                            Some(&prefix),
                        );
                        offset = offset
                            .checked_add(flat.duration_s)
                            .filter(|&tot| tot <= MAX_WORKOUT_DURATION_S)
                            .ok_or_else(|| {
                                format!(
                                    "Workout exceeds maximum duration ({MAX_WORKOUT_DURATION_S}s)"
                                )
                            })?;
                        flattened.push(flat);
                    }
                }
            }
            WorkoutStep::Atomic(atomic) => {
                if flattened.len() >= MAX_FLATTENED_STEPS {
                    return Err(format!(
                        "Workout exceeds maximum flattened step limit ({MAX_FLATTENED_STEPS})"
                    ));
                }
                let flat = flatten_atomic(atomic, ftp_watts, flattened.len(), offset, None);
                offset = offset
                    .checked_add(flat.duration_s)
                    .filter(|&tot| tot <= MAX_WORKOUT_DURATION_S)
                    .ok_or_else(|| {
                        format!("Workout exceeds maximum duration ({MAX_WORKOUT_DURATION_S}s)")
                    })?;
                flattened.push(flat);
            }
        }
    }

    Ok(flattened)
}

pub fn expand_planned_power_series(flattened: &[FlattenedStep], ftp_watts: u16) -> Vec<f64> {
    let mut total_seconds = 0u32;
    for s in flattened {
        total_seconds = total_seconds.saturating_add(s.duration_s);
    }
    let capped_total = (total_seconds as usize).min(MAX_WORKOUT_DURATION_S as usize);
    let mut series = Vec::with_capacity(capped_total);
    let est = js_round(f64::from(ftp_watts) * 0.75);

    for step in flattened {
        let remaining = capped_total.saturating_sub(series.len());
        if remaining == 0 {
            break;
        }
        let step_secs = (step.duration_s as usize).min(remaining);
        if step.mode == WorkoutStepMode::Erg
            && let (Some(w_start), Some(w_end)) = (step.watts_start, step.watts_end)
        {
            let denom = f64::from(step.duration_s.saturating_sub(1).max(1));
            let ws = f64::from(w_start);
            let we = f64::from(w_end);
            for t in 0..step_secs {
                let frac = if step.duration_s == 1 {
                    0.0
                } else {
                    f64::from(t as u32) / denom
                };
                series.push(js_round(ws + (we - ws) * frac));
            }
        } else {
            series.resize(series.len() + step_secs, est);
        }
    }

    series
}

pub fn predict_workout_load_from_flattened(
    flattened: &[FlattenedStep],
    ftp_watts: u16,
) -> Result<WorkoutLoadPrediction, String> {
    if ftp_watts == 0 {
        return Err("ftpWatts must be a positive number".to_string());
    }
    let mut total_duration_s = 0u32;
    for s in flattened {
        total_duration_s = total_duration_s
            .checked_add(s.duration_s)
            .filter(|&tot| tot <= MAX_WORKOUT_DURATION_S)
            .ok_or_else(|| {
                format!("Workout exceeds maximum duration ({MAX_WORKOUT_DURATION_S}s)")
            })?;
    }
    let _ = total_duration_s;
    let series = expand_planned_power_series(flattened, ftp_watts);
    let duration_s = series.len() as u32;
    let ftp_f = f64::from(ftp_watts);
    let np_raw = compute_normalized_power(&series);
    let np_watts = js_round(np_raw) as u16;
    let intensity_factor = to_fixed_dp(np_raw / ftp_f, 3);
    let tss = to_fixed_dp(
        ((f64::from(duration_s) * np_raw * (np_raw / ftp_f)) / (ftp_f * 3600.0)) * 100.0,
        1,
    );
    let zone_seconds = compute_power_zones(&series, ftp_watts);

    Ok(WorkoutLoadPrediction {
        duration_s,
        np_watts,
        intensity_factor,
        tss,
        zone_seconds,
    })
}

pub fn predict_workout_load(
    spec: &WorkoutSpec,
    ftp_watts: u16,
) -> Result<WorkoutLoadPrediction, String> {
    let flattened = flatten_workout(spec, ftp_watts)?;
    predict_workout_load_from_flattened(&flattened, ftp_watts)
}
