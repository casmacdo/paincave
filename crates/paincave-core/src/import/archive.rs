use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

use crate::fit::reader::{NormalizedFitSport, parse_fit_records};
use crate::physiology::{
    RunningMetricsOptions, RunningThresholds, compute_ride_metrics, compute_running_metrics,
    js_round, to_fixed_dp,
};
use crate::protocol::{
    HrZoneSeconds, PowerZoneSeconds, QualityFlags, RideUploadSummary, is_valid_iso_day,
};
use crate::routes::gpx::parse_gpx_route;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveSport {
    Cycling,
    Running,
    Strength,
    Mobility,
    Other,
}

impl ArchiveSport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cycling => "cycling",
            Self::Running => "running",
            Self::Strength => "strength",
            Self::Mobility => "mobility",
            Self::Other => "other",
        }
    }

    fn from_fit(s: NormalizedFitSport) -> Self {
        match s {
            NormalizedFitSport::Cycling => Self::Cycling,
            NormalizedFitSport::Running => Self::Running,
            NormalizedFitSport::Strength => Self::Strength,
            NormalizedFitSport::Mobility => Self::Mobility,
            NormalizedFitSport::Other => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveExternalProvider {
    StravaArchive,
    GarminArchive,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StravaCsvActivityRow {
    pub external_id: String,
    pub started_at: String,
    pub ride_day: String,
    pub name: String,
    pub raw_type: String,
    pub sport: ArchiveSport,
    pub sub_sport: Option<String>,
    pub duration_s: u32,
    pub elapsed_s: u32,
    pub distance_m: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub avg_power: Option<u16>,
    pub filename: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchiveBiometricsRow {
    pub day: String,
    #[serde(default)]
    pub hrv_rmssd_ms: Option<f64>,
    #[serde(default)]
    pub hrv_status: Option<String>,
    #[serde(default)]
    pub resting_hr_bpm: Option<u16>,
    #[serde(default)]
    pub sleep_duration_s: Option<u32>,
    #[serde(default)]
    pub sleep_score: Option<u16>,
    #[serde(default)]
    pub body_battery_high: Option<u16>,
    #[serde(default)]
    pub body_battery_low: Option<u16>,
    #[serde(default)]
    pub stress_avg: Option<u16>,
    #[serde(default)]
    pub steps: Option<u32>,
    #[serde(default)]
    pub weight_kg: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchiveLapSummary {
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
pub struct NormalizedArchiveBatchItem {
    pub summary: RideUploadSummary,
    pub sport: ArchiveSport,
    pub sub_sport: Option<String>,
    pub external_provider: ArchiveExternalProvider,
    pub external_id: String,
    pub distance_m: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub gap_s_per_km: Option<f64>,
    pub pa_hr_decoupling: Option<f64>,
    pub threshold_pace_snapshot: Option<f64>,
    pub laps: Vec<ArchiveLapSummary>,
}

pub fn map_archive_sport_name(raw_type: &str) -> (ArchiveSport, Option<String>) {
    let s = raw_type
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
        .to_lowercase();
    if s.contains("run") || s.contains("jog") {
        let sub = if s.contains("trail") {
            "trail"
        } else if s.contains("treadmill") {
            "treadmill"
        } else if s.contains("virtual") {
            "virtual_activity"
        } else {
            "road"
        };
        return (ArchiveSport::Running, Some(sub.to_string()));
    }
    if s.contains("ride") || s.contains("cycl") || s.contains("bik") || s.contains("velomobile") {
        let sub = if s.contains("virtual") {
            "virtual_activity"
        } else if s.contains("mountain") || s.contains("mtb") {
            "mountain"
        } else if s.contains("gravel") {
            "gravel"
        } else {
            "road"
        };
        return (ArchiveSport::Cycling, Some(sub.to_string()));
    }
    if s.contains("weight")
        || s.contains("strength")
        || s.contains("crossfit")
        || s.contains("workout")
    {
        return (
            ArchiveSport::Strength,
            Some("strength_training".to_string()),
        );
    }
    if s.contains("yoga")
        || s.contains("pilates")
        || s.contains("stretch")
        || s.contains("mobility")
    {
        return (ArchiveSport::Mobility, Some("mobility".to_string()));
    }
    let sub = if s.is_empty() { None } else { Some(s) };
    (ArchiveSport::Other, sub)
}

/// RFC 4180 compliant CSV parser supporting BOM, quoted commas, `""`, and CRLF.
pub fn parse_csv_rows(csv_text: &str) -> Vec<Vec<String>> {
    let text = csv_text.strip_prefix('\u{FEFF}').unwrap_or(csv_text);
    let chars: Vec<char> = text.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        if in_quotes {
            if ch == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    field.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else {
                field.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            row.push(std::mem::take(&mut field));
        } else if ch == '\r' {
            if chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if ch == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(ch);
        }
        i += 1;
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn parse_optional_num(raw: Option<&str>) -> Option<f64> {
    let cleaned = raw?.trim().replace(',', "");
    if cleaned.is_empty() {
        return None;
    }
    let n: f64 = cleaned.parse().ok()?;
    n.is_finite().then_some(n)
}

fn parse_strava_date_iso(raw: Option<&str>, fallback_now: DateTime<Utc>) -> String {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return fallback_now.to_rfc3339_opts(SecondsFormat::Millis, true);
    };
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return dt
            .with_timezone(&Utc)
            .to_rfc3339_opts(SecondsFormat::Millis, true);
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(s) {
        return dt
            .with_timezone(&Utc)
            .to_rfc3339_opts(SecondsFormat::Millis, true);
    }
    for fmt in [
        "%b %e, %Y, %I:%M:%S %p",
        "%b %e, %Y %I:%M:%S %p",
        "%b %e, %Y, %H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d",
    ] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            return DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc)
                .to_rfc3339_opts(SecondsFormat::Millis, true);
        }
    }
    if let Ok(nd) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
        && let Some(ndt) = nd.and_hms_opt(0, 0, 0)
    {
        return DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc)
            .to_rfc3339_opts(SecondsFormat::Millis, true);
    }
    fallback_now.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn parse_strava_activities_csv(csv_text: &str) -> Vec<StravaCsvActivityRow> {
    parse_strava_activities_csv_with_now(csv_text, Utc::now())
}

pub fn parse_strava_activities_csv_with_now(
    csv_text: &str,
    fallback_now: DateTime<Utc>,
) -> Vec<StravaCsvActivityRow> {
    let rows = parse_csv_rows(csv_text);
    if rows.len() < 2 {
        return Vec::new();
    }

    let header: Vec<String> = rows[0]
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let col_idx = |candidates: &[&str]| -> Option<usize> {
        for c in candidates {
            if let Some(pos) = header.iter().position(|h| h == c) {
                return Some(pos);
            }
        }
        None
    };

    let i_id = col_idx(&["activity id"]);
    let i_date = col_idx(&["activity date"]);
    let i_name = col_idx(&["activity name"]);
    let i_type = col_idx(&["activity type"]);
    let i_desc = col_idx(&["activity description"]);
    let i_elapsed = col_idx(&["elapsed time"]);
    let i_moving = col_idx(&["moving time"]);
    let i_dist = col_idx(&["distance"]);
    let i_elev = col_idx(&["elevation gain"]);
    let i_avg_hr = col_idx(&["average heart rate"]);
    let i_max_hr = col_idx(&["max heart rate"]);
    let i_avg_watts = col_idx(&["average watts"]);
    let i_file = col_idx(&["filename"]);

    let mut out = Vec::new();
    for cols in &rows[1..] {
        let cell = |idx: Option<usize>| -> Option<&str> {
            idx.and_then(|i| cols.get(i)).map(String::as_str)
        };
        let id = cell(i_id).map(str::trim).unwrap_or("");
        if id.is_empty() {
            continue;
        }
        let started_at = parse_strava_date_iso(cell(i_date), fallback_now);
        let ride_day = started_at.chars().take(10).collect::<String>();
        let raw_type = cell(i_type)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Other")
            .to_string();
        let (sport, sub_sport) = map_archive_sport_name(&raw_type);
        let elapsed_s =
            js_round(parse_optional_num(cell(i_elapsed)).unwrap_or(0.0)).max(0.0) as u32;
        let moving_s = js_round(parse_optional_num(cell(i_moving)).unwrap_or(f64::from(elapsed_s)))
            .max(0.0) as u32;

        let raw_dist = parse_optional_num(cell(i_dist));
        let distance_m = raw_dist.filter(|&d| d > 0.0).map(|d| {
            if d < 400.0 {
                to_fixed_dp(d * 1000.0, 1)
            } else {
                to_fixed_dp(d, 1)
            }
        });

        let filename = cell(i_file)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let name = cell(i_name)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| format!("{raw_type} {ride_day}"), str::to_string);

        out.push(StravaCsvActivityRow {
            external_id: id.to_string(),
            started_at,
            ride_day,
            name,
            raw_type,
            sport,
            sub_sport,
            duration_s: if moving_s > 0 { moving_s } else { elapsed_s },
            elapsed_s: if elapsed_s > 0 { elapsed_s } else { moving_s },
            distance_m,
            elevation_gain_m: parse_optional_num(cell(i_elev)),
            avg_hr: parse_optional_num(cell(i_avg_hr)).map(|v| js_round(v).max(0.0) as u16),
            max_hr: parse_optional_num(cell(i_max_hr)).map(|v| js_round(v).max(0.0) as u16),
            avg_power: parse_optional_num(cell(i_avg_watts)).map(|v| js_round(v).max(0.0) as u16),
            filename,
            description: cell(i_desc).map(str::trim).unwrap_or("").to_string(),
        });
    }

    out
}

pub fn parse_garmin_wellness_export_json(payload: &serde_json::Value) -> Vec<ArchiveBiometricsRow> {
    let items: Vec<&serde_json::Value> = match payload {
        serde_json::Value::Array(arr) => arr.iter().collect(),
        serde_json::Value::Object(_) => vec![payload],
        _ => return Vec::new(),
    };

    let mut out = Vec::new();
    let num = |obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]| -> Option<f64> {
        for k in keys {
            if let Some(v) = obj.get(*k).and_then(|x| x.as_f64())
                && v.is_finite()
            {
                return Some(v);
            }
        }
        None
    };
    let text =
        |obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]| -> Option<String> {
            for k in keys {
                if let Some(v) = obj.get(*k).and_then(|x| x.as_str()) {
                    let t = v.trim();
                    if !t.is_empty() {
                        return Some(t.to_string());
                    }
                }
            }
            None
        };

    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(day) = text(obj, &["calendarDate", "date", "day"]) else {
            continue;
        };
        if !is_valid_iso_day(&day) {
            continue;
        }
        let sleep_score_overall = obj
            .get("sleepScores")
            .and_then(|s| s.get("overallScore"))
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite());
        let weight_grams = num(obj, &["weight", "weightInGrams"]);

        out.push(ArchiveBiometricsRow {
            day,
            hrv_rmssd_ms: num(obj, &["lastNightAvg", "hrvRmssdMs", "weeklyAvg"]),
            hrv_status: text(obj, &["status", "hrvStatus"]),
            resting_hr_bpm: num(
                obj,
                &["restingHeartRate", "restingHeartRateInBeatsPerMinute"],
            )
            .map(|v| js_round(v).max(0.0) as u16),
            sleep_duration_s: num(obj, &["sleepTimeSeconds", "durationInSeconds"])
                .map(|v| js_round(v).max(0.0) as u32),
            sleep_score: sleep_score_overall
                .or_else(|| num(obj, &["sleepScore"]))
                .map(|v| js_round(v).max(0.0) as u16),
            body_battery_high: num(obj, &["bodyBatteryHighestValue", "highestBodyBattery"])
                .map(|v| js_round(v).max(0.0) as u16),
            body_battery_low: num(obj, &["bodyBatteryLowestValue", "lowestBodyBattery"])
                .map(|v| js_round(v).max(0.0) as u16),
            stress_avg: num(obj, &["averageStressLevel"]).map(|v| js_round(v).max(0.0) as u16),
            steps: num(obj, &["totalSteps", "steps"]).map(|v| js_round(v).max(0.0) as u32),
            weight_kg: weight_grams.map(|w| {
                if w > 400.0 {
                    to_fixed_dp(w / 1000.0, 2)
                } else {
                    to_fixed_dp(w, 2)
                }
            }),
        });
    }

    out
}

pub struct ArchiveActivityParams<'a> {
    pub ride_uuid: String,
    pub external_provider: ArchiveExternalProvider,
    pub external_id: String,
    pub name: String,
    pub started_at: String,
    pub sport: ArchiveSport,
    pub sub_sport: Option<String>,
    pub duration_s: Option<u32>,
    pub elapsed_s: Option<u32>,
    pub distance_m: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub avg_power: Option<u16>,
    pub notes: Option<String>,
    pub ftp_watts: Option<u16>,
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub weight_kg: Option<f64>,
    pub fit_bytes: Option<&'a [u8]>,
    pub gpx_xml: Option<&'a str>,
}

pub fn build_archive_activity_item(
    params: ArchiveActivityParams<'_>,
) -> Result<NormalizedArchiveBatchItem, String> {
    let ftp = params.ftp_watts.unwrap_or(250);
    let mut sport = params.sport;
    let mut sub_sport = params.sub_sport;
    let mut started_at = params.started_at;
    let mut distance_m = params.distance_m;
    let mut elevation_gain_m = params.elevation_gain_m;
    let mut elevation_loss_m: Option<f64> = None;
    let mut avg_pace_s_per_km: Option<f64> = None;
    let mut gap_s_per_km: Option<f64> = None;
    let mut pa_hr_decoupling: Option<f64> = None;
    let mut laps: Vec<ArchiveLapSummary> = Vec::new();

    let base_duration = params.duration_s.unwrap_or(0);
    let base_elapsed = params.elapsed_s.unwrap_or(base_duration).max(base_duration);

    let trimmed_name: String = params.name.chars().take(200).collect();
    let final_name = if trimmed_name.is_empty() {
        "Archived Activity".to_string()
    } else {
        trimmed_name
    };

    let mut summary = RideUploadSummary {
        ride_uuid: params.ride_uuid,
        name: final_name,
        source: "external_sync".to_string(),
        workout_id: None,
        planned_session_id: None,
        started_at: started_at.clone(),
        ride_day: started_at.chars().take(10).collect(),
        duration_s: base_duration,
        elapsed_s: base_elapsed,
        work_kj: match params.avg_power {
            Some(p) if base_duration > 0 => {
                to_fixed_dp((f64::from(p) * f64::from(base_duration)) / 1000.0, 1)
            }
            _ => 0.0,
        },
        distance_m: None,
        elevation_gain_m: None,
        elevation_loss_m: None,
        avg_power: params.avg_power,
        np_watts: None,
        intensity_factor: None,
        tss: to_fixed_dp((f64::from(base_duration) / 3600.0) * 50.0, 1),
        variability_index: None,
        avg_hr: params.avg_hr,
        max_hr: params.max_hr,
        efficiency_factor: None,
        pw_hr_decoupling: None,
        hrr_60s: None,
        time_gt_90_hrmax_s: 0,
        avg_cadence: None,
        compliance_pct: None,
        power_zones: PowerZoneSeconds::default(),
        hr_zones: HrZoneSeconds::default(),
        quality_flags: QualityFlags::default(),
        ftp_snapshot: ftp,
        lthr_snapshot: params.lthr_bpm,
        hrmax_snapshot: params.hrmax_bpm,
        weight_kg_snapshot: params.weight_kg,
        rpe: None,
        feel: None,
        notes: params
            .notes
            .unwrap_or_default()
            .chars()
            .take(2000)
            .collect(),
        upload_strava: None,
        intervals: Vec::new(),
        peaks: Vec::new(),
    };

    if let Some(fit_bytes) = params.fit_bytes
        && fit_bytes.len() >= 14
    {
        let parsed_fit = parse_fit_records(fit_bytes)?;
        if let Some(iso) = parsed_fit.start_time_iso {
            started_at = iso;
            summary.started_at = started_at.clone();
            summary.ride_day = started_at.chars().take(10).collect();
        }
        if parsed_fit.sport != NormalizedFitSport::Other {
            sport = ArchiveSport::from_fit(parsed_fit.sport);
        }
        if let Some(ss) = parsed_fit.sub_sport_name {
            sub_sport = Some(ss);
        }

        if sport == ArchiveSport::Running {
            let rm = compute_running_metrics(
                &parsed_fit.samples,
                &RunningThresholds {
                    threshold_pace_s_per_km: params.threshold_pace_s_per_km,
                    lthr_bpm: params.lthr_bpm,
                    hrmax_bpm: params.hrmax_bpm,
                    hrrest_bpm: None,
                },
                &RunningMetricsOptions {
                    session_distance_m: parsed_fit.total_distance_m.or(distance_m),
                    session_duration_s: parsed_fit.total_timer_time_s.or(Some(base_duration)),
                    session_elapsed_s: parsed_fit.total_elapsed_time_s.or(Some(base_elapsed)),
                    session_ascent_m: parsed_fit.total_ascent_m.or(elevation_gain_m),
                    session_descent_m: parsed_fit.total_descent_m,
                    fit_laps: Some(&parsed_fit.laps),
                },
            );
            distance_m = Some(rm.distance_m);
            elevation_gain_m = Some(rm.elevation_gain_m);
            elevation_loss_m = Some(rm.elevation_loss_m);
            avg_pace_s_per_km = rm.avg_pace_s_per_km;
            gap_s_per_km = rm.gap_s_per_km;
            pa_hr_decoupling = rm.pa_hr_decoupling;
            laps = rm
                .laps
                .into_iter()
                .map(|l| ArchiveLapSummary {
                    lap_index: l.lap_index,
                    duration_s: l.duration_s,
                    distance_m: l.distance_m,
                    avg_pace_s_per_km: l.avg_pace_s_per_km,
                    gap_s_per_km: l.gap_s_per_km,
                    avg_power: l.avg_power,
                    avg_hr: l.avg_hr,
                    max_hr: l.max_hr,
                    avg_cadence: l.avg_cadence,
                    elevation_gain_m: l.elevation_gain_m,
                    elevation_loss_m: l.elevation_loss_m,
                })
                .collect();
            summary.duration_s = rm.duration_s;
            summary.elapsed_s = rm.elapsed_s;
            summary.tss = rm.tss;
            summary.avg_hr = rm.avg_hr.or(summary.avg_hr);
            summary.max_hr = rm.max_hr.or(summary.max_hr);
            summary.avg_cadence = rm.avg_cadence_spm;
            summary.hr_zones = rm.hr_zones;
        } else if sport == ArchiveSport::Cycling && !parsed_fit.samples.is_empty() {
            let cm = compute_ride_metrics(
                &parsed_fit.samples,
                ftp,
                params.lthr_bpm,
                params.hrmax_bpm,
                params.weight_kg,
                None,
            );
            distance_m = parsed_fit.total_distance_m.or(distance_m);
            elevation_gain_m = parsed_fit.total_ascent_m.or(elevation_gain_m);
            elevation_loss_m = parsed_fit.total_descent_m;
            laps = parsed_fit
                .laps
                .into_iter()
                .map(|l| ArchiveLapSummary {
                    lap_index: l.lap_index,
                    duration_s: l.duration_s,
                    distance_m: l.distance_m,
                    avg_pace_s_per_km: l.avg_pace_s_per_km,
                    gap_s_per_km: None,
                    avg_power: l.avg_power,
                    avg_hr: l.avg_hr,
                    max_hr: l.max_hr,
                    avg_cadence: l.avg_cadence,
                    elevation_gain_m: l.elevation_gain_m,
                    elevation_loss_m: l.elevation_loss_m,
                })
                .collect();
            summary.duration_s = cm.duration_s;
            summary.elapsed_s = cm.elapsed_s;
            summary.work_kj = cm.work_kj;
            summary.avg_power = cm.avg_power;
            summary.np_watts = cm.np_watts;
            summary.intensity_factor = cm.intensity_factor;
            summary.tss = cm.tss;
            summary.variability_index = cm.variability_index;
            summary.avg_hr = cm.avg_hr;
            summary.max_hr = cm.max_hr;
            summary.efficiency_factor = cm.efficiency_factor;
            summary.pw_hr_decoupling = cm.pw_hr_decoupling;
            summary.hrr_60s = cm.hrr_60s;
            summary.time_gt_90_hrmax_s = cm.time_gt_90_hrmax_s;
            summary.avg_cadence = cm.avg_cadence;
            summary.power_zones = cm.power_zones;
            summary.hr_zones = cm.hr_zones;
            summary.quality_flags = cm.quality_flags;
            summary.peaks = cm.peaks;
        }
    } else if let Some(gpx_xml) = params.gpx_xml
        && let Ok(route) = parse_gpx_route(gpx_xml, &summary.name)
    {
        distance_m = Some(route.distance_m);
        elevation_gain_m = Some(route.total_ascent_m);
    }

    if sport == ArchiveSport::Running
        && avg_pace_s_per_km.is_none()
        && let Some(dist) = distance_m.filter(|&d| d > 50.0)
        && summary.duration_s > 0
    {
        avg_pace_s_per_km = Some(to_fixed_dp(
            (f64::from(summary.duration_s) / dist) * 1000.0,
            1,
        ));
    }

    Ok(NormalizedArchiveBatchItem {
        summary,
        sport,
        sub_sport,
        external_provider: params.external_provider,
        external_id: params.external_id,
        distance_m,
        elevation_gain_m,
        elevation_loss_m,
        avg_pace_s_per_km,
        gap_s_per_km,
        pa_hr_decoupling,
        threshold_pace_snapshot: params.threshold_pace_s_per_km,
        laps,
    })
}
