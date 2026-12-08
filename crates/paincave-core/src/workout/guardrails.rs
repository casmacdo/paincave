use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::PowerZoneSeconds;
use crate::workout::flatten::{
    WorkoutLoadPrediction, flatten_workout, predict_workout_load_from_flattened,
};
use crate::workout::run_schema::{
    DEFAULT_THRESHOLD_PACE_S_PER_KM, RunWorkoutSpec, flatten_run_workout_with_lthr,
    predict_run_workout_load_with_lthr,
};
use crate::workout::schema::{AtomicStep, WorkoutSpec, WorkoutStep};
use crate::workout::strength_schema::{StrengthWorkoutSpec, predict_strength_workout_load};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WorkoutSport {
    Cycling,
    Running,
    Strength,
}

impl WorkoutSport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cycling => "cycling",
            Self::Running => "running",
            Self::Strength => "strength",
        }
    }
}

#[cfg(test)]
mod strict_workout_schema_tests {
    use serde::de::DeserializeOwned;
    use serde_json::json;

    use super::AnyWorkoutSpec;
    use crate::workout::run_schema::RunWorkoutSpec;
    use crate::workout::strength_schema::StrengthWorkoutSpec;

    fn expect_deserialization_error<T: DeserializeOwned>(value: serde_json::Value) -> String {
        match serde_json::from_value::<T>(value) {
            Ok(_) => panic!("expected deserialization to reject the invalid workout"),
            Err(err) => err.to_string(),
        }
    }

    #[test]
    fn rejects_unknown_cycling_running_and_strength_fields() {
        let cycling = json!({
            "schema_version": 1,
            "sport": "cycling",
            "name": "Cycling",
            "category": "endurance",
            "steps": [{ "type": "steady", "duration_s": 600, "target_ftp": 0.68, "bogus": true }]
        });
        let err = expect_deserialization_error::<AnyWorkoutSpec>(cycling);
        assert!(err.to_string().contains("bogus"));

        let running = json!({
            "schema_version": 1,
            "sport": "running",
            "name": "Running",
            "category": "easy",
            "steps": [{ "type": "steady", "duration_s": 600, "pace_zone": "easy", "bogus": true }]
        });
        let err = expect_deserialization_error::<AnyWorkoutSpec>(running);
        assert!(err.to_string().contains("bogus"));

        let strength = json!({
            "schema_version": 1,
            "sport": "strength",
            "name": "Strength",
            "category": "full_body",
            "bogus": true,
            "blocks": [{
                "label": "Main",
                "block_type": "main",
                "exercises": [{
                    "name": "Squat",
                    "sets": 3,
                    "reps": 8
                }]
            }]
        });
        let err = expect_deserialization_error::<AnyWorkoutSpec>(strength);
        assert!(err.to_string().contains("bogus"));
    }

    #[test]
    fn rejects_negative_duration_and_requires_running_intensity() {
        let negative = json!({
            "schema_version": 1,
            "sport": "running",
            "name": "Bad duration",
            "category": "intervals",
            "steps": [{ "type": "interval", "duration_s": -60 }]
        });
        let err = expect_deserialization_error::<RunWorkoutSpec>(negative);
        assert!(err.to_string().contains("duration_s"));

        let untargeted = json!({
            "schema_version": 1,
            "sport": "running",
            "name": "Untargeted interval",
            "category": "intervals",
            "steps": [{ "type": "interval", "duration_s": 300 }]
        });
        let mut untargeted = match serde_json::from_value::<RunWorkoutSpec>(untargeted) {
            Ok(spec) => spec,
            Err(err) => panic!("unexpected deserialization error: {err}"),
        };
        let err = match untargeted.validate() {
            Ok(_) => panic!("expected untargeted running step to fail validation"),
            Err(err) => err,
        };
        assert!(
            err.to_string().contains("pace")
                || err.to_string().contains("HR")
                || err.to_string().contains("intensity")
        );
    }

    #[test]
    fn strength_schema_rejects_unknown_exercise_fields() {
        let spec = json!({
            "schema_version": 1,
            "sport": "strength",
            "name": "Strength",
            "category": "full_body",
            "blocks": [{
                "label": "Main",
                "block_type": "main",
                "exercises": [{
                    "name": "Squat",
                    "sets": 3,
                    "reps": 8,
                    "bogus": true
                }]
            }]
        });
        let err = expect_deserialization_error::<StrengthWorkoutSpec>(spec);
        assert!(err.to_string().contains("bogus"));
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[cfg_attr(feature = "codegen", ts(untagged))]
#[cfg_attr(feature = "codegen", schemars(untagged))]
pub enum AnyWorkoutSpec {
    Running(RunWorkoutSpec),
    Strength(StrengthWorkoutSpec),
    Cycling(WorkoutSpec),
}

impl Serialize for AnyWorkoutSpec {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Running(spec) => spec.serialize(serializer),
            Self::Strength(spec) => spec.serialize(serializer),
            Self::Cycling(spec) => spec.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for AnyWorkoutSpec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let sport = value.get("sport").and_then(|v| v.as_str());
        match sport {
            Some("running") => {
                let mut spec: RunWorkoutSpec =
                    serde_json::from_value(value).map_err(D::Error::custom)?;
                spec.validate().map_err(D::Error::custom)?;
                Ok(Self::Running(spec))
            }
            Some("strength") => {
                let mut spec: StrengthWorkoutSpec =
                    serde_json::from_value(value).map_err(D::Error::custom)?;
                spec.validate().map_err(D::Error::custom)?;
                Ok(Self::Strength(spec))
            }
            None | Some("cycling") => {
                let mut spec: WorkoutSpec =
                    serde_json::from_value(value).map_err(D::Error::custom)?;
                spec.validate().map_err(D::Error::custom)?;
                Ok(Self::Cycling(spec))
            }
            Some(other) => Err(D::Error::custom(format!(
                "Unsupported workout sport: {other}"
            ))),
        }
    }
}

impl AnyWorkoutSpec {
    pub fn sport(&self) -> WorkoutSport {
        match self {
            Self::Running(_) => WorkoutSport::Running,
            Self::Strength(_) => WorkoutSport::Strength,
            Self::Cycling(_) => WorkoutSport::Cycling,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Running(s) => &s.name,
            Self::Strength(s) => &s.name,
            Self::Cycling(s) => &s.name,
        }
    }

    pub fn description(&self) -> &str {
        match self {
            Self::Running(s) => &s.description,
            Self::Strength(s) => &s.description,
            Self::Cycling(s) => &s.description,
        }
    }

    pub fn category_str(&self) -> &'static str {
        match self {
            Self::Running(s) => s.category.as_str(),
            Self::Strength(s) => s.category.as_str(),
            Self::Cycling(s) => s.category.as_str(),
        }
    }

    pub fn validate(&mut self) -> Result<(), String> {
        match self {
            Self::Running(s) => s.validate(),
            Self::Strength(s) => s.validate(),
            Self::Cycling(s) => s.validate(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct GuardrailResult {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub predicted: WorkoutLoadPrediction,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RunGuardrailContext {
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub recent_weekly_km: Option<f64>,
    pub planned_week_km_before_this: Option<f64>,
    pub adjacent_quality_run: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RunGuardrailResult {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub predicted: crate::workout::run_schema::RunWorkoutLoadPrediction,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct StrengthGuardrailContext {
    pub adjacent_key_endurance_session: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct StrengthGuardrailResult {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub predicted: crate::workout::strength_schema::StrengthWorkoutLoadPrediction,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct MultiSportGuardrailContext {
    pub ftp_watts: u16,
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub recent_weekly_km: Option<f64>,
    pub planned_week_km_before_this: Option<f64>,
    pub adjacent_quality_run: bool,
    pub adjacent_key_endurance_session: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct PredictedMultiSportLoad {
    pub duration_s: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance_m: Option<u32>,
    pub np_watts: Option<u16>,
    pub intensity_factor: f64,
    pub tss: f64,
    pub zone_seconds: PowerZoneSeconds,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_pace_s_per_km: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_quality_session: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_sets: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_heavy_lower_body: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct MultiSportGuardrailResult {
    pub valid: bool,
    pub sport: WorkoutSport,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub predicted: PredictedMultiSportLoad,
}

const MIN_TOTAL_DURATION_S: u32 = 300;
const MAX_TOTAL_DURATION_S: u32 = 21_600;
const MIN_FTP_FRACTION: f64 = 0.25;
const MAX_FTP_FRACTION: f64 = 2.5;
const MAX_SUSTAINED_2MIN_FTP: f64 = 1.5;
const MAX_SUSTAINED_20MIN_FTP: f64 = 1.1;
const MAX_RUN_DISTANCE_M: u32 = 60_000;
const MIN_STRENGTH_DURATION_S: u32 = 600;
const MAX_STRENGTH_DURATION_S: u32 = 10_800;
const MAX_STRENGTH_TOTAL_SETS: u32 = 60;

fn check_atomic_step(step: &AtomicStep, ftp_watts: u16, path: &str, errors: &mut Vec<String>) {
    let ftp_f = f64::from(ftp_watts.max(1));
    match step {
        AtomicStep::Steady(s) => {
            let frac = s
                .target_ftp
                .unwrap_or_else(|| f64::from(s.target_watts.unwrap_or(0)) / ftp_f);
            if !(MIN_FTP_FRACTION..=MAX_FTP_FRACTION).contains(&frac) {
                errors.push(format!(
                    "{path}: target intensity {:.0}% FTP is outside safe bounds [25%, 250%]",
                    frac * 100.0
                ));
            }
            if s.duration_s > 120 && frac > MAX_SUSTAINED_2MIN_FTP {
                errors.push(format!(
                    "{path}: sustained block >120s ({}s) exceeds 150% FTP ({:.0}%)",
                    s.duration_s,
                    frac * 100.0
                ));
            }
            if s.duration_s > 1200 && frac > MAX_SUSTAINED_20MIN_FTP {
                errors.push(format!(
                    "{path}: sustained block >20m ({}s) exceeds 110% FTP ({:.0}%)",
                    s.duration_s,
                    frac * 100.0
                ));
            }
        }
        AtomicStep::Ramp(r) => {
            let start_frac = r
                .start_ftp
                .unwrap_or_else(|| f64::from(r.start_watts.unwrap_or(0)) / ftp_f);
            let end_frac = r
                .end_ftp
                .unwrap_or_else(|| f64::from(r.end_watts.unwrap_or(0)) / ftp_f);
            let min_frac = start_frac.min(end_frac);
            let max_frac = start_frac.max(end_frac);
            let avg_frac = (start_frac + end_frac) / 2.0;
            if !start_frac.is_finite()
                || !end_frac.is_finite()
                || min_frac < MIN_FTP_FRACTION
                || max_frac > MAX_FTP_FRACTION
            {
                errors.push(format!(
                    "{path}: ramp intensity range [{:.0}%, {:.0}%] FTP is outside safe bounds [25%, 250%]",
                    min_frac * 100.0,
                    max_frac * 100.0
                ));
            }
            if r.duration_s > 120 && avg_frac > MAX_SUSTAINED_2MIN_FTP {
                errors.push(format!(
                    "{path}: ramp >120s average intensity ({:.0}% FTP) exceeds 150% FTP",
                    avg_frac * 100.0
                ));
            }
            if r.duration_s > 1200 && avg_frac > MAX_SUSTAINED_20MIN_FTP {
                errors.push(format!(
                    "{path}: ramp >20m average intensity ({:.0}% FTP) exceeds 110% FTP",
                    avg_frac * 100.0
                ));
            }
        }
        AtomicStep::Slope(s) => {
            if !(-10.0..=20.0).contains(&s.grade_pct) {
                errors.push(format!(
                    "{path}: slope grade {}% is outside [-10%, 20%]",
                    s.grade_pct
                ));
            }
        }
        AtomicStep::FreeRide(_) => {}
    }
}

pub fn validate_workout_guardrails(spec: &WorkoutSpec, ftp_watts: u16) -> GuardrailResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    if !(50..=600).contains(&ftp_watts) {
        errors.push(format!(
            "Invalid athlete FTP ({ftp_watts}W); expected 50-600W"
        ));
    }

    for (idx, step) in spec.steps.iter().enumerate() {
        match step {
            WorkoutStep::Repeat(rep) => {
                for (inner_idx, inner) in rep.steps.iter().enumerate() {
                    check_atomic_step(
                        inner,
                        ftp_watts,
                        &format!("steps[{idx}].steps[{inner_idx}]"),
                        &mut errors,
                    );
                }
            }
            WorkoutStep::Atomic(atomic) => {
                check_atomic_step(atomic, ftp_watts, &format!("steps[{idx}]"), &mut errors);
            }
        }
    }

    let safe_ftp = ftp_watts.max(50);
    let flattened = match flatten_workout(spec, safe_ftp) {
        Ok(flat) => flat,
        Err(err) => {
            errors.push(err);
            return GuardrailResult {
                valid: false,
                errors,
                warnings,
                predicted: WorkoutLoadPrediction {
                    duration_s: 0,
                    np_watts: 0,
                    intensity_factor: 0.0,
                    tss: 0.0,
                    zone_seconds: Default::default(),
                },
            };
        }
    };
    let mut total_duration: u32 = 0;
    let mut contiguous_gt_150_s: u32 = 0;
    let mut contiguous_gt_110_s: u32 = 0;
    let mut max_contiguous_gt_150_s: u32 = 0;
    let mut max_contiguous_gt_110_s: u32 = 0;
    let safe_ftp_f = f64::from(safe_ftp);
    for s in &flattened {
        total_duration = total_duration.saturating_add(s.duration_s);
        let max_frac = match (s.watts_start, s.watts_end) {
            (Some(a), Some(b)) => f64::from(a.max(b)) / safe_ftp_f,
            (Some(a), None) | (None, Some(a)) => f64::from(a) / safe_ftp_f,
            (None, None) => 0.0,
        };
        if max_frac > 1.5 {
            contiguous_gt_150_s = contiguous_gt_150_s.saturating_add(s.duration_s);
            max_contiguous_gt_150_s = max_contiguous_gt_150_s.max(contiguous_gt_150_s);
        } else {
            contiguous_gt_150_s = 0;
        }
        if max_frac > 1.1 {
            contiguous_gt_110_s = contiguous_gt_110_s.saturating_add(s.duration_s);
            max_contiguous_gt_110_s = max_contiguous_gt_110_s.max(contiguous_gt_110_s);
        } else {
            contiguous_gt_110_s = 0;
        }
    }
    if max_contiguous_gt_150_s > 120 {
        errors.push(format!(
            "Contiguous sustained effort >150% FTP ({max_contiguous_gt_150_s}s) exceeds 120s safety cap"
        ));
    }
    if max_contiguous_gt_110_s > 1200 {
        errors.push(format!(
            "Contiguous sustained effort >110% FTP ({max_contiguous_gt_110_s}s) exceeds 1200s (20m) safety cap"
        ));
    }

    if total_duration < MIN_TOTAL_DURATION_S {
        errors.push(format!(
            "Total workout duration {total_duration}s is below minimum 300s (5 minutes)"
        ));
    }
    if total_duration > MAX_TOTAL_DURATION_S {
        errors.push(format!(
            "Total workout duration {total_duration}s exceeds maximum 21600s (6 hours)"
        ));
    }

    let predicted = if (1..=MAX_TOTAL_DURATION_S).contains(&total_duration) {
        predict_workout_load_from_flattened(&flattened, safe_ftp).unwrap_or(WorkoutLoadPrediction {
            duration_s: 0,
            np_watts: 0,
            intensity_factor: 0.0,
            tss: 0.0,
            zone_seconds: Default::default(),
        })
    } else {
        WorkoutLoadPrediction {
            duration_s: total_duration,
            np_watts: 0,
            intensity_factor: 0.0,
            tss: 0.0,
            zone_seconds: Default::default(),
        }
    };

    if predicted.tss > 120.0 {
        warnings.push(format!(
            "High predicted single-session TSS ({})",
            predicted.tss
        ));
    }
    if predicted.intensity_factor > 1.02 {
        warnings.push(format!(
            "High predicted Intensity Factor (IF {})",
            predicted.intensity_factor
        ));
    }
    if predicted.duration_s > 10_800 {
        warnings.push(format!(
            "Long indoor session ({} minutes)",
            js_round(f64::from(predicted.duration_s) / 60.0) as u32
        ));
    }

    GuardrailResult {
        valid: errors.is_empty(),
        errors,
        warnings,
        predicted,
    }
}

pub fn validate_run_workout_guardrails(
    spec: &RunWorkoutSpec,
    ctx: &RunGuardrailContext,
) -> RunGuardrailResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let threshold_pace = ctx
        .threshold_pace_s_per_km
        .filter(|&p| p.is_finite() && (150.0..=720.0).contains(&p))
        .unwrap_or(DEFAULT_THRESHOLD_PACE_S_PER_KM);
    let effective_lthr = crate::physiology::effective_lthr_bpm(ctx.lthr_bpm, ctx.hrmax_bpm);

    if let Err(e) = flatten_run_workout_with_lthr(spec, threshold_pace, effective_lthr) {
        errors.push(e);
        return RunGuardrailResult {
            valid: false,
            errors,
            warnings,
            predicted: crate::workout::run_schema::RunWorkoutLoadPrediction {
                duration_s: 0,
                distance_m: 0,
                np_watts: None,
                intensity_factor: 0.0,
                tss: 0.0,
                avg_pace_s_per_km: threshold_pace * 1.15,
                is_quality_session: false,
                zone_seconds: Default::default(),
            },
        };
    }
    let predicted = predict_run_workout_load_with_lthr(spec, threshold_pace, effective_lthr);

    if predicted.duration_s < MIN_TOTAL_DURATION_S {
        errors.push(format!(
            "Total running workout duration {}s is below minimum 300s (5 minutes)",
            predicted.duration_s
        ));
    }
    if predicted.duration_s > MAX_TOTAL_DURATION_S {
        errors.push(format!(
            "Total running workout duration {}s exceeds maximum 21600s (6 hours)",
            predicted.duration_s
        ));
    }
    if predicted.distance_m > MAX_RUN_DISTANCE_M {
        errors.push(format!(
            "Estimated running distance {:.1} km exceeds single-session cap (60 km)",
            f64::from(predicted.distance_m) / 1000.0
        ));
    }

    if predicted.tss > 130.0 {
        warnings.push(format!(
            "High predicted single-session running load (rTSS {})",
            predicted.tss
        ));
    }
    if predicted.duration_s > 9000 {
        warnings.push(format!(
            "Long running session ({} minutes)",
            js_round(f64::from(predicted.duration_s) / 60.0) as u32
        ));
    }

    let session_km = f64::from(predicted.distance_m) / 1000.0;
    if let Some(recent_km) = ctx.recent_weekly_km.filter(|&k| k.is_finite() && k > 5.0) {
        let planned_before = ctx
            .planned_week_km_before_this
            .filter(|&p| p.is_finite() && p >= 0.0)
            .unwrap_or(0.0);
        let projected_week_km = planned_before + session_km;
        let pct_jump = ((projected_week_km - recent_km) / recent_km) * 100.0;
        if pct_jump.is_finite() && pct_jump > 15.0 {
            warnings.push(format!(
                "Weekly running volume would jump +{:.0}% ({projected_week_km:.1} km vs {recent_km:.1} km 4-week avg, >15% guideline)",
                to_fixed_dp(pct_jump, 0)
            ));
        }
    }

    if predicted.is_quality_session && ctx.adjacent_quality_run {
        warnings.push(
            "Back-to-back quality running sessions scheduled within 24 hours; consider separating hard run days."
                .to_string(),
        );
    }

    RunGuardrailResult {
        valid: errors.is_empty(),
        errors,
        warnings,
        predicted,
    }
}

pub fn validate_strength_workout_guardrails(
    spec: &StrengthWorkoutSpec,
    ctx: &StrengthGuardrailContext,
) -> StrengthGuardrailResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let predicted = predict_strength_workout_load(spec);

    if predicted.duration_s < MIN_STRENGTH_DURATION_S {
        errors.push(format!(
            "Strength workout duration {}m is below minimum 10 minutes",
            js_round(f64::from(predicted.duration_s) / 60.0) as u32
        ));
    }
    if predicted.duration_s > MAX_STRENGTH_DURATION_S {
        errors.push(format!(
            "Strength workout duration {}m exceeds maximum 180 minutes",
            js_round(f64::from(predicted.duration_s) / 60.0) as u32
        ));
    }
    if predicted.total_sets > MAX_STRENGTH_TOTAL_SETS {
        errors.push(format!(
            "Strength workout total sets ({}) exceeds maximum {MAX_STRENGTH_TOTAL_SETS}",
            predicted.total_sets
        ));
    }

    if predicted.total_sets > 30 {
        warnings.push(format!(
            "High strength volume ({} total sets)",
            predicted.total_sets
        ));
    }

    if predicted.is_heavy_lower_body
        && let Some(endurance_label) = &ctx.adjacent_key_endurance_session
    {
        warnings.push(format!(
            "Heavy lower-body strength within 24 hours of key endurance session ({endurance_label}); consider spacing by >=24h."
        ));
    }

    StrengthGuardrailResult {
        valid: errors.is_empty(),
        errors,
        warnings,
        predicted,
    }
}

pub fn validate_any_workout_guardrails(
    spec: &AnyWorkoutSpec,
    ctx: &MultiSportGuardrailContext,
) -> MultiSportGuardrailResult {
    match spec {
        AnyWorkoutSpec::Running(run_spec) => {
            let res = validate_run_workout_guardrails(
                run_spec,
                &RunGuardrailContext {
                    threshold_pace_s_per_km: ctx.threshold_pace_s_per_km,
                    lthr_bpm: ctx.lthr_bpm,
                    hrmax_bpm: ctx.hrmax_bpm,
                    recent_weekly_km: ctx.recent_weekly_km,
                    planned_week_km_before_this: ctx.planned_week_km_before_this,
                    adjacent_quality_run: ctx.adjacent_quality_run,
                },
            );
            MultiSportGuardrailResult {
                valid: res.valid,
                sport: WorkoutSport::Running,
                errors: res.errors,
                warnings: res.warnings,
                predicted: PredictedMultiSportLoad {
                    duration_s: res.predicted.duration_s,
                    distance_m: Some(res.predicted.distance_m),
                    np_watts: None,
                    intensity_factor: res.predicted.intensity_factor,
                    tss: res.predicted.tss,
                    zone_seconds: res.predicted.zone_seconds,
                    avg_pace_s_per_km: Some(res.predicted.avg_pace_s_per_km),
                    is_quality_session: Some(res.predicted.is_quality_session),
                    total_sets: None,
                    is_heavy_lower_body: None,
                },
            }
        }
        AnyWorkoutSpec::Strength(str_spec) => {
            let res = validate_strength_workout_guardrails(
                str_spec,
                &StrengthGuardrailContext {
                    adjacent_key_endurance_session: ctx.adjacent_key_endurance_session.clone(),
                },
            );
            MultiSportGuardrailResult {
                valid: res.valid,
                sport: WorkoutSport::Strength,
                errors: res.errors,
                warnings: res.warnings,
                predicted: PredictedMultiSportLoad {
                    duration_s: res.predicted.duration_s,
                    distance_m: None,
                    np_watts: None,
                    intensity_factor: res.predicted.intensity_factor,
                    tss: res.predicted.tss,
                    zone_seconds: res.predicted.zone_seconds,
                    avg_pace_s_per_km: None,
                    is_quality_session: None,
                    total_sets: Some(res.predicted.total_sets),
                    is_heavy_lower_body: Some(res.predicted.is_heavy_lower_body),
                },
            }
        }
        AnyWorkoutSpec::Cycling(bike_spec) => {
            let res = validate_workout_guardrails(bike_spec, ctx.ftp_watts);
            MultiSportGuardrailResult {
                valid: res.valid,
                sport: WorkoutSport::Cycling,
                errors: res.errors,
                warnings: res.warnings,
                predicted: PredictedMultiSportLoad {
                    duration_s: res.predicted.duration_s,
                    distance_m: None,
                    np_watts: Some(res.predicted.np_watts),
                    intensity_factor: res.predicted.intensity_factor,
                    tss: res.predicted.tss,
                    zone_seconds: res.predicted.zone_seconds,
                    avg_pace_s_per_km: None,
                    is_quality_session: None,
                    total_sets: None,
                    is_heavy_lower_body: None,
                },
            }
        }
    }
}
