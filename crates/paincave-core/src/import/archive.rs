use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

use crate::fit::reader::{NormalizedFitSport, parse_fit_records};
use crate::physiology::{
    RunningMetricsOptions, RunningThresholds, RunningTssMethod, compute_ride_metrics,
    compute_running_metrics, js_round, to_fixed_dp,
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
    /// Provenance of `summary.tss` (`power`, `pace`, `hr`, `duration_fallback`).
    #[serde(default)]
    pub tss_source: Option<String>,
}

pub fn map_archive_sport_name(raw_type: &str) -> (ArchiveSport, Option<String>) {
    let s = raw_type
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
        .to_lowercase();
    if s.contains("run") || s.contains("jog") || s.contains("course") {
        let sub = if s.contains("trail") || s.contains("sentier") {
            "trail"
        } else if s.contains("treadmill") || s.contains("tapis") {
            "treadmill"
        } else if s.contains("virtual") || s.contains("virtuel") {
            "virtual_activity"
        } else {
            "road"
        };
        return (ArchiveSport::Running, Some(sub.to_string()));
    }
    if s.contains("ride")
        || s.contains("cycl")
        || s.contains("bik")
        || s.contains("velomobile")
        || s.contains("vélo")
        || s.contains("velo")
    {
        let sub = if s.contains("virtual") || s.contains("virtuel") {
            "virtual_activity"
        } else if s.contains("mountain") || s.contains("mtb") || s.contains("vtt") {
            "mountain"
        } else if s.contains("gravel") || s.contains("gravier") {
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
        || s.contains("musculation")
        || s.contains("poids")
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
        || s.contains("mobilit")
        || s.contains("étirement")
        || s.contains("etirement")
    {
        return (ArchiveSport::Mobility, Some("mobility".to_string()));
    }
    let sub = if s.is_empty() { None } else { Some(s) };
    (ArchiveSport::Other, sub)
}

/// RFC 4180 compliant CSV parser supporting BOM, quoted commas, `""`, and CRLF.
pub fn parse_csv_rows(csv_text: &str) -> Vec<Vec<String>> {
    let text = csv_text.strip_prefix('\u{FEFF}').unwrap_or(csv_text);
    let mut chars = text.chars().peekable();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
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
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if ch == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(ch);
        }
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn parse_optional_num(raw: Option<&str>) -> Option<f64> {
    let s = raw?.trim();
    if s.is_empty() {
        return None;
    }
    let cleaned = if s.contains(',') && !s.contains('.') {
        let comma_count = s.chars().filter(|&c| c == ',').count();
        let after_comma = s.rsplit_once(',').map_or("", |(_, tail)| tail);
        if comma_count == 1
            && (1..=2).contains(&after_comma.len())
            && after_comma.chars().all(|c| c.is_ascii_digit())
        {
            s.replace(',', ".")
        } else {
            s.replace(',', "")
        }
    } else {
        s.replace(',', "")
    };
    let n: f64 = cleaned.parse().ok()?;
    n.is_finite().then_some(n)
}

const MONTH_NAMES: &[(&[&str], &str)] = &[
    (
        &[
            "jan", "janv", "janvier", "enero", "ene", "januar", "janeiro", "gennaio", "gen",
        ],
        "Jan",
    ),
    (
        &[
            "feb",
            "février",
            "fevrier",
            "févr",
            "fevr",
            "febrero",
            "februar",
            "fevereiro",
            "fev",
            "febbraio",
        ],
        "Feb",
    ),
    (
        &[
            "mar", "mars", "mär", "märz", "maerz", "mrz", "marzo", "março", "marco",
        ],
        "Mar",
    ),
    (
        &["apr", "avr", "avril", "abr", "abril", "april", "aprile"],
        "Apr",
    ),
    (&["may", "mai", "mayo", "maio", "maggio", "mag"], "May"),
    (
        &["jun", "juin", "junio", "juni", "junho", "giugno", "giu"],
        "Jun",
    ),
    (
        &[
            "jul", "juil", "juillet", "julio", "juli", "julho", "luglio", "lug",
        ],
        "Jul",
    ),
    (&["aug", "août", "aout", "agosto", "ago", "august"], "Aug"),
    (
        &[
            "sep",
            "sept",
            "septembre",
            "septiembre",
            "september",
            "setembro",
            "set",
            "settembre",
        ],
        "Sep",
    ),
    (
        &[
            "oct", "octobre", "octubre", "oktober", "okt", "outubro", "ott", "ottobre",
        ],
        "Oct",
    ),
    (
        &["nov", "novembre", "noviembre", "november", "novembro"],
        "Nov",
    ),
    (
        &[
            "dec",
            "déc",
            "décembre",
            "decembre",
            "diciembre",
            "dic",
            "dezember",
            "dez",
            "dezembro",
            "dicembre",
        ],
        "Dec",
    ),
];

const DATE_CONNECTOR_WORDS: &[&str] =
    &["à", "a", "um", "às", "las", "alle", "at", "de", "del", "o"];

/// Rewrites localized month names to English abbreviations and drops connector words/commas.
fn normalize_localized_date(s: &str) -> String {
    let lowered = s
        .to_lowercase()
        .replace("a. m.", "am")
        .replace("p. m.", "pm")
        .replace("a.m.", "am")
        .replace("p.m.", "pm");
    lowered
        .replace(',', " ")
        .split_whitespace()
        .filter_map(|tok| {
            let tok = tok.trim_end_matches('.');
            if DATE_CONNECTOR_WORDS.contains(&tok) {
                return None;
            }
            let month = MONTH_NAMES
                .iter()
                .find(|(names, _)| names.contains(&tok))
                .map(|(_, abbr)| (*abbr).to_owned());
            Some(month.unwrap_or_else(|| tok.to_owned()))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn naive_to_iso(ndt: NaiveDateTime) -> String {
    DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc)
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse_naive_with(s: &str, datetime_fmts: &[&str], date_fmts: &[&str]) -> Option<String> {
    for fmt in datetime_fmts {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(naive_to_iso(ndt));
        }
    }
    for fmt in date_fmts {
        if let Ok(nd) = chrono::NaiveDate::parse_from_str(s, fmt)
            && let Some(ndt) = nd.and_hms_opt(0, 0, 0)
        {
            return Some(naive_to_iso(ndt));
        }
    }
    None
}

/// Parses a Strava CSV date cell as UTC; `None` when empty or in an unrecognized format.
fn parse_strava_date_iso(raw: Option<&str>) -> Option<String> {
    let s = raw.map(str::trim).filter(|s| !s.is_empty())?;
    if let Ok(dt) = DateTime::parse_from_rfc3339(s).or_else(|_| DateTime::parse_from_rfc2822(s)) {
        return Some(
            dt.with_timezone(&Utc)
                .to_rfc3339_opts(SecondsFormat::Millis, true),
        );
    }
    if let Some(iso) = parse_naive_with(
        s,
        &[
            "%Y-%m-%d %H:%M:%S%.f",
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%d %H:%M",
            "%Y-%m-%dT%H:%M",
            "%Y/%m/%d %H:%M:%S",
            "%Y/%m/%d %H:%M",
            "%d.%m.%Y %H:%M:%S",
            "%d.%m.%Y %H:%M",
        ],
        &["%Y-%m-%d", "%Y/%m/%d", "%d.%m.%Y"],
    ) {
        return Some(iso);
    }
    if let Some(iso) = parse_slash_date(s) {
        return Some(iso);
    }
    parse_naive_with(
        &normalize_localized_date(s),
        &[
            "%b %d %Y %I:%M:%S %p",
            "%b %d %Y %I:%M %p",
            "%b %d %Y %H:%M:%S",
            "%b %d %Y %H:%M",
            "%d %b %Y %I:%M:%S %p",
            "%d %b %Y %I:%M %p",
            "%d %b %Y %H:%M:%S",
            "%d %b %Y %H:%M",
        ],
        &["%b %d %Y", "%d %b %Y"],
    )
}

/// Slash dates are only accepted when day/month order is unambiguous.
fn parse_slash_date(s: &str) -> Option<String> {
    let date_part = s.split_whitespace().next()?;
    let mut parts = date_part.split('/');
    let first: u32 = parts.next()?.parse().ok()?;
    let second: u32 = parts.next()?.parse().ok()?;
    let (dt_fmts, date_fmts): (&[&str], &[&str]) = if first > 12 && second <= 12 {
        (&["%d/%m/%Y %H:%M:%S", "%d/%m/%Y %H:%M"], &["%d/%m/%Y"])
    } else if second > 12 && first <= 12 {
        (&["%m/%d/%Y %H:%M:%S", "%m/%d/%Y %H:%M"], &["%m/%d/%Y"])
    } else {
        return None;
    };
    parse_naive_with(s, dt_fmts, date_fmts)
}

/// Row that was skipped because its date could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StravaCsvRowError {
    /// 1-based CSV line index (header is line 1).
    pub row_number: usize,
    pub external_id: String,
    pub raw_date: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StravaCsvParseResult {
    pub rows: Vec<StravaCsvActivityRow>,
    pub errors: Vec<StravaCsvRowError>,
}

pub fn parse_strava_activities_csv(csv_text: &str) -> Vec<StravaCsvActivityRow> {
    parse_strava_activities_csv_checked(csv_text).rows
}

/// Rows with a missing/unparseable date are skipped (never defaulted to "now"); `_fallback_now` is ignored.
pub fn parse_strava_activities_csv_with_now(
    csv_text: &str,
    _fallback_now: DateTime<Utc>,
) -> Vec<StravaCsvActivityRow> {
    parse_strava_activities_csv_checked(csv_text).rows
}

/// Parses a Strava `activities.csv`, reporting rows skipped due to unparseable dates.
pub fn parse_strava_activities_csv_checked(csv_text: &str) -> StravaCsvParseResult {
    let rows = parse_csv_rows(csv_text);
    if rows.len() < 2 {
        return StravaCsvParseResult::default();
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
    // Strava exports duplicate "Elapsed Time"/"Distance" columns; the later ones hold raw seconds/meters.
    let all_idx = |name: &str| -> Vec<usize> {
        header
            .iter()
            .enumerate()
            .filter_map(|(i, h)| (h == name).then_some(i))
            .collect()
    };
    let elapsed_cols = all_idx("elapsed time");
    let dist_cols = all_idx("distance");
    let i_moving = col_idx(&["moving time"]);
    let i_elev = col_idx(&["elevation gain"]);
    let i_avg_hr = col_idx(&["average heart rate"]);
    let i_max_hr = col_idx(&["max heart rate"]);
    let i_avg_watts = col_idx(&["average watts"]);
    let i_file = col_idx(&["filename"]);

    let mut out = Vec::new();
    let mut errors = Vec::new();
    for (row_offset, cols) in rows[1..].iter().enumerate() {
        let cell = |idx: Option<usize>| -> Option<&str> {
            idx.and_then(|i| cols.get(i)).map(String::as_str)
        };
        let id = cell(i_id).map(str::trim).unwrap_or("");
        if id.is_empty() {
            continue;
        }
        let Some(started_at) = parse_strava_date_iso(cell(i_date)) else {
            errors.push(StravaCsvRowError {
                row_number: row_offset + 2,
                external_id: id.to_string(),
                raw_date: cell(i_date).map(str::trim).unwrap_or("").to_string(),
            });
            continue;
        };
        let ride_day = started_at.chars().take(10).collect::<String>();
        let raw_type = cell(i_type)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Other")
            .to_string();
        let (sport, sub_sport) = map_archive_sport_name(&raw_type);
        let elapsed_raw = elapsed_cols
            .iter()
            .rev()
            .find_map(|&i| parse_optional_num(cols.get(i).map(String::as_str)));
        let elapsed_s = js_round(elapsed_raw.unwrap_or(0.0)).max(0.0) as u32;
        let moving_s = js_round(parse_optional_num(cell(i_moving)).unwrap_or(f64::from(elapsed_s)))
            .max(0.0) as u32;

        let cell_num = |i: usize| parse_optional_num(cols.get(i).map(String::as_str));
        let distance_m = match dist_cols.as_slice() {
            [] => None,
            [only] => cell_num(*only).filter(|&d| d > 0.0).map(|d| {
                if d < 400.0 {
                    to_fixed_dp(d * 1000.0, 1)
                } else {
                    to_fixed_dp(d, 1)
                }
            }),
            [first, .., last] => cell_num(*last)
                .filter(|&d| d > 0.0)
                .map(|d| to_fixed_dp(d, 1))
                .or_else(|| {
                    // Display column: kilometers for short values, meters otherwise.
                    cell_num(*first).filter(|&d| d > 0.0).map(|d| {
                        if d < 400.0 {
                            to_fixed_dp(d * 1000.0, 1)
                        } else {
                            to_fixed_dp(d, 1)
                        }
                    })
                }),
        };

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
            elevation_gain_m: parse_optional_num(cell(i_elev)).filter(|&v| v >= 0.0),
            avg_hr: parse_optional_num(cell(i_avg_hr))
                .filter(|&v| v > 0.0)
                .map(|v| js_round(v) as u16),
            max_hr: parse_optional_num(cell(i_max_hr))
                .filter(|&v| v > 0.0)
                .map(|v| js_round(v) as u16),
            avg_power: parse_optional_num(cell(i_avg_watts))
                .filter(|&v| v > 0.0)
                .map(|v| js_round(v) as u16),
            filename,
            description: cell(i_desc).map(str::trim).unwrap_or("").to_string(),
        });
    }

    StravaCsvParseResult { rows: out, errors }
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
            hrv_rmssd_ms: num(obj, &["lastNightAvg", "hrvRmssdMs", "weeklyAvg"])
                .filter(|&v| v > 0.0),
            hrv_status: text(obj, &["status", "hrvStatus"]),
            resting_hr_bpm: num(
                obj,
                &["restingHeartRate", "restingHeartRateInBeatsPerMinute"],
            )
            .filter(|&v| v > 0.0)
            .map(|v| js_round(v) as u16),
            sleep_duration_s: num(obj, &["sleepTimeSeconds", "durationInSeconds"])
                .filter(|&v| v > 0.0)
                .map(|v| js_round(v) as u32),
            sleep_score: sleep_score_overall
                .or_else(|| num(obj, &["sleepScore"]))
                .filter(|&v| v > 0.0)
                .map(|v| js_round(v) as u16),
            body_battery_high: num(obj, &["bodyBatteryHighestValue", "highestBodyBattery"])
                .filter(|&v| (0.0..=100.0).contains(&v))
                .map(|v| js_round(v) as u16),
            body_battery_low: num(obj, &["bodyBatteryLowestValue", "lowestBodyBattery"])
                .filter(|&v| (0.0..=100.0).contains(&v))
                .map(|v| js_round(v) as u16),
            stress_avg: num(obj, &["averageStressLevel"])
                .filter(|&v| (1.0..=100.0).contains(&v))
                .map(|v| js_round(v) as u16),
            steps: num(obj, &["totalSteps", "steps"])
                .filter(|&v| v >= 0.0)
                .map(|v| js_round(v) as u32),
            weight_kg: weight_grams.filter(|&w| w > 0.0).map(|w| {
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
    if !is_valid_iso_day(params.started_at.get(0..10).unwrap_or("")) {
        return Err(format!("Invalid started_at: {}", params.started_at));
    }
    let ftp = params.ftp_watts.unwrap_or(250);
    let mut tss_source = "duration_fallback";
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
            tss_source = match rm.tss_method {
                RunningTssMethod::Rtss => "pace",
                RunningTssMethod::Hrtss => "hr",
                RunningTssMethod::Duration => "duration_fallback",
            };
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
            tss_source = if cm.intensity_factor.is_some() {
                "power"
            } else if hr_tss_applies(&parsed_fit.samples, params.lthr_bpm, params.hrmax_bpm) {
                "hr"
            } else {
                "duration_fallback"
            };
            summary.variability_index = cm.variability_index;
            summary.avg_hr = cm.avg_hr.or(summary.avg_hr);
            summary.max_hr = cm.max_hr.or(summary.max_hr);
            summary.efficiency_factor = cm.efficiency_factor;
            summary.pw_hr_decoupling = cm.pw_hr_decoupling;
            summary.hrr_60s = cm.hrr_60s;
            summary.time_gt_90_hrmax_s = cm.time_gt_90_hrmax_s;
            summary.avg_cadence = cm.avg_cadence;
            summary.power_zones = cm.power_zones;
            summary.hr_zones = cm.hr_zones;
            summary.quality_flags = cm.quality_flags;
            summary.peaks = cm.peaks;
        } else if sport != ArchiveSport::Cycling && !parsed_fit.samples.is_empty() {
            // Strength/mobility/other: no power model, so use HR (when thresholds allow) or duration.
            let cm = compute_ride_metrics(
                &parsed_fit.samples,
                0,
                params.lthr_bpm,
                params.hrmax_bpm,
                None,
                None,
            );
            distance_m = parsed_fit.total_distance_m.or(distance_m);
            elevation_gain_m = parsed_fit.total_ascent_m.or(elevation_gain_m);
            elevation_loss_m = parsed_fit.total_descent_m;
            let duration_s = parsed_fit
                .total_timer_time_s
                .filter(|&t| t > 0)
                .unwrap_or(cm.duration_s);
            summary.duration_s = duration_s;
            summary.elapsed_s = parsed_fit
                .total_elapsed_time_s
                .unwrap_or(cm.elapsed_s)
                .max(duration_s);
            summary.avg_hr = cm.avg_hr.or(summary.avg_hr);
            summary.max_hr = cm.max_hr.or(summary.max_hr);
            summary.hr_zones = cm.hr_zones;
            summary.time_gt_90_hrmax_s = cm.time_gt_90_hrmax_s;
            summary.avg_cadence = cm.avg_cadence;
            summary.quality_flags = cm.quality_flags;
            summary.tss = cm.tss;
            if hr_tss_applies(&parsed_fit.samples, params.lthr_bpm, params.hrmax_bpm) {
                tss_source = "hr";
            }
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
        tss_source: Some(tss_source.to_owned()),
    })
}

/// Mirrors the HR-TSS branch of `compute_ride_metrics` (>= 70% HR coverage and an LTHR/HRmax).
fn hr_tss_applies(
    samples: &[crate::protocol::TelemetrySample],
    lthr_bpm: Option<u16>,
    hrmax_bpm: Option<u16>,
) -> bool {
    if samples.is_empty() || crate::physiology::effective_lthr_bpm(lthr_bpm, hrmax_bpm).is_none() {
        return false;
    }
    let with_hr = samples
        .iter()
        .filter(|s| s.hr_bpm.is_some_and(|h| h > 0))
        .count();
    (with_hr as f64) / (samples.len() as f64) >= 0.70
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::encode_cycling_fit;
    use crate::protocol::TelemetrySample;

    const HEADER: &str = "Activity ID,Activity Date,Activity Name,Activity Type,Activity Description,Elapsed Time,Distance,Max Heart Rate,Filename,Elapsed Time,Moving Time,Distance,Elevation Gain\n";

    #[test]
    fn parses_localized_and_iso_dates_without_defaulting_to_now() {
        let cases = [
            ("May 12, 2026, 7:30:00 AM", "2026-05-12T07:30:00.000Z"),
            ("12 mai 2026 à 07:30:00", "2026-05-12T07:30:00.000Z"),
            ("12 de mayo de 2026 7:30:00", "2026-05-12T07:30:00.000Z"),
            ("12. März 2026, 19:05", "2026-03-12T19:05:00.000Z"),
            ("2026-05-12T07:30:00", "2026-05-12T07:30:00.000Z"),
            ("2026/05/12 07:30", "2026-05-12T07:30:00.000Z"),
            ("25/12/2025 06:00:00", "2025-12-25T06:00:00.000Z"),
            ("12/25/2025 06:00:00", "2025-12-25T06:00:00.000Z"),
        ];
        for (raw, expected) in cases {
            assert_eq!(
                parse_strava_date_iso(Some(raw)).as_deref(),
                Some(expected),
                "{raw}"
            );
        }
        assert_eq!(parse_strava_date_iso(Some("05/06/2025")), None);
        assert_eq!(parse_strava_date_iso(Some("not a date")), None);
        assert_eq!(parse_strava_date_iso(Some("  ")), None);
    }

    #[test]
    fn csv_skips_unparseable_dates_and_reports_them() {
        let csv = format!(
            "{HEADER}1,garbage,Bad,Run,,0,0,,,0,0,0,0\n2,\"May 12, 2026, 7:30:00 AM\",Good,Run,,0,0,,,0,0,0,0\n"
        );
        let parsed = parse_strava_activities_csv_checked(&csv);
        assert_eq!(parsed.rows.len(), 1);
        assert_eq!(parsed.rows[0].external_id, "2");
        assert_eq!(
            parsed.errors,
            vec![StravaCsvRowError {
                row_number: 2,
                external_id: "1".to_owned(),
                raw_date: "garbage".to_owned()
            }]
        );
        assert_eq!(parse_strava_activities_csv(&csv).len(), 1);
    }

    #[test]
    fn csv_prefers_raw_duplicate_distance_and_elapsed_columns() {
        // First Distance is kilometers (rounded), later one is raw meters; same for Elapsed Time.
        let csv = format!(
            "{HEADER}7,2026-05-12 07:30:00,Walk,Walk,,1800,0.3,,,1795.4,1700.0,312.4,5\n\
             8,2026-05-13 07:30:00,Ride,Ride,,3600,25.0,,,3601.0,3500.0,25012.6,50\n"
        );
        let rows = parse_strava_activities_csv(&csv);
        assert_eq!(rows[0].distance_m, Some(312.4));
        assert_eq!(rows[0].elapsed_s, 1795);
        assert_eq!(rows[0].duration_s, 1700);
        assert_eq!(rows[1].distance_m, Some(25012.6));
        assert_eq!(rows[1].elapsed_s, 3601);
    }

    fn strength_fit_params(fit: &[u8]) -> ArchiveActivityParams<'_> {
        ArchiveActivityParams {
            ride_uuid: "550e8400-e29b-41d4-a716-446655440123".to_owned(),
            external_provider: ArchiveExternalProvider::StravaArchive,
            external_id: "s1".to_owned(),
            name: "Lifting".to_owned(),
            started_at: "2026-05-12T07:30:00.000Z".to_owned(),
            sport: ArchiveSport::Strength,
            sub_sport: None,
            duration_s: None,
            elapsed_s: None,
            distance_m: None,
            elevation_gain_m: None,
            avg_hr: None,
            max_hr: None,
            avg_power: None,
            notes: None,
            ftp_watts: None,
            threshold_pace_s_per_km: None,
            lthr_bpm: Some(170),
            hrmax_bpm: None,
            weight_kg: None,
            fit_bytes: Some(fit),
            gpx_xml: None,
        }
    }

    fn strength_fit() -> Vec<u8> {
        let samples: Vec<TelemetrySample> = (0..900u32)
            .map(|t| {
                serde_json::from_value(serde_json::json!({
                    "t_s": t, "watts": null, "hr_bpm": 120 + (t % 20), "cadence_rpm": null
                }))
                .unwrap_or_else(|e| panic!("sample: {e}"))
            })
            .collect();
        let metrics =
            crate::physiology::compute_ride_metrics(&samples, 200, Some(170), None, None, None);
        let started_at: DateTime<Utc> = DateTime::parse_from_rfc3339("2026-05-12T07:30:00Z")
            .unwrap_or_else(|e| panic!("{e}"))
            .with_timezone(&Utc);
        let mut fit = encode_cycling_fit(started_at, &samples, &metrics);
        // Rewrite the session message sport (cycling=2) to fitness equipment (4).
        let pos = fit
            .windows(11)
            .position(|w| w[0] == 0x04 && w[9] == 2 && w[10] == 6)
            .unwrap_or_else(|| panic!("session message not found"));
        fit[pos + 9] = 4;
        fit
    }

    #[test]
    fn strength_fit_populates_hr_metrics_laps_and_hr_tss_source() {
        let fit = strength_fit();
        let item = build_archive_activity_item(strength_fit_params(&fit))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(item.sport, ArchiveSport::Strength);
        assert!(item.summary.duration_s >= 890);
        assert!(item.summary.elapsed_s >= item.summary.duration_s);
        assert!(item.summary.avg_hr.is_some_and(|h| (120..140).contains(&h)));
        assert!(item.summary.max_hr.is_some_and(|h| h >= 130));
        let z = &item.summary.hr_zones;
        assert!(z.z1 + z.z2 + z.z3 + z.z4 + z.z5 > 0);
        assert!(!item.laps.is_empty());
        assert!(item.summary.tss > 0.0);
        assert_eq!(item.tss_source.as_deref(), Some("hr"));
    }

    #[test]
    fn strength_fit_without_thresholds_reports_duration_fallback() {
        let fit = strength_fit();
        let mut params = strength_fit_params(&fit);
        params.lthr_bpm = None;
        let item = build_archive_activity_item(params).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(item.tss_source.as_deref(), Some("duration_fallback"));
        assert_eq!(item.summary.hr_zones, HrZoneSeconds::default());
    }

    #[test]
    fn rejects_unparseable_started_at() {
        let mut params = strength_fit_params(&[]);
        params.fit_bytes = None;
        params.started_at = "garbage-date".to_owned();
        assert!(build_archive_activity_item(params).is_err());
    }
}
