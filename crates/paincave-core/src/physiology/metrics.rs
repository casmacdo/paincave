use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::physiology::{compute_interval_executions, compute_mmp_curve, js_round, to_fixed_dp};
use crate::protocol::{
    FlattenedStep, HrZoneSeconds, IntervalExecution, IntervalStatus, MmpPoint, PowerZoneSeconds,
    QualityFlags, TelemetrySample, WorkoutStepMode,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideMetricsResult {
    pub duration_s: u32,
    pub elapsed_s: u32,
    pub work_kj: f64,
    pub avg_power: Option<u16>,
    pub np_watts: Option<u16>,
    pub intensity_factor: Option<f64>,
    pub tss: f64,
    pub variability_index: Option<f64>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub efficiency_factor: Option<f64>,
    pub pw_hr_decoupling: Option<f64>,
    pub hrr_60s: Option<i32>,
    pub time_gt_90_hrmax_s: u32,
    pub avg_cadence: Option<u16>,
    pub compliance_pct: Option<f64>,
    pub power_zones: PowerZoneSeconds,
    pub hr_zones: HrZoneSeconds,
    pub quality_flags: QualityFlags,
    pub intervals: Vec<IntervalExecution>,
    pub peaks: Vec<MmpPoint>,
}

pub fn compute_normalized_power(power_series: &[f64]) -> f64 {
    let n = power_series.len();
    if n == 0 {
        return 0.0;
    }
    let clean = |w: f64| if w.is_finite() { w.max(0.0) } else { 0.0 };
    if n < 30 {
        let sum: f64 = power_series.iter().map(|&w| clean(w)).sum();
        return sum / (n as f64);
    }

    let mut rolling_sum: f64 = power_series[..30].iter().map(|&w| clean(w)).sum();
    let mut sum_fourth = (rolling_sum / 30.0).powi(4);
    let mut count = 1usize;

    for i in 30..n {
        rolling_sum += clean(power_series[i]) - clean(power_series[i - 30]);
        let avg = rolling_sum / 30.0;
        sum_fourth += avg.powi(4);
        count += 1;
    }

    (sum_fourth / (count as f64)).powf(0.25)
}

pub fn compute_power_zones(power_series: &[f64], ftp_watts: u16) -> PowerZoneSeconds {
    let mut zones = PowerZoneSeconds::default();
    if ftp_watts == 0 || power_series.iter().all(|&w| !w.is_finite() || w <= 0.0) {
        return zones;
    }
    let ftp = f64::from(ftp_watts);
    for &w in power_series {
        let clean = if w.is_finite() { w.max(0.0) } else { 0.0 };
        let pct = (clean / ftp) * 100.0;
        if pct < 55.0 {
            zones.z1 += 1;
        } else if pct <= 75.0 {
            zones.z2 += 1;
        } else if pct <= 90.0 {
            zones.z3 += 1;
        } else if pct <= 105.0 {
            zones.z4 += 1;
        } else if pct <= 120.0 {
            zones.z5 += 1;
        } else if pct <= 150.0 {
            zones.z6 += 1;
        } else {
            zones.z7 += 1;
        }
    }
    zones
}

pub fn compute_hr_zones(hr_series: &[Option<u16>], lthr_bpm: Option<u16>) -> HrZoneSeconds {
    let mut zones = HrZoneSeconds::default();
    let Some(lthr) = lthr_bpm.filter(|&l| l > 0) else {
        return zones;
    };
    let lthr_f = f64::from(lthr);
    for hr_opt in hr_series {
        let Some(hr) = hr_opt.filter(|&h| h > 0) else {
            continue;
        };
        let pct = (f64::from(hr) / lthr_f) * 100.0;
        if pct < 81.0 {
            zones.z1 += 1;
        } else if pct < 90.0 {
            zones.z2 += 1;
        } else if pct < 94.0 {
            zones.z3 += 1;
        } else if pct < 100.0 {
            zones.z4 += 1;
        } else {
            zones.z5 += 1;
        }
    }
    zones
}

fn compute_pw_hr_decoupling(samples: &[TelemetrySample]) -> Option<f64> {
    let n = samples.len();
    if n < 1200 {
        return None;
    }

    let valid_hr = samples
        .iter()
        .filter(|s| s.hr_bpm.is_some_and(|hr| hr > 0))
        .count();
    if (valid_hr as f64) / (n as f64) < 0.85 {
        return None;
    }

    let warmup_skip = if n >= 2400 { 600 } else { 0 };
    let half = (n - warmup_skip) / 2;
    if half < 30 {
        return None;
    }

    let mut h1_power = Vec::with_capacity(half);
    let mut h2_power = Vec::with_capacity(half);
    let mut h1_hr_sum = 0.0_f64;
    let mut h1_hr_cnt = 0usize;
    let mut h2_hr_sum = 0.0_f64;
    let mut h2_hr_cnt = 0usize;

    for i in 0..half {
        let s1 = &samples[warmup_skip + i];
        let s2 = &samples[warmup_skip + half + i];
        h1_power.push(f64::from(s1.watts.unwrap_or(0)));
        h2_power.push(f64::from(s2.watts.unwrap_or(0)));
        if let Some(hr) = s1.hr_bpm.filter(|h| *h > 0) {
            h1_hr_sum += f64::from(hr);
            h1_hr_cnt += 1;
        }
        if let Some(hr) = s2.hr_bpm.filter(|h| *h > 0) {
            h2_hr_sum += f64::from(hr);
            h2_hr_cnt += 1;
        }
    }

    if h1_hr_cnt == 0 || h2_hr_cnt == 0 {
        return None;
    }

    let np1 = compute_normalized_power(&h1_power);
    let np2 = compute_normalized_power(&h2_power);
    let ef1 = np1 / (h1_hr_sum / (h1_hr_cnt as f64));
    let ef2 = np2 / (h2_hr_sum / (h2_hr_cnt as f64));
    if ef1 <= 0.0 {
        return None;
    }

    Some(to_fixed_dp(((ef1 - ef2) / ef1) * 100.0, 2))
}

fn compute_hrr_60s(
    samples: &[TelemetrySample],
    power_series: &[f64],
    ftp_watts: u16,
) -> Option<i32> {
    let n = samples.len();
    if n < 75 || ftp_watts == 0 {
        return None;
    }

    let recovery_threshold = 0.65 * f64::from(ftp_watts);
    let mut p_prefix = vec![0.0_f64; n + 1];
    let mut hr_prefix = vec![0.0_f64; n + 1];
    let mut hr_valid_prefix = vec![0i32; n + 1];

    for i in 0..n {
        p_prefix[i + 1] = p_prefix[i] + power_series[i];
        let valid_hr = samples[i].hr_bpm.filter(|h| *h > 0);
        hr_prefix[i + 1] = hr_prefix[i] + valid_hr.map_or(0.0, f64::from);
        hr_valid_prefix[i + 1] = hr_valid_prefix[i] + i32::from(valid_hr.is_some());
    }

    let mut best_peak_avg = -1.0_f64;
    let mut best_peak_idx: Option<usize> = None;

    for t in 14..=(n - 61) {
        if samples[t + 60].hr_bpm.is_none_or(|h| h == 0) {
            continue;
        }
        if hr_valid_prefix[t + 1] - hr_valid_prefix[t - 14] < 15 {
            continue;
        }
        let rec_power_sum = p_prefix[t + 61] - p_prefix[t + 1];
        if rec_power_sum / 60.0 >= recovery_threshold {
            continue;
        }
        let avg15 = (hr_prefix[t + 1] - hr_prefix[t - 14]) / 15.0;
        if avg15 > best_peak_avg {
            best_peak_avg = avg15;
            best_peak_idx = Some(t);
        }
    }

    let peak_idx = best_peak_idx?;
    let hr_later = samples[peak_idx + 60].hr_bpm?;
    Some(js_round(best_peak_avg - f64::from(hr_later)) as i32)
}

fn detect_erg_smoothing(
    samples: &[TelemetrySample],
    planned_steps: Option<&[FlattenedStep]>,
) -> bool {
    let mut step_map = HashMap::new();
    if let Some(steps) = planned_steps {
        for s in steps {
            step_map.insert(s.step_index, s);
        }
    }

    let mut run_count = 0usize;
    let mut run_sum = 0.0_f64;
    let mut run_sum_sq = 0.0_f64;
    let mut prev_target: Option<u16> = None;
    let mut prev_step_idx: Option<usize> = None;

    let is_smoothed = |cnt: usize, sum: f64, sum_sq: f64| -> bool {
        if cnt < 60 {
            return false;
        }
        let mean = sum / (cnt as f64);
        let variance = (sum_sq / (cnt as f64) - mean * mean).max(0.0);
        variance.sqrt() < 1.5
    };

    for s in samples {
        let is_steady_erg = match s.step_index.and_then(|idx| step_map.get(&idx)) {
            Some(step) => step.mode == WorkoutStepMode::Erg && step.watts_start == step.watts_end,
            None => s.target_watts.is_some(),
        };

        let valid_target =
            is_steady_erg && s.target_watts.is_some_and(|t| t >= 100) && s.watts.is_some();

        if valid_target && s.target_watts == prev_target && s.step_index == prev_step_idx {
            let diff = f64::from(s.watts.unwrap_or(0)) - f64::from(s.target_watts.unwrap_or(0));
            run_count += 1;
            run_sum += diff;
            run_sum_sq += diff * diff;
        } else {
            if is_smoothed(run_count, run_sum, run_sum_sq) {
                return true;
            }
            if valid_target {
                let diff = f64::from(s.watts.unwrap_or(0)) - f64::from(s.target_watts.unwrap_or(0));
                run_count = 1;
                run_sum = diff;
                run_sum_sq = diff * diff;
                prev_target = s.target_watts;
                prev_step_idx = s.step_index;
            } else {
                run_count = 0;
                run_sum = 0.0;
                run_sum_sq = 0.0;
                prev_target = None;
                prev_step_idx = None;
            }
        }
    }

    is_smoothed(run_count, run_sum, run_sum_sq)
}

fn compute_compliance_pct(intervals: &[IntervalExecution]) -> Option<f64> {
    let work_erg: Vec<&IntervalExecution> = intervals
        .iter()
        .filter(|iv| iv.is_work_interval && iv.target_watts.is_some_and(|t| t > 0))
        .collect();
    let candidates: Vec<&IntervalExecution> = if !work_erg.is_empty() {
        work_erg
    } else {
        intervals
            .iter()
            .filter(|iv| iv.target_watts.is_some_and(|t| t > 0))
            .collect()
    };

    if candidates.is_empty() {
        return None;
    }

    let mut weighted_score = 0.0_f64;
    let mut total_planned = 0.0_f64;
    for iv in candidates {
        if iv.planned_duration_s == 0 {
            continue;
        }
        let planned = f64::from(iv.planned_duration_s);
        total_planned += planned;
        if iv.status == IntervalStatus::Skipped {
            continue;
        }
        if let Some(pct) = iv.pct_of_target {
            let accuracy = (1.0 - (100.0 - pct).abs() / 100.0).max(0.0);
            let completion = (f64::from(iv.actual_duration_s) / planned).min(1.0);
            weighted_score += accuracy * completion * 100.0 * planned;
        }
    }

    if total_planned <= 0.0 {
        None
    } else {
        Some(to_fixed_dp(weighted_score / total_planned, 1))
    }
}

pub fn compute_ride_metrics(
    samples: &[TelemetrySample],
    ftp_watts: u16,
    lthr_bpm: Option<u16>,
    hrmax_bpm: Option<u16>,
    weight_kg: Option<f64>,
    planned_steps: Option<&[FlattenedStep]>,
) -> RideMetricsResult {
    let n = samples.len();
    let effective_lthr =
        lthr_bpm.or_else(|| hrmax_bpm.map(|hrmax| js_round(f64::from(hrmax) * 0.88) as u16));
    let mut power_series = Vec::with_capacity(n);
    let mut valid_power_series = Vec::with_capacity(n);
    let mut total_watts = 0.0_f64;
    let mut valid_power_count = 0usize;
    let mut power_dropouts = 0u32;
    let mut hr_sum = 0.0_f64;
    let mut hr_count = 0usize;
    let mut max_hr = 0u16;
    let mut hr_dropouts = 0u32;
    let mut time_gt_90_hrmax = 0u32;
    let mut cad_sum = 0.0_f64;
    let mut cad_count = 0usize;
    let mut hr_zones = HrZoneSeconds::default();

    let hrmax_threshold = hrmax_bpm.map(|h| 0.90 * f64::from(h));

    // Some(0) is coasting (sensor present); None is a dropout. Files with no positive
    // power at all are treated as power-less so they never emit power metrics.
    let has_any_positive_power = samples.iter().any(|s| s.watts.is_some_and(|w| w > 0));

    for s in samples {
        match s.watts.filter(|_| has_any_positive_power) {
            Some(w) => {
                let wf = f64::from(w);
                power_series.push(wf);
                valid_power_series.push(wf);
                total_watts += wf;
                valid_power_count += 1;
            }
            None => {
                if s.watts.is_none() {
                    power_dropouts += 1;
                }
                power_series.push(0.0);
            }
        }

        match s.hr_bpm.filter(|h| *h > 0) {
            Some(hr) => {
                let hrf = f64::from(hr);
                hr_sum += hrf;
                hr_count += 1;
                max_hr = max_hr.max(u16::from(hr));
                if hrmax_threshold.is_some_and(|thr| hrf > thr) {
                    time_gt_90_hrmax += 1;
                }
                if let Some(lthr) = effective_lthr.filter(|l| *l > 0) {
                    let pct = (hrf / f64::from(lthr)) * 100.0;
                    if pct < 81.0 {
                        hr_zones.z1 += 1;
                    } else if pct < 90.0 {
                        hr_zones.z2 += 1;
                    } else if pct < 94.0 {
                        hr_zones.z3 += 1;
                    } else if pct < 100.0 {
                        hr_zones.z4 += 1;
                    } else {
                        hr_zones.z5 += 1;
                    }
                }
            }
            None => {
                hr_dropouts += 1;
            }
        }

        if let Some(cad) = s.cadence_rpm {
            cad_sum += f64::from(cad);
            cad_count += 1;
        }
    }

    let first_ts = samples.first().map_or(0, |s| s.t_s);
    let last_ts = samples.last().map_or(0, |s| s.t_s);
    let elapsed_s = if n > 0 {
        (n as u32).max(last_ts.saturating_sub(first_ts).saturating_add(1))
    } else {
        0
    };

    let ftp_f = f64::from(ftp_watts);
    let work_kj = to_fixed_dp(total_watts / 1000.0, 1);
    let power_coverage = if n > 0 {
        (valid_power_count as f64) / (n as f64)
    } else {
        0.0
    };
    let avg_power = if valid_power_count > 0 && n > 0 {
        Some(js_round(total_watts / (valid_power_count as f64)) as u16)
    } else {
        None
    };

    let np_raw = if power_coverage >= 0.70 {
        Some(compute_normalized_power(&power_series))
    } else {
        None
    };
    let np_watts = np_raw.map(|np| js_round(np) as u16);
    let intensity_factor = match np_raw {
        Some(np) if ftp_watts > 0 => Some(to_fixed_dp(np / ftp_f, 3)),
        _ => None,
    };
    let avg_hr = if hr_count > 0 {
        Some(js_round(hr_sum / (hr_count as f64)) as u16)
    } else {
        None
    };
    let hr_coverage = if n > 0 {
        (hr_count as f64) / (n as f64)
    } else {
        0.0
    };
    let moving_s = if samples
        .iter()
        .any(|s| s.speed_kph.is_some_and(|speed| speed > 0.5))
    {
        samples
            .iter()
            .filter(|s| s.speed_kph.is_some_and(|speed| speed > 0.5))
            .count() as u32
    } else {
        elapsed_s
    };
    // Active recorded samples (not wall-clock elapsed) so pause gaps don't inflate TSS.
    let duration_s = n as u32;
    let tss = if let Some(np) = np_raw.filter(|_| ftp_watts > 0) {
        to_fixed_dp(
            (((f64::from(duration_s)) * np * (np / ftp_f)) / (ftp_f * 3600.0)) * 100.0,
            1,
        )
    } else if hr_coverage >= 0.70 && effective_lthr.is_some() && avg_hr.is_some() {
        let lthr = f64::from(effective_lthr.unwrap_or(170));
        let hr_rest = 52.0_f64;
        let avg = f64::from(avg_hr.unwrap_or(52));
        let hr_ratio = ((avg - hr_rest) / (lthr - hr_rest).max(40.0)).clamp(0.4, 1.15);
        to_fixed_dp(
            (f64::from(moving_s) / 3600.0) * hr_ratio * hr_ratio * 95.0,
            1,
        )
    } else {
        to_fixed_dp((f64::from(moving_s) / 3600.0) * 40.0, 1)
    };
    let variability_index = match (np_raw, avg_power) {
        (Some(np), Some(avg)) if avg > 0 => Some(to_fixed_dp(np / f64::from(avg), 2)),
        _ => None,
    };
    let efficiency_factor = match (np_raw, avg_hr) {
        (Some(np), Some(hr)) if hr > 0 && hr_coverage >= 0.8 => {
            Some(to_fixed_dp(np / f64::from(hr), 2))
        }
        _ => None,
    };

    let pw_hr_decoupling = if power_coverage >= 0.70 {
        compute_pw_hr_decoupling(samples)
    } else {
        None
    };
    let hrr_60s = if power_coverage >= 0.70 {
        compute_hrr_60s(samples, &power_series, ftp_watts)
    } else {
        None
    };
    let power_zones = if power_coverage >= 0.70 {
        compute_power_zones(&valid_power_series, ftp_watts)
    } else {
        PowerZoneSeconds::default()
    };
    let intervals = match planned_steps {
        Some(steps) => compute_interval_executions(samples, steps),
        None => Vec::new(),
    };
    let compliance_pct = compute_compliance_pct(&intervals);
    let peaks = if power_coverage >= 0.70 {
        compute_mmp_curve(&power_series, weight_kg)
    } else {
        Vec::new()
    };

    RideMetricsResult {
        duration_s,
        elapsed_s,
        work_kj,
        avg_power,
        np_watts,
        intensity_factor,
        tss,
        variability_index,
        avg_hr,
        max_hr: if hr_count > 0 { Some(max_hr) } else { None },
        efficiency_factor,
        pw_hr_decoupling,
        hrr_60s,
        time_gt_90_hrmax_s: time_gt_90_hrmax,
        avg_cadence: if cad_count > 0 {
            Some(js_round(cad_sum / (cad_count as f64)) as u16)
        } else {
            None
        },
        compliance_pct,
        power_zones,
        hr_zones,
        quality_flags: QualityFlags {
            power_dropouts_s: power_dropouts,
            hr_dropouts_s: hr_dropouts,
            erg_smoothing_detected: detect_erg_smoothing(samples, planned_steps),
        },
        intervals,
        peaks,
    }
}

#[cfg(test)]
mod ride_metrics_hardening_tests {
    use super::compute_ride_metrics;
    use crate::protocol::TelemetrySample;

    fn sample(t_s: u32, hr: Option<u8>, speed_kph: Option<f64>) -> TelemetrySample {
        TelemetrySample {
            t_s,
            watts: None,
            hr_bpm: hr,
            cadence_rpm: None,
            speed_kph,
            target_watts: None,
            step_index: None,
            erg_bias_pct: None,
            synthetic_route: false,
            lat_deg: None,
            lon_deg: None,
            elevation_m: None,
            distance_m: None,
            grade_pct: None,
        }
    }

    #[test]
    fn no_power_uses_hr_tss_and_never_emits_power_metrics() {
        let low_hr: Vec<TelemetrySample> =
            (0..600).map(|t| sample(t, Some(88), Some(20.0))).collect();
        let metrics = compute_ride_metrics(&low_hr, 250, Some(170), Some(190), None, None);
        assert!(metrics.tss > 0.0 && metrics.tss < 20.0);
        assert_eq!(metrics.avg_power, None);
        assert_eq!(metrics.np_watts, None);
        assert!(metrics.peaks.is_empty());
        assert_eq!(metrics.power_zones.z1, 0);
        assert_eq!(metrics.power_zones.z2, 0);

        let hr140: Vec<TelemetrySample> = (0..3600)
            .map(|t| sample(t, Some(140), Some(20.0)))
            .collect();
        let metrics = compute_ride_metrics(&hr140, 250, Some(170), Some(190), None, None);
        assert!(metrics.tss >= 40.0 && metrics.tss < 70.0);
    }

    #[test]
    fn duration_fallback_excludes_stationary_speed_gaps() {
        let mut samples = Vec::with_capacity(5876);
        for t in 0..839 {
            samples.push(sample(t, None, Some(0.0)));
        }
        for t in 839..5876 {
            samples.push(sample(t, None, Some(20.0)));
        }
        let metrics = compute_ride_metrics(&samples, 250, None, None, None, None);
        assert!(metrics.tss >= 55.0 && metrics.tss <= 57.0);
        assert!(metrics.peaks.is_empty());
    }

    fn power_sample(t_s: u32, watts: Option<u16>, hr: Option<u8>) -> TelemetrySample {
        TelemetrySample {
            watts,
            ..sample(t_s, hr, None)
        }
    }

    #[test]
    fn coasting_zero_watts_is_not_a_dropout_and_counts_in_z1() {
        // 65% pedalling at 200 W, 35% coasting at Some(0).
        let samples: Vec<TelemetrySample> = (0..3600)
            .map(|t| power_sample(t, Some(if t % 20 < 13 { 200 } else { 0 }), Some(140)))
            .collect();
        let m = compute_ride_metrics(&samples, 250, Some(170), Some(190), None, None);
        assert_eq!(m.quality_flags.power_dropouts_s, 0);
        assert!(m.np_watts.is_some());
        assert!(!m.peaks.is_empty());
        assert!(m.power_zones.z1 >= 1260);
        assert_eq!(m.avg_power, Some(130));
    }

    #[test]
    fn missing_power_samples_are_dropouts() {
        let samples: Vec<TelemetrySample> = (0..100)
            .map(|t| power_sample(t, if t < 90 { Some(200) } else { None }, None))
            .collect();
        let m = compute_ride_metrics(&samples, 250, None, None, None, None);
        assert_eq!(m.quality_flags.power_dropouts_s, 10);
    }

    #[test]
    fn power_tss_ignores_pause_gap() {
        let mut samples: Vec<TelemetrySample> = (0..1800)
            .map(|t| power_sample(t, Some(250), Some(140)))
            .collect();
        samples.extend((3600..5400).map(|t| power_sample(t, Some(250), Some(140))));
        let m = compute_ride_metrics(&samples, 250, Some(170), Some(190), None, None);
        assert_eq!(m.duration_s, 3600);
        assert_eq!(m.elapsed_s, 5400);
        assert!((m.tss - 100.0).abs() < 1.0, "tss {}", m.tss);
    }

    #[test]
    fn single_power_spike_on_hr_only_ride_has_no_decoupling() {
        let samples: Vec<TelemetrySample> = (0..3000)
            .map(|t| power_sample(t, if t == 1500 { Some(900) } else { None }, Some(140)))
            .collect();
        let m = compute_ride_metrics(&samples, 250, Some(170), Some(190), None, None);
        assert_eq!(m.pw_hr_decoupling, None);
        assert_eq!(m.np_watts, None);
    }

    #[test]
    fn time_gt_90_hrmax_is_strictly_greater_than_90_percent() {
        let samples = vec![
            sample(0, Some(180), Some(20.0)),
            sample(1, Some(181), Some(20.0)),
        ];
        let metrics = compute_ride_metrics(&samples, 250, Some(170), Some(200), None, None);
        assert_eq!(metrics.time_gt_90_hrmax_s, 1);
    }
}
