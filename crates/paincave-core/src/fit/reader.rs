use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::TelemetrySample;

const FIT_EPOCH_UNIX_S: i64 = 631_065_600; // 1989-12-31T00:00:00Z
const MAX_FIT_BYTES: usize = 16 * 1024 * 1024;
const MAX_FIT_RECORDS: usize = 100_000;
const MAX_FIT_LAPS: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalizedFitSport {
    Cycling,
    Running,
    Strength,
    Mobility,
    Other,
}

impl NormalizedFitSport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cycling => "cycling",
            Self::Running => "running",
            Self::Strength => "strength",
            Self::Mobility => "mobility",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedFitLap {
    pub lap_index: usize,
    pub start_time_iso: Option<String>,
    pub duration_s: u32,
    pub elapsed_s: u32,
    pub distance_m: Option<f64>,
    pub avg_speed_mps: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub avg_power: Option<u16>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub avg_cadence: Option<u16>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedFitRide {
    pub start_time_iso: Option<String>,
    pub sport: NormalizedFitSport,
    pub sport_code: Option<u8>,
    pub sub_sport: Option<u8>,
    pub sub_sport_name: Option<String>,
    pub has_gps: bool,
    pub total_distance_m: Option<f64>,
    pub total_ascent_m: Option<f64>,
    pub total_descent_m: Option<f64>,
    pub total_timer_time_s: Option<u32>,
    pub total_elapsed_time_s: Option<u32>,
    pub laps: Vec<ParsedFitLap>,
    pub samples: Vec<TelemetrySample>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DownsampledPoint {
    pub t_s: u32,
    pub watts: Option<u16>,
    pub hr_bpm: Option<u16>,
    pub cadence_rpm: Option<u16>,
    pub speed_kph: Option<f64>,
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    pub elevation_m: Option<f64>,
}

#[derive(Debug, Clone)]
struct FitFieldDef {
    field_num: u8,
    size: u8,
    _base_type: u8,
}

#[derive(Debug, Clone)]
struct FitLocalDef {
    little_endian: bool,
    global_msg_num: u16,
    fields: Vec<FitFieldDef>,
    dev_bytes: usize,
}

struct RawRecord {
    ts: Option<u32>,
    watts: Option<u16>,
    hr: Option<u8>,
    cadence: Option<u8>,
    speed_kph: Option<f64>,
    distance_m: Option<f64>,
    lat_deg: Option<f64>,
    lon_deg: Option<f64>,
    elevation_m: Option<f64>,
}

pub fn map_fit_sport_code(
    sport_code: Option<u8>,
    sub_sport_code: Option<u8>,
) -> NormalizedFitSport {
    match sport_code {
        Some(1) | Some(11) => NormalizedFitSport::Running,
        Some(2) => NormalizedFitSport::Cycling,
        Some(10) | Some(4) => match sub_sport_code {
            Some(43..=45) => NormalizedFitSport::Mobility,
            _ => NormalizedFitSport::Strength,
        },
        None => NormalizedFitSport::Cycling,
        Some(_) => NormalizedFitSport::Other,
    }
}

pub fn map_fit_sub_sport_name(sub_sport: Option<u8>) -> Option<&'static str> {
    match sub_sport {
        Some(0) => Some("generic"),
        Some(1) => Some("treadmill"),
        Some(2) => Some("street"),
        Some(3) => Some("trail"),
        Some(4) => Some("track"),
        Some(5) => Some("spin"),
        Some(6) => Some("indoor_cycling"),
        Some(7) => Some("road"),
        Some(8) => Some("mountain"),
        Some(9) => Some("downhill"),
        Some(10) => Some("cyclocross"),
        Some(11) => Some("handcycling"),
        Some(12) => Some("track_cycling"),
        Some(13) => Some("gravel"),
        Some(14) => Some("e_bike"),
        Some(16) => Some("gravel"),
        Some(20) => Some("strength_training"),
        Some(26) => Some("indoor_cardio"),
        Some(27) => Some("hiit"),
        Some(28) => Some("rowing"),
        Some(29) => Some("elliptical"),
        Some(30) => Some("stair_climber"),
        Some(31) => Some("skiing"),
        Some(32) => Some("snowboarding"),
        Some(33) => Some("cross_country_skiing"),
        Some(34) => Some("stand_up_paddleboarding"),
        Some(35) => Some("kayaking"),
        Some(36) => Some("surfing"),
        Some(37) => Some("wind_kitesurfing"),
        Some(38) => Some("swim"),
        Some(39) => Some("open_water"),
        Some(40) => Some("pool"),
        Some(41) => Some("walking"),
        Some(42) => Some("hiking"),
        Some(43..=45) => Some("mobility"),
        Some(58) => Some("virtual_activity"),
        _ => None,
    }
}

fn read_uint(bytes: &[u8], offset: usize, size: usize, little_endian: bool) -> Option<u32> {
    if offset.checked_add(size)? > bytes.len() {
        return None;
    }
    match size {
        1 => Some(u32::from(bytes[offset])),
        2 => {
            let b = [bytes[offset], bytes[offset + 1]];
            Some(u32::from(if little_endian {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            }))
        }
        4 => {
            let b = [
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ];
            Some(if little_endian {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            })
        }
        _ => None,
    }
}

fn read_sint32(bytes: &[u8], offset: usize, little_endian: bool) -> Option<i32> {
    if offset.checked_add(4)? > bytes.len() {
        return None;
    }
    let b = [
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ];
    Some(if little_endian {
        i32::from_le_bytes(b)
    } else {
        i32::from_be_bytes(b)
    })
}

fn fit_timestamp_to_iso(fit_ts: u32) -> String {
    let unix_s = FIT_EPOCH_UNIX_S + i64::from(fit_ts);
    let (year, month, day, hour, minute, second) = civil_time_from_unix_seconds(unix_s);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.000Z")
}

fn civil_time_from_unix_seconds(unix_s: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = unix_s.div_euclid(86_400);
    let seconds = unix_s.rem_euclid(86_400) as u32;
    let hour = seconds / 3_600;
    let minute = (seconds % 3_600) / 60;
    let second = seconds % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    (year, month as u32, day as u32, hour, minute, second)
}

/// Pure-Rust FIT v1/v2 decoder extracting multi-sport session metadata (msg 18),
/// lap splits (msg 19), and 1Hz telemetry records (msg 20).
pub fn parse_fit_records(fit_bytes: &[u8]) -> Result<ParsedFitRide, String> {
    if fit_bytes.len() > MAX_FIT_BYTES {
        return Err("FIT file exceeds maximum allowed size (16 MiB)".to_string());
    }
    if fit_bytes.len() < 14 {
        return Err("FIT file too short".to_string());
    }
    let header_size = usize::from(fit_bytes[0]);
    if header_size < 12 || header_size > fit_bytes.len() {
        return Err(format!("Invalid FIT header size: {header_size}"));
    }
    if &fit_bytes[8..12] != b".FIT" {
        return Err("Invalid FIT signature".to_string());
    }

    let data_size =
        u32::from_le_bytes([fit_bytes[4], fit_bytes[5], fit_bytes[6], fit_bytes[7]]) as usize;
    let data_end = fit_bytes.len().min(header_size.saturating_add(data_size));

    let mut local_defs: HashMap<u8, FitLocalDef> = HashMap::new();
    let mut raw_records: Vec<RawRecord> = Vec::new();
    let mut laps: Vec<ParsedFitLap> = Vec::new();

    let mut cursor = header_size;
    let mut last_timestamp = 0u32;
    let mut file_time_created: Option<u32> = None;
    let mut session_start_time: Option<u32> = None;
    let mut sport_code: Option<u8> = None;
    let mut sub_sport: Option<u8> = None;
    let mut total_distance_m: Option<f64> = None;
    let mut total_ascent_m: Option<f64> = None;
    let mut total_descent_m: Option<f64> = None;
    let mut total_timer_time_s: Option<u32> = None;
    let mut total_elapsed_time_s: Option<u32> = None;
    let mut has_gps = false;

    while cursor < data_end {
        let header = fit_bytes[cursor];
        cursor += 1;

        let is_compressed_ts = (header & 0x80) != 0;
        let is_definition = !is_compressed_ts && (header & 0x40) != 0;

        if is_definition {
            let local_num = header & 0x0f;
            let has_dev_data = (header & 0x20) != 0;
            if cursor + 5 > data_end {
                break;
            }
            cursor += 1; // reserved
            let arch = fit_bytes[cursor];
            cursor += 1;
            let little_endian = arch == 0;
            let Some(global_msg_u32) = read_uint(fit_bytes, cursor, 2, little_endian) else {
                break;
            };
            let global_msg_num = global_msg_u32 as u16;
            cursor += 2;
            let num_fields = usize::from(fit_bytes[cursor]);
            cursor += 1;
            if cursor + num_fields * 3 > data_end {
                break;
            }
            let mut fields = Vec::with_capacity(num_fields);
            for _ in 0..num_fields {
                fields.push(FitFieldDef {
                    field_num: fit_bytes[cursor],
                    size: fit_bytes[cursor + 1],
                    _base_type: fit_bytes[cursor + 2],
                });
                cursor += 3;
            }
            let mut dev_bytes = 0usize;
            if has_dev_data {
                if cursor >= data_end {
                    break;
                }
                let num_dev = usize::from(fit_bytes[cursor]);
                cursor += 1;
                if cursor + num_dev * 3 > data_end {
                    break;
                }
                for _ in 0..num_dev {
                    dev_bytes += usize::from(fit_bytes[cursor + 1]);
                    cursor += 3;
                }
            }
            local_defs.insert(
                local_num,
                FitLocalDef {
                    little_endian,
                    global_msg_num,
                    fields,
                    dev_bytes,
                },
            );
            continue;
        }

        let local_num = if is_compressed_ts {
            (header >> 5) & 0x03
        } else {
            header & 0x0f
        };
        let Some(def) = local_defs.get(&local_num) else {
            break;
        };
        let record_byte_len = def
            .fields
            .iter()
            .map(|f| usize::from(f.size))
            .sum::<usize>()
            .saturating_add(def.dev_bytes);
        if record_byte_len == 0 {
            return Err("Malformed FIT file: zero-length data record definition".to_string());
        }

        let compressed_ts = if is_compressed_ts {
            let time_offset = u32::from(header & 0x1f);
            let low5 = last_timestamp & 0x1f;
            let cts = if time_offset >= low5 {
                (last_timestamp & !0x1f) + time_offset
            } else {
                (last_timestamp & !0x1f).wrapping_add(0x20 + time_offset)
            };
            last_timestamp = cts;
            Some(cts)
        } else {
            None
        };

        let mut ts = compressed_ts;
        let mut watts: Option<u16> = None;
        let mut hr: Option<u8> = None;
        let mut cadence: Option<u8> = None;
        let mut legacy_speed_kph: Option<f64> = None;
        let mut enhanced_speed_kph: Option<f64> = None;
        let mut distance_m: Option<f64> = None;
        let mut lat_deg: Option<f64> = None;
        let mut lon_deg: Option<f64> = None;
        let mut legacy_elevation_m: Option<f64> = None;
        let mut enhanced_elevation_m: Option<f64> = None;

        let mut lap_start_ts: Option<u32> = None;
        let mut lap_elapsed_s: Option<u32> = None;
        let mut lap_timer_s: Option<u32> = None;
        let mut lap_distance_m: Option<f64> = None;
        let mut lap_legacy_avg_speed_mps: Option<f64> = None;
        let mut lap_enhanced_avg_speed_mps: Option<f64> = None;
        let mut lap_avg_hr: Option<u16> = None;
        let mut lap_max_hr: Option<u16> = None;
        let mut lap_avg_cadence: Option<u16> = None;
        let mut lap_avg_power: Option<u16> = None;
        let mut lap_ascent_m: Option<f64> = None;
        let mut lap_descent_m: Option<f64> = None;
        let mut truncated = false;

        for f in &def.fields {
            let fsize = usize::from(f.size);
            if cursor + fsize > data_end {
                cursor = data_end;
                truncated = true;
                break;
            }
            let field_offset = cursor;
            let val_opt = read_uint(fit_bytes, field_offset, fsize, def.little_endian);
            cursor += fsize;
            let Some(val) = val_opt else {
                continue;
            };

            // Per FIT spec, field 253 (timestamp) on any message updates the compressed-timestamp reference.
            if f.field_num == 253 && fsize == 4 && val != u32::MAX {
                last_timestamp = val;
            }

            match def.global_msg_num {
                20 => match (f.field_num, fsize) {
                    (253, 4) if val != u32::MAX => {
                        ts = Some(val);
                    }
                    (0, 4) => {
                        if let Some(semi) = read_sint32(fit_bytes, field_offset, def.little_endian)
                            && semi != i32::MAX
                        {
                            lat_deg = Some((f64::from(semi) * 180.0) / 2_147_483_648.0);
                        }
                    }
                    (1, 4) => {
                        if let Some(semi) = read_sint32(fit_bytes, field_offset, def.little_endian)
                            && semi != i32::MAX
                        {
                            lon_deg = Some((f64::from(semi) * 180.0) / 2_147_483_648.0);
                        }
                    }
                    (2, 2) if val != 0xffff => {
                        legacy_elevation_m = Some(to_fixed_dp(f64::from(val) / 5.0 - 500.0, 1));
                    }
                    (78, 4) if val != u32::MAX => {
                        enhanced_elevation_m = Some(to_fixed_dp(f64::from(val) / 5.0 - 500.0, 1));
                    }
                    (3, 1) if val != 0xff => hr = Some(val as u8),
                    (4, 1) if val != 0xff => cadence = Some(val as u8),
                    (5, 4) if val != u32::MAX => {
                        distance_m = Some(to_fixed_dp(f64::from(val) / 100.0, 2));
                    }
                    (7, 2) if val != 0xffff => watts = Some(val as u16),
                    (6, 2) if val != 0xffff => {
                        legacy_speed_kph = Some(to_fixed_dp((f64::from(val) / 1000.0) * 3.6, 1));
                    }
                    (73, 4) if val != u32::MAX => {
                        enhanced_speed_kph = Some(to_fixed_dp((f64::from(val) / 1000.0) * 3.6, 1));
                    }
                    _ => {}
                },
                19 => match (f.field_num, fsize) {
                    (2, 4) if val != u32::MAX => lap_start_ts = Some(val),
                    (7, 4) if val != u32::MAX => {
                        lap_elapsed_s = Some(js_round(f64::from(val) / 1000.0) as u32);
                    }
                    (8, 4) if val != u32::MAX => {
                        lap_timer_s = Some(js_round(f64::from(val) / 1000.0) as u32);
                    }
                    (9, 4) if val != u32::MAX => {
                        lap_distance_m = Some(to_fixed_dp(f64::from(val) / 100.0, 2));
                    }
                    (13, 2) if val != 0xffff => {
                        lap_legacy_avg_speed_mps = Some(f64::from(val) / 1000.0);
                    }
                    (110, 4) if val != u32::MAX => {
                        lap_enhanced_avg_speed_mps = Some(f64::from(val) / 1000.0);
                    }
                    (15, 1) if val != 0xff => lap_avg_hr = Some(val as u16),
                    (16, 1) if val != 0xff => lap_max_hr = Some(val as u16),
                    (17, 1) if val != 0xff => lap_avg_cadence = Some(val as u16),
                    (19, 2) if val != 0xffff => lap_avg_power = Some(val as u16),
                    (21, 2) if val != 0xffff => lap_ascent_m = Some(f64::from(val)),
                    (22, 2) if val != 0xffff => lap_descent_m = Some(f64::from(val)),
                    _ => {}
                },
                18 => match (f.field_num, fsize) {
                    (2, 4) if val != u32::MAX && session_start_time.is_none() => {
                        session_start_time = Some(val);
                    }
                    (5, 1) if val != 0xff && sport_code.is_none() => {
                        sport_code = Some(val as u8);
                    }
                    (6, 1) if val != 0xff && sub_sport.is_none() => {
                        sub_sport = Some(val as u8);
                    }
                    (7, 4) if val != u32::MAX => {
                        let s = js_round(f64::from(val) / 1000.0) as u32;
                        total_elapsed_time_s =
                            Some(total_elapsed_time_s.unwrap_or(0).saturating_add(s));
                    }
                    (8, 4) if val != u32::MAX => {
                        let s = js_round(f64::from(val) / 1000.0) as u32;
                        total_timer_time_s =
                            Some(total_timer_time_s.unwrap_or(0).saturating_add(s));
                    }
                    (9, 4) if val != u32::MAX => {
                        let d = to_fixed_dp(f64::from(val) / 100.0, 2);
                        total_distance_m =
                            Some(to_fixed_dp(total_distance_m.unwrap_or(0.0) + d, 2));
                    }
                    (22, 2) if val != 0xffff => {
                        total_ascent_m = Some(total_ascent_m.unwrap_or(0.0) + f64::from(val));
                    }
                    (23, 2) if val != 0xffff => {
                        total_descent_m = Some(total_descent_m.unwrap_or(0.0) + f64::from(val));
                    }
                    _ => {}
                },
                0 if f.field_num == 4
                    && fsize == 4
                    && val != u32::MAX
                    && file_time_created.is_none() =>
                {
                    file_time_created = Some(val);
                }
                _ => {}
            }
        }

        if truncated || cursor.saturating_add(def.dev_bytes) > data_end {
            break;
        }
        cursor = cursor.saturating_add(def.dev_bytes);

        if def.global_msg_num == 20 {
            if raw_records.len() >= MAX_FIT_RECORDS {
                return Err(format!(
                    "FIT record count exceeds maximum allowed ({MAX_FIT_RECORDS})"
                ));
            }
            let (clean_lat, clean_lon) = match valid_gps_coords(lat_deg, lon_deg) {
                Some((lat, lon)) => {
                    has_gps = true;
                    (Some(lat), Some(lon))
                }
                None => (None, None),
            };
            raw_records.push(RawRecord {
                ts,
                watts,
                hr,
                cadence,
                speed_kph: enhanced_speed_kph.or(legacy_speed_kph),
                distance_m,
                lat_deg: clean_lat,
                lon_deg: clean_lon,
                elevation_m: enhanced_elevation_m.or(legacy_elevation_m),
            });
        } else if def.global_msg_num == 19 {
            if laps.len() >= MAX_FIT_LAPS {
                return Err(format!(
                    "FIT lap count exceeds maximum allowed ({MAX_FIT_LAPS})"
                ));
            }
            let duration_s = lap_timer_s.or(lap_elapsed_s).unwrap_or(0);
            let lap_avg_speed_mps = lap_enhanced_avg_speed_mps.or(lap_legacy_avg_speed_mps);
            let resolved_speed = lap_avg_speed_mps.or_else(|| match (lap_distance_m, duration_s) {
                (Some(d), dur) if dur > 0 => Some(d / f64::from(dur)),
                _ => None,
            });
            let pace = resolved_speed
                .filter(|&s| s > 0.2)
                .map(|s| to_fixed_dp(1000.0 / s, 1));
            laps.push(ParsedFitLap {
                lap_index: laps.len(),
                start_time_iso: lap_start_ts.map(fit_timestamp_to_iso),
                duration_s,
                elapsed_s: lap_elapsed_s.unwrap_or(duration_s),
                distance_m: lap_distance_m,
                avg_speed_mps: resolved_speed.map(|s| to_fixed_dp(s, 3)),
                avg_pace_s_per_km: pace,
                avg_power: lap_avg_power,
                avg_hr: lap_avg_hr,
                max_hr: lap_max_hr,
                avg_cadence: lap_avg_cadence,
                elevation_gain_m: lap_ascent_m,
                elevation_loss_m: lap_descent_m,
            });
        }
    }

    let first_record_ts = raw_records.iter().find_map(|r| r.ts);
    let first_ts = first_record_ts.or(session_start_time).or(file_time_created);
    let samples = raw_records
        .into_iter()
        .enumerate()
        .map(|(idx, r)| TelemetrySample {
            t_s: match (r.ts, first_ts) {
                (Some(t), Some(ft)) => t.checked_sub(ft).unwrap_or(idx as u32),
                _ => idx as u32,
            },
            watts: r.watts,
            hr_bpm: r.hr,
            cadence_rpm: r.cadence,
            speed_kph: r.speed_kph,
            target_watts: None,
            step_index: None,
            erg_bias_pct: None,
            synthetic_route: false,
            lat_deg: r.lat_deg,
            lon_deg: r.lon_deg,
            elevation_m: r.elevation_m,
            distance_m: r.distance_m,
            grade_pct: None,
            bearing_deg: None,
        })
        .collect();

    let resolved_start = session_start_time.or(first_record_ts).or(file_time_created);
    Ok(ParsedFitRide {
        start_time_iso: resolved_start.map(fit_timestamp_to_iso),
        sport: map_fit_sport_code(sport_code, sub_sport),
        sport_code,
        sub_sport,
        sub_sport_name: map_fit_sub_sport_name(sub_sport).map(str::to_string),
        has_gps,
        total_distance_m,
        total_ascent_m,
        total_descent_m,
        total_timer_time_s,
        total_elapsed_time_s,
        laps,
        samples,
    })
}

fn valid_gps_coords(lat_opt: Option<f64>, lon_opt: Option<f64>) -> Option<(f64, f64)> {
    let (Some(lat), Some(lon)) = (lat_opt, lon_opt) else {
        return None;
    };
    if !lat.is_finite()
        || !lon.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
        || (lat == 0.0 && lon == 0.0)
    {
        return None;
    }
    Some((lat, lon))
}

pub fn downsample_records(
    samples: &[TelemetrySample],
    bucket_seconds: u32,
) -> Vec<DownsampledPoint> {
    let bucket = bucket_seconds.max(1);
    if samples.is_empty() {
        return Vec::new();
    }
    if bucket == 1 {
        return samples
            .iter()
            .map(|s| {
                let coords = valid_gps_coords(s.lat_deg, s.lon_deg);
                DownsampledPoint {
                    t_s: s.t_s,
                    watts: s.watts,
                    hr_bpm: s.hr_bpm.map(u16::from),
                    cadence_rpm: s.cadence_rpm.map(u16::from),
                    speed_kph: s.speed_kph.filter(|v| v.is_finite() && *v >= 0.0),
                    lat_deg: coords.map(|(lat, _)| lat),
                    lon_deg: coords.map(|(_, lon)| lon),
                    elevation_m: s.elevation_m.filter(|e| e.is_finite()),
                }
            })
            .collect();
    }

    #[derive(Default)]
    struct BucketAccum {
        w_sum: f64,
        w_cnt: usize,
        h_sum: f64,
        h_cnt: usize,
        c_sum: f64,
        c_cnt: usize,
        spd_sum: f64,
        spd_cnt: usize,
        lat_deg: Option<f64>,
        lon_deg: Option<f64>,
        elevation_m: Option<f64>,
    }

    let mut buckets: BTreeMap<u32, BucketAccum> = BTreeMap::new();
    for s in samples {
        let key = (s.t_s / bucket) * bucket;
        let acc = buckets.entry(key).or_default();
        if let Some(w) = s.watts {
            acc.w_sum += f64::from(w);
            acc.w_cnt += 1;
        }
        if let Some(h) = s.hr_bpm {
            acc.h_sum += f64::from(h);
            acc.h_cnt += 1;
        }
        if let Some(c) = s.cadence_rpm {
            acc.c_sum += f64::from(c);
            acc.c_cnt += 1;
        }
        if let Some(spd) = s.speed_kph.filter(|v| v.is_finite() && *v >= 0.0) {
            acc.spd_sum += spd;
            acc.spd_cnt += 1;
        }
        if let Some((lat, lon)) = valid_gps_coords(s.lat_deg, s.lon_deg) {
            acc.lat_deg = Some(lat);
            acc.lon_deg = Some(lon);
        }
        if let Some(elevation) = s.elevation_m.filter(|e| e.is_finite()) {
            acc.elevation_m = Some(elevation);
        }
    }

    buckets
        .into_iter()
        .map(|(t_s, acc)| DownsampledPoint {
            t_s,
            watts: if acc.w_cnt > 0 {
                Some(js_round(acc.w_sum / (acc.w_cnt as f64)) as u16)
            } else {
                None
            },
            hr_bpm: if acc.h_cnt > 0 {
                Some(js_round(acc.h_sum / (acc.h_cnt as f64)) as u16)
            } else {
                None
            },
            cadence_rpm: if acc.c_cnt > 0 {
                Some(js_round(acc.c_sum / (acc.c_cnt as f64)) as u16)
            } else {
                None
            },
            speed_kph: if acc.spd_cnt > 0 {
                Some(to_fixed_dp(acc.spd_sum / (acc.spd_cnt as f64), 1))
            } else {
                None
            },
            lat_deg: acc.lat_deg,
            lon_deg: acc.lon_deg,
            elevation_m: acc.elevation_m,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsample_ignores_null_island_and_partial_gps_pairs() {
        let mk = |t_s: u32, lat_deg: Option<f64>, lon_deg: Option<f64>| TelemetrySample {
            t_s,
            watts: Some(200),
            hr_bpm: Some(140),
            cadence_rpm: Some(90),
            speed_kph: Some(30.0),
            target_watts: None,
            step_index: None,
            erg_bias_pct: None,
            synthetic_route: false,
            lat_deg,
            lon_deg,
            elevation_m: Some(100.0),
            distance_m: None,
            grade_pct: None,
            bearing_deg: None,
        };
        let samples = vec![
            mk(0, Some(45.5), Some(-73.5)),
            mk(1, Some(0.0), Some(0.0)),
            mk(2, Some(45.6), None),
        ];
        let one_sec = downsample_records(&samples, 1);
        assert_eq!(one_sec[0].lat_deg, Some(45.5));
        assert_eq!(one_sec[1].lat_deg, None);
        assert_eq!(one_sec[2].lat_deg, None);

        let grouped = downsample_records(&samples, 5);
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].lat_deg, Some(45.5));
        assert_eq!(grouped[0].lon_deg, Some(-73.5));
    }

    #[test]
    fn parse_fit_rejects_oversized_and_zero_byte_definition_and_ignores_null_island() {
        let oversized = vec![0u8; MAX_FIT_BYTES + 1];
        assert!(parse_fit_records(&oversized).is_err());

        // Minimal 14-byte FIT header + 0-field record definition + 1 data byte -> must not spin
        let mut zero_def = vec![
            14, 0x10, 0x00, 0x00, 7, 0, 0, 0, b'.', b'F', b'I', b'T', 0x00, 0x00, 0x40, 0x00, 0x00,
            20, 0x00, 0x00, 0x00,
        ];
        let zero_def_data_len = (zero_def.len() as u32 - 14).to_le_bytes();
        zero_def[4..8].copy_from_slice(&zero_def_data_len);
        assert!(parse_fit_records(&zero_def).is_err());

        // Valid definition for record msg 20 with (0,4) lat=0 and (1,4) lon=0 (null island)
        let mut null_island = vec![
            14, 0x10, 0x00, 0x00, 0, 0, 0, 0, b'.', b'F', b'I', b'T', 0x00, 0x00, 0x40, 0x00, 0x00,
            20, 0x00, 2, 0, 4, 0x85, 1, 4, 0x85, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let null_island_data_len = (null_island.len() as u32 - 14).to_le_bytes();
        null_island[4..8].copy_from_slice(&null_island_data_len);
        let parsed = match parse_fit_records(&null_island) {
            Ok(p) => p,
            Err(e) => panic!("null island record should parse: {e}"),
        };
        assert!(!parsed.has_gps);
    }

    #[test]
    fn enhanced_altitude_field_78_round_trips_unsigned_scale() {
        let mut fit = vec![14, 0x10, 0, 0, 0, 0, 0, 0, b'.', b'F', b'I', b'T', 0, 0];
        fit.extend_from_slice(&[0x40, 0, 0, 20, 0, 2, 78, 4, 0x86, 2, 2, 0x84, 0x00]);
        fit.extend_from_slice(&3000u32.to_le_bytes());
        fit.extend_from_slice(&2000u16.to_le_bytes());
        let data_len = (fit.len() - 14) as u32;
        fit[4..8].copy_from_slice(&data_len.to_le_bytes());

        let parsed = match parse_fit_records(&fit) {
            Ok(parsed) => parsed,
            Err(error) => panic!("field 78 FIT record should parse: {error}"),
        };
        assert_eq!(parsed.samples.len(), 1);
        assert_eq!(parsed.samples[0].elevation_m, Some(100.0));
    }

    #[test]
    fn record_timestamp_before_first_ts_does_not_clamp_to_zero() {
        let mut fit = vec![14, 0x10, 0, 0, 0, 0, 0, 0, b'.', b'F', b'I', b'T', 0, 0];
        fit.extend_from_slice(&[0x40, 0, 0, 20, 0, 1, 253, 4, 0x86]);
        for ts in [100u32, 90, 110] {
            fit.push(0x00);
            fit.extend_from_slice(&ts.to_le_bytes());
        }
        let data_len = (fit.len() - 14) as u32;
        fit[4..8].copy_from_slice(&data_len.to_le_bytes());

        let parsed = match parse_fit_records(&fit) {
            Ok(parsed) => parsed,
            Err(error) => panic!("timestamp FIT record should parse: {error}"),
        };
        assert_eq!(
            parsed
                .samples
                .iter()
                .map(|sample| sample.t_s)
                .collect::<Vec<_>>(),
            vec![0, 1, 10]
        );
    }
}
