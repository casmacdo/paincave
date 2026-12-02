pub mod cp;
pub mod intervals;
pub mod metrics;
pub mod mmp;
pub mod pmc;
pub mod running;

pub use cp::{CriticalPowerEstimate, estimate_critical_power};
pub use intervals::compute_interval_executions;
pub use metrics::{
    RideMetricsResult, compute_hr_zones, compute_normalized_power, compute_power_zones,
    compute_ride_metrics,
};
pub use mmp::{MMP_DURATIONS, compute_mmp_curve};
pub use pmc::{DailyPmcOptions, DailyPmcPoint, DailyTssInput, compute_daily_pmc, enumerate_days};
pub use running::{
    RunningBestEffort, RunningLapSummary, RunningMetricsOptions, RunningMetricsResult,
    RunningThresholds, RunningTssMethod, compute_running_grade_factor, compute_running_metrics,
};

/// Matches JS `Math.round(x)` (rounds half toward +infinity).
#[inline]
pub fn js_round(x: f64) -> f64 {
    let r = (x + 0.5).floor();
    if r == 0.0 { 0.0 } else { r }
}

/// Matches JS `Number(x.toFixed(decimals))` (exact decimal expansion of IEEE-754 `x`, rounded half away from zero).
#[inline]
pub fn to_fixed_dp(x: f64, decimals: i32) -> f64 {
    if !x.is_finite() {
        return x;
    }
    if x == 0.0 {
        return 0.0;
    }
    if decimals < 0 {
        let factor = 10_f64.powi(decimals);
        let r = (x * factor).round() / factor;
        return if r == 0.0 { 0.0 } else { r };
    }
    let abs = x.abs();
    if abs >= 1e21 {
        return x;
    }
    let d = decimals as usize;
    let full = format!("{:.*}", d + 64, abs);
    let Some((int_str, frac_str)) = full.split_once('.') else {
        return x;
    };
    let frac_bytes = frac_str.as_bytes();
    let round_up = frac_bytes.get(d).copied().unwrap_or(b'0') >= b'5';

    let mut int_digits: Vec<u8> = int_str.as_bytes().to_vec();
    let mut frac_digits: Vec<u8> = frac_bytes[..d.min(frac_bytes.len())].to_vec();

    if round_up {
        let mut carry = true;
        for byte in frac_digits.iter_mut().rev() {
            if *byte < b'9' {
                *byte += 1;
                carry = false;
                break;
            }
            *byte = b'0';
        }
        if carry {
            for byte in int_digits.iter_mut().rev() {
                if *byte < b'9' {
                    *byte += 1;
                    carry = false;
                    break;
                }
                *byte = b'0';
            }
            if carry {
                int_digits.insert(0, b'1');
            }
        }
    }

    let rounded_str = if d == 0 {
        String::from_utf8(int_digits).unwrap_or_default()
    } else {
        let mut combined = Vec::with_capacity(int_digits.len() + 1 + frac_digits.len());
        combined.extend_from_slice(&int_digits);
        combined.push(b'.');
        combined.extend_from_slice(&frac_digits);
        String::from_utf8(combined).unwrap_or_default()
    };

    let mag: f64 = rounded_str.parse().unwrap_or(abs);
    if mag == 0.0 {
        0.0
    } else if x.is_sign_negative() {
        -mag
    } else {
        mag
    }
}
