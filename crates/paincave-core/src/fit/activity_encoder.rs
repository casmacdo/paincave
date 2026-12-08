use chrono::{DateTime, Utc};

use crate::fit::crc::compute_fit_crc16;
use crate::physiology::RideMetricsResult;
use crate::protocol::TelemetrySample;

const FIT_EPOCH_UNIX_S: i64 = 631_065_600;
const ELEVATION_HYSTERESIS_M: f64 = 1.0;

struct LapSummary {
    start_ts: u32,
    elapsed_s: u32,
    timer_s: u32,
    distance_m: f64,
    avg_hr: u8,
    max_hr: u8,
    avg_cadence: u8,
    avg_power: u16,
    max_power: u16,
}

fn compute_interval_laps(
    samples: &[TelemetrySample],
    distances_m: &[f64],
    metrics: &RideMetricsResult,
    start_fit_ts: u32,
) -> Vec<LapSummary> {
    let mut bounds_by_step: std::collections::HashMap<usize, (usize, usize, Option<u16>)> =
        std::collections::HashMap::new();
    for (i, s) in samples.iter().enumerate() {
        let Some(step_idx) = s.step_index else {
            continue;
        };
        bounds_by_step
            .entry(step_idx)
            .and_modify(|(_, last, max_p)| {
                *last = i;
                if let Some(w) = s.watts {
                    *max_p = Some(max_p.map_or(w, |m| m.max(w)));
                }
            })
            .or_insert((i, i, s.watts));
    }

    let mut laps = Vec::new();
    for interval in &metrics.intervals {
        let Some(&(first, last, max_power)) = bounds_by_step.get(&interval.step_index) else {
            continue;
        };
        let before = first.checked_sub(1).map_or(0.0, |i| distances_m[i]);
        laps.push(LapSummary {
            start_ts: start_fit_ts.saturating_add(samples[first].t_s),
            elapsed_s: samples[last]
                .t_s
                .saturating_sub(samples[first].t_s)
                .saturating_add(1),
            timer_s: interval.actual_duration_s,
            distance_m: (distances_m[last] - before).max(0.0),
            avg_hr: interval.avg_hr.map_or(0xff, |h| h.min(254) as u8),
            max_hr: interval.max_hr.map_or(0xff, |h| h.min(254) as u8),
            avg_cadence: interval.avg_cadence.map_or(0xff, |c| c.min(254) as u8),
            avg_power: interval.actual_avg_watts.map_or(0xffff, |w| w.min(65534)),
            max_power: max_power.map_or(0xffff, |w| w.min(65534)),
        });
    }
    laps.sort_by_key(|lap| lap.start_ts);
    laps
}

fn to_fit_timestamp(utc: DateTime<Utc>) -> u32 {
    (utc.timestamp() - FIT_EPOCH_UNIX_S).clamp(0, i64::from(u32::MAX - 1)) as u32
}

fn push_def(buf: &mut Vec<u8>, local_id: u8, global_msg: u16, fields: &[(u8, u8, u8)]) {
    buf.push(0x40 | (local_id & 0x0f));
    buf.push(0x00);
    buf.push(0x00);
    buf.extend_from_slice(&global_msg.to_le_bytes());
    buf.push(fields.len() as u8);
    for &(field_num, size, base_type) in fields {
        buf.push(field_num);
        buf.push(size);
        buf.push(base_type);
    }
}

/// Encodes a standard FIT v2.0 Indoor Cycling Activity file containing
/// `file_id`, timer `event`s, 1Hz `record`s, `lap`, `session`, and `activity` messages.
pub fn encode_cycling_fit(
    started_at: DateTime<Utc>,
    samples: &[TelemetrySample],
    metrics: &RideMetricsResult,
) -> Vec<u8> {
    let has_synthetic_route = samples.iter().any(|sample| sample.synthetic_route);
    let mut data =
        Vec::with_capacity(256 + samples.len() * if has_synthetic_route { 26 } else { 16 });
    let start_fit_ts = to_fit_timestamp(started_at);
    let end_fit_ts = start_fit_ts.saturating_add(metrics.elapsed_s);
    let file_product = if has_synthetic_route { 65001u16 } else { 1u16 };
    let sub_sport: u8 = if has_synthetic_route { 58 } else { 6 };

    push_def(
        &mut data,
        0,
        0,
        &[
            (0, 1, 0x00),
            (1, 2, 0x84),
            (2, 2, 0x84),
            (3, 4, 0x8c),
            (4, 4, 0x86),
        ],
    );
    data.push(0x00);
    data.push(4);
    data.extend_from_slice(&255u16.to_le_bytes());
    data.extend_from_slice(&file_product.to_le_bytes());
    data.extend_from_slice(&1001u32.to_le_bytes());
    data.extend_from_slice(&start_fit_ts.to_le_bytes());

    push_def(
        &mut data,
        1,
        21,
        &[(253, 4, 0x86), (0, 1, 0x00), (1, 1, 0x00), (4, 1, 0x02)],
    );
    data.push(0x01);
    data.extend_from_slice(&start_fit_ts.to_le_bytes());
    data.push(0);
    data.push(0);
    data.push(0);

    if has_synthetic_route {
        push_def(
            &mut data,
            2,
            20,
            &[
                (0, 4, 0x85),
                (1, 4, 0x85),
                (2, 2, 0x84),
                (253, 4, 0x86),
                (3, 1, 0x02),
                (4, 1, 0x02),
                (5, 4, 0x86),
                (6, 2, 0x84),
                (7, 2, 0x84),
            ],
        );
    } else {
        push_def(
            &mut data,
            2,
            20,
            &[
                (253, 4, 0x86),
                (3, 1, 0x02),
                (4, 1, 0x02),
                (5, 4, 0x86),
                (6, 2, 0x84),
                (7, 2, 0x84),
            ],
        );
    }

    let mut cumulative_distance_m = 0.0_f64;
    let mut synthetic_distance_m: Option<f64> = None;
    let mut max_power: Option<u16> = None;
    let mut ref_elevation_m: Option<f64> = None;
    let mut prev_t_s: Option<u32> = None;
    let mut record_distances_m: Vec<f64> = Vec::with_capacity(samples.len());
    let mut total_ascent_m = 0.0_f64;
    let mut total_descent_m = 0.0_f64;

    for s in samples {
        let ts = start_fit_ts.saturating_add(s.t_s);
        let hr = s.hr_bpm.filter(|h| *h > 0).map_or(0xff, |h| h.min(254));
        let cad = s.cadence_rpm.map_or(0xff, |c| c.min(254));
        let speed_ms = s
            .speed_kph
            .filter(|k| k.is_finite() && *k >= 0.0)
            .map(|k| k / 3.6);
        let dist_m = if s.synthetic_route {
            if let Some(distance_m) = s.distance_m.filter(|d| d.is_finite() && *d >= 0.0) {
                synthetic_distance_m = Some(distance_m);
                distance_m
            } else {
                cumulative_distance_m
            }
        } else {
            let dt_s = prev_t_s.map_or(0, |prev| s.t_s.saturating_sub(prev));
            if let Some(ms) = speed_ms {
                cumulative_distance_m += ms * f64::from(dt_s);
            }
            cumulative_distance_m
        };
        prev_t_s = Some(s.t_s);
        record_distances_m.push(dist_m);
        if let Some(elev) = s.elevation_m.filter(|e| e.is_finite()) {
            match ref_elevation_m {
                None => ref_elevation_m = Some(elev),
                Some(reference) => {
                    let delta = elev - reference;
                    if delta >= ELEVATION_HYSTERESIS_M {
                        total_ascent_m += delta;
                        ref_elevation_m = Some(elev);
                    } else if delta <= -ELEVATION_HYSTERESIS_M {
                        total_descent_m += -delta;
                        ref_elevation_m = Some(elev);
                    }
                }
            }
        }
        let dist_cm = (dist_m * 100.0).round().clamp(0.0, (u32::MAX - 1) as f64) as u32;
        let speed_mms = speed_ms.map_or(0xffff, |ms| (ms * 1000.0).round().min(65534.0) as u16);
        let power = s.watts.map_or(0xffff, |w| w.min(65534));
        if let Some(w) = s.watts {
            max_power = Some(max_power.map_or(w, |m| m.max(w)));
        }

        data.push(0x02);
        if has_synthetic_route {
            let lat_semicircles = s
                .lat_deg
                .filter(|lat| lat.is_finite() && (-90.0..=90.0).contains(lat))
                .map(|lat| {
                    ((lat / 180.0) * 2_147_483_648.0)
                        .round()
                        .clamp(i32::MIN as f64, (i32::MAX - 1) as f64) as i32
                })
                .unwrap_or(i32::MAX);
            let lon_semicircles = s
                .lon_deg
                .filter(|lon| lon.is_finite() && (-180.0..=180.0).contains(lon))
                .map(|lon| {
                    ((lon / 180.0) * 2_147_483_648.0)
                        .round()
                        .clamp(i32::MIN as f64, (i32::MAX - 1) as f64) as i32
                })
                .unwrap_or(i32::MAX);
            let altitude_encoded = s
                .elevation_m
                .filter(|e| e.is_finite())
                .map(|elevation| ((elevation + 500.0) * 5.0).round().clamp(0.0, 65534.0) as u16)
                .unwrap_or(0xffff);
            data.extend_from_slice(&lat_semicircles.to_le_bytes());
            data.extend_from_slice(&lon_semicircles.to_le_bytes());
            data.extend_from_slice(&altitude_encoded.to_le_bytes());
        }
        data.extend_from_slice(&ts.to_le_bytes());
        data.push(hr);
        data.push(cad);
        data.extend_from_slice(&dist_cm.to_le_bytes());
        data.extend_from_slice(&speed_mms.to_le_bytes());
        data.extend_from_slice(&power.to_le_bytes());
    }

    data.push(0x01);
    data.extend_from_slice(&end_fit_ts.to_le_bytes());
    data.push(0);
    data.push(4);
    data.push(0);

    let total_elapsed_ms = metrics.elapsed_s.saturating_mul(1000);
    let total_timer_ms = metrics.duration_s.saturating_mul(1000);
    let total_dist_m = synthetic_distance_m.unwrap_or(cumulative_distance_m);
    let total_dist_cm = (total_dist_m * 100.0)
        .round()
        .clamp(0.0, (u32::MAX - 1) as f64) as u32;
    let avg_hr_u8 = metrics.avg_hr.map_or(0xff, |h| h.min(254) as u8);
    let max_hr_u8 = metrics.max_hr.map_or(0xff, |h| h.min(254) as u8);
    let avg_cad_u8 = metrics.avg_cadence.map_or(0xff, |c| c.min(254) as u8);
    let avg_pwr_u16 = metrics.avg_power.map_or(0xffff, |w| w.min(65534));
    let max_pwr_u16 = max_power.map_or(0xffff, |w| w.min(65534));
    let np_u16 = metrics.np_watts.map_or(0xffff, |w| w.min(65534));
    let tss_tenths = if metrics.tss.is_finite() {
        (metrics.tss * 10.0).round().clamp(0.0, 65534.0) as u16
    } else {
        0xffff
    };
    let if_thousandths = metrics
        .intensity_factor
        .filter(|v| v.is_finite())
        .map_or(0xffff, |v| (v * 1000.0).round().clamp(0.0, 65534.0) as u16);
    let total_work_j = if metrics.work_kj.is_finite() {
        (metrics.work_kj * 1000.0)
            .round()
            .clamp(0.0, (u32::MAX - 1) as f64) as u32
    } else {
        u32::MAX
    };
    let total_ascent_u16 = if has_synthetic_route {
        total_ascent_m.round().clamp(0.0, 65534.0) as u16
    } else {
        0xffff
    };
    let total_descent_u16 = if has_synthetic_route {
        total_descent_m.round().clamp(0.0, 65534.0) as u16
    } else {
        0xffff
    };

    push_def(
        &mut data,
        3,
        19,
        &[
            (253, 4, 0x86),
            (2, 4, 0x86),
            (7, 4, 0x86),
            (8, 4, 0x86),
            (9, 4, 0x86),
            (15, 1, 0x02),
            (16, 1, 0x02),
            (17, 1, 0x02),
            (19, 2, 0x84),
            (20, 2, 0x84),
            (21, 2, 0x84),
            (22, 2, 0x84),
            (25, 1, 0x00),
            (39, 1, 0x00),
        ],
    );
    let interval_laps = compute_interval_laps(samples, &record_distances_m, metrics, start_fit_ts);
    let mut push_lap = |lap: &LapSummary, ascent: u16, descent: u16| {
        let lap_end_ts = lap.start_ts.saturating_add(lap.elapsed_s);
        let lap_dist_cm = (lap.distance_m * 100.0)
            .round()
            .clamp(0.0, (u32::MAX - 1) as f64) as u32;
        data.push(0x03);
        data.extend_from_slice(&lap_end_ts.to_le_bytes());
        data.extend_from_slice(&lap.start_ts.to_le_bytes());
        data.extend_from_slice(&lap.elapsed_s.saturating_mul(1000).to_le_bytes());
        data.extend_from_slice(&lap.timer_s.saturating_mul(1000).to_le_bytes());
        data.extend_from_slice(&lap_dist_cm.to_le_bytes());
        data.push(lap.avg_hr);
        data.push(lap.max_hr);
        data.push(lap.avg_cadence);
        data.extend_from_slice(&lap.avg_power.to_le_bytes());
        data.extend_from_slice(&lap.max_power.to_le_bytes());
        data.extend_from_slice(&ascent.to_le_bytes());
        data.extend_from_slice(&descent.to_le_bytes());
        data.push(2);
        data.push(sub_sport);
    };
    if interval_laps.is_empty() {
        push_lap(
            &LapSummary {
                start_ts: start_fit_ts,
                elapsed_s: metrics.elapsed_s,
                timer_s: metrics.duration_s,
                distance_m: total_dist_m,
                avg_hr: avg_hr_u8,
                max_hr: max_hr_u8,
                avg_cadence: avg_cad_u8,
                avg_power: avg_pwr_u16,
                max_power: max_pwr_u16,
            },
            total_ascent_u16,
            total_descent_u16,
        );
    } else {
        for lap in &interval_laps {
            push_lap(lap, 0xffff, 0xffff);
        }
    }
    let num_laps = interval_laps.len().max(1).min(usize::from(u16::MAX)) as u16;

    push_def(
        &mut data,
        4,
        18,
        &[
            (253, 4, 0x86),
            (2, 4, 0x86),
            (5, 1, 0x00),
            (6, 1, 0x00),
            (7, 4, 0x86),
            (8, 4, 0x86),
            (9, 4, 0x86),
            (16, 1, 0x02),
            (17, 1, 0x02),
            (18, 1, 0x02),
            (20, 2, 0x84),
            (21, 2, 0x84),
            (22, 2, 0x84),
            (23, 2, 0x84),
            (26, 2, 0x84),
            (34, 2, 0x84),
            (35, 2, 0x84),
            (36, 2, 0x84),
            (48, 4, 0x86),
        ],
    );
    data.push(0x04);
    data.extend_from_slice(&end_fit_ts.to_le_bytes());
    data.extend_from_slice(&start_fit_ts.to_le_bytes());
    data.push(2);
    data.push(sub_sport);
    data.extend_from_slice(&total_elapsed_ms.to_le_bytes());
    data.extend_from_slice(&total_timer_ms.to_le_bytes());
    data.extend_from_slice(&total_dist_cm.to_le_bytes());
    data.push(avg_hr_u8);
    data.push(max_hr_u8);
    data.push(avg_cad_u8);
    data.extend_from_slice(&avg_pwr_u16.to_le_bytes());
    data.extend_from_slice(&max_pwr_u16.to_le_bytes());
    data.extend_from_slice(&total_ascent_u16.to_le_bytes());
    data.extend_from_slice(&total_descent_u16.to_le_bytes());
    data.extend_from_slice(&num_laps.to_le_bytes());
    data.extend_from_slice(&np_u16.to_le_bytes());
    data.extend_from_slice(&tss_tenths.to_le_bytes());
    data.extend_from_slice(&if_thousandths.to_le_bytes());
    data.extend_from_slice(&total_work_j.to_le_bytes());

    push_def(
        &mut data,
        5,
        34,
        &[
            (253, 4, 0x86),
            (0, 4, 0x86),
            (1, 2, 0x84),
            (2, 1, 0x00),
            (3, 1, 0x00),
            (4, 1, 0x00),
        ],
    );
    data.push(0x05);
    data.extend_from_slice(&end_fit_ts.to_le_bytes());
    data.extend_from_slice(&total_timer_ms.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.push(0);
    data.push(26);
    data.push(1);

    let data_size = data.len() as u32;
    let mut header = Vec::with_capacity(14);
    header.push(14);
    header.push(0x20);
    header.extend_from_slice(&21126u16.to_le_bytes());
    header.extend_from_slice(&data_size.to_le_bytes());
    header.extend_from_slice(b".FIT");
    let header_crc = compute_fit_crc16(&header, 0, header.len());
    header.extend_from_slice(&header_crc.to_le_bytes());

    let mut out = Vec::with_capacity(14 + data.len() + 2);
    out.extend_from_slice(&header);
    out.extend_from_slice(&data);
    let file_crc = compute_fit_crc16(&out, 0, out.len());
    out.extend_from_slice(&file_crc.to_le_bytes());
    out
}
