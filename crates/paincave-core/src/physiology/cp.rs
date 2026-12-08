use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::MmpPoint;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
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
    let mut deduped: BTreeMap<u32, u16> = BTreeMap::new();
    for p in peaks {
        if (CP_MIN_DURATION_S..=CP_MAX_DURATION_S).contains(&p.duration_s) && p.watts > 0 {
            deduped
                .entry(p.duration_s)
                .and_modify(|cur| *cur = (*cur).max(p.watts))
                .or_insert(p.watts);
        }
    }

    if deduped.len() < 3 {
        return None;
    }

    let pts: Vec<(f64, f64)> = deduped
        .iter()
        .map(|(&dur_s, &watts)| (f64::from(dur_s), f64::from(watts) * f64::from(dur_s)))
        .collect();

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
    let r_squared = ((ss_xy * ss_xy) / (ss_xx * ss_yy)).clamp(0.0, 1.0);
    if cp <= 50.0 || w_prime < 2000.0 || r_squared < 0.95 {
        return None;
    }

    let mmp20 = deduped.get(&1200).copied();
    let eftp = mmp20
        .map(|w| js_round(f64::from(w) * 0.95) as u16)
        .unwrap_or_else(|| js_round(cp) as u16);

    Some(CriticalPowerEstimate {
        cp_watts: js_round(cp) as u16,
        w_prime_j: js_round(w_prime) as u32,
        r_squared: to_fixed_dp(r_squared, 4),
        eftp_watts: eftp,
    })
}
