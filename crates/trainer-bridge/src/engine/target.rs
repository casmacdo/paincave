use crate::protocol::{FlattenedStep, OPEN_ENDED_STEP_DURATION_S, WorkoutStepMode};
use crate::route::SyntheticRoute;

pub(super) const MAX_STEP_LABEL_CHARS: usize = 160;

pub(super) fn compute_sim_grade(route: &SyntheticRoute, trainer_difficulty_pct: u8) -> f64 {
    let current_grade = route.position_at(route.distance_m()).grade_pct;
    let scaled = (current_grade * f64::from(trainer_difficulty_pct) / 100.0).clamp(-10.0, 20.0);
    (scaled * 10.0).round() / 10.0
}

pub(super) fn format_prefixed_step_label(prefix: &str, route_name: &str) -> String {
    format!("{prefix}{route_name}")
        .chars()
        .take(MAX_STEP_LABEL_CHARS)
        .collect()
}

pub(super) fn build_route_step(
    step_index: usize,
    start_offset_s: u32,
    route_name: &str,
    sim_mode: bool,
    ftp_watts: u16,
) -> FlattenedStep {
    if sim_mode {
        FlattenedStep {
            step_index,
            label: format_prefixed_step_label("SIM: ", route_name),
            start_offset_s,
            duration_s: OPEN_ENDED_STEP_DURATION_S,
            mode: WorkoutStepMode::Slope,
            watts_start: None,
            watts_end: None,
            grade_pct: Some(0.0),
            resistance_pct: None,
            cadence_rpm: None,
            text_cue: None,
            is_work_interval: false,
        }
    } else {
        let endurance_w = ((u32::from(ftp_watts) * 65) / 100) as u16;
        FlattenedStep {
            step_index,
            label: format_prefixed_step_label("Route: ", route_name),
            start_offset_s,
            duration_s: OPEN_ENDED_STEP_DURATION_S,
            mode: WorkoutStepMode::Erg,
            watts_start: Some(endurance_w),
            watts_end: Some(endurance_w),
            grade_pct: None,
            resistance_pct: None,
            cadence_rpm: None,
            text_cue: None,
            is_work_interval: false,
        }
    }
}

pub(super) fn default_free_ride_step() -> FlattenedStep {
    FlattenedStep {
        step_index: 0,
        label: "Free Ride".to_string(),
        start_offset_s: 0,
        duration_s: 3600,
        mode: WorkoutStepMode::Erg,
        watts_start: Some(150),
        watts_end: Some(150),
        grade_pct: None,
        resistance_pct: None,
        cadence_rpm: None,
        text_cue: None,
        is_work_interval: false,
    }
}
