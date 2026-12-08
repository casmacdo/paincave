use std::collections::{BTreeMap, VecDeque};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::physiology::to_fixed_dp;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct DailyTssInput {
    pub day: String,
    pub total_tss: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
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
const MAX_PMC_DAYS: i64 = 14_610;

fn parse_day_utc(day: &str) -> Result<NaiveDate, String> {
    if !crate::protocol::is_valid_iso_day(day) {
        return Err(format!("Invalid day format '{day}'; expected YYYY-MM-DD"));
    }
    NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map_err(|_| format!("Invalid day format '{day}'; expected YYYY-MM-DD"))
}

pub fn enumerate_days(start_day: &str, end_day: &str) -> Result<Vec<String>, String> {
    let start = parse_day_utc(start_day)?;
    let end = parse_day_utc(end_day)?;
    if end < start {
        return Ok(Vec::new());
    }
    let total_days = (end - start).num_days() + 1;
    if total_days > MAX_PMC_DAYS {
        return Err(format!(
            "PMC span {total_days} days exceeds maximum allowed ({MAX_PMC_DAYS})"
        ));
    }
    let mut days = Vec::with_capacity(total_days as usize);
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
    let initial_ctl = opts.initial_ctl.filter(|v| v.is_finite()).unwrap_or(0.0);
    let mut ctl = initial_ctl;
    let mut atl = opts.initial_atl.filter(|v| v.is_finite()).unwrap_or(0.0);
    let mut ctl_history: VecDeque<f64> = VecDeque::with_capacity(8);
    if let Some(window) = opts.prior_ctl_window {
        let skip = window.len().saturating_sub(7);
        let tail: Vec<f64> = window
            .into_iter()
            .skip(skip)
            .map(|val| if val.is_finite() { val } else { 0.0 })
            .collect();
        if !tail.is_empty() && tail.len() < 7 {
            for _ in 0..(7 - tail.len()) {
                ctl_history.push_back(0.0);
            }
        }
        for val in tail {
            ctl_history.push_back(val);
        }
    }
    let mut out = Vec::with_capacity(all_days.len());

    for day in all_days {
        let tss = tss_by_day.get(&day).copied().unwrap_or(0.0);
        let tsb = ctl - atl;
        ctl += (tss - ctl) / CTL_TAU;
        atl += (tss - atl) / ATL_TAU;
        ctl_history.push_back(ctl);
        if ctl_history.len() > 8 {
            ctl_history.pop_front();
        }

        let prev7_ctl = if ctl_history.len() >= 8 {
            ctl_history.front().copied().unwrap_or(initial_ctl)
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
