use serde::{Deserialize, Serialize};

use crate::fit::reader::ParsedFitLap;
use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::{HrZoneSeconds, TelemetrySample};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RunningThresholds {
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub hrrest_bpm: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RunningLapSummary {
    pub lap_index: usize,
    pub duration_s: u32,
    pub distance_m: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub gap_s_per_km: Option<f64>,
    pub avg_power: Option<u16>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub avg_cadence: Option<u16>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RunningBestEffort {
    pub distance_m: u32,
    pub duration_s: u32,
    pub pace_s_per_km: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RunningTssMethod {
    Rtss,
    Hrtss,
    Duration,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RunningMetricsResult {
    pub duration_s: u32,
    pub elapsed_s: u32,
    pub distance_m: f64,
    pub elevation_gain_m: f64,
    pub elevation_loss_m: f64,
    pub avg_pace_s_per_km: Option<f64>,
    pub gap_s_per_km: Option<f64>,
    pub pa_hr_decoupling: Option<f64>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub avg_cadence_spm: Option<u16>,
    pub tss: f64,
    pub tss_method: RunningTssMethod,
    pub hr_zones: HrZoneSeconds,
    pub best_efforts: Vec<RunningBestEffort>,
    pub laps: Vec<RunningLapSummary>,
}

#[derive(Debug, Clone, Default)]
pub struct RunningMetricsOptions<'a> {
    pub session_distance_m: Option<f64>,
    pub session_duration_s: Option<u32>,
    pub session_elapsed_s: Option<u32>,
    pub session_ascent_m: Option<f64>,
    pub session_descent_m: Option<f64>,
    pub fit_laps: Option<&'a [ParsedFitLap]>,
}

const EARTH_RADIUS_M: f64 = 6_371_000.0;
const BEST_EFFORT_DISTANCES: [u32; 4] = [400, 1000, 5000, 10000];
/// Segments faster than this (~2:18/km) are treated as GPS glitches, not running.
const MAX_PLAUSIBLE_SPEED_MPS: f64 = 12.0;
/// Per-sample dt clamp (seconds) so pauses don't dominate zone time while allowing Smart Recording.
const MAX_ZONE_SAMPLE_DT_S: u32 = 10;
const MIN_HR_COVERAGE_FOR_HRTSS: f64 = 0.70;
const MAX_PLAUSIBLE_RUN_DISTANCE_M: f64 = 1_000_000.0;
const MAX_GPS_STEP_SPEED_MPS: f64 = 12.0;

/// Time-weighted HR zones: each sample counts for the gap to the next one (clamped to 1..=10s).
fn compute_weighted_hr_zones(samples: &[TelemetrySample], lthr_bpm: Option<u16>) -> HrZoneSeconds {
    let mut zones = HrZoneSeconds::default();
    let Some(lthr) = lthr_bpm.filter(|&l| l > 0) else {
        return zones;
    };
    let lthr_f = f64::from(lthr);
    for (i, s) in samples.iter().enumerate() {
        let Some(hr) = s.hr_bpm.filter(|&h| h > 0) else {
            continue;
        };
        let gap = match (samples.get(i + 1), i.checked_sub(1).map(|p| &samples[p])) {
            (Some(next), _) => next.t_s.saturating_sub(s.t_s),
            (None, Some(prev)) => s.t_s.saturating_sub(prev.t_s),
            (None, None) => 1,
        };
        let dt = gap.clamp(1, MAX_ZONE_SAMPLE_DT_S);
        crate::physiology::metrics::add_hr_zone_seconds(&mut zones, f64::from(hr), lthr_f, dt);
    }
    zones
}

fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let d_lat = (lat2 - lat1).to_radians();
    let d_lon = (lon2 - lon1).to_radians();
    let a = (d_lat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (d_lon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.sqrt().atan2((1.0 - a).max(0.0).sqrt())
}

/// Minetti-calibrated running energy cost multiplier as a function of grade %.
pub fn compute_running_grade_factor(grade_pct: f64) -> f64 {
    if !grade_pct.is_finite() {
        return 1.0;
    }
    let g = grade_pct.clamp(-25.0, 25.0) / 100.0;
    let cost =
        155.4 * g.powi(5) - 30.4 * g.powi(4) - 43.3 * g.powi(3) + 46.3 * g.powi(2) + 19.5 * g + 3.6;
    let ratio = cost / 3.6;
    ratio.clamp(0.75, 2.6)
}

fn normalize_running_cadence_spm(raw_cadence: Option<u16>) -> Option<u16> {
    let raw = raw_cadence.filter(|&c| c > 0)?;
    if raw < 120 { Some(raw * 2) } else { Some(raw) }
}

struct CumulativePoint {
    t_s: u32,
    dist_m: f64,
    elev_m: Option<f64>,
    hr_bpm: Option<u16>,
    cadence_spm: Option<u16>,
    gap_speed_mps: Option<f64>,
}

fn build_cumulative_points(samples: &[TelemetrySample]) -> Vec<CumulativePoint> {
    if samples.is_empty() {
        return Vec::new();
    }
    let n = samples.len();
    let mut smoothed_elev: Vec<Option<f64>> = Vec::with_capacity(n);
    for i in 0..n {
        let Some(cur) = samples[i].elevation_m.filter(|v| v.is_finite()) else {
            smoothed_elev.push(None);
            continue;
        };
        let prev = i
            .checked_sub(1)
            .and_then(|p| samples[p].elevation_m)
            .filter(|v| v.is_finite());
        let next = samples
            .get(i + 1)
            .and_then(|s| s.elevation_m)
            .filter(|v| v.is_finite());
        match (prev, next) {
            (Some(p), Some(nx)) => smoothed_elev.push(Some(0.25 * p + 0.5 * cur + 0.25 * nx)),
            _ => smoothed_elev.push(Some(cur)),
        }
    }

    let mut points = Vec::with_capacity(n);
    let mut cum_dist = 0.0_f64;

    for i in 0..n {
        let s = &samples[i];
        let prev = if i > 0 { Some(&samples[i - 1]) } else { None };
        let dt = prev.map_or(1, |p| s.t_s.saturating_sub(p.t_s).max(1));
        let mut delta_dist = 0.0_f64;

        if let Some(d) = s
            .distance_m
            .filter(|d| d.is_finite() && *d >= 0.0 && *d <= MAX_PLAUSIBLE_RUN_DISTANCE_M)
        {
            delta_dist = (d - cum_dist).max(0.0);
            cum_dist = cum_dist.max(d);
        } else if let (Some(p), Some(lat), Some(lon)) = (prev, s.lat_deg, s.lon_deg)
            && let (Some(p_lat), Some(p_lon)) = (p.lat_deg, p.lon_deg)
            && crate::physiology::is_valid_gps_coord(lat, lon)
            && crate::physiology::is_valid_gps_coord(p_lat, p_lon)
        {
            let seg = haversine_m(p_lat, p_lon, lat, lon);
            if seg.is_finite() && seg <= MAX_GPS_STEP_SPEED_MPS * f64::from(dt) {
                delta_dist = seg;
                cum_dist = (cum_dist + delta_dist).min(MAX_PLAUSIBLE_RUN_DISTANCE_M);
            }
        } else if let Some(spd) = s.speed_kph.filter(|v| v.is_finite() && *v > 0.0) {
            delta_dist = (spd / 3.6) * f64::from(dt);
            cum_dist = (cum_dist + delta_dist).min(MAX_PLAUSIBLE_RUN_DISTANCE_M);
        }

        let raw_speed_mps = if let Some(spd) = s.speed_kph.filter(|v| v.is_finite() && *v > 0.0) {
            Some(spd / 3.6)
        } else if delta_dist > 0.0 {
            Some(delta_dist / f64::from(dt))
        } else {
            None
        };

        let mut grade_pct = 0.0_f64;
        if i > 0
            && delta_dist >= 1.5
            && let (Some(e_cur), Some(e_prev)) = (smoothed_elev[i], smoothed_elev[i - 1])
        {
            grade_pct = ((e_cur - e_prev) / delta_dist) * 100.0;
        }

        let gap_speed_mps = raw_speed_mps
            .filter(|&spd| spd > 0.3)
            .map(|spd| spd * compute_running_grade_factor(grade_pct));

        points.push(CumulativePoint {
            t_s: s.t_s,
            dist_m: cum_dist,
            elev_m: smoothed_elev[i],
            hr_bpm: s.hr_bpm.map(u16::from),
            cadence_spm: normalize_running_cadence_spm(s.cadence_rpm.map(u16::from)),
            gap_speed_mps,
        });
    }

    points
}

fn compute_best_efforts(points: &[CumulativePoint]) -> Vec<RunningBestEffort> {
    if points.len() < 2 {
        return Vec::new();
    }
    // Rebuild cumulative distance without physically impossible segments.
    let mut clean_dist = Vec::with_capacity(points.len());
    clean_dist.push(0.0);
    for w in points.windows(2) {
        let dt = f64::from(w[1].t_s.saturating_sub(w[0].t_s).max(1));
        let delta = (w[1].dist_m - w[0].dist_m).max(0.0);
        let kept = if delta / dt > MAX_PLAUSIBLE_SPEED_MPS {
            0.0
        } else {
            delta
        };
        let prev = clean_dist.last().copied().unwrap_or(0.0);
        clean_dist.push(prev + kept);
    }
    let total_dist = clean_dist[clean_dist.len() - 1];
    let mut results = Vec::new();

    for target_dist in BEST_EFFORT_DISTANCES {
        let target_f = f64::from(target_dist);
        if total_dist < target_f {
            continue;
        }
        let mut best_time = f64::INFINITY;
        let mut left = 0usize;

        for right in 1..points.len() {
            let p_right = &points[right];
            while left + 1 < right && clean_dist[right] - clean_dist[left + 1] >= target_f {
                left += 1;
            }
            let span_dist = clean_dist[right] - clean_dist[left];
            if span_dist >= target_f {
                let span_time = f64::from(p_right.t_s.saturating_sub(points[left].t_s));
                if span_time > 0.0 {
                    let scaled_time = span_time * (target_f / span_dist);
                    if scaled_time < best_time {
                        best_time = scaled_time;
                    }
                }
            }
        }

        if best_time.is_finite() && best_time > 0.0 {
            results.push(RunningBestEffort {
                distance_m: target_dist,
                duration_s: js_round(best_time) as u32,
                pace_s_per_km: to_fixed_dp((best_time / target_f) * 1000.0, 1),
            });
        }
    }

    results
}

fn compute_pa_hr_decoupling(points: &[CumulativePoint]) -> Option<f64> {
    if points.len() < 1200 {
        return None;
    }
    let total_duration = points[points.len() - 1].t_s.saturating_sub(points[0].t_s);
    if total_duration < 1200 {
        return None;
    }

    let mid_t = f64::from(points[0].t_s) + f64::from(total_duration) / 2.0;
    let mut sum_speed1 = 0.0_f64;
    let mut sum_hr1 = 0.0_f64;
    let mut cnt1 = 0usize;
    let mut sum_speed2 = 0.0_f64;
    let mut sum_hr2 = 0.0_f64;
    let mut cnt2 = 0usize;

    for p in points {
        let Some(gap_spd) = p.gap_speed_mps.filter(|&s| s > 0.5) else {
            continue;
        };
        let Some(hr) = p.hr_bpm.filter(|&h| h > 40) else {
            continue;
        };
        if f64::from(p.t_s) <= mid_t {
            sum_speed1 += gap_spd;
            sum_hr1 += f64::from(hr);
            cnt1 += 1;
        } else {
            sum_speed2 += gap_spd;
            sum_hr2 += f64::from(hr);
            cnt2 += 1;
        }
    }

    if cnt1 < 300 || cnt2 < 300 {
        return None;
    }
    let ef1 = (sum_speed1 / (cnt1 as f64)) / (sum_hr1 / (cnt1 as f64));
    let ef2 = (sum_speed2 / (cnt2 as f64)) / (sum_hr2 / (cnt2 as f64));
    if ef1 <= 0.0 {
        return None;
    }
    Some(to_fixed_dp(((ef1 - ef2) / ef1) * 100.0, 1))
}

fn build_auto_1km_splits(points: &[CumulativePoint]) -> Vec<RunningLapSummary> {
    if points.len() < 2 {
        return Vec::new();
    }
    let total_dist = points[points.len() - 1].dist_m;
    if total_dist < 400.0 {
        return Vec::new();
    }

    let mut splits = Vec::new();
    let mut start_idx = 0usize;
    let mut next_km = 1000.0_f64;

    let finalize_split =
        |from_idx: usize, to_idx: usize, lap_index: usize, out: &mut Vec<RunningLapSummary>| {
            let first = &points[from_idx];
            let last = &points[to_idx];
            let dist = (last.dist_m - first.dist_m).max(0.0);
            let dur = f64::from(last.t_s.saturating_sub(first.t_s).max(1));
            if dist < 100.0 {
                return;
            }

            let mut hr_sum = 0.0_f64;
            let mut hr_cnt = 0usize;
            let mut max_hr = 0u16;
            let mut cad_sum = 0.0_f64;
            let mut cad_cnt = 0usize;
            let mut gap_speed_sum = 0.0_f64;
            let mut gap_cnt = 0usize;
            let mut gain = 0.0_f64;
            let mut loss = 0.0_f64;
            let mut ref_elev: Option<f64> = None;

            for p in &points[from_idx..=to_idx] {
                if let Some(hr) = p.hr_bpm.filter(|&h| h > 0) {
                    hr_sum += f64::from(hr);
                    hr_cnt += 1;
                    max_hr = max_hr.max(hr);
                }
                if let Some(cad) = p.cadence_spm.filter(|&c| c > 0) {
                    cad_sum += f64::from(cad);
                    cad_cnt += 1;
                }
                if let Some(spd) = p.gap_speed_mps.filter(|&s| s > 0.3) {
                    gap_speed_sum += spd;
                    gap_cnt += 1;
                }
                if let Some(elev) = p.elev_m {
                    match ref_elev {
                        None => ref_elev = Some(elev),
                        Some(prev_e) => {
                            let de = elev - prev_e;
                            if de >= 1.0 {
                                gain += de;
                                ref_elev = Some(elev);
                            } else if de <= -1.0 {
                                loss += -de;
                                ref_elev = Some(elev);
                            }
                        }
                    }
                }
            }

            let avg_pace = to_fixed_dp((dur / dist) * 1000.0, 1);
            let avg_gap_speed = if gap_cnt > 0 {
                Some(gap_speed_sum / (gap_cnt as f64))
            } else {
                None
            };
            let gap_pace = avg_gap_speed
                .filter(|&s| s > 0.3)
                .map_or(avg_pace, |s| to_fixed_dp(1000.0 / s, 1));

            out.push(RunningLapSummary {
                lap_index,
                duration_s: js_round(dur) as u32,
                distance_m: Some(to_fixed_dp(dist, 1)),
                avg_pace_s_per_km: Some(avg_pace),
                gap_s_per_km: Some(gap_pace),
                avg_power: None,
                avg_hr: if hr_cnt > 0 {
                    Some(js_round(hr_sum / (hr_cnt as f64)) as u16)
                } else {
                    None
                },
                max_hr: if max_hr > 0 { Some(max_hr) } else { None },
                avg_cadence: if cad_cnt > 0 {
                    Some(js_round(cad_sum / (cad_cnt as f64)) as u16)
                } else {
                    None
                },
                elevation_gain_m: Some(to_fixed_dp(gain, 1)),
                elevation_loss_m: Some(to_fixed_dp(loss, 1)),
            });
        };

    for (i, pt) in points.iter().enumerate().skip(1) {
        if pt.dist_m.is_finite() && pt.dist_m >= next_km {
            finalize_split(start_idx, i, splits.len(), &mut splits);
            start_idx = i;
            next_km = ((pt.dist_m / 1000.0).floor() + 1.0) * 1000.0;
        }
    }
    if start_idx < points.len() - 1 {
        finalize_split(start_idx, points.len() - 1, splits.len(), &mut splits);
    }
    splits
}

pub fn compute_running_metrics(
    samples: &[TelemetrySample],
    thresholds: &RunningThresholds,
    opts: &RunningMetricsOptions<'_>,
) -> RunningMetricsResult {
    let points = build_cumulative_points(samples);
    let sample_duration = if points.len() >= 2 {
        points[points.len() - 1]
            .t_s
            .saturating_sub(points[0].t_s)
            .saturating_add(1)
            .max(1)
    } else {
        points.len() as u32
    };
    let duration_s = opts
        .session_duration_s
        .filter(|&d| d > 0)
        .unwrap_or(sample_duration);
    let elapsed_s = opts
        .session_elapsed_s
        .filter(|&e| e > 0)
        .unwrap_or(duration_s);

    let cum_dist = points.last().map_or(0.0, |p| p.dist_m);
    let distance_m = opts
        .session_distance_m
        .filter(|&d| d.is_finite() && d > 0.0)
        .unwrap_or_else(|| to_fixed_dp(cum_dist, 1));

    let mut elev_gain = 0.0_f64;
    let mut elev_loss = 0.0_f64;
    let mut ref_elev: Option<f64> = None;
    let mut hr_sum = 0.0_f64;
    let mut hr_cnt = 0usize;
    let mut max_hr = 0u16;
    let mut cad_sum = 0.0_f64;
    let mut cad_cnt = 0usize;
    let mut gap_speed_sum = 0.0_f64;
    let mut gap_speed_cnt = 0usize;

    for p in &points {
        if let Some(hr) = p.hr_bpm.filter(|&h| h > 0) {
            hr_sum += f64::from(hr);
            hr_cnt += 1;
            max_hr = max_hr.max(hr);
        }
        if let Some(cad) = p.cadence_spm.filter(|&c| c > 0) {
            cad_sum += f64::from(cad);
            cad_cnt += 1;
        }
        if let Some(spd) = p.gap_speed_mps.filter(|&s| s > 0.3) {
            gap_speed_sum += spd;
            gap_speed_cnt += 1;
        }
        if let Some(elev) = p.elev_m {
            match ref_elev {
                None => ref_elev = Some(elev),
                Some(prev_e) => {
                    let de = elev - prev_e;
                    if de >= 1.0 {
                        elev_gain += de;
                        ref_elev = Some(elev);
                    } else if de <= -1.0 {
                        elev_loss += -de;
                        ref_elev = Some(elev);
                    }
                }
            }
        }
    }

    let elevation_gain_m = opts
        .session_ascent_m
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or_else(|| to_fixed_dp(elev_gain, 1));
    let elevation_loss_m = opts
        .session_descent_m
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or_else(|| to_fixed_dp(elev_loss, 1));

    let avg_pace = if distance_m > 50.0 && duration_s > 0 {
        Some(to_fixed_dp(
            (f64::from(duration_s) / distance_m) * 1000.0,
            1,
        ))
    } else {
        None
    };

    let avg_gap_speed_mps = if gap_speed_cnt > 0 {
        Some(gap_speed_sum / (gap_speed_cnt as f64))
    } else {
        None
    };
    let gap_pace = avg_gap_speed_mps
        .filter(|&s| s > 0.3)
        .map_or(avg_pace, |s| Some(to_fixed_dp(1000.0 / s, 1)));

    let avg_hr = if hr_cnt > 0 {
        Some(js_round(hr_sum / (hr_cnt as f64)) as u16)
    } else {
        None
    };
    let hr_coverage = if samples.is_empty() {
        0.0
    } else {
        samples
            .iter()
            .filter(|s| s.hr_bpm.is_some_and(|h| h > 0))
            .count() as f64
            / samples.len() as f64
    };
    let derived_lthr =
        crate::physiology::effective_lthr_bpm(thresholds.lthr_bpm, thresholds.hrmax_bpm);
    let hr_zones = compute_weighted_hr_zones(samples, derived_lthr);

    let hours = f64::from(duration_s) / 3600.0;
    let (tss, tss_method) = if let (Some(gp), Some(tp)) = (
        gap_pace.filter(|&p| p.is_finite() && p > 0.0),
        thresholds
            .threshold_pace_s_per_km
            .filter(|&t| t.is_finite() && t > 0.0),
    ) {
        let intensity_factor = (tp / gp).min(1.35);
        (
            to_fixed_dp(hours * intensity_factor * intensity_factor * 100.0, 1),
            RunningTssMethod::Rtss,
        )
    } else if let (Some(ahr), Some(lthr_val)) = (avg_hr, derived_lthr)
        && hr_coverage >= MIN_HR_COVERAGE_FOR_HRTSS
    {
        let lthr = f64::from(lthr_val);
        let hr_rest = f64::from(thresholds.hrrest_bpm.unwrap_or(52));
        let hr_ratio = ((f64::from(ahr) - hr_rest) / (lthr - hr_rest).max(40.0)).clamp(0.4, 1.15);
        (
            to_fixed_dp(hours * hr_ratio * hr_ratio * 95.0, 1),
            RunningTssMethod::Hrtss,
        )
    } else {
        (to_fixed_dp(hours * 55.0, 1), RunningTssMethod::Duration)
    };

    let laps = match opts.fit_laps {
        Some(fit_laps) if !fit_laps.is_empty() => fit_laps
            .iter()
            .map(|l| {
                let clean_dist = l.distance_m.filter(|v| v.is_finite() && *v >= 0.0);
                let clean_gain = l.elevation_gain_m.filter(|v| v.is_finite() && *v >= 0.0);
                let clean_loss = l.elevation_loss_m.filter(|v| v.is_finite() && *v >= 0.0);
                let clean_pace = l.avg_pace_s_per_km.filter(|v| v.is_finite() && *v > 0.0);
                let grade_pct = match clean_dist {
                    Some(d) if d > 20.0 && (clean_gain.is_some() || clean_loss.is_some()) => {
                        ((clean_gain.unwrap_or(0.0) - clean_loss.unwrap_or(0.0)) / d) * 100.0
                    }
                    _ => 0.0,
                };
                let lap_gap =
                    clean_pace.map(|p| to_fixed_dp(p / compute_running_grade_factor(grade_pct), 1));
                RunningLapSummary {
                    lap_index: l.lap_index,
                    duration_s: l.duration_s,
                    distance_m: clean_dist,
                    avg_pace_s_per_km: clean_pace,
                    gap_s_per_km: lap_gap,
                    avg_power: l.avg_power,
                    avg_hr: l.avg_hr,
                    max_hr: l.max_hr,
                    avg_cadence: normalize_running_cadence_spm(l.avg_cadence),
                    elevation_gain_m: clean_gain,
                    elevation_loss_m: clean_loss,
                }
            })
            .collect(),
        _ => build_auto_1km_splits(&points),
    };

    RunningMetricsResult {
        duration_s,
        elapsed_s,
        distance_m,
        elevation_gain_m,
        elevation_loss_m,
        avg_pace_s_per_km: avg_pace,
        gap_s_per_km: gap_pace,
        pa_hr_decoupling: compute_pa_hr_decoupling(&points),
        avg_hr,
        max_hr: if max_hr > 0 { Some(max_hr) } else { None },
        avg_cadence_spm: if cad_cnt > 0 {
            Some(js_round(cad_sum / (cad_cnt as f64)) as u16)
        } else {
            None
        },
        tss,
        tss_method,
        hr_zones,
        best_efforts: compute_best_efforts(&points),
        laps,
    }
}

#[cfg(test)]
mod running_hardening_tests {
    use super::*;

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
            bearing_deg: None,
        }
    }

    #[test]
    fn smart_recording_hr_zones_are_time_weighted() {
        let samples: Vec<TelemetrySample> = (0..300)
            .map(|i| sample(i * 4, Some(120), Some(10.0)))
            .collect();
        let zones = compute_weighted_hr_zones(&samples, Some(170));
        assert_eq!(zones.z1, 300 * 4);
    }

    #[test]
    fn sparse_hr_falls_back_from_hrtss() {
        let samples: Vec<TelemetrySample> = (0..1000)
            .map(|t| sample(t, if t % 10 == 0 { Some(150) } else { None }, Some(10.0)))
            .collect();
        let thresholds = RunningThresholds {
            lthr_bpm: Some(170),
            ..Default::default()
        };
        let m = compute_running_metrics(&samples, &thresholds, &RunningMetricsOptions::default());
        assert_eq!(m.tss_method, RunningTssMethod::Duration);
    }

    #[test]
    fn gps_glitch_does_not_create_best_effort() {
        let mut samples: Vec<TelemetrySample> =
            (0..600).map(|t| sample(t, None, Some(10.8))).collect();
        // 2 km teleport in a single second.
        for (i, s) in samples.iter_mut().enumerate() {
            s.distance_m = Some(if i < 300 {
                i as f64 * 3.0
            } else {
                i as f64 * 3.0 + 2000.0
            });
        }
        let thresholds = RunningThresholds::default();
        let m = compute_running_metrics(&samples, &thresholds, &RunningMetricsOptions::default());
        let k = m.best_efforts.iter().find(|b| b.distance_m == 1000);
        assert!(k.is_none_or(|b| b.duration_s >= 300), "{k:?}");
    }

    #[test]
    fn auto_splits_skip_multiple_km_in_one_step() {
        let mut samples: Vec<TelemetrySample> = (0..5).map(|t| sample(t, None, None)).collect();
        for (i, s) in samples.iter_mut().enumerate() {
            s.distance_m = Some(if i < 2 {
                i as f64 * 400.0
            } else {
                3500.0 + i as f64 * 100.0
            });
        }
        let points = build_cumulative_points(&samples);
        let splits = build_auto_1km_splits(&points);
        assert!(splits.len() <= 3);
    }
}
