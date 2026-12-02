use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::physiology::to_fixed_dp;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyTssInput {
    pub day: String,
    pub total_tss: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyPmcPoint {
    pub day: String,
    pub total_tss: f64,
    pub ctl: f64,
    pub atl: f64,
    pub tsb: f64,
    pub ramp_rate_7d: f64,
}

#[derive(Debug, Clone, Default)]
pub struct DailyPmcOptions {
    pub start_day: Option<String>,
    pub end_day: Option<String>,
    pub initial_ctl: Option<f64>,
    pub initial_atl: Option<f64>,
    pub prior_ctl_window: Option<Vec<f64>>,
}

const CTL_TAU: f64 = 42.0;
const ATL_TAU: f64 = 7.0;

fn parse_day_utc(day: &str) -> Result<NaiveDate, String> {
    let mut parts = day.split('-');
    let y: i32 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|&v| v > 0)
        .ok_or_else(|| format!("Invalid day format '{day}'; expected YYYY-MM-DD"))?;
    let m: u32 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|&v| v > 0)
        .ok_or_else(|| format!("Invalid day format '{day}'; expected YYYY-MM-DD"))?;
    let d: u32 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|&v| v > 0)
        .ok_or_else(|| format!("Invalid day format '{day}'; expected YYYY-MM-DD"))?;
    if parts.next().is_some() {
        return Err(format!("Invalid day format '{day}'; expected YYYY-MM-DD"));
    }
    NaiveDate::from_ymd_opt(y, m, d)
        .ok_or_else(|| format!("Invalid day format '{day}'; expected YYYY-MM-DD"))
}

pub fn enumerate_days(start_day: &str, end_day: &str) -> Result<Vec<String>, String> {
    let start = parse_day_utc(start_day)?;
    let end = parse_day_utc(end_day)?;
    if end < start {
        return Ok(Vec::new());
    }
    let mut days = Vec::new();
    let mut cur = start;
    while cur <= end {
        days.push(cur.format("%Y-%m-%d").to_string());
        match cur.succ_opt() {
            Some(next) => cur = next,
            None => break,
        }
    }
    Ok(days)
}

/// Computes continuous daily PMC (CTL/ATL/TSB/ramp_rate_7d) filling zero-TSS rest days.
/// TSB on day k reflects pre-ride freshness (CTL_{k-1} - ATL_{k-1}).
pub fn compute_daily_pmc(
    inputs: &[DailyTssInput],
    options: Option<DailyPmcOptions>,
) -> Result<Vec<DailyPmcPoint>, String> {
    let opts = options.unwrap_or_default();
    let mut tss_by_day: BTreeMap<String, f64> = BTreeMap::new();
    for row in inputs {
        let cur = tss_by_day.entry(row.day.clone()).or_insert(0.0);
        if row.total_tss.is_finite() {
            *cur += row.total_tss.max(0.0);
        }
    }

    let start_day = opts.start_day.or_else(|| tss_by_day.keys().next().cloned());
    let end_day = opts
        .end_day
        .or_else(|| tss_by_day.keys().next_back().cloned());

    let (Some(start), Some(end)) = (start_day, end_day) else {
        return Ok(Vec::new());
    };

    let all_days = enumerate_days(&start, &end)?;
    let initial_ctl = opts.initial_ctl.unwrap_or(0.0);
    let mut ctl = initial_ctl;
    let mut atl = opts.initial_atl.unwrap_or(0.0);
    let mut ctl_history: Vec<f64> = opts.prior_ctl_window.unwrap_or_default();
    let mut out = Vec::with_capacity(all_days.len());

    for day in all_days {
        let tss = tss_by_day.get(&day).copied().unwrap_or(0.0);
        let tsb = ctl - atl;
        ctl += (tss - ctl) / CTL_TAU;
        atl += (tss - atl) / ATL_TAU;
        ctl_history.push(ctl);

        let prev7_ctl = if ctl_history.len() >= 8 {
            ctl_history[ctl_history.len() - 8]
        } else {
            initial_ctl
        };
        let ramp_rate_7d = ctl - prev7_ctl;

        out.push(DailyPmcPoint {
            day,
            total_tss: to_fixed_dp(tss, 1),
            ctl: to_fixed_dp(ctl, 2),
            atl: to_fixed_dp(atl, 2),
            tsb: to_fixed_dp(tsb, 2),
            ramp_rate_7d: to_fixed_dp(ramp_rate_7d, 2),
        });
    }

    Ok(out)
}
