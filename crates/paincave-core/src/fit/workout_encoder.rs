use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::fit::crc::compute_fit_crc16;
use crate::physiology::js_round;
use crate::workout::guardrails::AnyWorkoutSpec;
use crate::workout::run_schema::{
    DEFAULT_THRESHOLD_PACE_S_PER_KM, RunAtomicStep, RunWorkoutStep, estimate_run_step_pace_s_per_km,
};
use crate::workout::schema::{AtomicStep, WorkoutStep};

const FIT_EPOCH_UNIX_S: i64 = 631_065_600;
const FIT_PROTOCOL_VERSION: u8 = 0x20;
const FIT_PROFILE_VERSION: u16 = 2140;
const STEP_NAME_BYTES: usize = 32;
const WORKOUT_NAME_BYTES: usize = 32;

/// Garmin Edge/Forerunner devices silently drop or reject workouts with more steps than this.
pub const GARMIN_MAX_WORKOUT_STEPS: usize = 50;

pub const FIT_FILE_TYPE_WORKOUT: u8 = 5;
pub const FIT_SPORT_RUNNING: u8 = 1;
pub const FIT_SPORT_CYCLING: u8 = 2;
pub const FIT_SPORT_TRAINING: u8 = 10;
pub const FIT_SUB_SPORT_GENERIC: u8 = 0;
pub const FIT_SUB_SPORT_STRENGTH_TRAINING: u8 = 20;

pub mod fit_wkt_step_duration {
    pub const TIME: u8 = 0;
    pub const DISTANCE: u8 = 1;
    pub const OPEN: u8 = 5;
    pub const REPEAT_UNTIL_STEPS_CMPLT: u8 = 6;
}

pub mod fit_wkt_step_target {
    pub const SPEED: u8 = 0;
    pub const HEART_RATE: u8 = 1;
    pub const OPEN: u8 = 2;
    pub const POWER: u8 = 4;
}

pub mod fit_intensity {
    pub const ACTIVE: u8 = 0;
    pub const REST: u8 = 1;
    pub const WARMUP: u8 = 2;
    pub const COOLDOWN: u8 = 3;
    pub const RECOVERY: u8 = 4;
}

#[derive(Debug, Clone, Default)]
pub struct EncodeFitWorkoutOptions {
    pub ftp_watts: Option<u16>,
    pub threshold_pace_s_per_km: Option<f64>,
    pub created_at_iso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedFitWorkoutStep {
    pub message_index: u16,
    pub name: String,
    pub duration_type: u8,
    pub duration_value: u32,
    pub target_type: u8,
    pub target_value: u32,
    pub custom_target_low: u32,
    pub custom_target_high: u32,
    pub intensity: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedFitWorkout {
    pub valid_header: bool,
    pub valid_header_crc: bool,
    pub valid_file_crc: bool,
    pub file_type: Option<u8>,
    pub sport: Option<u8>,
    pub sub_sport: Option<u8>,
    pub workout_name: Option<String>,
    pub num_valid_steps: Option<u16>,
    pub steps: Vec<DecodedFitWorkoutStep>,
}

struct EncodedWorkoutStep {
    message_index: u16,
    name: String,
    duration_type: u8,
    duration_value: u32,
    target_type: u8,
    target_value: u32,
    custom_target_low: u32,
    custom_target_high: u32,
    intensity: u8,
}

fn transliterate_ascii(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => "a",
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => "A",
        'ç' => "c",
        'Ç' => "C",
        'è' | 'é' | 'ê' | 'ë' => "e",
        'È' | 'É' | 'Ê' | 'Ë' => "E",
        'ì' | 'í' | 'î' | 'ï' => "i",
        'Ì' | 'Í' | 'Î' | 'Ï' => "I",
        'ñ' => "n",
        'Ñ' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => "o",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => "O",
        'ù' | 'ú' | 'û' | 'ü' => "u",
        'Ù' | 'Ú' | 'Û' | 'Ü' => "U",
        'ý' | 'ÿ' => "y",
        'Ý' => "Y",
        'œ' => "oe",
        'Œ' => "OE",
        'æ' => "ae",
        'Æ' => "AE",
        '—' | '–' => "-",
        '’' | '‘' => "'",
        '“' | '”' => "\"",
        _ => " ",
    }
}

fn encode_fixed_ascii(text: &str, fixed_len: usize) -> Vec<u8> {
    if fixed_len == 0 {
        return Vec::new();
    }
    let mut out = vec![0u8; fixed_len];
    let mut clean = String::with_capacity(text.len());
    for c in text.chars() {
        let code = c as u32;
        if (0x20..=0x7e).contains(&code) {
            clean.push(c);
        } else {
            clean.push_str(transliterate_ascii(c));
        }
    }
    let trimmed = clean.trim();
    let max_chars = fixed_len.saturating_sub(1);
    for (i, b) in trimmed.as_bytes().iter().take(max_chars).enumerate() {
        out[i] = *b;
    }
    out[fixed_len - 1] = 0;
    out
}

fn decode_fixed_ascii(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn hash_serial_number(seed: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for unit in seed.encode_utf16() {
        h ^= u32::from(unit);
        h = h.wrapping_mul(16_777_619);
    }
    if h == 0 { 1 } else { h }
}

fn build_run_step(
    step: &RunAtomicStep,
    message_index: u16,
    threshold_pace_s_per_km: f64,
) -> EncodedWorkoutStep {
    let duration_type = if step.distance_m.is_some() {
        fit_wkt_step_duration::DISTANCE
    } else {
        fit_wkt_step_duration::TIME
    };
    let duration_value = if let Some(d) = step.distance_m {
        d.saturating_mul(100)
    } else {
        step.duration_s.unwrap_or(60).saturating_mul(1000)
    };

    let mut target_type = fit_wkt_step_target::OPEN;
    let mut target_value = 0u32;
    let mut custom_target_low = 0u32;
    let mut custom_target_high = 0u32;

    if !step.open_target.unwrap_or(false) {
        if let Some([p0, p1]) = step.pace_range_s_per_km {
            let fast_pace = p0.min(p1);
            let slow_pace = p0.max(p1);
            if fast_pace.is_finite() && slow_pace.is_finite() && fast_pace > 0.0 && slow_pace > 0.0
            {
                target_type = fit_wkt_step_target::SPEED;
                custom_target_low = js_round((1000.0 / slow_pace) * 1000.0)
                    .clamp(100.0, f64::from(u32::MAX - 1))
                    as u32;
                custom_target_high = (js_round((1000.0 / fast_pace) * 1000.0)
                    .clamp(100.0, f64::from(u32::MAX - 1))
                    as u32)
                    .max(custom_target_low.saturating_add(10).min(u32::MAX - 1));
            }
        } else if step.pace_zone.is_some() {
            let center_pace = estimate_run_step_pace_s_per_km(step, threshold_pace_s_per_km);
            let fast_pace = center_pace * 0.97;
            let slow_pace = center_pace * 1.03;
            if fast_pace.is_finite() && slow_pace.is_finite() && fast_pace > 0.0 && slow_pace > 0.0
            {
                target_type = fit_wkt_step_target::SPEED;
                custom_target_low = js_round((1000.0 / slow_pace) * 1000.0)
                    .clamp(100.0, f64::from(u32::MAX - 1))
                    as u32;
                custom_target_high = (js_round((1000.0 / fast_pace) * 1000.0)
                    .clamp(100.0, f64::from(u32::MAX - 1))
                    as u32)
                    .max(custom_target_low.saturating_add(10).min(u32::MAX - 1));
            }
        } else if let Some([h0, h1]) = step.hr_range_bpm {
            let low_hr = h0.min(h1);
            let high_hr = h0.max(h1);
            target_type = fit_wkt_step_target::HEART_RATE;
            custom_target_low = u32::from(low_hr) + 100;
            custom_target_high = u32::from(high_hr) + 100;
        } else if let Some(hz) = step.hr_zone {
            target_type = fit_wkt_step_target::HEART_RATE;
            target_value = u32::from(hz.zone_number());
        }
    }

    let intensity = match step.step_type.as_str() {
        "warmup" => fit_intensity::WARMUP,
        "cooldown" => fit_intensity::COOLDOWN,
        "recovery" => fit_intensity::RECOVERY,
        _ => fit_intensity::ACTIVE,
    };

    let name = step
        .label
        .clone()
        .or_else(|| step.pace_zone.map(|z| z.as_str().to_string()))
        .unwrap_or_else(|| step.step_type.as_str().to_string());

    EncodedWorkoutStep {
        message_index,
        name,
        duration_type,
        duration_value,
        target_type,
        target_value,
        custom_target_low,
        custom_target_high,
        intensity,
    }
}

fn build_cycling_step(step: &AtomicStep, message_index: u16, ftp_watts: u16) -> EncodedWorkoutStep {
    let ftp_f = f64::from(ftp_watts);
    let duration_type = fit_wkt_step_duration::TIME;
    let duration_value = step.duration_s().saturating_mul(1000);
    let mut target_type = fit_wkt_step_target::OPEN;
    let mut custom_target_low = 0u32;
    let mut custom_target_high = 0u32;
    let mut intensity = fit_intensity::ACTIVE;

    match step {
        AtomicStep::Steady(s) => {
            let watts = s
                .target_watts
                .unwrap_or_else(|| js_round(s.target_ftp.unwrap_or(0.7) * ftp_f).max(0.0) as u16);
            target_type = fit_wkt_step_target::POWER;
            custom_target_low = u32::from(watts.saturating_sub(5)) + 1000;
            custom_target_high = u32::from(watts) + 5 + 1000;
            if f64::from(watts) < ftp_f * 0.6 {
                intensity = fit_intensity::RECOVERY;
            }
        }
        AtomicStep::Ramp(r) => {
            let start_w = r
                .start_watts
                .unwrap_or_else(|| js_round(r.start_ftp.unwrap_or(0.5) * ftp_f).max(0.0) as u16);
            let end_w = r
                .end_watts
                .unwrap_or_else(|| js_round(r.end_ftp.unwrap_or(0.75) * ftp_f).max(0.0) as u16);
            target_type = fit_wkt_step_target::POWER;
            custom_target_low = u32::from(start_w.min(end_w)) + 1000;
            custom_target_high = u32::from(start_w.max(end_w)) + 1000;
            intensity = if end_w >= start_w {
                fit_intensity::WARMUP
            } else {
                fit_intensity::COOLDOWN
            };
        }
        AtomicStep::Slope(_) | AtomicStep::FreeRide(_) => {}
    }

    let name = step
        .label()
        .map(str::to_string)
        .unwrap_or_else(|| step.step_type_name().to_string());

    EncodedWorkoutStep {
        message_index,
        name,
        duration_type,
        duration_value,
        target_type,
        target_value: 0,
        custom_target_low,
        custom_target_high,
        intensity,
    }
}

fn build_workout_steps(
    spec: &AnyWorkoutSpec,
    ftp_watts: u16,
    threshold_pace_s_per_km: f64,
) -> (u8, u8, Vec<EncodedWorkoutStep>) {
    let mut steps = Vec::new();
    match spec {
        AnyWorkoutSpec::Running(run_spec) => {
            for step in &run_spec.steps {
                match step {
                    RunWorkoutStep::Repeat(rep) => {
                        if rep.steps.is_empty() {
                            continue;
                        }
                        let start_index = steps.len() as u32;
                        for inner in &rep.steps {
                            steps.push(build_run_step(
                                inner,
                                steps.len() as u16,
                                threshold_pace_s_per_km,
                            ));
                        }
                        steps.push(EncodedWorkoutStep {
                            message_index: steps.len() as u16,
                            name: rep
                                .label
                                .clone()
                                .unwrap_or_else(|| format!("Repeat x{}", rep.count)),
                            duration_type: fit_wkt_step_duration::REPEAT_UNTIL_STEPS_CMPLT,
                            duration_value: start_index,
                            target_type: fit_wkt_step_target::OPEN,
                            target_value: u32::from(rep.count),
                            custom_target_low: 0,
                            custom_target_high: 0,
                            intensity: fit_intensity::ACTIVE,
                        });
                    }
                    RunWorkoutStep::Atomic(atomic) => {
                        steps.push(build_run_step(
                            atomic,
                            steps.len() as u16,
                            threshold_pace_s_per_km,
                        ));
                    }
                }
            }
            (FIT_SPORT_RUNNING, FIT_SUB_SPORT_GENERIC, steps)
        }
        AnyWorkoutSpec::Strength(str_spec) => {
            for block in &str_spec.blocks {
                let base_intensity = if matches!(block.block_type.as_str(), "warmup" | "mobility") {
                    fit_intensity::WARMUP
                } else {
                    fit_intensity::ACTIVE
                };
                for ex in &block.exercises {
                    let start_index = steps.len() as u32;
                    let rep_str = ex.reps.display_short();
                    let full_name = format!("{} {rep_str}", ex.name);
                    let truncated: String = full_name.chars().take(STEP_NAME_BYTES - 1).collect();
                    steps.push(EncodedWorkoutStep {
                        message_index: steps.len() as u16,
                        name: truncated,
                        duration_type: fit_wkt_step_duration::OPEN,
                        duration_value: 0,
                        target_type: fit_wkt_step_target::OPEN,
                        target_value: 0,
                        custom_target_low: 0,
                        custom_target_high: 0,
                        intensity: base_intensity,
                    });
                    if ex.rest_s > 0 {
                        steps.push(EncodedWorkoutStep {
                            message_index: steps.len() as u16,
                            name: "Rest".to_string(),
                            duration_type: fit_wkt_step_duration::TIME,
                            duration_value: u32::from(ex.rest_s) * 1000,
                            target_type: fit_wkt_step_target::OPEN,
                            target_value: 0,
                            custom_target_low: 0,
                            custom_target_high: 0,
                            intensity: fit_intensity::REST,
                        });
                    }
                    if ex.sets > 1 {
                        steps.push(EncodedWorkoutStep {
                            message_index: steps.len() as u16,
                            name: format!("{} sets", ex.sets),
                            duration_type: fit_wkt_step_duration::REPEAT_UNTIL_STEPS_CMPLT,
                            duration_value: start_index,
                            target_type: fit_wkt_step_target::OPEN,
                            target_value: u32::from(ex.sets),
                            custom_target_low: 0,
                            custom_target_high: 0,
                            intensity: base_intensity,
                        });
                    }
                }
            }
            (FIT_SPORT_TRAINING, FIT_SUB_SPORT_STRENGTH_TRAINING, steps)
        }
        AnyWorkoutSpec::Cycling(bike_spec) => {
            for step in &bike_spec.steps {
                match step {
                    WorkoutStep::Repeat(rep) => {
                        if rep.steps.is_empty() {
                            continue;
                        }
                        let start_index = steps.len() as u32;
                        for inner in &rep.steps {
                            steps.push(build_cycling_step(inner, steps.len() as u16, ftp_watts));
                        }
                        steps.push(EncodedWorkoutStep {
                            message_index: steps.len() as u16,
                            name: rep
                                .label
                                .clone()
                                .unwrap_or_else(|| format!("Repeat x{}", rep.count)),
                            duration_type: fit_wkt_step_duration::REPEAT_UNTIL_STEPS_CMPLT,
                            duration_value: start_index,
                            target_type: fit_wkt_step_target::OPEN,
                            target_value: u32::from(rep.count),
                            custom_target_low: 0,
                            custom_target_high: 0,
                            intensity: fit_intensity::ACTIVE,
                        });
                    }
                    WorkoutStep::Atomic(atomic) => {
                        steps.push(build_cycling_step(atomic, steps.len() as u16, ftp_watts));
                    }
                }
            }
            (FIT_SPORT_CYCLING, FIT_SUB_SPORT_GENERIC, steps)
        }
    }
}

/// Number of `workout_step` messages (including repeat steps) the FIT encoder emits for `spec`.
pub fn fit_workout_step_count(spec: &AnyWorkoutSpec) -> usize {
    build_workout_steps(spec, 250, DEFAULT_THRESHOLD_PACE_S_PER_KM)
        .2
        .len()
}

/// Returns a warning when the encoded workout exceeds Garmin's 50-step device limit.
pub fn fit_workout_step_limit_warning(spec: &AnyWorkoutSpec) -> Option<String> {
    let count = fit_workout_step_count(spec);
    (count > GARMIN_MAX_WORKOUT_STEPS).then(|| {
        format!(
            "Workout encodes to {count} FIT steps; Garmin devices support at most {GARMIN_MAX_WORKOUT_STEPS}"
        )
    })
}

/// Pure-Rust Garmin .FIT Workout binary encoder (`file_type = 5`).
pub fn encode_workout_to_fit(spec: &AnyWorkoutSpec, options: &EncodeFitWorkoutOptions) -> Vec<u8> {
    let ftp_watts = options.ftp_watts.filter(|&w| w > 50).unwrap_or(250);
    let threshold_pace = options
        .threshold_pace_s_per_km
        .filter(|&p| p.is_finite() && (150.0..=720.0).contains(&p))
        .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);
    let created_unix_s = options
        .created_at_iso
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map_or_else(|| Utc::now().timestamp(), |dt| dt.timestamp());
    let fit_timestamp =
        (created_unix_s - FIT_EPOCH_UNIX_S).clamp(1, i64::from(u32::MAX - 1)) as u32;

    let (sport, sub_sport, steps) = build_workout_steps(spec, ftp_watts, threshold_pace);
    let mut data: Vec<u8> = Vec::new();

    // 1. file_id (global msg 0, local msg 0)
    data.extend_from_slice(&[
        0x40, 0x00, 0x00, 0x00, 0x00, 5, 0, 1, 0x00, 1, 2, 0x84, 2, 2, 0x84, 3, 4, 0x8c, 4, 4, 0x86,
    ]);
    data.push(0x00);
    data.push(FIT_FILE_TYPE_WORKOUT);
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    let serial = hash_serial_number(&format!("{}:{fit_timestamp}", spec.name()));
    data.extend_from_slice(&serial.to_le_bytes());
    data.extend_from_slice(&fit_timestamp.to_le_bytes());

    // 2. workout (global msg 26, local msg 1)
    data.extend_from_slice(&[
        0x41,
        0x00,
        0x00,
        26,
        0x00,
        5,
        4,
        1,
        0x00,
        5,
        4,
        0x8c,
        6,
        2,
        0x84,
        8,
        WORKOUT_NAME_BYTES as u8,
        0x07,
        11,
        1,
        0x00,
    ]);
    data.push(0x01);
    data.push(sport);
    data.extend_from_slice(&0x0000_0020u32.to_le_bytes());
    data.extend_from_slice(&(steps.len() as u16).to_le_bytes());
    data.extend_from_slice(&encode_fixed_ascii(spec.name(), WORKOUT_NAME_BYTES));
    data.push(sub_sport);

    // 3. workout_step (global msg 27, local msg 2)
    data.extend_from_slice(&[
        0x42,
        0x00,
        0x00,
        27,
        0x00,
        9,
        254,
        2,
        0x84,
        0,
        STEP_NAME_BYTES as u8,
        0x07,
        1,
        1,
        0x00,
        2,
        4,
        0x86,
        3,
        1,
        0x00,
        4,
        4,
        0x86,
        5,
        4,
        0x86,
        6,
        4,
        0x86,
        7,
        1,
        0x00,
    ]);

    for step in &steps {
        data.push(0x02);
        data.extend_from_slice(&step.message_index.to_le_bytes());
        data.extend_from_slice(&encode_fixed_ascii(&step.name, STEP_NAME_BYTES));
        data.push(step.duration_type);
        data.extend_from_slice(&step.duration_value.to_le_bytes());
        data.push(step.target_type);
        data.extend_from_slice(&step.target_value.to_le_bytes());
        data.extend_from_slice(&step.custom_target_low.to_le_bytes());
        data.extend_from_slice(&step.custom_target_high.to_le_bytes());
        data.push(step.intensity);
    }

    let mut out = vec![0u8; 14 + data.len() + 2];
    out[0] = 14;
    out[1] = FIT_PROTOCOL_VERSION;
    out[2..4].copy_from_slice(&FIT_PROFILE_VERSION.to_le_bytes());
    out[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
    out[8..12].copy_from_slice(b".FIT");
    let header_crc = compute_fit_crc16(&out, 0, 12);
    out[12..14].copy_from_slice(&header_crc.to_le_bytes());
    out[14..14 + data.len()].copy_from_slice(&data);
    let file_crc = compute_fit_crc16(&out, 0, 14 + data.len());
    out[14 + data.len()..].copy_from_slice(&file_crc.to_le_bytes());
    out
}

const MAX_DECODED_WORKOUT_FIT_BYTES: usize = 16 * 1024 * 1024;

pub fn decode_fit_workout(bytes: &[u8]) -> DecodedFitWorkout {
    let invalid = || DecodedFitWorkout {
        valid_header: false,
        valid_header_crc: false,
        valid_file_crc: false,
        file_type: None,
        sport: None,
        sub_sport: None,
        workout_name: None,
        num_valid_steps: None,
        steps: Vec::new(),
    };
    if bytes.len() < 14 || bytes.len() > MAX_DECODED_WORKOUT_FIT_BYTES {
        return invalid();
    }

    let header_size = usize::from(bytes[0]);
    let data_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let valid_header = (header_size == 12 || header_size == 14)
        && &bytes[8..12] == b".FIT"
        && header_size
            .checked_add(data_size)
            .and_then(|n| n.checked_add(2))
            == Some(bytes.len());
    if !valid_header {
        return invalid();
    }
    let header_crc_stored = if header_size == 14 {
        u16::from_le_bytes([bytes[12], bytes[13]])
    } else {
        0
    };
    let expected_header_crc = compute_fit_crc16(bytes, 0, 12);
    let valid_header_crc =
        header_size == 12 || header_crc_stored == 0 || header_crc_stored == expected_header_crc;
    let data_end = bytes.len().min(header_size.saturating_add(data_size));
    let crc_start = if header_size == 14 && header_crc_stored != 0 {
        0
    } else {
        header_size
    };
    let expected_file_crc = compute_fit_crc16(bytes, crc_start, data_end);
    let valid_file_crc = data_end + 2 <= bytes.len()
        && u16::from_le_bytes([bytes[data_end], bytes[data_end + 1]]) == expected_file_crc;

    struct Def {
        little_endian: bool,
        global_msg: u16,
        fields: Vec<(u8, u8)>,
        dev_data_size: usize,
    }

    let mut defs: HashMap<u8, Def> = HashMap::new();
    let mut cursor = header_size;

    let mut file_type: Option<u8> = None;
    let mut sport: Option<u8> = None;
    let mut sub_sport: Option<u8> = None;
    let mut workout_name: Option<String> = None;
    let mut num_valid_steps: Option<u16> = None;
    let mut steps = Vec::new();

    while cursor < data_end {
        let hdr = bytes[cursor];
        cursor += 1;
        // Compressed-timestamp headers carry the local message type in bits 5-6 and are data-only.
        let compressed_timestamp = (hdr & 0x80) != 0;
        let is_def = !compressed_timestamp && (hdr & 0x40) != 0;
        let local_num = if compressed_timestamp {
            (hdr >> 5) & 0x03
        } else {
            hdr & 0x0f
        };

        if is_def {
            if cursor + 5 > data_end {
                break;
            }
            cursor += 1; // reserved
            let little_endian = bytes[cursor] == 0;
            cursor += 1;
            let global_msg = if little_endian {
                u16::from_le_bytes([bytes[cursor], bytes[cursor + 1]])
            } else {
                u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]])
            };
            cursor += 2;
            let num_fields = usize::from(bytes[cursor]);
            cursor += 1;
            if cursor + num_fields * 3 > data_end {
                break;
            }
            let mut fields = Vec::with_capacity(num_fields);
            for _ in 0..num_fields {
                fields.push((bytes[cursor], bytes[cursor + 1]));
                cursor += 3;
            }
            let mut dev_data_size = 0usize;
            if (hdr & 0x20) != 0 {
                let Some(&num_dev_fields) = bytes.get(cursor).filter(|_| cursor < data_end) else {
                    break;
                };
                cursor += 1;
                let num_dev_fields = usize::from(num_dev_fields);
                if cursor + num_dev_fields * 3 > data_end {
                    break;
                }
                for _ in 0..num_dev_fields {
                    dev_data_size += usize::from(bytes[cursor + 1]);
                    cursor += 3;
                }
            }
            defs.insert(
                local_num,
                Def {
                    little_endian,
                    global_msg,
                    fields,
                    dev_data_size,
                },
            );
            continue;
        }

        let Some(def) = defs.get(&local_num) else {
            break;
        };
        let record_byte_len = def
            .fields
            .iter()
            .map(|&(_, s)| usize::from(s))
            .sum::<usize>()
            .saturating_add(def.dev_data_size);
        if record_byte_len == 0 {
            break;
        }
        let mut step_rec = DecodedFitWorkoutStep {
            message_index: 0,
            name: String::new(),
            duration_type: 0,
            duration_value: 0,
            target_type: 0,
            target_value: 0,
            custom_target_low: 0,
            custom_target_high: 0,
            intensity: 0,
        };
        let mut truncated = false;

        for &(fnum, fsize_u8) in &def.fields {
            let fsize = usize::from(fsize_u8);
            if cursor + fsize > data_end {
                cursor = data_end;
                truncated = true;
                break;
            }
            let off = cursor;
            cursor += fsize;
            let read_u = || -> u32 {
                match fsize {
                    1 => u32::from(bytes[off]),
                    2 => u32::from(if def.little_endian {
                        u16::from_le_bytes([bytes[off], bytes[off + 1]])
                    } else {
                        u16::from_be_bytes([bytes[off], bytes[off + 1]])
                    }),
                    4 => {
                        if def.little_endian {
                            u32::from_le_bytes([
                                bytes[off],
                                bytes[off + 1],
                                bytes[off + 2],
                                bytes[off + 3],
                            ])
                        } else {
                            u32::from_be_bytes([
                                bytes[off],
                                bytes[off + 1],
                                bytes[off + 2],
                                bytes[off + 3],
                            ])
                        }
                    }
                    _ => 0,
                }
            };

            match (def.global_msg, fnum) {
                (0, 0) => file_type = Some(read_u() as u8),
                (26, 4) => sport = Some(read_u() as u8),
                (26, 6) => num_valid_steps = Some(read_u() as u16),
                (26, 8) => workout_name = Some(decode_fixed_ascii(&bytes[off..off + fsize])),
                (26, 11) => sub_sport = Some(read_u() as u8),
                (27, 254) => step_rec.message_index = read_u() as u16,
                (27, 0) => step_rec.name = decode_fixed_ascii(&bytes[off..off + fsize]),
                (27, 1) => step_rec.duration_type = read_u() as u8,
                (27, 2) => step_rec.duration_value = read_u(),
                (27, 3) => step_rec.target_type = read_u() as u8,
                (27, 4) => step_rec.target_value = read_u(),
                (27, 5) => step_rec.custom_target_low = read_u(),
                (27, 6) => step_rec.custom_target_high = read_u(),
                (27, 7) => step_rec.intensity = read_u() as u8,
                _ => {}
            }
        }

        if truncated || cursor.saturating_add(def.dev_data_size) > data_end {
            break;
        }
        cursor = cursor.saturating_add(def.dev_data_size);

        if def.global_msg == 27 && !def.fields.is_empty() && steps.len() < 1_000 {
            steps.push(step_rec);
        }
    }

    DecodedFitWorkout {
        valid_header,
        valid_header_crc,
        valid_file_crc,
        file_type,
        sport,
        sub_sport,
        workout_name,
        num_valid_steps,
        steps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap_fit(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; 14 + data.len() + 2];
        out[0] = 14;
        out[1] = FIT_PROTOCOL_VERSION;
        out[2..4].copy_from_slice(&FIT_PROFILE_VERSION.to_le_bytes());
        out[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
        out[8..12].copy_from_slice(b".FIT");
        let header_crc = compute_fit_crc16(&out, 0, 12);
        out[12..14].copy_from_slice(&header_crc.to_le_bytes());
        out[14..14 + data.len()].copy_from_slice(data);
        let file_crc = compute_fit_crc16(&out, 0, 14 + data.len());
        out[14 + data.len()..].copy_from_slice(&file_crc.to_le_bytes());
        out
    }

    #[test]
    fn decoder_skips_developer_fields_and_compressed_timestamps() {
        let data = [
            // workout_step definition (local 1) with one developer field of 2 bytes
            0x61, 0x00, 0x00, 27, 0x00, 1, 1, 1, 0x00, 1, 0, 2, 1,
            // normal data message: duration_type = 0 + 2 developer bytes
            0x01, 0, 0xaa,
            0xbb, // compressed-timestamp data message (local 1): duration_type = 5
            0xa5, 5, 0xcc, 0xdd, // normal data message again to prove alignment is preserved
            0x01, 1, 0xee, 0xff,
        ];
        let decoded = decode_fit_workout(&wrap_fit(&data));
        assert!(decoded.valid_header && decoded.valid_file_crc);
        let types: Vec<u8> = decoded.steps.iter().map(|s| s.duration_type).collect();
        assert_eq!(types, vec![0, 5, 1]);
    }

    #[test]
    fn warns_when_workout_exceeds_garmin_step_limit() -> Result<(), serde_json::Error> {
        let spec = |n: usize| -> Result<AnyWorkoutSpec, serde_json::Error> {
            let steps: Vec<_> = (0..n)
                .map(|_| serde_json::json!({"type": "steady", "duration_s": 60, "target_ftp": 0.6}))
                .collect();
            let ws = serde_json::from_value(serde_json::json!({
                "schema_version": 1, "name": "Many steps", "steps": steps
            }))?;
            Ok(AnyWorkoutSpec::Cycling(ws))
        };
        let ok = spec(GARMIN_MAX_WORKOUT_STEPS)?;
        assert_eq!(fit_workout_step_count(&ok), GARMIN_MAX_WORKOUT_STEPS);
        assert!(fit_workout_step_limit_warning(&ok).is_none());
        let too_many = spec(GARMIN_MAX_WORKOUT_STEPS + 1)?;
        assert!(fit_workout_step_limit_warning(&too_many).is_some());
        Ok(())
    }
}
