use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::Value;

use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::PowerZoneSeconds;
use crate::workout::schema::RepeatLiteral;

pub const RUN_WORKOUT_CATEGORIES: [&str; 10] = [
    "recovery",
    "easy",
    "long_run",
    "tempo",
    "threshold",
    "intervals",
    "hills",
    "strides",
    "race",
    "custom",
];

pub const RUN_PACE_ZONES: [&str; 6] = [
    "recovery",
    "easy",
    "marathon",
    "threshold",
    "interval",
    "repetition",
];

pub const RUN_HR_ZONES: [&str; 5] = ["Z1", "Z2", "Z3", "Z4", "Z5"];

pub const DEFAULT_THRESHOLD_PACE_S_PER_KM: f64 = 270.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RunWorkoutCategory {
    Recovery,
    Easy,
    LongRun,
    Tempo,
    Threshold,
    Intervals,
    Hills,
    Strides,
    Race,
    #[default]
    Custom,
}

impl RunWorkoutCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recovery => "recovery",
            Self::Easy => "easy",
            Self::LongRun => "long_run",
            Self::Tempo => "tempo",
            Self::Threshold => "threshold",
            Self::Intervals => "intervals",
            Self::Hills => "hills",
            Self::Strides => "strides",
            Self::Race => "race",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RunPaceZone {
    Recovery,
    Easy,
    Marathon,
    Threshold,
    Interval,
    Repetition,
}

impl RunPaceZone {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recovery => "recovery",
            Self::Easy => "easy",
            Self::Marathon => "marathon",
            Self::Threshold => "threshold",
            Self::Interval => "interval",
            Self::Repetition => "repetition",
        }
    }

    pub fn multiplier(self) -> f64 {
        match self {
            Self::Recovery => 1.28,
            Self::Easy => 1.18,
            Self::Marathon => 1.07,
            Self::Threshold => 1.0,
            Self::Interval => 0.92,
            Self::Repetition => 0.86,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub enum RunHrZone {
    Z1,
    Z2,
    Z3,
    Z4,
    Z5,
}

impl RunHrZone {
    pub fn zone_number(self) -> u8 {
        match self {
            Self::Z1 => 1,
            Self::Z2 => 2,
            Self::Z3 => 3,
            Self::Z4 => 4,
            Self::Z5 => 5,
        }
    }

    pub fn intensity_factor(self) -> f64 {
        match self {
            Self::Z1 => 0.65,
            Self::Z2 => 0.78,
            Self::Z3 => 0.88,
            Self::Z4 => 0.98,
            Self::Z5 => 1.08,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RunAtomicStepType {
    Warmup,
    Steady,
    Interval,
    Recovery,
    Cooldown,
}

impl RunAtomicStepType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warmup => "warmup",
            Self::Steady => "steady",
            Self::Interval => "interval",
            Self::Recovery => "recovery",
            Self::Cooldown => "cooldown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RunAtomicStep {
    #[serde(rename = "type")]
    pub step_type: RunAtomicStepType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 10, max = 21600)))]
    pub duration_s: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 50, max = 100000)))]
    pub distance_m: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace_zone: Option<RunPaceZone>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(inner(range(min = 120.0, max = 900.0))))]
    pub pace_range_s_per_km: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hr_zone: Option<RunHrZone>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(inner(range(min = 60, max = 230))))]
    pub hr_range_bpm: Option<[u16; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 1.0, max = 10.0)))]
    pub rpe: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_target: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 80)))]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 200)))]
    pub text_cue: Option<String>,
}

impl RunAtomicStep {
    pub fn validate(&self) -> Result<(), String> {
        if self.duration_s.is_some() == self.distance_m.is_some() {
            return Err(
                "running step must specify exactly one of duration_s or distance_m".to_string(),
            );
        }
        if let Some(d) = self.duration_s
            && !(10..=21600).contains(&d)
        {
            return Err("running step duration_s must be within 10..=21600".to_string());
        }
        if let Some(dist) = self.distance_m
            && !(50..=100_000).contains(&dist)
        {
            return Err("running step distance_m must be within 50..=100000".to_string());
        }
        if let Some([a, b]) = self.pace_range_s_per_km
            && (!a.is_finite()
                || !b.is_finite()
                || !(120.0..=900.0).contains(&a)
                || !(120.0..=900.0).contains(&b))
        {
            return Err("pace_range_s_per_km values must be within 120..=900".to_string());
        }
        if let Some([a, b]) = self.hr_range_bpm
            && (!(60..=230).contains(&a) || !(60..=230).contains(&b))
        {
            return Err("hr_range_bpm values must be within 60..=230".to_string());
        }
        if let Some(rpe) = self.rpe
            && (!rpe.is_finite() || !(1.0..=10.0).contains(&rpe))
        {
            return Err("rpe must be within 1..=10".to_string());
        }
        let has_intensity_target = self.pace_zone.is_some()
            || self.pace_range_s_per_km.is_some()
            || self.hr_zone.is_some()
            || self.hr_range_bpm.is_some()
            || self.rpe.is_some()
            || self.open_target.is_some_and(|open| open);
        if matches!(
            self.step_type,
            RunAtomicStepType::Steady | RunAtomicStepType::Interval
        ) && !has_intensity_target
        {
            return Err(
                "running steady and interval steps must specify pace, HR, RPE, or open_target"
                    .to_string(),
            );
        }
        if let Some(l) = &self.label {
            let t = l.trim();
            if t.is_empty() || t.chars().count() > 80 {
                return Err("running step label must be 1..=80 characters".to_string());
            }
        }
        if let Some(q) = &self.text_cue {
            let t = q.trim();
            if t.is_empty() || t.chars().count() > 200 {
                return Err("running step text_cue must be 1..=200 characters".to_string());
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RunRepeatStep {
    #[serde(rename = "type")]
    pub step_type: RepeatLiteral,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 80)))]
    pub label: Option<String>,
    #[cfg_attr(feature = "codegen", schemars(range(min = 2, max = 50)))]
    pub count: u16,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 12)))]
    pub steps: Vec<RunAtomicStep>,
}

impl RunRepeatStep {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(l) = &self.label {
            let t = l.trim();
            if t.is_empty() || t.chars().count() > 80 {
                return Err("running repeat label must be 1..=80 characters".to_string());
            }
        }
        if !(2..=50).contains(&self.count) {
            return Err("running repeat count must be within 2..=50".to_string());
        }
        if self.steps.is_empty() || self.steps.len() > 12 {
            return Err("running repeat steps must contain 1..=12 steps".to_string());
        }
        for s in &self.steps {
            s.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[cfg_attr(feature = "codegen", ts(untagged))]
#[cfg_attr(feature = "codegen", schemars(untagged))]
pub enum RunWorkoutStep {
    Repeat(RunRepeatStep),
    Atomic(RunAtomicStep),
}

impl Serialize for RunWorkoutStep {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Repeat(repeat) => repeat.serialize(serializer),
            Self::Atomic(atomic) => atomic.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for RunWorkoutStep {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Value::deserialize(deserializer)?;
        if let Some(duration) = value.get("duration_s").and_then(Value::as_i64)
            && duration < 0
        {
            return Err(D::Error::custom(
                "running step field 'duration_s' must be a positive integer",
            ));
        }
        if let Some(steps) = value.get("steps").and_then(Value::as_array) {
            for step in steps {
                if let Some(duration) = step.get("duration_s").and_then(Value::as_i64)
                    && duration < 0
                {
                    return Err(D::Error::custom(
                        "running step field 'duration_s' must be a positive integer",
                    ));
                }
            }
        }
        let step_type = value
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| D::Error::custom("running workout step requires string field 'type'"))?;
        if step_type == "repeat" {
            return serde_json::from_value::<RunRepeatStep>(value)
                .map(Self::Repeat)
                .map_err(D::Error::custom);
        }
        serde_json::from_value::<RunAtomicStep>(value)
            .map(Self::Atomic)
            .map_err(D::Error::custom)
    }
}

impl RunWorkoutStep {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Repeat(r) => r.validate(),
            Self::Atomic(a) => a.validate(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RunWorkoutSpec {
    #[cfg_attr(feature = "codegen", schemars(range(min = 1, max = 1)))]
    pub schema_version: u32,
    #[cfg_attr(feature = "codegen", schemars(regex(pattern = "^running$")))]
    pub sport: String,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 120)))]
    pub name: String,
    #[serde(default)]
    #[cfg_attr(feature = "codegen", schemars(length(max = 1000)))]
    pub description: String,
    #[serde(default)]
    pub category: RunWorkoutCategory,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 100)))]
    pub steps: Vec<RunWorkoutStep>,
}

impl RunWorkoutSpec {
    pub fn validate(&mut self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("schema_version must be 1".to_string());
        }
        if self.sport != "running" {
            return Err("running workout sport must be 'running'".to_string());
        }
        self.name = self.name.trim().to_string();
        if self.name.is_empty() || self.name.chars().count() > 120 {
            return Err("running workout name must be 1..=120 characters".to_string());
        }
        self.description = self.description.trim().to_string();
        if self.description.chars().count() > 1000 {
            return Err("running workout description max length is 1000".to_string());
        }
        if self.steps.is_empty() || self.steps.len() > 100 {
            return Err("running workout steps must contain 1..=100 entries".to_string());
        }
        for s in &self.steps {
            s.validate()?;
        }
        let expanded = flattened_run_step_count(self);
        if expanded > MAX_FLATTENED_RUN_STEPS {
            return Err(run_step_limit_error(expanded));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct FlattenedRunStep {
    pub step_index: usize,
    #[serde(rename = "type")]
    pub step_type: RunAtomicStepType,
    pub label: String,
    pub duration_s: u32,
    pub distance_m: u32,
    pub target_pace_s_per_km: f64,
    pub pace_zone: Option<RunPaceZone>,
    pub hr_zone: Option<RunHrZone>,
    pub intensity_factor: f64,
    pub is_work_interval: bool,
    pub text_cue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RunWorkoutLoadPrediction {
    pub duration_s: u32,
    pub distance_m: u32,
    pub np_watts: Option<u16>,
    pub intensity_factor: f64,
    pub tss: f64,
    pub avg_pace_s_per_km: f64,
    pub is_quality_session: bool,
    pub zone_seconds: PowerZoneSeconds,
}

fn sanitize_threshold_pace(tp: f64) -> f64 {
    if tp.is_finite() && (150.0..=720.0).contains(&tp) {
        tp
    } else {
        DEFAULT_THRESHOLD_PACE_S_PER_KM
    }
}

const MAX_FLATTENED_RUN_STEPS: usize = crate::workout::flatten::MAX_FLATTENED_STEPS;

/// Pace as a multiple of threshold pace for an RPE (1..=10), linearly interpolated.
fn rpe_pace_multiplier(rpe: f64) -> f64 {
    const TABLE: [f64; 10] = [1.35, 1.30, 1.24, 1.18, 1.12, 1.07, 1.0, 0.95, 0.90, 0.86];
    let pos = rpe.clamp(1.0, 10.0) - 1.0;
    if pos >= 9.0 {
        return TABLE[9];
    }
    let lo = pos.floor() as usize;
    let frac = pos - pos.floor();
    TABLE[lo] + (TABLE[lo + 1] - TABLE[lo]) * frac
}

/// Intensity factor for a heart rate expressed as a fraction of LTHR, linearly interpolated.
fn hr_fraction_intensity_factor(frac: f64) -> f64 {
    const POINTS: [(f64, f64); 6] = [
        (0.70, 0.55),
        (0.81, 0.65),
        (0.89, 0.78),
        (0.95, 0.88),
        (1.00, 0.98),
        (1.06, 1.08),
    ];
    if frac <= POINTS[0].0 {
        return POINTS[0].1;
    }
    for w in POINTS.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if frac <= x1 {
            return y0 + (y1 - y0) * (frac - x0) / (x1 - x0);
        }
    }
    POINTS[POINTS.len() - 1].1
}

pub fn estimate_run_step_pace_s_per_km(step: &RunAtomicStep, threshold_pace_s_per_km: f64) -> f64 {
    estimate_run_step_pace_with_lthr(step, threshold_pace_s_per_km, None)
}

/// Like [`estimate_run_step_pace_s_per_km`], additionally mapping `hr_range_bpm` through `lthr_bpm`.
pub fn estimate_run_step_pace_with_lthr(
    step: &RunAtomicStep,
    threshold_pace_s_per_km: f64,
    lthr_bpm: Option<u16>,
) -> f64 {
    let tp = sanitize_threshold_pace(threshold_pace_s_per_km);
    if let Some([p0, p1]) = step.pace_range_s_per_km
        && p0.is_finite()
        && p1.is_finite()
        && p0 > 0.0
        && p1 > 0.0
    {
        return (p0 + p1) / 2.0;
    }
    if let Some(pz) = step.pace_zone {
        return tp * pz.multiplier();
    }
    if let Some(hz) = step.hr_zone {
        return tp / hz.intensity_factor();
    }
    if let (Some([h0, h1]), Some(lthr)) = (step.hr_range_bpm, lthr_bpm)
        && lthr > 0
    {
        let frac = (f64::from(h0) + f64::from(h1)) / 2.0 / f64::from(lthr);
        return tp / hr_fraction_intensity_factor(frac);
    }
    if let Some(rpe) = step.rpe.filter(|r| r.is_finite()) {
        return tp * rpe_pace_multiplier(rpe);
    }
    match step.step_type {
        RunAtomicStepType::Interval => tp * RunPaceZone::Threshold.multiplier(),
        RunAtomicStepType::Warmup
        | RunAtomicStepType::Cooldown
        | RunAtomicStepType::Recovery
        | RunAtomicStepType::Steady => tp * RunPaceZone::Easy.multiplier(),
    }
}

/// Number of atomic steps `spec` expands to once repeats are unrolled.
fn flattened_run_step_count(spec: &RunWorkoutSpec) -> usize {
    spec.steps
        .iter()
        .map(|s| match s {
            RunWorkoutStep::Repeat(r) => usize::from(r.count) * r.steps.len(),
            RunWorkoutStep::Atomic(_) => 1,
        })
        .sum()
}

fn run_step_limit_error(count: usize) -> String {
    format!(
        "running workout expands to {count} steps, exceeding the {MAX_FLATTENED_RUN_STEPS}-step limit"
    )
}

pub fn flatten_run_workout(
    spec: &RunWorkoutSpec,
    threshold_pace_s_per_km: f64,
) -> Result<Vec<FlattenedRunStep>, String> {
    flatten_run_workout_with_lthr(spec, threshold_pace_s_per_km, None)
}

/// Like [`flatten_run_workout`], mapping `hr_range_bpm` targets through `lthr_bpm` when provided.
pub fn flatten_run_workout_with_lthr(
    spec: &RunWorkoutSpec,
    threshold_pace_s_per_km: f64,
    lthr_bpm: Option<u16>,
) -> Result<Vec<FlattenedRunStep>, String> {
    let count = flattened_run_step_count(spec);
    if count > MAX_FLATTENED_RUN_STEPS {
        return Err(run_step_limit_error(count));
    }
    let tp = sanitize_threshold_pace(threshold_pace_s_per_km);
    let mut out = Vec::with_capacity(count);

    let mut push_atomic = |step: &RunAtomicStep, repeat_prefix: Option<&str>| {
        let raw_pace = estimate_run_step_pace_with_lthr(step, tp, lthr_bpm);
        let pace = if raw_pace.is_finite() && raw_pace > 0.0 {
            raw_pace
        } else {
            tp * RunPaceZone::Easy.multiplier()
        };
        let duration_s = match step.duration_s {
            Some(d) => d,
            None => {
                js_round((f64::from(step.distance_m.unwrap_or(0)) / 1000.0) * pace).max(10.0) as u32
            }
        };
        let distance_m = match step.distance_m {
            Some(dist) => dist,
            None => js_round((f64::from(duration_s) / pace) * 1000.0).max(10.0) as u32,
        };
        let intensity_factor = to_fixed_dp((tp / pace).clamp(0.5, 1.4), 3);
        let is_work = step.step_type == RunAtomicStepType::Interval
            || matches!(
                step.pace_zone,
                Some(RunPaceZone::Threshold | RunPaceZone::Interval | RunPaceZone::Repetition)
            )
            || intensity_factor >= 0.95;

        let base_label = step
            .label
            .as_deref()
            .or_else(|| step.pace_zone.map(RunPaceZone::as_str))
            .unwrap_or_else(|| step.step_type.as_str());
        let label = match repeat_prefix {
            Some(prefix) => format!("{prefix} {base_label}"),
            None => base_label.to_string(),
        };

        out.push(FlattenedRunStep {
            step_index: out.len(),
            step_type: step.step_type,
            label,
            duration_s,
            distance_m,
            target_pace_s_per_km: to_fixed_dp(pace, 1),
            pace_zone: step.pace_zone,
            hr_zone: step.hr_zone,
            intensity_factor,
            is_work_interval: is_work,
            text_cue: step.text_cue.clone(),
        });
    };

    for step in &spec.steps {
        match step {
            RunWorkoutStep::Repeat(rep) => {
                for r in 1..=rep.count {
                    let prefix = match &rep.label {
                        Some(lbl) => format!("{lbl} {r}/{}", rep.count),
                        None => format!("Rep {r}/{}", rep.count),
                    };
                    for inner in &rep.steps {
                        push_atomic(inner, Some(&prefix));
                    }
                }
            }
            RunWorkoutStep::Atomic(atomic) => {
                push_atomic(atomic, None);
            }
        }
    }

    Ok(out)
}

pub fn predict_run_workout_load(
    spec: &RunWorkoutSpec,
    threshold_pace_s_per_km: f64,
) -> RunWorkoutLoadPrediction {
    predict_run_workout_load_with_lthr(spec, threshold_pace_s_per_km, None)
}

pub fn predict_run_workout_load_with_lthr(
    spec: &RunWorkoutSpec,
    threshold_pace_s_per_km: f64,
    lthr_bpm: Option<u16>,
) -> RunWorkoutLoadPrediction {
    // Oversized specs are rejected by validation; they predict as empty here.
    let flat =
        flatten_run_workout_with_lthr(spec, threshold_pace_s_per_km, lthr_bpm).unwrap_or_default();
    let mut total_duration_s = 0u32;
    let mut total_distance_m = 0u32;
    let mut weighted_if_sq = 0.0_f64;
    let mut quality_seconds = 0u32;
    let mut zones = PowerZoneSeconds::default();

    for s in &flat {
        total_duration_s = total_duration_s.saturating_add(s.duration_s);
        total_distance_m = total_distance_m.saturating_add(s.distance_m);
        weighted_if_sq += f64::from(s.duration_s) * s.intensity_factor * s.intensity_factor;
        if s.is_work_interval {
            quality_seconds = quality_seconds.saturating_add(s.duration_s);
        }
        if s.intensity_factor < 0.78 {
            zones.z1 = zones.z1.saturating_add(s.duration_s);
        } else if s.intensity_factor < 0.88 {
            zones.z2 = zones.z2.saturating_add(s.duration_s);
        } else if s.intensity_factor < 0.95 {
            zones.z3 = zones.z3.saturating_add(s.duration_s);
        } else if s.intensity_factor < 1.03 {
            zones.z4 = zones.z4.saturating_add(s.duration_s);
        } else if s.intensity_factor < 1.12 {
            zones.z5 = zones.z5.saturating_add(s.duration_s);
        } else {
            zones.z6 = zones.z6.saturating_add(s.duration_s);
        }
    }

    let effective_if = if total_duration_s > 0 {
        (weighted_if_sq / f64::from(total_duration_s)).sqrt()
    } else {
        0.75
    };
    let tss = (f64::from(total_duration_s) / 3600.0) * effective_if * effective_if * 100.0;
    let avg_pace = if total_distance_m > 0 {
        to_fixed_dp(
            f64::from(total_duration_s) / (f64::from(total_distance_m) / 1000.0),
            1,
        )
    } else {
        sanitize_threshold_pace(threshold_pace_s_per_km) * 1.15
    };

    let is_quality = matches!(
        spec.category,
        RunWorkoutCategory::Tempo
            | RunWorkoutCategory::Threshold
            | RunWorkoutCategory::Intervals
            | RunWorkoutCategory::Hills
            | RunWorkoutCategory::Race
    ) || quality_seconds >= 600;

    RunWorkoutLoadPrediction {
        duration_s: total_duration_s,
        distance_m: total_distance_m,
        np_watts: None,
        intensity_factor: to_fixed_dp(effective_if, 3),
        tss: to_fixed_dp(tss, 1),
        avg_pace_s_per_km: avg_pace,
        is_quality_session: is_quality,
        zone_seconds: zones,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok<T>(r: Result<T, String>) -> T {
        match r {
            Ok(v) => v,
            Err(e) => panic!("unexpected error: {e}"),
        }
    }

    fn expect_err<T>(r: Result<T, String>) -> String {
        match r {
            Ok(_) => panic!("expected an error"),
            Err(e) => e,
        }
    }

    fn atomic(step_type: RunAtomicStepType) -> RunAtomicStep {
        RunAtomicStep {
            step_type,
            duration_s: Some(600),
            distance_m: None,
            pace_zone: None,
            pace_range_s_per_km: None,
            hr_zone: None,
            hr_range_bpm: None,
            rpe: None,
            open_target: None,
            label: None,
            text_cue: None,
        }
    }

    fn spec_with(steps: Vec<RunWorkoutStep>) -> RunWorkoutSpec {
        RunWorkoutSpec {
            schema_version: 1,
            sport: "running".to_owned(),
            name: "Test".to_owned(),
            description: String::new(),
            category: RunWorkoutCategory::Custom,
            steps,
        }
    }

    fn repeat_of(count: u16, inner: usize) -> RunWorkoutStep {
        RunWorkoutStep::Repeat(RunRepeatStep {
            step_type: RepeatLiteral::Repeat,
            label: None,
            count,
            steps: (0..inner)
                .map(|_| atomic(RunAtomicStepType::Warmup))
                .collect(),
        })
    }

    #[test]
    fn flatten_errors_instead_of_truncating_past_1000_steps() {
        let mut spec = spec_with(vec![repeat_of(50, 12), repeat_of(50, 12)]);
        let err = expect_err(flatten_run_workout(&spec, 270.0));
        assert!(err.contains("1200 steps"), "{err}");
        assert!(expect_err(spec.validate()).contains("1000-step limit"));

        let within = spec_with(vec![repeat_of(50, 12), repeat_of(50, 8)]);
        assert_eq!(ok(flatten_run_workout(&within, 270.0)).len(), 1000);
    }

    #[test]
    fn rpe_maps_to_pace_and_is_monotonic() {
        let mut step = atomic(RunAtomicStepType::Steady);
        step.rpe = Some(7.0);
        assert!((estimate_run_step_pace_s_per_km(&step, 300.0) - 300.0).abs() < 1e-9);
        let mut last = f64::MAX;
        for rpe in [1.0, 2.5, 4.0, 5.5, 7.0, 8.5, 10.0] {
            step.rpe = Some(rpe);
            let pace = estimate_run_step_pace_s_per_km(&step, 300.0);
            assert!(pace < last, "rpe {rpe} pace {pace} not faster than {last}");
            last = pace;
        }
    }

    #[test]
    fn hr_range_maps_through_lthr_only_when_known() {
        let mut step = atomic(RunAtomicStepType::Steady);
        step.hr_range_bpm = Some([150, 160]);
        let default_easy = 300.0 * RunPaceZone::Easy.multiplier();
        assert!((estimate_run_step_pace_s_per_km(&step, 300.0) - default_easy).abs() < 1e-9);

        let z4 = estimate_run_step_pace_with_lthr(&step, 300.0, Some(155));
        assert!((z4 - 300.0 / 0.98).abs() < 1e-6, "{z4}");
        step.hr_range_bpm = Some([120, 130]);
        let easy = estimate_run_step_pace_with_lthr(&step, 300.0, Some(170));
        assert!(easy > 300.0 * 1.2, "{easy}");
    }
}
