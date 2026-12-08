//! Fitness overview (PMC, weekly rollups, MMP, CP/W') and daily biometrics readiness baselines.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::runtime::{
    Runtime, SqlRow, SqlVal, iso_week_bounds, row_f64, row_i64, row_opt_f64, row_opt_i64,
    row_opt_str, row_str, shift_day,
};
use crate::services::pmc_store::athlete_local_today;
use paincave_core::physiology::{estimate_critical_power, to_fixed_dp};
use paincave_core::protocol::MmpPoint;

/// Compute the full `/api/fitness/overview` and MCP `get_fitness_overview` payload.
pub async fn get_fitness_overview(
    rt: &dyn Runtime,
    user_id: &str,
    days: i64,
) -> Result<Value, String> {
    let clamped_days = days.clamp(7, 365);
    let today = athlete_local_today(rt, user_id).await;
    let start_day = shift_day(&today, -(clamped_days - 1)).unwrap_or_else(|| today.clone());

    let pmc_rows = rt
        .db_all(
            "SELECT day, total_tss, ctl, atl, tsb, ramp_rate_7d
             FROM daily_pmc
             WHERE user_id = ? AND day >= ? AND day <= ?
             ORDER BY day ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(start_day.as_str()),
                SqlVal::from(today.as_str()),
            ],
        )
        .await?;

    let daily_pmc: Vec<Value> = pmc_rows
        .iter()
        .map(|r| {
            json!({
                "day": row_str(r, "day"),
                "total_tss": row_f64(r, "total_tss"),
                "ctl": row_f64(r, "ctl"),
                "atl": row_f64(r, "atl"),
                "tsb": row_f64(r, "tsb"),
                "ramp_rate_7d": row_f64(r, "ramp_rate_7d"),
            })
        })
        .collect();

    let current_pmc = if let Some(r) = pmc_rows.last() {
        json!({
            "day": row_str(r, "day"),
            "total_tss": row_f64(r, "total_tss"),
            "ctl": row_f64(r, "ctl"),
            "atl": row_f64(r, "atl"),
            "tsb": row_f64(r, "tsb"),
            "ramp_rate_7d": row_f64(r, "ramp_rate_7d"),
        })
    } else {
        let latest_pmc_row = rt
            .db_first(
                "SELECT day, total_tss, ctl, atl, tsb, ramp_rate_7d
                 FROM daily_pmc
                 WHERE user_id = ? AND day <= ?
                 ORDER BY day DESC LIMIT 1",
                &[SqlVal::from(user_id), SqlVal::from(today.as_str())],
            )
            .await?;
        match latest_pmc_row {
            Some(ref r) => json!({
                "day": row_str(r, "day"),
                "total_tss": row_f64(r, "total_tss"),
                "ctl": row_f64(r, "ctl"),
                "atl": row_f64(r, "atl"),
                "tsb": row_f64(r, "tsb"),
                "ramp_rate_7d": row_f64(r, "ramp_rate_7d"),
            }),
            None => json!({
                "day": today,
                "total_tss": 0.0,
                "ctl": 0.0,
                "atl": 0.0,
                "tsb": 0.0,
                "ramp_rate_7d": 0.0,
            }),
        }
    };

    // Weekly rollups grouped by ISO Monday start date (newest week first)
    let ride_rows = rt
        .db_all(
            "SELECT ride_day,
                    COUNT(*) AS rides,
                    COALESCE(SUM(duration_s), 0) AS duration_s,
                    COALESCE(SUM(tss), 0) AS tss,
                    COALESCE(SUM(work_kj), 0) AS work_kj,
                    COALESCE(SUM(COALESCE(distance_m, 0)), 0) AS distance_m
             FROM rides
             WHERE user_id = ? AND ride_day >= ? AND ride_day <= ?
             GROUP BY ride_day
             ORDER BY ride_day DESC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(start_day.as_str()),
                SqlVal::from(today.as_str()),
            ],
        )
        .await?;

    #[derive(Default)]
    struct WeekAcc {
        rides: i64,
        duration_s: i64,
        tss: f64,
        work_kj: f64,
        distance_m: f64,
    }
    let mut by_week: BTreeMap<String, WeekAcc> = BTreeMap::new();
    for r in &ride_rows {
        let day = row_str(r, "ride_day");
        let week_start = iso_week_bounds(&day)
            .map(|(m, _)| m)
            .unwrap_or_else(|| day.clone());
        let entry = by_week.entry(week_start).or_default();
        entry.rides += row_i64(r, "rides");
        entry.duration_s += row_i64(r, "duration_s");
        entry.tss += row_f64(r, "tss");
        entry.work_kj += row_f64(r, "work_kj");
        entry.distance_m += row_f64(r, "distance_m");
    }
    let weekly_rollups: Vec<Value> = by_week
        .into_iter()
        .rev()
        .map(|(week_start, acc)| {
            json!({
                "week_start": week_start,
                "rides": acc.rides,
                "duration_s": acc.duration_s,
                "hours": to_fixed_dp(acc.duration_s as f64 / 3600.0, 2),
                "tss": to_fixed_dp(acc.tss, 1),
                "work_kj": to_fixed_dp(acc.work_kj, 1),
                "distance_m": to_fixed_dp(acc.distance_m, 1),
            })
        })
        .collect();

    let day_42 = shift_day(&today, -41).unwrap_or_else(|| today.clone());
    let day_90 = shift_day(&today, -89).unwrap_or_else(|| today.clone());

    let (mmp_42_points, mmp_90_points) =
        fetch_mmp_curves(rt, user_id, &day_42, &day_90, &today).await?;
    let cp_estimate = estimate_critical_power(&mmp_42_points);

    Ok(json!({
        "current_pmc": current_pmc,
        "daily_pmc": daily_pmc,
        "weekly_rollups": weekly_rollups,
        "mmp_42d": mmp_42_points,
        "mmp_90d": mmp_90_points,
        "cp_estimate_42d": cp_estimate,
    }))
}

async fn fetch_mmp_curves(
    rt: &dyn Runtime,
    user_id: &str,
    day_42: &str,
    day_90: &str,
    today: &str,
) -> Result<(Vec<MmpPoint>, Vec<MmpPoint>), String> {
    let rows = rt
        .db_all(
            "WITH peaks_90 AS (
               SELECT rp.duration_s,
                      rp.watts,
                      COALESCE(
                        rp.w_per_kg,
                        CASE
                          WHEN r.weight_kg_snapshot IS NOT NULL
                               AND r.weight_kg_snapshot > 0
                          THEN rp.watts / r.weight_kg_snapshot
                          ELSE NULL
                        END
                      ) AS w_per_kg,
                      r.ride_day,
                      rp.ride_uuid
               FROM ride_peaks rp
               INNER JOIN rides r ON r.ride_uuid = rp.ride_uuid
               WHERE r.user_id = ?
                 AND r.ride_day >= ?
                 AND r.ride_day <= ?
                 AND rp.watts > 0
             ),
             ranked_42 AS (
               SELECT '42d' AS bucket,
                      duration_s,
                      watts,
                      w_per_kg,
                      ROW_NUMBER() OVER (
                        PARTITION BY duration_s
                        ORDER BY watts DESC, ride_day DESC, ride_uuid DESC
                      ) AS peak_rank
               FROM peaks_90
               WHERE ride_day >= ?
             ),
             ranked_90 AS (
               SELECT '90d' AS bucket,
                      duration_s,
                      watts,
                      w_per_kg,
                      ROW_NUMBER() OVER (
                        PARTITION BY duration_s
                        ORDER BY watts DESC, ride_day DESC, ride_uuid DESC
                      ) AS peak_rank
               FROM peaks_90
             )
             SELECT bucket, duration_s, watts, w_per_kg
             FROM ranked_42
             WHERE peak_rank = 1
             UNION ALL
             SELECT bucket, duration_s, watts, w_per_kg
             FROM ranked_90
             WHERE peak_rank = 1
             ORDER BY bucket ASC, duration_s ASC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(day_90),
                SqlVal::from(today),
                SqlVal::from(day_42),
            ],
        )
        .await?;

    let mut mmp_42 = Vec::new();
    let mut mmp_90 = Vec::new();
    for r in &rows {
        let point = MmpPoint {
            duration_s: row_i64(r, "duration_s").max(0) as u32,
            watts: row_i64(r, "watts").clamp(0, u16::MAX as i64) as u16,
            w_per_kg: row_opt_f64(r, "w_per_kg").map(|v| to_fixed_dp(v, 2)),
        };
        if row_str(r, "bucket") == "42d" {
            mmp_42.push(point);
        } else {
            mmp_90.push(point);
        }
    }
    Ok((mmp_42, mmp_90))
}

/// True when a `daily_biometrics` row contains at least one populated biometric metric
/// (filters out empty skeleton rows left behind by Garmin empty daily summaries).
pub fn has_any_biometric_value(r: &SqlRow) -> bool {
    row_opt_f64(r, "hrv_rmssd_ms").is_some()
        || row_opt_i64(r, "resting_hr_bpm").is_some()
        || row_opt_i64(r, "sleep_duration_s").is_some()
        || row_opt_i64(r, "sleep_deep_s").is_some()
        || row_opt_i64(r, "sleep_rem_s").is_some()
        || row_opt_i64(r, "sleep_light_s").is_some()
        || row_opt_i64(r, "sleep_awake_s").is_some()
        || row_opt_i64(r, "sleep_score").is_some()
        || row_opt_i64(r, "body_battery_high").is_some()
        || row_opt_i64(r, "body_battery_low").is_some()
        || row_opt_i64(r, "body_battery_charged").is_some()
        || row_opt_i64(r, "stress_avg").is_some()
        || row_opt_i64(r, "steps").is_some()
        || row_opt_f64(r, "spo2_avg").is_some()
        || row_opt_f64(r, "weight_kg").is_some()
        || row_opt_str(r, "cycle_phase").is_some()
}

/// Format a DB `daily_biometrics` row cleanly.
pub fn format_biometrics_row(r: &SqlRow) -> Value {
    let resting_hr = row_opt_i64(r, "resting_hr_bpm").filter(|&hr| (35..=110).contains(&hr));
    let rejected_resting_hr =
        row_opt_i64(r, "resting_hr_bpm").filter(|&hr| !(35..=110).contains(&hr));
    json!({
        "day": row_str(r, "day"),
        "hrv_rmssd_ms": row_opt_f64(r, "hrv_rmssd_ms"),
        "hrv_status": row_opt_str(r, "hrv_status"),
        "resting_hr_bpm": resting_hr,
        "resting_hr_rejected": rejected_resting_hr.is_some(),
        "sleep_duration_s": row_opt_i64(r, "sleep_duration_s"),
        "sleep_deep_s": row_opt_i64(r, "sleep_deep_s"),
        "sleep_rem_s": row_opt_i64(r, "sleep_rem_s"),
        "sleep_light_s": row_opt_i64(r, "sleep_light_s"),
        "sleep_awake_s": row_opt_i64(r, "sleep_awake_s"),
        "sleep_score": row_opt_i64(r, "sleep_score"),
        "body_battery_high": row_opt_i64(r, "body_battery_high"),
        "body_battery_low": row_opt_i64(r, "body_battery_low"),
        "body_battery_charged": row_opt_i64(r, "body_battery_charged"),
        "stress_avg": row_opt_i64(r, "stress_avg"),
        "steps": row_opt_i64(r, "steps"),
        "spo2_avg": row_opt_f64(r, "spo2_avg"),
        "weight_kg": row_opt_f64(r, "weight_kg"),
        "cycle_phase": row_opt_str(r, "cycle_phase"),
        "source": row_str(r, "source"),
    })
}

fn mean_opt(vals: impl Iterator<Item = f64>, decimals: i32) -> Option<f64> {
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for v in vals {
        sum += v;
        cnt += 1;
    }
    if cnt == 0 {
        None
    } else {
        Some(to_fixed_dp(sum / (cnt as f64), decimals))
    }
}

/// Compute 7-day vs 60-day readiness baseline from `daily_biometrics` (ignoring empty rows).
pub async fn compute_biometrics_baseline(rt: &dyn Runtime, user_id: &str) -> Result<Value, String> {
    let today = athlete_local_today(rt, user_id).await;
    let since_60d = shift_day(&today, -59).unwrap_or_else(|| today.clone());

    let raw_rows = rt
        .db_all(
            "SELECT * FROM daily_biometrics
             WHERE user_id = ? AND day >= ? AND day <= ?
             ORDER BY day DESC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(since_60d),
                SqlVal::from(today.as_str()),
            ],
        )
        .await?;

    Ok(compute_biometrics_baseline_from_slice(&raw_rows, &today))
}

fn compute_biometrics_baseline_from_slice(raw_rows: &[SqlRow], today: &str) -> Value {
    let since_60d = shift_day(today, -59).unwrap_or_else(|| today.to_owned());
    let since_7d = shift_day(today, -6).unwrap_or_else(|| today.to_owned());

    let valid_rows: Vec<&SqlRow> = raw_rows
        .iter()
        .filter(|r| {
            let day = row_str(r, "day");
            day.as_str() >= since_60d.as_str()
                && day.as_str() <= today
                && has_any_biometric_value(r)
        })
        .collect();

    let latest = valid_rows.first().map(|r| format_biometrics_row(r));
    let recent_7d: Vec<&SqlRow> = valid_rows
        .iter()
        .copied()
        .filter(|r| row_str(r, "day").as_str() >= since_7d.as_str())
        .collect();
    let prior_rows: Vec<&SqlRow> = valid_rows
        .iter()
        .copied()
        .filter(|r| row_str(r, "day").as_str() < since_7d.as_str())
        .collect();
    let baseline_rows = if prior_rows.is_empty() {
        &valid_rows
    } else {
        &prior_rows
    };

    let hrv_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_f64(r, "hrv_rmssd_ms")),
        1,
    );
    let hrv_7d_n = recent_7d
        .iter()
        .filter(|r| row_opt_f64(r, "hrv_rmssd_ms").is_some())
        .count();
    let hrv_baseline_avg = mean_opt(
        baseline_rows
            .iter()
            .filter_map(|r| row_opt_f64(r, "hrv_rmssd_ms")),
        1,
    );
    let hrv_baseline_n = baseline_rows
        .iter()
        .filter(|r| row_opt_f64(r, "hrv_rmssd_ms").is_some())
        .count();
    let hrv_delta_pct = match (hrv_7d_avg, hrv_baseline_avg) {
        (Some(cur), Some(base)) if base > 0.0 => {
            Some(to_fixed_dp(((cur - base) / base) * 100.0, 1))
        }
        _ => None,
    };

    let resting_hr_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
            .filter(|&hr| (35..=110).contains(&hr))
            .map(|hr| hr as f64),
        1,
    );
    let resting_hr_7d_n = recent_7d
        .iter()
        .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
        .filter(|&hr| (35..=110).contains(&hr))
        .count();
    let resting_hr_baseline_avg = mean_opt(
        baseline_rows
            .iter()
            .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
            .filter(|&hr| (35..=110).contains(&hr))
            .map(|hr| hr as f64),
        1,
    );
    let resting_hr_baseline_n = baseline_rows
        .iter()
        .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
        .filter(|&hr| (35..=110).contains(&hr))
        .count();
    let resting_hr_rejected_n = valid_rows
        .iter()
        .filter_map(|r| row_opt_i64(r, "resting_hr_bpm"))
        .filter(|&hr| !(35..=110).contains(&hr))
        .count();
    let sleep_hours_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_f64(r, "sleep_duration_s").map(|s| s / 3600.0)),
        2,
    );
    let sleep_score_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_f64(r, "sleep_score")),
        1,
    );
    let body_battery_7d_avg = mean_opt(
        recent_7d
            .iter()
            .filter_map(|r| row_opt_f64(r, "body_battery_high")),
        1,
    );

    json!({
        "latest": latest,
        "biometrics_days_available": valid_rows.len(),
        "baseline_window_days": 60,
        "hrv_7d_n": hrv_7d_n,
        "hrv_baseline_n": hrv_baseline_n,
        "hrv_7d_avg": hrv_7d_avg,
        "hrv_baseline_avg": hrv_baseline_avg,
        "hrv_delta_pct": hrv_delta_pct,
        "resting_hr_7d_n": resting_hr_7d_n,
        "resting_hr_baseline_n": resting_hr_baseline_n,
        "resting_hr_rejected_n": resting_hr_rejected_n,
        "resting_hr_7d_avg": resting_hr_7d_avg,
        "resting_hr_baseline_avg": resting_hr_baseline_avg,
        "sleep_hours_7d_avg": sleep_hours_7d_avg,
        "sleep_score_7d_avg": sleep_score_7d_avg,
        "body_battery_7d_avg": body_battery_7d_avg,
    })
}

/// Return daily biometrics rows over the last `days` alongside readiness summary.
pub async fn get_biometrics_history(
    rt: &dyn Runtime,
    user_id: &str,
    days: i64,
) -> Result<Value, String> {
    let clamped_days = days.clamp(7, 365);
    let today = athlete_local_today(rt, user_id).await;
    let since = shift_day(&today, -(clamped_days - 1)).unwrap_or_else(|| today.clone());

    let raw_rows = rt
        .db_all(
            "SELECT * FROM daily_biometrics
             WHERE user_id = ? AND day >= ? AND day <= ?
             ORDER BY day DESC",
            &[
                SqlVal::from(user_id),
                SqlVal::from(since),
                SqlVal::from(today.as_str()),
            ],
        )
        .await?;

    let biometrics: Vec<Value> = raw_rows
        .iter()
        .filter(|r| has_any_biometric_value(r))
        .map(format_biometrics_row)
        .collect();
    let mut summary = if clamped_days >= 60 {
        compute_biometrics_baseline_from_slice(&raw_rows, &today)
    } else {
        compute_biometrics_baseline(rt, user_id).await?
    };
    if let Some(obj) = summary.as_object_mut() {
        obj.insert(
            "rows_returned".to_owned(),
            serde_json::Value::from(biometrics.len()),
        );
    }

    Ok(json!({
        "days": clamped_days,
        "summary": summary,
        "biometrics": biometrics,
    }))
}
