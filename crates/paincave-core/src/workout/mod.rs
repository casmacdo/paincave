#[cfg(feature = "full")]
pub mod export;
pub mod flatten;
pub mod guardrails;
#[cfg(feature = "full")]
pub mod import;
pub mod run_schema;
pub mod schema;
pub mod strength_schema;

#[cfg(feature = "full")]
pub use export::{to_erg_text, to_mrc_text, to_zwo_xml};
pub use flatten::{
    MAX_FLATTENED_STEPS, WorkoutLoadPrediction, expand_planned_power_series, flatten_workout,
    predict_workout_load, predict_workout_load_from_flattened,
};
pub use guardrails::{
    AnyWorkoutSpec, GuardrailResult, MultiSportGuardrailContext, MultiSportGuardrailResult,
    PredictedMultiSportLoad, RunGuardrailContext, RunGuardrailResult, StrengthGuardrailContext,
    StrengthGuardrailResult, WorkoutSport, validate_any_workout_guardrails,
    validate_run_workout_guardrails, validate_strength_workout_guardrails,
    validate_workout_guardrails,
};
#[cfg(feature = "full")]
pub use import::{
    ErgMrcImportOptions, import_erg_or_mrc_text, import_workout_file, import_zwo_xml,
};
pub use run_schema::{
    DEFAULT_THRESHOLD_PACE_S_PER_KM, FlattenedRunStep, RUN_HR_ZONES, RUN_PACE_ZONES,
    RUN_WORKOUT_CATEGORIES, RunAtomicStep, RunAtomicStepType, RunHrZone, RunPaceZone,
    RunRepeatStep, RunWorkoutCategory, RunWorkoutLoadPrediction, RunWorkoutSpec, RunWorkoutStep,
    estimate_run_step_pace_s_per_km, estimate_run_step_pace_with_lthr, flatten_run_workout,
    flatten_run_workout_with_lthr, predict_run_workout_load, predict_run_workout_load_with_lthr,
};
pub use schema::{
    AtomicStep, FreeRideStep, RampStep, RepeatStep, SlopeStep, SteadyStep, WORKOUT_CATEGORIES,
    WorkoutCategory, WorkoutSpec, WorkoutStep,
};
pub use strength_schema::{
    STRENGTH_MOVEMENT_PATTERNS, STRENGTH_WORKOUT_CATEGORIES, StrengthBlock, StrengthBlockType,
    StrengthExercise, StrengthMovementPattern, StrengthReps, StrengthWorkoutCategory,
    StrengthWorkoutLoadPrediction, StrengthWorkoutSpec, is_heavy_lower_body_strength,
    predict_strength_workout_load,
};
