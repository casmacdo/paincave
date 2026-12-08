#[cfg(feature = "full")]
pub mod cp;
pub mod intervals;
pub mod metrics;
pub mod mmp;
#[cfg(feature = "full")]
pub mod pmc;
pub mod running;

#[cfg(feature = "full")]
pub use cp::{CriticalPowerEstimate, estimate_critical_power};
pub use intervals::compute_interval_executions;
pub use metrics::{
    RideMetricsResult, compute_hr_zones, compute_normalized_power, compute_power_zones,
    compute_ride_metrics,
};
pub use mmp::{MMP_DURATIONS, compute_mmp_curve};
#[cfg(feature = "full")]
pub use pmc::{DailyPmcOptions, DailyPmcPoint, DailyTssInput, compute_daily_pmc, enumerate_days};
pub use running::{
    RunningBestEffort, RunningLapSummary, RunningMetricsOptions, RunningMetricsResult,
    RunningThresholds, RunningTssMethod, compute_running_grade_factor, compute_running_metrics,
};

/// Derives effective LTHR from explicit `lthr_bpm` (> 0) or `0.88 * hrmax_bpm` (> 0).
#[inline]
pub fn effective_lthr_bpm(lthr_bpm: Option<u16>, hrmax_bpm: Option<u16>) -> Option<u16> {
    lthr_bpm.filter(|&v| v > 0).or_else(|| {
        hrmax_bpm
            .filter(|&v| v > 0)
            .map(|h| js_round(f64::from(h) * 0.88) as u16)
    })
}

/// Returns true when `(lat, lon)` is finite, in WGS-84 range, and not Null Island `(0.0, 0.0)`.
#[inline]
pub fn is_valid_gps_coord(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && !(lat.abs() < 1e-6 && lon.abs() < 1e-6)
}

/// Matches JS `Math.round(x)` (rounds half toward +infinity).
#[inline]
pub fn js_round(x: f64) -> f64 {
    let r = (x + 0.5).floor();
    if r == 0.0 { 0.0 } else { r }
}

/// Matches JS `Number(x.toFixed(decimals))` (exact decimal expansion of IEEE-754 `x`, rounded half away from zero).
#[inline]
pub fn to_fixed_dp(x: f64, decimals: i32) -> f64 {
    use core::fmt::Write as _;

    if !x.is_finite() {
        return x;
    }
    if x == 0.0 {
        return 0.0;
    }
    if decimals < 0 {
        let clamped = decimals.clamp(-12, -1);
        let factor = 10_f64.powi(clamped);
        let r = (x * factor).round() / factor;
        return if r == 0.0 { 0.0 } else { r };
    }
    let abs = x.abs();
    if abs >= 1e21 {
        return x;
    }
    let d = decimals as usize;
    let mag: f64 = if d <= 100 {
        struct FixedStackBuf {
            buf: [u8; 192],
            len: usize,
        }
        impl core::fmt::Write for FixedStackBuf {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                let bytes = s.as_bytes();
                let end = 1 + self.len + bytes.len();
                if end > self.buf.len() {
                    return Err(core::fmt::Error);
                }
                self.buf[1 + self.len..end].copy_from_slice(bytes);
                self.len += bytes.len();
                Ok(())
            }
        }

        let mut stack = FixedStackBuf {
            buf: [0; 192],
            len: 0,
        };
        if write!(&mut stack, "{:.*}", d + 64, abs).is_err() {
            return to_fixed_dp_alloc(x, abs, d);
        }
        let end_all = 1 + stack.len;
        let Some(rel_dot) = stack.buf[1..end_all].iter().position(|&b| b == b'.') else {
            return x;
        };
        let dot = 1 + rel_dot;
        let frac_start = dot + 1;
        let frac_len = end_all - frac_start;
        let round_up = frac_len > d && stack.buf[frac_start + d] >= b'5';
        let frac_end = frac_start + d.min(frac_len);

        let start = if round_up {
            let mut carry = true;
            for byte in stack.buf[frac_start..frac_end].iter_mut().rev() {
                if *byte < b'9' {
                    *byte += 1;
                    carry = false;
                    break;
                }
                *byte = b'0';
            }
            if carry {
                for byte in stack.buf[1..dot].iter_mut().rev() {
                    if *byte < b'9' {
                        *byte += 1;
                        carry = false;
                        break;
                    }
                    *byte = b'0';
                }
            }
            if carry {
                stack.buf[0] = b'1';
                0
            } else {
                1
            }
        } else {
            1
        };

        let out_slice = if d == 0 {
            &stack.buf[start..dot]
        } else {
            &stack.buf[start..frac_end]
        };
        core::str::from_utf8(out_slice)
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(abs)
    } else {
        return to_fixed_dp_alloc(x, abs, d);
    };

    if mag == 0.0 {
        0.0
    } else if x.is_sign_negative() {
        -mag
    } else {
        mag
    }
}

#[cold]
fn to_fixed_dp_alloc(x: f64, abs: f64, d: usize) -> f64 {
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
