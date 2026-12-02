use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::MmpPoint;

pub const MMP_DURATIONS: [u32; 11] = [5, 15, 30, 60, 120, 300, 480, 720, 1200, 1800, 3600];

/// Computes Mean Maximal Power (MMP) across all standard durations using O(N) prefix sums.
pub fn compute_mmp_curve(power_series: &[f64], weight_kg: Option<f64>) -> Vec<MmpPoint> {
    let n = power_series.len();
    if n == 0 {
        return Vec::new();
    }

    let mut prefix = Vec::with_capacity(n + 1);
    prefix.push(0.0_f64);
    let mut acc = 0.0_f64;
    for &w in power_series {
        if w.is_finite() && w > 0.0 {
            acc += w;
        }
        prefix.push(acc);
    }

    let valid_weight = weight_kg.filter(|w| w.is_finite() && *w > 0.0);
    let mut peaks = Vec::new();

    for duration in MMP_DURATIONS {
        let d_usize = duration as usize;
        if d_usize > n {
            continue;
        }
        let mut max_sum = 0.0_f64;
        for i in 0..=(n - d_usize) {
            let sum = prefix[i + d_usize] - prefix[i];
            if sum > max_sum {
                max_sum = sum;
            }
        }
        let watts = js_round(max_sum / f64::from(duration)).max(0.0) as u16;
        peaks.push(MmpPoint {
            duration_s: duration,
            watts,
            w_per_kg: valid_weight.map(|w| to_fixed_dp(f64::from(watts) / w, 2)),
        });
    }

    peaks
}
