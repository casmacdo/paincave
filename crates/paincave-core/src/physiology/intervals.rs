use std::collections::HashMap;

use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::{
    FlattenedStep, IntervalExecution, IntervalStatus, OPEN_ENDED_STEP_DURATION_S, TelemetrySample,
    WorkoutStepMode,
};

/// Computes per-interval execution and compliance by pairing 1Hz telemetry samples
/// (tagged with `step_index`) against the planned `FlattenedStep` list.
pub fn compute_interval_executions(
    samples: &[TelemetrySample],
    planned_steps: &[FlattenedStep],
) -> Vec<IntervalExecution> {
    let mut by_step: HashMap<usize, Vec<&TelemetrySample>> = HashMap::new();
    for sample in samples {
        if let Some(step_idx) = sample.step_index {
            by_step.entry(step_idx).or_default().push(sample);
        }
    }

    planned_steps
        .iter()
        .filter_map(|step| {
            let target_watts = match (step.mode, step.watts_start, step.watts_end) {
                (WorkoutStepMode::Erg, Some(s), Some(e)) => {
                    Some(js_round((f64::from(s) + f64::from(e)) / 2.0) as u16)
                }
                _ => None,
            };

            let open_ended = step.duration_s == OPEN_ENDED_STEP_DURATION_S;
            let step_samples = by_step.get(&step.step_index);
            let actual_duration = step_samples.map_or(0, Vec::len) as u32;
            if actual_duration == 0 {
                if open_ended {
                    return None;
                }
                return Some(IntervalExecution {
                    step_index: step.step_index,
                    label: step.label.clone(),
                    mode: step.mode,
                    is_work_interval: step.is_work_interval,
                    planned_duration_s: step.duration_s,
                    actual_duration_s: 0,
                    target_watts,
                    actual_avg_watts: None,
                    pct_of_target: None,
                    avg_hr: None,
                    max_hr: None,
                    hr_drift_bpm: None,
                    avg_cadence: None,
                    erg_bias_pct: 100,
                    status: IntervalStatus::Skipped,
                });
            }

            let list = step_samples.map(Vec::as_slice).unwrap_or(&[]);
            let mut power_sum = 0u64;
            let mut power_cnt = 0u32;
            let mut hr_sum = 0u64;
            let mut hr_cnt = 0u32;
            let mut max_hr = 0u16;
            let mut cad_sum = 0u64;
            let mut cad_cnt = 0u32;
            let mut bias_sum = 0u64;
            let mut bias_cnt = 0u32;
            let mut valid_hrs = Vec::new();

            for s in list {
                if let Some(w) = s.watts {
                    power_sum += u64::from(w);
                    power_cnt += 1;
                }
                if let Some(hr) = s.hr_bpm.filter(|h| *h > 0) {
                    hr_sum += u64::from(hr);
                    hr_cnt += 1;
                    max_hr = max_hr.max(u16::from(hr));
                    valid_hrs.push(hr);
                }
                if let Some(cad) = s.cadence_rpm {
                    cad_sum += u64::from(cad);
                    cad_cnt += 1;
                }
                if let Some(bias) = s.erg_bias_pct.filter(|b| *b > 0) {
                    bias_sum += u64::from(bias);
                    bias_cnt += 1;
                }
            }

            let actual_avg_watts = if power_cnt > 0 {
                Some(js_round((power_sum as f64) / f64::from(power_cnt)) as u16)
            } else {
                None
            };
            let pct_of_target = match (actual_avg_watts, target_watts) {
                (Some(actual), Some(target)) if target > 0 => Some(to_fixed_dp(
                    (f64::from(actual) / f64::from(target)) * 100.0,
                    1,
                )),
                _ => None,
            };

            let hr_drift_bpm = if actual_duration >= 60 && valid_hrs.len() >= 30 {
                let third = (valid_hrs.len() / 3).max(1);
                let first_sum: f64 = valid_hrs[..third].iter().map(|h| f64::from(*h)).sum();
                let last_sum: f64 = valid_hrs[valid_hrs.len() - third..]
                    .iter()
                    .map(|h| f64::from(*h))
                    .sum();
                Some(js_round(last_sum / (third as f64) - first_sum / (third as f64)) as i32)
            } else {
                None
            };

            let status = if open_ended
                || actual_duration >= (f64::from(step.duration_s) * 0.9).floor() as u32
            {
                IntervalStatus::Completed
            } else {
                IntervalStatus::Partial
            };

            Some(IntervalExecution {
                step_index: step.step_index,
                label: step.label.clone(),
                mode: step.mode,
                is_work_interval: step.is_work_interval,
                planned_duration_s: if open_ended {
                    actual_duration
                } else {
                    step.duration_s
                },
                actual_duration_s: actual_duration,
                target_watts,
                actual_avg_watts,
                pct_of_target,
                avg_hr: if hr_cnt > 0 {
                    Some(js_round((hr_sum as f64) / f64::from(hr_cnt)) as u16)
                } else {
                    None
                },
                max_hr: if hr_cnt > 0 { Some(max_hr) } else { None },
                hr_drift_bpm,
                avg_cadence: if cad_cnt > 0 {
                    Some(js_round((cad_sum as f64) / f64::from(cad_cnt)) as u16)
                } else {
                    None
                },
                erg_bias_pct: if bias_cnt > 0 {
                    js_round((bias_sum as f64) / f64::from(bias_cnt)) as u16
                } else {
                    100
                },
                status,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physiology::compute_ride_metrics;

    #[test]
    fn open_ended_route_step_completes_without_inflated_duration_or_zero_compliance() {
        let steps = vec![FlattenedStep {
            step_index: 0,
            label: "Route: Mont-Royal".to_string(),
            start_offset_s: 0,
            duration_s: OPEN_ENDED_STEP_DURATION_S,
            mode: WorkoutStepMode::Erg,
            watts_start: Some(162),
            watts_end: Some(162),
            grade_pct: None,
            resistance_pct: None,
            cadence_rpm: None,
            text_cue: None,
            is_work_interval: true,
        }];
        let samples: Vec<TelemetrySample> = (0..10)
            .map(|t_s| TelemetrySample {
                t_s,
                watts: Some(162),
                hr_bpm: Some(140),
                cadence_rpm: Some(90),
                speed_kph: Some(30.0),
                target_watts: Some(162),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: true,
                lat_deg: Some(45.5),
                lon_deg: Some(-73.6),
                elevation_m: Some(100.0),
                distance_m: Some(f64::from(t_s) * 8.3),
                grade_pct: Some(1.0),
                bearing_deg: None,
            })
            .collect();
        let metrics = compute_ride_metrics(
            &samples,
            250,
            Some(170),
            Some(190),
            Some(72.0),
            Some(&steps),
        );
        assert_eq!(metrics.intervals.len(), 1);
        assert_eq!(metrics.intervals[0].status, IntervalStatus::Completed);
        assert_eq!(metrics.intervals[0].planned_duration_s, 10);
        assert_eq!(metrics.intervals[0].actual_duration_s, 10);
        assert_eq!(metrics.compliance_pct, Some(100.0));
    }
}
