use serde::{Deserialize, Serialize};

use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::MmpPoint;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CriticalPowerEstimate {
    pub cp_watts: u16,
    pub w_prime_j: u32,
    pub r_squared: f64,
    pub eftp_watts: u16,
}

const CP_MIN_DURATION_S: u32 = 120;
const CP_MAX_DURATION_S: u32 = 1200;

/// 2-parameter Critical Power & W' estimation via linear regression on
/// Total Work W(d) = W' + CP * d over available MMP points in [120s, 1200s].
pub fn estimate_critical_power(peaks: &[MmpPoint]) -> Option<CriticalPowerEstimate> {
    let pts: Vec<(f64, f64)> = peaks
        .iter()
        .filter(|p| {
            p.duration_s >= CP_MIN_DURATION_S && p.duration_s <= CP_MAX_DURATION_S && p.watts > 0
        })
        .map(|p| {
            (
                f64::from(p.duration_s),
                f64::from(p.watts) * f64::from(p.duration_s),
            )
        })
        .collect();

    if pts.len() < 3 {
        return None;
    }

    let n = pts.len() as f64;
    let sum_x: f64 = pts.iter().map(|(x, _)| *x).sum();
    let sum_y: f64 = pts.iter().map(|(_, y)| *y).sum();
    let mean_x = sum_x / n;
    let mean_y = sum_y / n;

    let mut ss_xx = 0.0;
    let mut ss_xy = 0.0;
    let mut ss_yy = 0.0;
    for (x, y) in pts {
        let dx = x - mean_x;
        let dy = y - mean_y;
        ss_xx += dx * dx;
        ss_xy += dx * dy;
        ss_yy += dy * dy;
    }
    if ss_xx <= 0.0 || ss_yy <= 0.0 {
        return None;
    }

    let cp = ss_xy / ss_xx;
    let w_prime = mean_y - cp * mean_x;
    let r_squared = (ss_xy * ss_xy) / (ss_xx * ss_yy);
    if cp <= 50.0 || w_prime < 2000.0 || r_squared < 0.95 {
        return None;
    }

    let mmp20 = peaks.iter().find(|p| p.duration_s == 1200);
    let eftp = mmp20
        .map(|p| js_round(f64::from(p.watts) * 0.95) as u16)
        .unwrap_or_else(|| js_round(cp) as u16);

    Some(CriticalPowerEstimate {
        cp_watts: js_round(cp) as u16,
        w_prime_j: js_round(w_prime) as u32,
        r_squared: to_fixed_dp(r_squared, 4),
        eftp_watts: eftp,
    })
}
