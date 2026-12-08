use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::Value;

pub const WORKOUT_CATEGORIES: [&str; 10] = [
    "recovery",
    "endurance",
    "tempo",
    "sweet_spot",
    "threshold",
    "vo2max",
    "anaerobic",
    "sprint",
    "test",
    "custom",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WorkoutCategory {
    Recovery,
    Endurance,
    Tempo,
    SweetSpot,
    Threshold,
    Vo2max,
    Anaerobic,
    Sprint,
    Test,
    #[default]
    Custom,
}

impl WorkoutCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recovery => "recovery",
            Self::Endurance => "endurance",
            Self::Tempo => "tempo",
            Self::SweetSpot => "sweet_spot",
            Self::Threshold => "threshold",
            Self::Vo2max => "vo2max",
            Self::Anaerobic => "anaerobic",
            Self::Sprint => "sprint",
            Self::Test => "test",
            Self::Custom => "custom",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        match s {
            "recovery" => Some(Self::Recovery),
            "endurance" => Some(Self::Endurance),
            "tempo" => Some(Self::Tempo),
            "sweet_spot" => Some(Self::SweetSpot),
            "threshold" => Some(Self::Threshold),
            "vo2max" => Some(Self::Vo2max),
            "anaerobic" => Some(Self::Anaerobic),
            "sprint" => Some(Self::Sprint),
            "test" => Some(Self::Test),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SteadyStep {
    #[cfg_attr(feature = "codegen", schemars(range(min = 5, max = 14400)))]
    pub duration_s: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "codegen",
        schemars(range(max = 5.0), extend("exclusiveMinimum" = 0.0))
    )]
    pub target_ftp: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 1, max = 2500)))]
    pub target_watts: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 80)))]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 40, max = 140)))]
    pub cadence_rpm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 200)))]
    pub text_cue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RampStep {
    #[cfg_attr(feature = "codegen", schemars(range(min = 10, max = 7200)))]
    pub duration_s: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "codegen",
        schemars(range(max = 5.0), extend("exclusiveMinimum" = 0.0))
    )]
    pub start_ftp: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "codegen",
        schemars(range(max = 5.0), extend("exclusiveMinimum" = 0.0))
    )]
    pub end_ftp: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 1, max = 2500)))]
    pub start_watts: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 1, max = 2500)))]
    pub end_watts: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 80)))]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 40, max = 140)))]
    pub cadence_rpm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 200)))]
    pub text_cue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SlopeStep {
    #[cfg_attr(feature = "codegen", schemars(range(min = 5, max = 14400)))]
    pub duration_s: u32,
    #[cfg_attr(feature = "codegen", schemars(range(min = -10.0, max = 20.0)))]
    pub grade_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 80)))]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 40, max = 140)))]
    pub cadence_rpm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 200)))]
    pub text_cue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FreeRideStep {
    #[cfg_attr(feature = "codegen", schemars(range(min = 5, max = 14400)))]
    pub duration_s: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 0.0, max = 100.0)))]
    pub resistance_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 80)))]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(range(min = 40, max = 140)))]
    pub cadence_rpm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 200)))]
    pub text_cue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AtomicStep {
    Steady(SteadyStep),
    Ramp(RampStep),
    Slope(SlopeStep),
    FreeRide(FreeRideStep),
}

impl AtomicStep {
    pub fn duration_s(&self) -> u32 {
        match self {
            Self::Steady(s) => s.duration_s,
            Self::Ramp(r) => r.duration_s,
            Self::Slope(s) => s.duration_s,
            Self::FreeRide(f) => f.duration_s,
        }
    }

    pub fn label(&self) -> Option<&str> {
        match self {
            Self::Steady(s) => s.label.as_deref(),
            Self::Ramp(r) => r.label.as_deref(),
            Self::Slope(s) => s.label.as_deref(),
            Self::FreeRide(f) => f.label.as_deref(),
        }
    }

    pub fn cadence_rpm(&self) -> Option<u16> {
        match self {
            Self::Steady(s) => s.cadence_rpm,
            Self::Ramp(r) => r.cadence_rpm,
            Self::Slope(s) => s.cadence_rpm,
            Self::FreeRide(f) => f.cadence_rpm,
        }
    }

    pub fn text_cue(&self) -> Option<&str> {
        match self {
            Self::Steady(s) => s.text_cue.as_deref(),
            Self::Ramp(r) => r.text_cue.as_deref(),
            Self::Slope(s) => s.text_cue.as_deref(),
            Self::FreeRide(f) => f.text_cue.as_deref(),
        }
    }

    pub fn step_type_name(&self) -> &'static str {
        match self {
            Self::Steady(_) => "steady",
            Self::Ramp(_) => "ramp",
            Self::Slope(_) => "slope",
            Self::FreeRide(_) => "free_ride",
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let check_common = |label: &Option<String>,
                            cadence: Option<u16>,
                            cue: &Option<String>|
         -> Result<(), String> {
            if let Some(l) = label {
                let t = l.trim();
                if t.is_empty() || t.chars().count() > 80 {
                    return Err("step label must be 1..=80 characters".to_string());
                }
            }
            if let Some(c) = cadence
                && !(40..=140).contains(&c)
            {
                return Err("cadence_rpm must be within 40..=140".to_string());
            }
            if let Some(q) = cue {
                let t = q.trim();
                if t.is_empty() || t.chars().count() > 200 {
                    return Err("text_cue must be 1..=200 characters".to_string());
                }
            }
            Ok(())
        };

        match self {
            Self::Steady(s) => {
                if !(5..=14400).contains(&s.duration_s) {
                    return Err("steady duration_s must be within 5..=14400".to_string());
                }
                if s.target_ftp.is_some() == s.target_watts.is_some() {
                    return Err(
                        "steady step must specify exactly one of target_ftp or target_watts"
                            .to_string(),
                    );
                }
                if let Some(f) = s.target_ftp
                    && (!f.is_finite() || f <= 0.0 || f > 5.0)
                {
                    return Err("target_ftp must be > 0 and <= 5.0".to_string());
                }
                if let Some(w) = s.target_watts
                    && (w == 0 || w > 2500)
                {
                    return Err("target_watts must be 1..=2500".to_string());
                }
                check_common(&s.label, s.cadence_rpm, &s.text_cue)
            }
            Self::Ramp(r) => {
                if !(10..=7200).contains(&r.duration_s) {
                    return Err("ramp duration_s must be within 10..=7200".to_string());
                }
                let has_ftp = r.start_ftp.is_some() && r.end_ftp.is_some();
                let has_watts = r.start_watts.is_some() && r.end_watts.is_some();
                let partial_ftp = r.start_ftp.is_some() != r.end_ftp.is_some();
                let partial_watts = r.start_watts.is_some() != r.end_watts.is_some();
                if partial_ftp || partial_watts || has_ftp == has_watts {
                    return Err(
                        "ramp step must specify either (start_ftp & end_ftp) or (start_watts & end_watts)"
                            .to_string(),
                    );
                }
                for f in [r.start_ftp, r.end_ftp].into_iter().flatten() {
                    if !f.is_finite() || f <= 0.0 || f > 5.0 {
                        return Err("ramp ftp targets must be > 0 and <= 5.0".to_string());
                    }
                }
                for w in [r.start_watts, r.end_watts].into_iter().flatten() {
                    if w == 0 || w > 2500 {
                        return Err("ramp watts targets must be 1..=2500".to_string());
                    }
                }
                check_common(&r.label, r.cadence_rpm, &r.text_cue)
            }
            Self::Slope(s) => {
                if !(5..=14400).contains(&s.duration_s) {
                    return Err("slope duration_s must be within 5..=14400".to_string());
                }
                if !s.grade_pct.is_finite() || !(-10.0..=20.0).contains(&s.grade_pct) {
                    return Err("grade_pct must be within -10..=20".to_string());
                }
                check_common(&s.label, s.cadence_rpm, &s.text_cue)
            }
            Self::FreeRide(f) => {
                if !(5..=14400).contains(&f.duration_s) {
                    return Err("free_ride duration_s must be within 5..=14400".to_string());
                }
                if let Some(res) = f.resistance_pct
                    && (!res.is_finite() || !(0.0..=100.0).contains(&res))
                {
                    return Err("resistance_pct must be within 0..=100".to_string());
                }
                check_common(&f.label, f.cadence_rpm, &f.text_cue)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RepeatStep {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 80)))]
    pub label: Option<String>,
    #[cfg_attr(feature = "codegen", schemars(range(min = 2, max = 50)))]
    pub count: u16,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 20)))]
    pub steps: Vec<AtomicStep>,
}

impl RepeatStep {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(l) = &self.label {
            let t = l.trim();
            if t.is_empty() || t.chars().count() > 80 {
                return Err("repeat label must be 1..=80 characters".to_string());
            }
        }
        if !(2..=50).contains(&self.count) {
            return Err("repeat count must be within 2..=50".to_string());
        }
        if self.steps.is_empty() || self.steps.len() > 20 {
            return Err("repeat steps must contain 1..=20 atomic steps".to_string());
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
pub enum WorkoutStep {
    Repeat(RepeatTagStep),
    Atomic(AtomicStep),
}

// Helper for unambiguous tagged repeat vs atomic deserialization
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RepeatTagStep {
    #[serde(rename = "type")]
    pub step_type: RepeatLiteral,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 80)))]
    pub label: Option<String>,
    #[cfg_attr(feature = "codegen", schemars(range(min = 2, max = 50)))]
    pub count: u16,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 20)))]
    pub steps: Vec<AtomicStep>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RepeatLiteral {
    #[default]
    Repeat,
}

impl RepeatTagStep {
    pub fn validate(&self) -> Result<(), String> {
        RepeatStep {
            label: self.label.clone(),
            count: self.count,
            steps: self.steps.clone(),
        }
        .validate()
    }
}

impl Serialize for WorkoutStep {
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

impl<'de> Deserialize<'de> for WorkoutStep {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Value::deserialize(deserializer)?;
        if let Some(duration) = value.get("duration_s").and_then(Value::as_i64)
            && duration < 0
        {
            return Err(D::Error::custom(
                "workout step field 'duration_s' must be a positive integer",
            ));
        }
        if let Some(steps) = value.get("steps").and_then(Value::as_array) {
            for step in steps {
                if let Some(duration) = step.get("duration_s").and_then(Value::as_i64)
                    && duration < 0
                {
                    return Err(D::Error::custom(
                        "workout step field 'duration_s' must be a positive integer",
                    ));
                }
            }
        }
        let step_type = value
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| D::Error::custom("workout step requires string field 'type'"))?;
        match step_type {
            "repeat" => serde_json::from_value::<RepeatTagStep>(value)
                .map(Self::Repeat)
                .map_err(D::Error::custom),
            "steady" | "ramp" | "slope" | "free_ride" => {
                serde_json::from_value::<AtomicStep>(value)
                    .map(Self::Atomic)
                    .map_err(D::Error::custom)
            }
            other => Err(D::Error::custom(format!(
                "unknown workout step type '{other}'"
            ))),
        }
    }
}

impl WorkoutStep {
    pub fn repeat(label: Option<String>, count: u16, steps: Vec<AtomicStep>) -> Self {
        Self::Repeat(RepeatTagStep {
            step_type: RepeatLiteral::Repeat,
            label,
            count,
            steps,
        })
    }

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
pub struct WorkoutSpec {
    #[cfg_attr(feature = "codegen", schemars(range(min = 1, max = 1)))]
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", schemars(regex(pattern = "^cycling$")))]
    pub sport: Option<String>,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 120)))]
    pub name: String,
    #[serde(default)]
    #[cfg_attr(feature = "codegen", schemars(length(max = 1000)))]
    pub description: String,
    #[serde(default)]
    pub category: WorkoutCategory,
    #[cfg_attr(feature = "codegen", schemars(length(min = 1, max = 100)))]
    pub steps: Vec<WorkoutStep>,
}

impl WorkoutSpec {
    pub fn validate(&mut self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("schema_version must be 1".to_string());
        }
        if let Some(s) = &self.sport
            && s != "cycling"
        {
            return Err(format!("invalid cycling workout sport '{s}'"));
        }
        self.name = self.name.trim().to_string();
        if self.name.is_empty() || self.name.chars().count() > 120 {
            return Err("workout name must be 1..=120 characters".to_string());
        }
        self.description = self.description.trim().to_string();
        if self.description.chars().count() > 1000 {
            return Err("workout description max length is 1000".to_string());
        }
        if self.steps.is_empty() || self.steps.len() > 100 {
            return Err("workout steps must contain 1..=100 entries".to_string());
        }
        let mut expanded_steps = 0usize;
        for step in &self.steps {
            step.validate()?;
            let add = match step {
                WorkoutStep::Repeat(r) => usize::from(r.count).saturating_mul(r.steps.len()),
                WorkoutStep::Atomic(_) => 1,
            };
            expanded_steps = expanded_steps.saturating_add(add);
            if expanded_steps > crate::workout::flatten::MAX_FLATTENED_STEPS {
                return Err(format!(
                    "Workout exceeds maximum flattened step limit ({})",
                    crate::workout::flatten::MAX_FLATTENED_STEPS
                ));
            }
        }
        Ok(())
    }
}
