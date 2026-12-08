use serde::{Deserialize, Serialize};

use crate::protocol::{FlattenedStep, RoutePayload, WorkoutStepMode};

#[derive(Debug, Clone)]
pub(super) struct ActiveWorkoutMeta {
    pub workout_id: Option<String>,
    pub planned_session_id: Option<String>,
    pub name: String,
    pub ftp_watts: u16,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub weight_kg: Option<f64>,
}

impl Default for ActiveWorkoutMeta {
    fn default() -> Self {
        Self {
            workout_id: None,
            planned_session_id: None,
            name: "Free Ride".to_string(),
            ftp_watts: 250,
            lthr_bpm: Some(170),
            hrmax_bpm: Some(190),
            weight_kg: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct PersistedActiveWorkoutState {
    #[serde(default)]
    pub workout_id: Option<String>,
    #[serde(default)]
    pub planned_session_id: Option<String>,
    #[serde(default = "default_recovered_workout_name")]
    pub name: String,
    #[serde(default = "default_recovered_ftp")]
    pub ftp_watts: u16,
    #[serde(default)]
    pub lthr_bpm: Option<u16>,
    #[serde(default)]
    pub hrmax_bpm: Option<u16>,
    #[serde(default)]
    pub weight_kg: Option<f64>,
    #[serde(default)]
    pub steps: Vec<FlattenedStep>,
    #[serde(default)]
    pub route: Option<RoutePayload>,
    #[serde(default = "default_recovered_erg_bias")]
    pub erg_bias_pct: u16,
    #[serde(default)]
    pub step_index: usize,
    #[serde(default)]
    pub step_elapsed_s: u32,
    #[serde(default)]
    pub elapsed_s: u32,
    #[serde(default)]
    pub manual_mode_override: Option<WorkoutStepMode>,
    #[serde(default)]
    pub manual_watts_override: Option<u16>,
    #[serde(default)]
    pub manual_grade_override: Option<f64>,
    #[serde(default)]
    pub manual_resistance_override: Option<f64>,
    #[serde(default)]
    pub session_route_active: bool,
    #[serde(default)]
    pub route_sim_mode: bool,
    #[serde(default = "default_recovered_route_difficulty")]
    pub route_trainer_difficulty_pct: u8,
    #[serde(default)]
    pub synthetic_route_distance_m: f64,
}

fn default_recovered_workout_name() -> String {
    "Free Ride".to_string()
}

fn default_recovered_ftp() -> u16 {
    250
}

fn default_recovered_erg_bias() -> u16 {
    100
}

fn default_recovered_route_difficulty() -> u8 {
    100
}

impl Default for PersistedActiveWorkoutState {
    fn default() -> Self {
        Self {
            workout_id: None,
            planned_session_id: None,
            name: default_recovered_workout_name(),
            ftp_watts: default_recovered_ftp(),
            lthr_bpm: None,
            hrmax_bpm: None,
            weight_kg: None,
            steps: Vec::new(),
            route: None,
            erg_bias_pct: default_recovered_erg_bias(),
            step_index: 0,
            step_elapsed_s: 0,
            elapsed_s: 0,
            manual_mode_override: None,
            manual_watts_override: None,
            manual_grade_override: None,
            manual_resistance_override: None,
            session_route_active: false,
            route_sim_mode: false,
            route_trainer_difficulty_pct: default_recovered_route_difficulty(),
            synthetic_route_distance_m: 0.0,
        }
    }
}
