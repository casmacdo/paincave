#[cfg(feature = "full")]
use std::sync::LazyLock;

#[cfg(feature = "full")]
use regex::Regex;
use serde::{Deserialize, Serialize};

#[cfg(feature = "full")]
static RE_RPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:rpe\s*(\d+(?:\.\d+)?)|(\d+(?:\.\d+)?)\s*rpe)")
        .unwrap_or_else(|_| unreachable!())
});
#[cfg(feature = "full")]
static RE_RIR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:(\d+(?:\.\d+)?)\s*rir|rir\s*(\d+(?:\.\d+)?))")
        .unwrap_or_else(|_| unreachable!())
});

use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::PowerZoneSeconds;

pub const STRENGTH_WORKOUT_CATEGORIES: [&str; 7] = [
    "full_body",
    "lower_body",
    "upper_body",
    "core_stability",
    "power_plyo",
    "mobility_prehab",
    "custom",
];

pub const STRENGTH_MOVEMENT_PATTERNS: [&str; 10] = [
    "squat",
    "hinge",
    "lunge",
    "push",
    "pull",
    "core",
    "plyo",
    "carry",
    "full_body",
    "mobility",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StrengthWorkoutCategory {
    FullBody,
    LowerBody,
    UpperBody,
    CoreStability,
    PowerPlyo,
    MobilityPrehab,
    #[default]
    Custom,
}

impl StrengthWorkoutCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FullBody => "full_body",
            Self::LowerBody => "lower_body",
            Self::UpperBody => "upper_body",
            Self::CoreStability => "core_stability",
            Self::PowerPlyo => "power_plyo",
            Self::MobilityPrehab => "mobility_prehab",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StrengthMovementPattern {
    Squat,
    Hinge,
    Lunge,
    Push,
    Pull,
    Core,
    Plyo,
    Carry,
    #[default]
    FullBody,
    Mobility,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StrengthBlockType {
    Warmup,
    #[default]
    Main,
    Superset,
    Circuit,
    Accessory,
    Mobility,
}

impl StrengthBlockType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warmup => "warmup",
            Self::Main => "main",
            Self::Superset => "superset",
            Self::Circuit => "circuit",
            Self::Accessory => "accessory",
            Self::Mobility => "mobility",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(untagged)]
pub enum StrengthReps {
    Int(#[cfg_attr(feature = "codegen", schemars(range(min = 1, max = 200)))] u16),
    Text(#[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 40)))] String),
}

impl StrengthReps {
    pub fn display_short(&self) -> String {
        match self {
            Self::Int(n) => format!("{n}r"),
            Self::Text(s) => s.clone(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Int(n) => {
                if !(1..=200).contains(n) {
                    return Err("exercise reps int must be 1..=200".to_string());
                }
            }
            Self::Text(s) => {
                let t = s.trim();
                if t.is_empty() || t.chars().count() > 40 {
                    return Err("exercise reps text must be 1..=40 characters".to_string());
                }
            }
        }
        Ok(())
    }
}

fn default_rest_s() -> u16 {
    90
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StrengthExercise {
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 120)))]
    pub name: String,
    #[serde(default)]
    pub movement_pattern: StrengthMovementPattern,
    #[cfg_attr(feature = "codegen", schemars(range(min = 1, max = 20)))]
    pub sets: u16,
    pub reps: StrengthReps,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 40)))]
    pub target_rpe_or_rir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(max = 120)))]
    pub load_notes: Option<String>,
    #[serde(default = "default_rest_s")]
    #[cfg_attr(feature = "codegen", schemars(range(max = 600)))]
    pub rest_s: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(max = 24)))]
    pub tempo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(max = 240)))]
    pub notes: Option<String>,
}

impl StrengthExercise {
    pub fn validate(&mut self) -> Result<(), String> {
        self.name = self.name.trim().to_string();
        if self.name.is_empty() || self.name.chars().count() > 120 {
            return Err("exercise name must be 1..=120 characters".to_string());
        }
        if !(1..=20).contains(&self.sets) {
            return Err("exercise sets must be 1..=20".to_string());
        }
        self.reps.validate()?;
        if self.rest_s > 600 {
            return Err("exercise rest_s must be 0..=600".to_string());
        }
        if let Some(rpe) = &self.target_rpe_or_rir {
            let t = rpe.trim();
            if t.is_empty() || t.chars().count() > 40 {
                return Err("target_rpe_or_rir must be 1..=40 characters".to_string());
            }
        }
        if let Some(ln) = &self.load_notes
            && ln.trim().chars().count() > 120
        {
            return Err("load_notes max length is 120".to_string());
        }
        if let Some(tempo) = &self.tempo
            && tempo.trim().chars().count() > 24
        {
            return Err("tempo max length is 24".to_string());
        }
        if let Some(notes) = &self.notes
            && notes.trim().chars().count() > 240
        {
            return Err("exercise notes max length is 240".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StrengthBlock {
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 80)))]
    pub label: String,
    #[serde(default)]
    pub block_type: StrengthBlockType,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 20)))]
    pub exercises: Vec<StrengthExercise>,
}

impl StrengthBlock {
    pub fn validate(&mut self) -> Result<(), String> {
        self.label = self.label.trim().to_string();
        if self.label.is_empty() || self.label.chars().count() > 80 {
            return Err("strength block label must be 1..=80 characters".to_string());
        }
        if self.exercises.is_empty() || self.exercises.len() > 20 {
            return Err("strength block must contain 1..=20 exercises".to_string());
        }
        for ex in &mut self.exercises {
            ex.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StrengthWorkoutSpec {
    #[cfg_attr(feature = "codegen", schemars(range(min = 1, max = 1)))]
    pub schema_version: u32,
    #[cfg_attr(feature = "codegen", schemars(regex(pattern = "^strength$")))]
    pub sport: String,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 120)))]
    pub name: String,
    #[serde(default)]
    #[cfg_attr(feature = "codegen", schemars(length(max = 1000)))]
    pub description: String,
    #[serde(default)]
    pub category: StrengthWorkoutCategory,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 10, max = 180)))]
    pub estimated_duration_min: Option<u16>,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 12)))]
    pub blocks: Vec<StrengthBlock>,
}

impl StrengthWorkoutSpec {
    pub fn validate(&mut self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("schema_version must be 1".to_string());
        }
        if self.sport != "strength" {
            return Err("strength workout sport must be 'strength'".to_string());
        }
        self.name = self.name.trim().to_string();
        if self.name.is_empty() || self.name.chars().count() > 120 {
            return Err("strength workout name must be 1..=120 characters".to_string());
        }
        self.description = self.description.trim().to_string();
        if self.description.chars().count() > 1000 {
            return Err("strength workout description max length is 1000".to_string());
        }
        if let Some(m) = self.estimated_duration_min
            && !(10..=180).contains(&m)
        {
            return Err("estimated_duration_min must be 10..=180".to_string());
        }
        if self.blocks.is_empty() || self.blocks.len() > 12 {
            return Err("strength workout must contain 1..=12 blocks".to_string());
        }
        for b in &mut self.blocks {
            b.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct StrengthWorkoutLoadPrediction {
    pub duration_s: u32,
    pub np_watts: Option<u16>,
    pub intensity_factor: f64,
    pub tss: f64,
    pub total_sets: u32,
    pub is_heavy_lower_body: bool,
    pub zone_seconds: PowerZoneSeconds,
}

fn parse_rpe_intensity(target: Option<&str>) -> f64 {
    let Some(t) = target else {
        return 7.0;
    };
    #[cfg(all(feature = "wasm-client", not(feature = "full")))]
    {
        let lower = t.to_ascii_lowercase();
        if lower.contains("rir")
            && let Some(val) = first_decimal_number(&lower)
        {
            return (10.0 - val).clamp(1.0, 10.0);
        }
        if let Some(val) = first_decimal_number(&lower) {
            return val.clamp(1.0, 10.0);
        }
        7.0
    }
    #[cfg(feature = "full")]
    {
        if let Some(caps) = RE_RPE.captures(t)
            && let Some(m) = caps.get(1).or_else(|| caps.get(2))
            && let Ok(val) = m.as_str().parse::<f64>()
            && val.is_finite()
        {
            return val.clamp(1.0, 10.0);
        }
        if let Some(caps) = RE_RIR.captures(t)
            && let Some(m) = caps.get(1).or_else(|| caps.get(2))
            && let Ok(val) = m.as_str().parse::<f64>()
            && val.is_finite()
        {
            return (10.0 - val).clamp(1.0, 10.0);
        }
        7.0
    }
}

#[cfg(all(feature = "wasm-client", not(feature = "full")))]
fn first_decimal_number(text: &str) -> Option<f64> {
    let mut start: Option<usize> = None;
    for (index, byte) in text.bytes().enumerate() {
        if byte.is_ascii_digit() || byte == b'.' {
            start.get_or_insert(index);
        } else if let Some(begin) = start.take()
            && let Ok(value) = text[begin..index].parse::<f64>()
        {
            return Some(value);
        }
    }
    start.and_then(|begin| text[begin..].parse::<f64>().ok())
}

pub fn is_heavy_lower_body_strength(spec: &StrengthWorkoutSpec) -> bool {
    let mut lower_body_working_sets = 0u32;
    let mut high_rpe_lower = false;

    for block in &spec.blocks {
        if matches!(
            block.block_type,
            StrengthBlockType::Warmup | StrengthBlockType::Mobility
        ) {
            continue;
        }
        for ex in &block.exercises {
            if matches!(
                ex.movement_pattern,
                StrengthMovementPattern::Squat
                    | StrengthMovementPattern::Hinge
                    | StrengthMovementPattern::Lunge
                    | StrengthMovementPattern::Plyo
            ) {
                lower_body_working_sets += u32::from(ex.sets);
                if parse_rpe_intensity(ex.target_rpe_or_rir.as_deref()) >= 7.5
                    || ex.movement_pattern == StrengthMovementPattern::Plyo
                {
                    high_rpe_lower = true;
                }
            }
        }
    }

    matches!(
        spec.category,
        StrengthWorkoutCategory::LowerBody | StrengthWorkoutCategory::PowerPlyo
    ) || (lower_body_working_sets >= 6 && high_rpe_lower)
        || lower_body_working_sets >= 9
}

pub fn predict_strength_workout_load(spec: &StrengthWorkoutSpec) -> StrengthWorkoutLoadPrediction {
    let mut total_sets = 0u32;
    let mut working_sets = 0u32;
    let mut rpe_sum = 0.0_f64;
    let mut estimated_sec = 0.0_f64;

    for block in &spec.blocks {
        let is_warmup = matches!(
            block.block_type,
            StrengthBlockType::Warmup | StrengthBlockType::Mobility
        );
        let work_sec_per_set = if is_warmup { 35.0 } else { 45.0 };
        for ex in &block.exercises {
            let sets_u32 = u32::from(ex.sets);
            total_sets += sets_u32;
            estimated_sec += f64::from(ex.sets) * (work_sec_per_set + f64::from(ex.rest_s));
            if !is_warmup {
                working_sets += sets_u32;
                rpe_sum +=
                    parse_rpe_intensity(ex.target_rpe_or_rir.as_deref()) * f64::from(ex.sets);
            }
        }
    }

    let duration_s = match spec.estimated_duration_min {
        Some(m) => u32::from(m) * 60,
        None => js_round(estimated_sec).max(600.0) as u32,
    };
    let avg_rpe = if working_sets > 0 {
        rpe_sum / f64::from(working_sets)
    } else {
        5.5
    };
    let intensity_factor = to_fixed_dp((0.45 + avg_rpe * 0.04).clamp(0.5, 0.85), 3);
    let tss = to_fixed_dp(
        (f64::from(duration_s) / 3600.0) * intensity_factor * intensity_factor * 90.0,
        1,
    );

    StrengthWorkoutLoadPrediction {
        duration_s,
        np_watts: None,
        intensity_factor,
        tss,
        total_sets,
        is_heavy_lower_body: is_heavy_lower_body_strength(spec),
        zone_seconds: PowerZoneSeconds {
            z1: duration_s,
            ..PowerZoneSeconds::default()
        },
    }
}
