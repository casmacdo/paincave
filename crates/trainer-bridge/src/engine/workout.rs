use std::collections::VecDeque;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::engine::erg_guard::{ErgGuard, ErgGuardOutcome};
use crate::fit::encoder::encode_cycling_fit;
use crate::physiology::compute_ride_metrics;
use crate::protocol::{
    BridgeCommand, BridgeEvent, FlattenedStep, LiveHistoryPoint, OPEN_ENDED_STEP_DURATION_S,
    RideUploadSummary, RoutePayload, TelemetrySample, UploadStatus, WorkoutExecutionState,
    WorkoutStepMode,
};
use crate::route::{SyntheticRoute, SyntheticRoutePosition};
use crate::storage::sqlite::SqliteStore;
use crate::transport::TrainerTransport;

#[derive(Debug, Clone)]
struct ActiveWorkoutMeta {
    workout_id: Option<String>,
    planned_session_id: Option<String>,
    name: String,
    ftp_watts: u16,
    lthr_bpm: Option<u16>,
    hrmax_bpm: Option<u16>,
    weight_kg: Option<f64>,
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
struct PersistedActiveWorkoutState {
    #[serde(default)]
    workout_id: Option<String>,
    #[serde(default)]
    planned_session_id: Option<String>,
    #[serde(default = "default_recovered_workout_name")]
    name: String,
    #[serde(default = "default_recovered_ftp")]
    ftp_watts: u16,
    #[serde(default)]
    lthr_bpm: Option<u16>,
    #[serde(default)]
    hrmax_bpm: Option<u16>,
    #[serde(default)]
    weight_kg: Option<f64>,
    #[serde(default)]
    steps: Vec<FlattenedStep>,
    #[serde(default)]
    route: Option<RoutePayload>,
    #[serde(default = "default_recovered_erg_bias")]
    erg_bias_pct: u16,
    #[serde(default)]
    step_index: usize,
    #[serde(default)]
    step_elapsed_s: u32,
    #[serde(default)]
    elapsed_s: u32,
    #[serde(default)]
    manual_mode_override: Option<WorkoutStepMode>,
    #[serde(default)]
    manual_watts_override: Option<u16>,
    #[serde(default)]
    manual_grade_override: Option<f64>,
    #[serde(default)]
    manual_resistance_override: Option<f64>,
    #[serde(default)]
    session_route_active: bool,
    #[serde(default)]
    route_sim_mode: bool,
    #[serde(default = "default_recovered_route_difficulty")]
    route_trainer_difficulty_pct: u8,
    #[serde(default)]
    synthetic_route_distance_m: f64,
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

pub struct WorkoutEngine {
    transport: Arc<dyn TrainerTransport>,
    store: SqliteStore,
    upload_notify: Arc<Notify>,
    state: WorkoutExecutionState,
    ride_uuid: Option<String>,
    started_at: Option<DateTime<Utc>>,
    meta: ActiveWorkoutMeta,
    steps: Vec<FlattenedStep>,
    step_index: usize,
    step_elapsed_s: u32,
    elapsed_s: u32,
    erg_bias_pct: u16,
    manual_mode_override: Option<WorkoutStepMode>,
    manual_watts_override: Option<u16>,
    manual_grade_override: Option<f64>,
    manual_resistance_override: Option<f64>,
    last_sent_mode: Option<WorkoutStepMode>,
    last_sent_watts: Option<u16>,
    last_sent_grade: Option<f64>,
    last_sent_resistance: Option<f64>,
    erg_guard: ErgGuard,
    samples: Vec<TelemetrySample>,
    watts_window_3s: VecDeque<u16>,
    synthetic_route_enabled: bool,
    session_route_active: bool,
    route_sim_mode: bool,
    route_trainer_difficulty_pct: u8,
    loaded_route_payload: Option<RoutePayload>,
    synthetic_route: SyntheticRoute,
    last_route_position: Option<SyntheticRoutePosition>,
}

impl WorkoutEngine {
    pub fn new(
        transport: Arc<dyn TrainerTransport>,
        store: SqliteStore,
        upload_notify: Arc<Notify>,
    ) -> Self {
        Self {
            transport,
            store,
            upload_notify,
            state: WorkoutExecutionState::Idle,
            ride_uuid: None,
            started_at: None,
            meta: ActiveWorkoutMeta::default(),
            steps: Vec::new(),
            step_index: 0,
            step_elapsed_s: 0,
            elapsed_s: 0,
            erg_bias_pct: 100,
            manual_mode_override: None,
            manual_watts_override: None,
            manual_grade_override: None,
            manual_resistance_override: None,
            last_sent_mode: None,
            last_sent_watts: None,
            last_sent_grade: None,
            last_sent_resistance: None,
            erg_guard: ErgGuard::new(),
            samples: Vec::new(),
            watts_window_3s: VecDeque::with_capacity(3),
            synthetic_route_enabled: false,
            session_route_active: false,
            route_sim_mode: false,
            route_trainer_difficulty_pct: 100,
            loaded_route_payload: None,
            synthetic_route: SyntheticRoute::default(),
            last_route_position: None,
        }
    }

    fn route_active(&self) -> bool {
        self.session_route_active || self.synthetic_route_enabled
    }

    fn clear_session_route(&mut self) {
        self.session_route_active = false;
        self.route_sim_mode = false;
        self.route_trainer_difficulty_pct = 100;
        self.loaded_route_payload = None;
        self.synthetic_route = SyntheticRoute::default();
        self.last_route_position = None;
    }

    pub fn session_state_event(&self) -> BridgeEvent {
        let start = self.samples.len().saturating_sub(7200);
        let history = self.samples[start..]
            .iter()
            .map(|s| LiveHistoryPoint {
                t_s: s.t_s,
                watts: s.watts,
                target_watts: s.target_watts,
                hr_bpm: s.hr_bpm,
            })
            .collect();
        BridgeEvent::SessionState {
            workout_name: if self.state == WorkoutExecutionState::Idle {
                None
            } else {
                Some(self.meta.name.clone())
            },
            steps: self.steps.clone(),
            route: self.loaded_route_payload.clone(),
            history,
        }
    }

    async fn snapshot_telemetry_event(&self) -> BridgeEvent {
        let (raw, sensors) = self.transport.read_sample().await;
        let mut watts_3s = None;
        if !self.watts_window_3s.is_empty() {
            let sum: u32 = self.watts_window_3s.iter().map(|w| u32::from(*w)).sum();
            watts_3s = Some((sum as f64 / self.watts_window_3s.len() as f64).round() as u16);
        }

        let (mut mode, mut target_watts, mut target_grade, _) = self.compute_desired_target();
        let route_active = self.route_active();
        if route_active && self.route_sim_mode && self.manual_mode_override.is_none() {
            let current_grade = self
                .synthetic_route
                .position_at(self.synthetic_route.distance_m())
                .grade_pct;
            let scaled = (current_grade * f64::from(self.route_trainer_difficulty_pct) / 100.0)
                .clamp(-10.0, 20.0);
            mode = WorkoutStepMode::Slope;
            target_watts = None;
            target_grade = Some((scaled * 10.0).round() / 10.0);
        }

        let cur_step = self.steps.get(self.step_index);
        let step_remaining_s = self.step_remaining_s();
        let telemetry_route = if route_active {
            self.last_route_position
        } else {
            None
        };

        BridgeEvent::Telemetry {
            ts_ms: Utc::now().timestamp_millis(),
            ride_uuid: self.ride_uuid.clone(),
            workout_name: if self.state == WorkoutExecutionState::Idle {
                None
            } else {
                Some(self.meta.name.clone())
            },
            state: self.state,
            elapsed_s: self.elapsed_s,
            step_index: self.step_index,
            total_steps: self.steps.len(),
            step_label: cur_step.map(|s| s.label.clone()),
            step_elapsed_s: self.step_elapsed_s,
            step_remaining_s,
            mode,
            target_watts,
            target_grade_pct: target_grade,
            erg_bias_pct: self.erg_bias_pct,
            target_cadence_rpm: cur_step.and_then(|s| s.cadence_rpm),
            watts: raw.watts,
            watts_3s,
            cadence_rpm: raw.cadence_rpm,
            hr_bpm: raw.hr_bpm,
            speed_kph: telemetry_route.map_or(raw.speed_kph, |position| Some(position.speed_kph)),
            synthetic_route: telemetry_route.is_some(),
            lat_deg: telemetry_route.map(|position| position.lat_deg),
            lon_deg: telemetry_route.map(|position| position.lon_deg),
            elevation_m: telemetry_route.map(|position| position.elevation_m),
            distance_m: telemetry_route.map(|position| position.distance_m),
            grade_pct: telemetry_route.map(|position| position.grade_pct),
            text_cue: cur_step.and_then(|s| s.text_cue.clone()),
            sensors,
            pending_uploads: self.store.pending_upload_count().unwrap_or(0),
        }
    }

    pub fn with_synthetic_route(mut self, enabled: bool) -> Self {
        self.synthetic_route_enabled = enabled;
        self
    }

    pub fn recover_active_ride(
        &mut self,
        ride_uuid: &str,
        name: &str,
        started_at: &str,
        meta_json: Option<&str>,
        mut samples: Vec<TelemetrySample>,
    ) {
        let parsed = meta_json
            .and_then(|json| serde_json::from_str::<PersistedActiveWorkoutState>(json).ok());
        let fallback_steps = meta_json
            .and_then(|json| serde_json::from_str::<Vec<FlattenedStep>>(json).ok())
            .unwrap_or_default();
        let mut recovered = parsed.unwrap_or_default();

        if recovered.name.is_empty() {
            recovered.name = name.to_string();
        }
        if recovered.ftp_watts == 0 {
            recovered.ftp_watts = 250;
        }
        if recovered.steps.is_empty() {
            recovered.steps = fallback_steps;
        }
        if recovered.steps.is_empty() {
            recovered.steps = vec![FlattenedStep {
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
            }];
        }

        self.reset_session();
        self.ride_uuid = Some(ride_uuid.to_string());
        self.started_at = DateTime::parse_from_rfc3339(started_at)
            .ok()
            .map(|value| value.with_timezone(&Utc));
        self.meta = ActiveWorkoutMeta {
            workout_id: recovered.workout_id,
            planned_session_id: recovered.planned_session_id,
            name: recovered.name,
            ftp_watts: recovered.ftp_watts,
            lthr_bpm: recovered.lthr_bpm,
            hrmax_bpm: recovered.hrmax_bpm,
            weight_kg: recovered.weight_kg,
        };
        self.steps = recovered.steps;
        self.erg_bias_pct = recovered.erg_bias_pct.clamp(50, 150);
        self.manual_mode_override = recovered.manual_mode_override;
        self.manual_watts_override = recovered.manual_watts_override;
        self.manual_grade_override = recovered.manual_grade_override;
        self.manual_resistance_override = recovered.manual_resistance_override;
        self.session_route_active = recovered.session_route_active || recovered.route.is_some();
        self.route_sim_mode = recovered.route_sim_mode;
        self.route_trainer_difficulty_pct = recovered.route_trainer_difficulty_pct.clamp(10, 100);

        if let Some(route_payload) = recovered.route {
            match SyntheticRoute::from_points(
                route_payload.points.clone(),
                route_payload.loop_route,
            ) {
                Ok(built) => {
                    self.synthetic_route = built;
                    self.session_route_active = true;
                    self.loaded_route_payload = Some(route_payload);
                }
                Err(err) => {
                    tracing::warn!(error = %err, "Discarding invalid recovered synthetic route");
                    self.clear_session_route();
                }
            }
        }

        samples.sort_by_key(|sample| sample.t_s);
        let recovered_elapsed = samples.last().map_or(recovered.elapsed_s, |sample| {
            recovered.elapsed_s.max(sample.t_s.saturating_add(1))
        });
        self.elapsed_s = recovered_elapsed;
        self.samples = samples;

        if self.steps.is_empty() {
            self.step_index = 0;
            self.step_elapsed_s = 0;
        } else if self
            .steps
            .get(recovered.step_index)
            .is_some_and(|step| recovered.step_elapsed_s <= step.duration_s)
        {
            self.step_index = recovered.step_index;
            self.step_elapsed_s = recovered.step_elapsed_s;
        } else {
            let elapsed_in_workout = self.elapsed_s;
            let mut restored_index = 0usize;
            let mut restored_step_elapsed = 0u32;
            for (index, step) in self.steps.iter().enumerate() {
                if elapsed_in_workout < step.start_offset_s {
                    break;
                }
                if elapsed_in_workout < step.start_offset_s.saturating_add(step.duration_s) {
                    restored_index = index;
                    restored_step_elapsed = elapsed_in_workout.saturating_sub(step.start_offset_s);
                    break;
                }
                restored_index = index;
                restored_step_elapsed = step.duration_s;
            }
            self.step_index = restored_index;
            self.step_elapsed_s = restored_step_elapsed;
        }

        let route_distance = self
            .samples
            .iter()
            .rev()
            .find_map(|sample| sample.distance_m)
            .unwrap_or(recovered.synthetic_route_distance_m);
        if self.session_route_active {
            self.synthetic_route.restore_distance_m(route_distance);
        }

        self.watts_window_3s.clear();
        for sample in self.samples.iter().rev().take(3).rev() {
            if let Some(watts) = sample.watts {
                self.watts_window_3s.push_back(watts);
            }
        }
        self.state = WorkoutExecutionState::Paused;
    }

    fn persisted_active_workout_state(&self) -> PersistedActiveWorkoutState {
        PersistedActiveWorkoutState {
            workout_id: self.meta.workout_id.clone(),
            planned_session_id: self.meta.planned_session_id.clone(),
            name: self.meta.name.clone(),
            ftp_watts: self.meta.ftp_watts,
            lthr_bpm: self.meta.lthr_bpm,
            hrmax_bpm: self.meta.hrmax_bpm,
            weight_kg: self.meta.weight_kg,
            steps: self.steps.clone(),
            route: self.loaded_route_payload.clone(),
            erg_bias_pct: self.erg_bias_pct,
            step_index: self.step_index,
            step_elapsed_s: self.step_elapsed_s,
            elapsed_s: self.elapsed_s,
            manual_mode_override: self.manual_mode_override,
            manual_watts_override: self.manual_watts_override,
            manual_grade_override: self.manual_grade_override,
            manual_resistance_override: self.manual_resistance_override,
            session_route_active: self.session_route_active,
            route_sim_mode: self.route_sim_mode,
            route_trainer_difficulty_pct: self.route_trainer_difficulty_pct,
            synthetic_route_distance_m: self.synthetic_route.distance_m(),
        }
    }

    fn persist_recovery_state(&self) {
        let Some(ride_uuid) = &self.ride_uuid else {
            return;
        };
        match serde_json::to_string(&self.persisted_active_workout_state()) {
            Ok(meta_json) => {
                if let Err(err) = self.store.update_ride_metadata(ride_uuid, &meta_json) {
                    tracing::warn!(error = %err, ride_uuid = %ride_uuid, "Failed to persist active ride recovery metadata");
                }
            }
            Err(err) => {
                tracing::warn!(error = %err, ride_uuid = %ride_uuid, "Failed to serialize active ride recovery metadata");
            }
        }
    }

    pub fn state(&self) -> WorkoutExecutionState {
        self.state
    }

    pub fn elapsed_s(&self) -> u32 {
        self.elapsed_s
    }

    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    pub fn build_current_ride_summary(
        &self,
        name_override: Option<String>,
        rpe: Option<u8>,
        feel: Option<u8>,
        notes: Option<String>,
        upload_strava: Option<bool>,
    ) -> Option<RideUploadSummary> {
        let uuid = self.ride_uuid.clone()?;
        let started = self.started_at?;
        if self.samples.is_empty() && self.elapsed_s == 0 {
            return None;
        }
        let metrics = compute_ride_metrics(
            &self.samples,
            self.meta.ftp_watts,
            self.meta.lthr_bpm,
            self.meta.hrmax_bpm,
            self.meta.weight_kg,
            Some(&self.steps),
        );
        let (distance_m, elevation_gain_m, elevation_loss_m) =
            compute_sample_distance_and_elevation(&self.samples);
        let title = name_override
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(200).collect())
            .unwrap_or_else(|| self.meta.name.clone());

        Some(RideUploadSummary {
            ride_uuid: uuid,
            name: title,
            source: "indoor_bridge".to_string(),
            workout_id: self.meta.workout_id.clone(),
            planned_session_id: self.meta.planned_session_id.clone(),
            started_at: started.to_rfc3339(),
            ride_day: started.format("%Y-%m-%d").to_string(),
            duration_s: metrics.duration_s,
            elapsed_s: metrics.elapsed_s,
            work_kj: metrics.work_kj,
            distance_m,
            elevation_gain_m,
            elevation_loss_m,
            avg_power: metrics.avg_power,
            np_watts: metrics.np_watts,
            intensity_factor: metrics.intensity_factor,
            tss: metrics.tss,
            variability_index: metrics.variability_index,
            avg_hr: metrics.avg_hr,
            max_hr: metrics.max_hr,
            efficiency_factor: metrics.efficiency_factor,
            pw_hr_decoupling: metrics.pw_hr_decoupling,
            hrr_60s: metrics.hrr_60s,
            time_gt_90_hrmax_s: metrics.time_gt_90_hrmax_s,
            avg_cadence: metrics.avg_cadence,
            compliance_pct: metrics.compliance_pct,
            power_zones: metrics.power_zones,
            hr_zones: metrics.hr_zones,
            quality_flags: metrics.quality_flags,
            ftp_snapshot: self.meta.ftp_watts,
            lthr_snapshot: self.meta.lthr_bpm,
            hrmax_snapshot: self.meta.hrmax_bpm,
            weight_kg_snapshot: self.meta.weight_kg,
            rpe,
            feel,
            notes: notes.unwrap_or_default(),
            upload_strava,
            intervals: metrics.intervals,
            peaks: metrics.peaks,
        })
    }

    fn reset_session(&mut self) {
        self.ride_uuid = None;
        self.started_at = None;
        self.step_index = 0;
        self.step_elapsed_s = 0;
        self.elapsed_s = 0;
        self.erg_bias_pct = 100;
        self.manual_mode_override = None;
        self.manual_watts_override = None;
        self.manual_grade_override = None;
        self.manual_resistance_override = None;
        self.last_sent_mode = None;
        self.last_sent_watts = None;
        self.last_sent_grade = None;
        self.last_sent_resistance = None;
        self.erg_guard.reset();
        self.samples.clear();
        self.synthetic_route.reset();
        self.last_route_position = None;
    }

    fn current_step(&self) -> Option<&FlattenedStep> {
        self.steps.get(self.step_index)
    }

    fn step_remaining_s(&self) -> u32 {
        self.current_step().map_or(0, |step| {
            if step.duration_s == OPEN_ENDED_STEP_DURATION_S {
                0
            } else {
                step.duration_s.saturating_sub(self.step_elapsed_s)
            }
        })
    }

    fn move_to_step(&mut self, step_index: usize) {
        if self.steps.get(step_index).is_some() {
            self.step_index = step_index;
            self.step_elapsed_s = 0;
            self.manual_mode_override = None;
        }
    }

    fn compute_desired_target(&self) -> (WorkoutStepMode, Option<u16>, Option<f64>, Option<f64>) {
        if let Some(mode) = self.manual_mode_override {
            return match mode {
                WorkoutStepMode::Erg => {
                    let base = self.manual_watts_override.unwrap_or(150);
                    let biased = ((u32::from(base) * u32::from(self.erg_bias_pct)) / 100) as u16;
                    (WorkoutStepMode::Erg, Some(biased), None, None)
                }
                WorkoutStepMode::Slope => (
                    WorkoutStepMode::Slope,
                    None,
                    Some(self.manual_grade_override.unwrap_or(0.0)),
                    None,
                ),
                WorkoutStepMode::Resistance => (
                    WorkoutStepMode::Resistance,
                    None,
                    None,
                    Some(self.manual_resistance_override.unwrap_or(20.0)),
                ),
            };
        }

        let Some(step) = self.current_step() else {
            return (WorkoutStepMode::Erg, Some(120), None, None);
        };

        match step.mode {
            WorkoutStepMode::Erg => {
                let w_start = step.watts_start.unwrap_or(120);
                let w_end = step.watts_end.unwrap_or(w_start);
                let denom = step.duration_s.saturating_sub(1).max(1);
                let frac = if step.duration_s <= 1 {
                    0.0
                } else {
                    (f64::from(self.step_elapsed_s) / f64::from(denom)).clamp(0.0, 1.0)
                };
                let raw_w =
                    (f64::from(w_start) + (f64::from(w_end) - f64::from(w_start)) * frac).round();
                let biased = ((raw_w * f64::from(self.erg_bias_pct)) / 100.0).round() as u16;
                (WorkoutStepMode::Erg, Some(biased), None, None)
            }
            WorkoutStepMode::Slope => (
                WorkoutStepMode::Slope,
                None,
                Some(step.grade_pct.unwrap_or(0.0)),
                None,
            ),
            WorkoutStepMode::Resistance => (
                WorkoutStepMode::Resistance,
                None,
                None,
                Some(step.resistance_pct.unwrap_or(20.0)),
            ),
        }
    }

    async fn apply_trainer_command(
        &mut self,
        mode: WorkoutStepMode,
        watts: Option<u16>,
        grade: Option<f64>,
        resistance: Option<f64>,
    ) {
        match mode {
            WorkoutStepMode::Erg => {
                let target = watts.unwrap_or(100);
                if self.last_sent_mode != Some(WorkoutStepMode::Erg)
                    || self.last_sent_watts != Some(target)
                {
                    if let Err(err) = self.transport.set_erg_watts(target).await {
                        tracing::warn!(error = %err, "Failed to send ERG target to trainer");
                    } else {
                        self.last_sent_mode = Some(WorkoutStepMode::Erg);
                        self.last_sent_watts = Some(target);
                        self.last_sent_grade = None;
                        self.last_sent_resistance = None;
                    }
                }
            }
            WorkoutStepMode::Slope => {
                let g = grade.unwrap_or(0.0);
                if self.last_sent_mode != Some(WorkoutStepMode::Slope)
                    || self.last_sent_grade != Some(g)
                {
                    if let Err(err) = self.transport.set_slope_grade(g).await {
                        tracing::warn!(error = %err, "Failed to send slope grade to trainer");
                    } else {
                        self.last_sent_mode = Some(WorkoutStepMode::Slope);
                        self.last_sent_grade = Some(g);
                        self.last_sent_watts = None;
                        self.last_sent_resistance = None;
                    }
                }
            }
            WorkoutStepMode::Resistance => {
                let r = resistance.unwrap_or(20.0);
                if self.last_sent_mode != Some(WorkoutStepMode::Resistance)
                    || self.last_sent_resistance != Some(r)
                {
                    if let Err(err) = self.transport.set_resistance_pct(r).await {
                        tracing::warn!(error = %err, "Failed to send resistance pct to trainer");
                    } else {
                        self.last_sent_mode = Some(WorkoutStepMode::Resistance);
                        self.last_sent_resistance = Some(r);
                        self.last_sent_watts = None;
                        self.last_sent_grade = None;
                    }
                }
            }
        }
    }

    pub async fn handle_command(&mut self, cmd: BridgeCommand) -> Vec<BridgeEvent> {
        let mut events = Vec::new();
        match cmd {
            BridgeCommand::ScanSensors => {
                if let Err(err) = self.transport.scan_sensors().await {
                    events.push(BridgeEvent::Error {
                        code: "SCAN_FAILED".to_string(),
                        message: err.to_string(),
                    });
                }
            }
            BridgeCommand::StartHrvMeasurement { duration_s } => {
                if let Err(err) = self.transport.start_hrv_measurement(duration_s).await {
                    events.push(BridgeEvent::Error {
                        code: "HRV_START_FAILED".to_string(),
                        message: err.to_string(),
                    });
                } else {
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::CancelHrvMeasurement => {
                if let Err(err) = self.transport.cancel_hrv_measurement().await {
                    events.push(BridgeEvent::Error {
                        code: "HRV_CANCEL_FAILED".to_string(),
                        message: err.to_string(),
                    });
                } else {
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::StartLiveStreams { streams } => {
                if let Err(err) = self.transport.start_live_streams(&streams).await {
                    events.push(BridgeEvent::Error {
                        code: "LIVE_STREAM_START_FAILED".to_string(),
                        message: err.to_string(),
                    });
                } else {
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::StopLiveStreams { streams } => {
                if let Err(err) = self.transport.stop_live_streams(&streams).await {
                    events.push(BridgeEvent::Error {
                        code: "LIVE_STREAM_STOP_FAILED".to_string(),
                        message: err.to_string(),
                    });
                } else {
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::LoadWorkout {
                workout_id,
                planned_session_id,
                name,
                ftp_watts,
                lthr_bpm,
                hrmax_bpm,
                weight_kg,
                steps,
                route,
            } => {
                if matches!(
                    self.state,
                    WorkoutExecutionState::Running
                        | WorkoutExecutionState::Paused
                        | WorkoutExecutionState::AutoPaused
                        | WorkoutExecutionState::Completed
                ) {
                    events.push(self.session_state_event());
                    events.push(BridgeEvent::Error {
                        code: "WORKOUT_ACTIVE".to_string(),
                        message: "Save or discard the current ride before loading a new workout"
                            .to_string(),
                    });
                    return events;
                }
                let parsed_route = if let Some(payload) = route {
                    let route_copy = payload.clone();
                    match SyntheticRoute::from_points(payload.points, payload.loop_route) {
                        Ok(built) => Some((
                            built,
                            payload.sim_mode,
                            payload.trainer_difficulty_pct.clamp(10, 100),
                            route_copy,
                        )),
                        Err(err) => {
                            events.push(BridgeEvent::Error {
                                code: "INVALID_ROUTE".to_string(),
                                message: err.to_string(),
                            });
                            return events;
                        }
                    }
                } else {
                    None
                };

                self.reset_session();
                if let Some((built, sim_mode, difficulty, route_copy)) = parsed_route {
                    self.synthetic_route = built;
                    self.session_route_active = true;
                    self.route_sim_mode = sim_mode;
                    self.route_trainer_difficulty_pct = difficulty;
                    self.loaded_route_payload = Some(route_copy);
                } else {
                    self.clear_session_route();
                }
                self.meta = ActiveWorkoutMeta {
                    workout_id,
                    planned_session_id,
                    name,
                    ftp_watts,
                    lthr_bpm,
                    hrmax_bpm,
                    weight_kg,
                };
                self.steps = steps;
                self.state = WorkoutExecutionState::Armed;
                events.push(self.session_state_event());
            }
            BridgeCommand::LoadRoute {
                name,
                ftp_watts,
                lthr_bpm,
                hrmax_bpm,
                weight_kg,
                route,
            } => {
                if matches!(
                    self.state,
                    WorkoutExecutionState::Running
                        | WorkoutExecutionState::Paused
                        | WorkoutExecutionState::AutoPaused
                        | WorkoutExecutionState::Completed
                ) {
                    events.push(self.session_state_event());
                    events.push(BridgeEvent::Error {
                        code: "WORKOUT_ACTIVE".to_string(),
                        message: "Save or discard the current ride before loading a route"
                            .to_string(),
                    });
                    return events;
                }
                let route_copy = route.clone();
                let built = match SyntheticRoute::from_points(route.points, route.loop_route) {
                    Ok(built) => built,
                    Err(err) => {
                        events.push(BridgeEvent::Error {
                            code: "INVALID_ROUTE".to_string(),
                            message: err.to_string(),
                        });
                        return events;
                    }
                };
                self.reset_session();
                self.synthetic_route = built;
                self.session_route_active = true;
                self.route_sim_mode = route.sim_mode;
                self.route_trainer_difficulty_pct = route.trainer_difficulty_pct.clamp(10, 100);
                self.loaded_route_payload = Some(route_copy);
                self.meta = ActiveWorkoutMeta {
                    workout_id: None,
                    planned_session_id: None,
                    name,
                    ftp_watts,
                    lthr_bpm,
                    hrmax_bpm,
                    weight_kg,
                };
                let step = if route.sim_mode {
                    FlattenedStep {
                        step_index: 0,
                        label: format!("SIM: {}", route.name),
                        start_offset_s: 0,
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
                        step_index: 0,
                        label: format!("Route: {}", route.name),
                        start_offset_s: 0,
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
                };
                self.steps = vec![step];
                self.state = WorkoutExecutionState::Armed;
                events.push(self.session_state_event());
            }
            BridgeCommand::Start => {
                if self.state == WorkoutExecutionState::Completed {
                    events.push(BridgeEvent::Error {
                        code: "RIDE_UNSAVED".to_string(),
                        message: "Save or discard the completed ride before starting a new workout"
                            .to_string(),
                    });
                    return events;
                }
                if matches!(
                    self.state,
                    WorkoutExecutionState::Idle | WorkoutExecutionState::Armed
                ) {
                    if self.steps.is_empty() {
                        self.steps = vec![FlattenedStep {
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
                        }];
                    }
                    self.reset_session();
                    let uuid = Uuid::new_v4().to_string();
                    let now = Utc::now();
                    let started_str = now.to_rfc3339();
                    let meta_json = serde_json::to_string(&PersistedActiveWorkoutState {
                        workout_id: self.meta.workout_id.clone(),
                        planned_session_id: self.meta.planned_session_id.clone(),
                        name: self.meta.name.clone(),
                        ftp_watts: self.meta.ftp_watts,
                        lthr_bpm: self.meta.lthr_bpm,
                        hrmax_bpm: self.meta.hrmax_bpm,
                        weight_kg: self.meta.weight_kg,
                        steps: self.steps.clone(),
                        route: self.loaded_route_payload.clone(),
                        erg_bias_pct: self.erg_bias_pct,
                        step_index: self.step_index,
                        step_elapsed_s: self.step_elapsed_s,
                        elapsed_s: self.elapsed_s,
                        manual_mode_override: self.manual_mode_override,
                        manual_watts_override: self.manual_watts_override,
                        manual_grade_override: self.manual_grade_override,
                        manual_resistance_override: self.manual_resistance_override,
                        session_route_active: self.session_route_active,
                        route_sim_mode: self.route_sim_mode,
                        route_trainer_difficulty_pct: self.route_trainer_difficulty_pct,
                        synthetic_route_distance_m: self.synthetic_route.distance_m(),
                    })
                    .unwrap_or_else(|_| "{}".to_string());
                    if let Err(err) =
                        self.store
                            .begin_ride(&uuid, &self.meta.name, &started_str, &meta_json)
                    {
                        events.push(BridgeEvent::Error {
                            code: "STORAGE_ERROR".to_string(),
                            message: err.to_string(),
                        });
                        return events;
                    }
                    self.ride_uuid = Some(uuid);
                    self.started_at = Some(now);
                    self.state = WorkoutExecutionState::Running;
                    events.push(self.session_state_event());
                }
            }
            BridgeCommand::Pause => {
                if matches!(
                    self.state,
                    WorkoutExecutionState::Running | WorkoutExecutionState::AutoPaused
                ) {
                    self.state = WorkoutExecutionState::Paused;
                    let recovery = ((u32::from(self.meta.ftp_watts) * 45) / 100) as u16;
                    self.apply_trainer_command(
                        WorkoutStepMode::Erg,
                        Some(recovery.min(110)),
                        None,
                        None,
                    )
                    .await;
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::Resume => {
                if matches!(
                    self.state,
                    WorkoutExecutionState::Paused | WorkoutExecutionState::AutoPaused
                ) {
                    self.erg_guard.reset();
                    self.state = WorkoutExecutionState::Running;
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::ContinueOnRoute => {
                if self.state != WorkoutExecutionState::Completed {
                    events.push(BridgeEvent::Error {
                        code: "INVALID_STATE".to_string(),
                        message: "Continue on route is only available after completing a workout"
                            .to_string(),
                    });
                    return events;
                }
                let Some(route) = self.loaded_route_payload.clone() else {
                    events.push(BridgeEvent::Error {
                        code: "ROUTE_NOT_LOADED".to_string(),
                        message: "Continue on route requires a route loaded with the workout"
                            .to_string(),
                    });
                    return events;
                };
                if !self.session_route_active {
                    events.push(BridgeEvent::Error {
                        code: "ROUTE_NOT_LOADED".to_string(),
                        message: "Continue on route requires a route loaded with the workout"
                            .to_string(),
                    });
                    return events;
                }

                self.manual_mode_override = None;
                self.manual_watts_override = None;
                self.manual_grade_override = None;
                self.manual_resistance_override = None;
                self.erg_guard.reset();

                let route_name = route.name;
                let route_step_index = self.steps.len();
                let route_step = if self.route_sim_mode {
                    FlattenedStep {
                        step_index: route_step_index,
                        label: format!("SIM: {route_name}"),
                        start_offset_s: self.elapsed_s,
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
                    let endurance_w = ((u32::from(self.meta.ftp_watts) * 65) / 100) as u16;
                    FlattenedStep {
                        step_index: route_step_index,
                        label: format!("Route: {route_name}"),
                        start_offset_s: self.elapsed_s,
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
                };
                self.steps.push(route_step);
                self.step_index = route_step_index;
                self.step_elapsed_s = 0;
                self.state = WorkoutExecutionState::Running;

                let (mut mode, mut target_watts, mut target_grade, mut target_res) =
                    self.compute_desired_target();
                if self.route_sim_mode {
                    let current_grade = self
                        .synthetic_route
                        .position_at(self.synthetic_route.distance_m())
                        .grade_pct;
                    let scaled = (current_grade * f64::from(self.route_trainer_difficulty_pct)
                        / 100.0)
                        .clamp(-10.0, 20.0);
                    mode = WorkoutStepMode::Slope;
                    target_watts = None;
                    target_grade = Some((scaled * 10.0).round() / 10.0);
                    target_res = None;
                }
                self.apply_trainer_command(mode, target_watts, target_grade, target_res)
                    .await;
                events.push(self.session_state_event());
                events.push(self.snapshot_telemetry_event().await);
            }
            BridgeCommand::SkipStep => {
                if self.step_index + 1 < self.steps.len() {
                    let next_index = self.step_index + 1;
                    self.move_to_step(next_index);
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::PrevStep => {
                if self
                    .current_step()
                    .is_some_and(|step| step.duration_s == OPEN_ENDED_STEP_DURATION_S)
                {
                    events.push(self.snapshot_telemetry_event().await);
                } else {
                    if self.step_elapsed_s <= 5 && self.step_index > 0 {
                        self.move_to_step(self.step_index - 1);
                    } else {
                        self.move_to_step(self.step_index);
                    }
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::ExtendStep { seconds } => {
                if self.state == WorkoutExecutionState::Completed && seconds > 0 {
                    if let Some(last) = self.steps.last_mut() {
                        last.duration_s = last.duration_s.saturating_add(seconds as u32);
                        self.state = WorkoutExecutionState::Running;
                        self.erg_guard.reset();
                        events.push(self.session_state_event());
                        events.push(self.snapshot_telemetry_event().await);
                    }
                } else if let Some(step) = self.steps.get_mut(self.step_index)
                    && step.duration_s != OPEN_ENDED_STEP_DURATION_S
                {
                    let min_dur = i64::from(self.step_elapsed_s) + 5;
                    let max_dur = i64::from(OPEN_ENDED_STEP_DURATION_S - 1);
                    let updated = (i64::from(step.duration_s) + i64::from(seconds))
                        .clamp(min_dur, max_dur) as u32;
                    step.duration_s = updated;
                    let mut next_offset = step.start_offset_s.saturating_add(step.duration_s);
                    for later in self.steps.iter_mut().skip(self.step_index + 1) {
                        later.start_offset_s = next_offset;
                        next_offset = next_offset.saturating_add(later.duration_s);
                    }
                    events.push(self.session_state_event());
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::SetErgBias { bias_pct } => {
                self.erg_bias_pct = bias_pct.clamp(50, 150);
                events.push(self.snapshot_telemetry_event().await);
            }
            BridgeCommand::SetManualTarget {
                mode,
                watts,
                grade_pct,
                resistance_pct,
            } => {
                self.manual_mode_override = Some(mode);
                self.manual_watts_override = watts;
                self.manual_grade_override = grade_pct;
                self.manual_resistance_override = resistance_pct;
            }
            BridgeCommand::ClearManualTarget => {
                self.manual_mode_override = None;
                self.manual_watts_override = None;
                self.manual_grade_override = None;
                self.manual_resistance_override = None;
            }
            BridgeCommand::SetRouteMode {
                sim_mode,
                trainer_difficulty_pct,
            } => {
                self.route_sim_mode = sim_mode;
                if let Some(diff) = trainer_difficulty_pct {
                    self.route_trainer_difficulty_pct = diff.clamp(10, 100);
                }
                self.manual_mode_override = None;
                self.manual_watts_override = None;
                self.manual_grade_override = None;
                self.manual_resistance_override = None;
                if let Some(ref mut payload) = self.loaded_route_payload {
                    payload.sim_mode = sim_mode;
                    payload.trainer_difficulty_pct = self.route_trainer_difficulty_pct;
                }
                if let Some(step) = self.steps.iter_mut().find(|step| {
                    step.duration_s == OPEN_ENDED_STEP_DURATION_S
                        && (step.label.starts_with("SIM: ") || step.label.starts_with("Route: "))
                }) {
                    let route_name = step
                        .label
                        .strip_prefix("SIM: ")
                        .or_else(|| step.label.strip_prefix("Route: "))
                        .unwrap_or(&self.meta.name)
                        .to_owned();
                    if sim_mode {
                        step.label = format!("SIM: {route_name}");
                        step.mode = WorkoutStepMode::Slope;
                        step.watts_start = None;
                        step.watts_end = None;
                        step.grade_pct = Some(0.0);
                    } else {
                        let endurance_w = ((u32::from(self.meta.ftp_watts) * 65) / 100) as u16;
                        step.label = format!("Route: {route_name}");
                        step.mode = WorkoutStepMode::Erg;
                        step.watts_start = Some(endurance_w);
                        step.watts_end = Some(endurance_w);
                        step.grade_pct = None;
                    }
                }
                events.push(self.session_state_event());
            }
            BridgeCommand::RequestRideSummary => {
                if let Some(summary) = self.build_current_ride_summary(None, None, None, None, None)
                {
                    events.push(BridgeEvent::RideSummaryPreview {
                        summary: Box::new(summary),
                        sample_count: self.samples.len(),
                    });
                } else {
                    events.push(BridgeEvent::Error {
                        code: "NO_ACTIVE_RIDE".to_string(),
                        message: "No active ride data to summarize".to_string(),
                    });
                }
            }
            BridgeCommand::RetryUploads => {
                let _ = self.store.reset_retry_timers();
                self.upload_notify.notify_one();
            }
            BridgeCommand::StopAndSave {
                name,
                rpe,
                feel,
                notes,
                upload_strava,
            } => {
                let Some(summary) =
                    self.build_current_ride_summary(name, rpe, feel, notes, upload_strava)
                else {
                    events.push(BridgeEvent::Error {
                        code: "NO_ACTIVE_RIDE".to_string(),
                        message: "No active ride data to save".to_string(),
                    });
                    return events;
                };
                if let Some(started) = self.started_at {
                    let metrics = compute_ride_metrics(
                        &self.samples,
                        self.meta.ftp_watts,
                        self.meta.lthr_bpm,
                        self.meta.hrmax_bpm,
                        self.meta.weight_kg,
                        Some(&self.steps),
                    );
                    let fit_bytes = encode_cycling_fit(started, &self.samples, &metrics);
                    let fit_len = fit_bytes.len();
                    let uuid = summary.ride_uuid.clone();

                    match serde_json::to_string(&summary) {
                        Ok(summary_json) => {
                            let now_unix = Utc::now().timestamp();
                            if let Err(err) = self.store.finish_and_queue_upload(
                                &uuid,
                                &summary_json,
                                &fit_bytes,
                                now_unix,
                            ) {
                                events.push(BridgeEvent::Error {
                                    code: "SAVE_FAILED".to_string(),
                                    message: err.to_string(),
                                });
                                return events;
                            } else {
                                self.upload_notify.notify_one();
                                events.push(BridgeEvent::RideSaved {
                                    ride_uuid: uuid,
                                    upload_status: UploadStatus::Queued,
                                    fit_bytes: fit_len,
                                });
                            }
                        }
                        Err(err) => {
                            events.push(BridgeEvent::Error {
                                code: "SERIALIZE_FAILED".to_string(),
                                message: err.to_string(),
                            });
                            return events;
                        }
                    }
                }
                self.reset_session();
                self.clear_session_route();
                self.steps.clear();
                self.meta = ActiveWorkoutMeta::default();
                self.state = WorkoutExecutionState::Idle;
                events.push(self.session_state_event());
            }
            BridgeCommand::Discard => {
                if let Some(uuid) = &self.ride_uuid {
                    let _ = self.store.discard_ride(uuid);
                }
                self.reset_session();
                self.clear_session_route();
                self.steps.clear();
                self.meta = ActiveWorkoutMeta::default();
                self.state = WorkoutExecutionState::Idle;
                events.push(self.session_state_event());
            }
            BridgeCommand::InjectMockFault {
                cadence_zero_seconds,
            } => {
                if let Err(err) = self
                    .transport
                    .inject_fault_cadence_zero(cadence_zero_seconds)
                    .await
                {
                    events.push(BridgeEvent::Error {
                        code: "FAULT_INJECT_FAILED".to_string(),
                        message: err.to_string(),
                    });
                }
            }
        }
        self.persist_recovery_state();
        events
    }

    pub async fn tick_one_second(&mut self) -> BridgeEvent {
        self.transport.advance_simulated_second().await;
        let (raw, sensors) = self.transport.read_sample().await;
        let mut route_position: Option<SyntheticRoutePosition> = None;

        if let Some(w) = raw.watts {
            if self.watts_window_3s.len() == 3 {
                self.watts_window_3s.pop_front();
            }
            self.watts_window_3s.push_back(w);
        }
        let watts_3s = if self.watts_window_3s.is_empty() {
            None
        } else {
            let sum: u32 = self.watts_window_3s.iter().map(|w| u32::from(*w)).sum();
            Some((sum as f64 / self.watts_window_3s.len() as f64).round() as u16)
        };

        let (mut mode, mut target_watts, mut target_grade, mut target_res) =
            self.compute_desired_target();
        let route_active = self.route_active();

        if route_active && self.route_sim_mode && self.manual_mode_override.is_none() {
            let current_grade = self
                .synthetic_route
                .position_at(self.synthetic_route.distance_m())
                .grade_pct;
            let scaled = (current_grade * f64::from(self.route_trainer_difficulty_pct) / 100.0)
                .clamp(-10.0, 20.0);
            let quantized = (scaled * 10.0).round() / 10.0;
            mode = WorkoutStepMode::Slope;
            target_watts = None;
            target_grade = Some(quantized);
            target_res = None;
        }

        if matches!(
            self.state,
            WorkoutExecutionState::Running | WorkoutExecutionState::AutoPaused
        ) {
            if mode == WorkoutStepMode::Erg {
                let desired = target_watts.unwrap_or(120);
                match self.erg_guard.update_with_power(
                    mode,
                    self.elapsed_s,
                    desired,
                    raw.cadence_rpm,
                    raw.watts,
                ) {
                    ErgGuardOutcome::Normal { effective_watts } => {
                        target_watts = Some(effective_watts);
                        self.state = WorkoutExecutionState::Running;
                    }
                    ErgGuardOutcome::EnterAutoPause { recovery_watts }
                    | ErgGuardOutcome::StayAutoPaused { recovery_watts } => {
                        target_watts = Some(recovery_watts);
                        self.state = WorkoutExecutionState::AutoPaused;
                    }
                    ErgGuardOutcome::ResumedWithRamp { effective_watts } => {
                        target_watts = Some(effective_watts);
                        self.state = WorkoutExecutionState::Running;
                    }
                }
            } else {
                self.erg_guard.update_with_power(
                    mode,
                    self.elapsed_s,
                    0,
                    raw.cadence_rpm,
                    raw.watts,
                );
                self.state = WorkoutExecutionState::Running;
            }

            self.apply_trainer_command(mode, target_watts, target_grade, target_res)
                .await;

            if self.state == WorkoutExecutionState::Running {
                let sample = if route_active {
                    let rider_weight_kg = self.meta.weight_kg.unwrap_or(75.0);
                    let grade_override =
                        if self.manual_mode_override == Some(WorkoutStepMode::Slope) {
                            self.manual_grade_override
                        } else {
                            None
                        };
                    let position = self.synthetic_route.advance_one_second_with_grade_override(
                        raw.watts,
                        rider_weight_kg,
                        grade_override,
                    );
                    self.last_route_position = Some(position);
                    route_position = Some(position);
                    TelemetrySample {
                        t_s: self.elapsed_s,
                        watts: raw.watts,
                        hr_bpm: raw.hr_bpm,
                        cadence_rpm: raw.cadence_rpm,
                        speed_kph: Some(position.speed_kph),
                        target_watts,
                        step_index: Some(self.step_index),
                        erg_bias_pct: Some(self.erg_bias_pct),
                        synthetic_route: true,
                        lat_deg: Some(position.lat_deg),
                        lon_deg: Some(position.lon_deg),
                        elevation_m: Some(position.elevation_m),
                        distance_m: Some(position.distance_m),
                        grade_pct: Some(position.grade_pct),
                    }
                } else {
                    TelemetrySample {
                        t_s: self.elapsed_s,
                        watts: raw.watts,
                        hr_bpm: raw.hr_bpm,
                        cadence_rpm: raw.cadence_rpm,
                        speed_kph: raw.speed_kph,
                        target_watts,
                        step_index: Some(self.step_index),
                        erg_bias_pct: Some(self.erg_bias_pct),
                        synthetic_route: false,
                        lat_deg: None,
                        lon_deg: None,
                        elevation_m: None,
                        distance_m: None,
                        grade_pct: None,
                    }
                };
                if let Some(uuid) = &self.ride_uuid
                    && let Err(err) = self.store.append_sample(uuid, &sample)
                {
                    tracing::warn!(error = %err, "Failed to persist 1Hz sample to SQLite");
                }
                self.samples.push(sample);
                self.elapsed_s += 1;
                self.step_elapsed_s += 1;

                if let Some(cur) = self.steps.get(self.step_index)
                    && self.step_elapsed_s >= cur.duration_s
                {
                    let open_ended_route =
                        route_active && cur.duration_s == OPEN_ENDED_STEP_DURATION_S;
                    if !open_ended_route && self.step_index + 1 < self.steps.len() {
                        self.step_index += 1;
                        self.step_elapsed_s = 0;
                        self.manual_mode_override = None;
                    } else if !open_ended_route {
                        self.state = WorkoutExecutionState::Completed;
                        let cooldown_w = ((u32::from(self.meta.ftp_watts) * 45) / 100) as u16;
                        mode = WorkoutStepMode::Erg;
                        target_watts = Some(cooldown_w.min(120));
                        self.apply_trainer_command(mode, target_watts, None, None)
                            .await;
                    }
                }
            }
        }

        let cur_step = self.steps.get(self.step_index);
        let step_remaining = cur_step.map_or(0, |s| {
            if s.duration_s == OPEN_ENDED_STEP_DURATION_S {
                0
            } else {
                s.duration_s.saturating_sub(self.step_elapsed_s)
            }
        });
        let pending_uploads = self.store.pending_upload_count().unwrap_or(0);

        let telemetry_route = if route_active {
            route_position.or(self.last_route_position)
        } else {
            None
        };

        self.persist_recovery_state();

        BridgeEvent::Telemetry {
            ts_ms: Utc::now().timestamp_millis(),
            ride_uuid: self.ride_uuid.clone(),
            workout_name: if self.state == WorkoutExecutionState::Idle {
                None
            } else {
                Some(self.meta.name.clone())
            },
            state: self.state,
            elapsed_s: self.elapsed_s,
            step_index: self.step_index,
            total_steps: self.steps.len(),
            step_label: cur_step.map(|s| s.label.clone()),
            step_elapsed_s: self.step_elapsed_s,
            step_remaining_s: step_remaining,
            mode,
            target_watts,
            target_grade_pct: target_grade,
            erg_bias_pct: self.erg_bias_pct,
            target_cadence_rpm: cur_step.and_then(|s| s.cadence_rpm),
            watts: raw.watts,
            watts_3s,
            cadence_rpm: raw.cadence_rpm,
            hr_bpm: raw.hr_bpm,
            speed_kph: telemetry_route.map_or(raw.speed_kph, |position| Some(position.speed_kph)),
            synthetic_route: telemetry_route.is_some(),
            lat_deg: telemetry_route.map(|position| position.lat_deg),
            lon_deg: telemetry_route.map(|position| position.lon_deg),
            elevation_m: telemetry_route.map(|position| position.elevation_m),
            distance_m: telemetry_route.map(|position| position.distance_m),
            grade_pct: telemetry_route.map(|position| position.grade_pct),
            text_cue: cur_step.and_then(|s| s.text_cue.clone()),
            sensors,
            pending_uploads,
        }
    }
}

fn compute_sample_distance_and_elevation(
    samples: &[TelemetrySample],
) -> (Option<f64>, Option<f64>, Option<f64>) {
    let mut cumulative_distance_m = 0.0_f64;
    let mut synthetic_distance_m: Option<f64> = None;
    let mut prev_elevation_m: Option<f64> = None;
    let mut total_ascent_m = 0.0_f64;
    let mut total_descent_m = 0.0_f64;
    let mut saw_elevation = false;

    for sample in samples {
        if sample.synthetic_route {
            if let Some(d) = sample.distance_m.filter(|d| d.is_finite() && *d >= 0.0) {
                synthetic_distance_m = Some(d);
            }
        } else if let Some(speed_kph) = sample.speed_kph.filter(|k| k.is_finite() && *k > 0.0) {
            cumulative_distance_m += speed_kph / 3.6;
        }
        if let Some(elev) = sample.elevation_m.filter(|e| e.is_finite()) {
            saw_elevation = true;
            if let Some(prev) = prev_elevation_m {
                let delta = elev - prev;
                if delta > 0.0 {
                    total_ascent_m += delta;
                } else if delta < 0.0 {
                    total_descent_m += -delta;
                }
            }
            prev_elevation_m = Some(elev);
        }
    }

    let distance_m = synthetic_distance_m
        .or_else(|| (cumulative_distance_m > 0.0).then_some(cumulative_distance_m))
        .map(|d| (d * 10.0).round() / 10.0);
    let gain_m = saw_elevation.then(|| (total_ascent_m * 10.0).round() / 10.0);
    let loss_m = saw_elevation.then(|| (total_descent_m * 10.0).round() / 10.0);
    (distance_m, gain_m, loss_m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::RoutePoint;
    use crate::transport::mock::MockTransport;

    fn sample_steps() -> Vec<FlattenedStep> {
        vec![
            FlattenedStep {
                step_index: 0,
                label: "Warmup".to_string(),
                start_offset_s: 0,
                duration_s: 20,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(150),
                watts_end: Some(250),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: Some(90),
                text_cue: Some("Warm up".to_string()),
                is_work_interval: false,
            },
            FlattenedStep {
                step_index: 1,
                label: "Threshold".to_string(),
                start_offset_s: 20,
                duration_s: 15,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(260),
                watts_end: Some(260),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: Some(90),
                text_cue: None,
                is_work_interval: true,
            },
        ]
    }

    #[tokio::test]
    async fn pause_prev_resume_updates_step_telemetry_synchronously() {
        let transport = Arc::new(MockTransport::new());
        let store = match SqliteStore::open_in_memory() {
            Ok(store) => store,
            Err(error) => panic!("failed to open in-memory SQLite: {error}"),
        };
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify);

        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: Some("w-prev".to_string()),
                planned_session_id: None,
                name: "Prev Regression".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: None,
                steps: sample_steps(),
                route: None,
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;

        for _ in 0..21 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.step_index, 1);
        assert_eq!(engine.step_elapsed_s, 1);

        engine.handle_command(BridgeCommand::Pause).await;
        let prev_events = engine.handle_command(BridgeCommand::PrevStep).await;
        assert_eq!(engine.step_index, 0);
        assert_eq!(engine.step_elapsed_s, 0);

        let resume_events = engine.handle_command(BridgeCommand::Resume).await;
        assert!(resume_events.iter().any(|event| matches!(
            event,
            BridgeEvent::Telemetry {
                step_index: 0,
                step_elapsed_s: 0,
                step_remaining_s: 20,
                ..
            }
        )));

        let event = engine.tick_one_second().await;
        if let BridgeEvent::Telemetry {
            step_index,
            step_elapsed_s,
            step_remaining_s,
            ..
        } = event
        {
            assert_eq!(step_index, 0);
            assert_eq!(step_elapsed_s, 1);
            assert_eq!(step_remaining_s, 19);
        } else {
            panic!("expected telemetry event");
        }
        assert!(prev_events.iter().any(|event| matches!(
            event,
            BridgeEvent::Telemetry {
                step_index: 0,
                step_elapsed_s: 0,
                step_remaining_s: 20,
                ..
            }
        )));
    }

    #[tokio::test]
    async fn saves_started_route_with_no_connected_sensors() -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify);
        let route = RoutePayload {
            name: "No Sensor Route".to_string(),
            points: vec![
                RoutePoint {
                    lat_deg: 45.50884,
                    lon_deg: -73.58781,
                    elevation_m: 30.0,
                },
                RoutePoint {
                    lat_deg: 45.50984,
                    lon_deg: -73.58881,
                    elevation_m: 31.0,
                },
            ],
            loop_route: true,
            sim_mode: true,
            trainer_difficulty_pct: 100,
        };

        let load_events = engine
            .handle_command(BridgeCommand::LoadRoute {
                name: "No Sensor Route".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: None,
                route,
            })
            .await;
        assert!(matches!(load_events[0], BridgeEvent::SessionState { .. }));
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);

        engine.handle_command(BridgeCommand::Start).await;
        for _ in 0..4 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.elapsed_s(), 4);

        let save_events = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: None,
                notes: None,
                upload_strava: None,
            })
            .await;
        assert!(
            save_events
                .iter()
                .any(|event| matches!(event, BridgeEvent::RideSaved { .. }))
        );
        assert_eq!(engine.state(), WorkoutExecutionState::Idle);
        Ok(())
    }

    #[tokio::test]
    async fn workout_engine_executes_erg_guard_and_saves_fit_to_upload_queue() -> anyhow::Result<()>
    {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store.clone(), notify);

        let load_events = engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: Some("w-1".to_string()),
                planned_session_id: None,
                name: "Test Ride".to_string(),
                ftp_watts: 260,
                lthr_bpm: Some(172),
                hrmax_bpm: Some(190),
                weight_kg: Some(72.0),
                steps: sample_steps(),
                route: None,
            })
            .await;
        assert_eq!(load_events.len(), 1);
        assert!(matches!(load_events[0], BridgeEvent::SessionState { .. }));
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);

        engine.handle_command(BridgeCommand::Start).await;
        assert_eq!(engine.state(), WorkoutExecutionState::Running);

        // Run 5 normal seconds (default mode keeps synthetic route disabled)
        for _ in 0..5 {
            let event = engine.tick_one_second().await;
            if let BridgeEvent::Telemetry {
                synthetic_route,
                lat_deg,
                lon_deg,
                elevation_m,
                distance_m,
                grade_pct,
                target_cadence_rpm,
                ..
            } = event
            {
                assert!(!synthetic_route);
                assert!(lat_deg.is_none());
                assert!(lon_deg.is_none());
                assert!(elevation_m.is_none());
                assert!(distance_m.is_none());
                assert!(grade_pct.is_none());
                assert_eq!(target_cadence_rpm, Some(90));
            } else {
                anyhow::bail!("expected telemetry event");
            }
        }
        assert_eq!(engine.elapsed_s(), 5);

        // Inject 4 seconds of zero cadence -> triggers AutoPaused, then recovers
        engine
            .handle_command(BridgeCommand::InjectMockFault {
                cadence_zero_seconds: 4,
            })
            .await;

        let mut saw_auto_pause = false;
        for _ in 0..10 {
            let ev = engine.tick_one_second().await;
            if let BridgeEvent::Telemetry { state, .. } = ev
                && state == WorkoutExecutionState::AutoPaused
            {
                saw_auto_pause = true;
            }
        }
        assert!(saw_auto_pause);
        assert_eq!(engine.state(), WorkoutExecutionState::Running);

        // Run remaining ticks to completion
        for _ in 0..30 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.state(), WorkoutExecutionState::Completed);

        let save_events = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: Some(4),
                notes: Some("Clean recovery".to_string()),
                upload_strava: None,
            })
            .await;
        assert_eq!(save_events.len(), 2);
        assert!(matches!(save_events[0], BridgeEvent::RideSaved { .. }));
        assert!(matches!(
            save_events[1],
            BridgeEvent::SessionState {
                workout_name: None,
                ..
            }
        ));
        assert_eq!(store.pending_upload_count()?, 1);
        Ok(())
    }

    #[tokio::test]
    async fn recovers_crashed_ride_as_paused_with_saved_samples() -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store.clone(), notify);
        let steps = sample_steps();
        let meta_json = serde_json::to_string(&PersistedActiveWorkoutState {
            workout_id: Some("w-recovery".to_string()),
            planned_session_id: None,
            name: "Recovered Ride".to_string(),
            ftp_watts: 260,
            lthr_bpm: Some(172),
            hrmax_bpm: Some(190),
            weight_kg: Some(72.0),
            steps: steps.clone(),
            route: None,
            erg_bias_pct: 95,
            step_index: 1,
            step_elapsed_s: 7,
            elapsed_s: 27,
            manual_mode_override: None,
            manual_watts_override: None,
            manual_grade_override: None,
            manual_resistance_override: None,
            session_route_active: false,
            route_sim_mode: false,
            route_trainer_difficulty_pct: 100,
            synthetic_route_distance_m: 0.0,
        })?;
        let samples = vec![TelemetrySample {
            t_s: 26,
            watts: Some(260),
            hr_bpm: Some(160),
            cadence_rpm: Some(88),
            speed_kph: Some(36.0),
            target_watts: Some(260),
            step_index: Some(1),
            erg_bias_pct: Some(95),
            synthetic_route: false,
            lat_deg: None,
            lon_deg: None,
            elevation_m: None,
            distance_m: None,
            grade_pct: None,
        }];
        store.begin_ride(
            "uuid-recovery",
            "Recovered Ride",
            "2026-11-27T12:00:00Z",
            &meta_json,
        )?;
        store.update_ride_metadata("uuid-recovery", &meta_json)?;
        store.append_sample("uuid-recovery", &samples[0])?;

        engine.recover_active_ride(
            "uuid-recovery",
            "Recovered Ride",
            "2026-11-27T12:00:00Z",
            Some(&meta_json),
            samples,
        );

        assert_eq!(engine.state(), WorkoutExecutionState::Paused);
        assert_eq!(engine.elapsed_s(), 27);
        assert_eq!(engine.ride_uuid.as_deref(), Some("uuid-recovery"));
        assert_eq!(engine.step_index, 1);
        assert_eq!(engine.step_elapsed_s, 7);
        assert_eq!(engine.samples.len(), 1);

        engine.handle_command(BridgeCommand::Resume).await;
        assert_eq!(engine.state(), WorkoutExecutionState::Running);
        engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: Some(4),
                notes: None,
                upload_strava: None,
            })
            .await;

        assert_eq!(store.pending_upload_count()?, 1);
        Ok(())
    }

    #[tokio::test]
    async fn opt_in_synthetic_route_uses_measured_power_and_persists_across_pause()
    -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify).with_synthetic_route(true);

        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: Some("w-route".to_string()),
                planned_session_id: None,
                name: "Virtual Route Ride".to_string(),
                ftp_watts: 260,
                lthr_bpm: Some(172),
                hrmax_bpm: Some(190),
                weight_kg: Some(72.0),
                steps: sample_steps(),
                route: None,
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;

        let mut last_distance = 0.0;
        for _ in 0..3 {
            let event = engine.tick_one_second().await;
            if let BridgeEvent::Telemetry {
                synthetic_route,
                lat_deg,
                lon_deg,
                elevation_m,
                distance_m,
                grade_pct,
                ..
            } = event
            {
                assert!(synthetic_route);
                assert!(lat_deg.is_some());
                assert!(lon_deg.is_some());
                assert!(elevation_m.is_some());
                let dist = distance_m.ok_or_else(|| anyhow::anyhow!("missing distance"))?;
                assert!(dist > last_distance);
                last_distance = dist;
                assert!(grade_pct.is_some());
            } else {
                anyhow::bail!("expected synthetic route telemetry");
            }
        }

        // Pausing keeps the last known route position instead of blanking out telemetry
        engine.handle_command(BridgeCommand::Pause).await;
        let paused_ev = engine.tick_one_second().await;
        if let BridgeEvent::Telemetry {
            synthetic_route,
            distance_m,
            ..
        } = paused_ev
        {
            assert!(synthetic_route);
            assert_eq!(distance_m, Some(last_distance));
        } else {
            anyhow::bail!("expected paused telemetry event");
        }
        Ok(())
    }

    #[tokio::test]
    async fn load_route_sim_mode_dispatches_difficulty_scaled_grade_and_records_gps()
    -> anyhow::Result<()> {
        use crate::protocol::{RoutePayload, RoutePoint};

        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        // Synthetic route disabled globally — explicitly loading a route activates it per-session
        let mut engine = WorkoutEngine::new(transport.clone(), store, notify);

        // ~111m horizontal segment rising 8.89m -> ~8.0% climb
        let climb_points = vec![
            RoutePoint {
                lat_deg: 45.0,
                lon_deg: 6.0,
                elevation_m: 1000.0,
            },
            RoutePoint {
                lat_deg: 45.001,
                lon_deg: 6.0,
                elevation_m: 1008.89,
            },
            RoutePoint {
                lat_deg: 45.002,
                lon_deg: 6.0,
                elevation_m: 1017.78,
            },
        ];

        let load_events = engine
            .handle_command(BridgeCommand::LoadRoute {
                name: "Alpine Climb".to_string(),
                ftp_watts: 260,
                lthr_bpm: Some(172),
                hrmax_bpm: Some(190),
                weight_kg: Some(72.0),
                route: RoutePayload {
                    name: "Alpine Climb".to_string(),
                    points: climb_points,
                    loop_route: true,
                    sim_mode: true,
                    trainer_difficulty_pct: 50,
                },
            })
            .await;
        assert_eq!(load_events.len(), 1);
        assert!(matches!(
            load_events[0],
            BridgeEvent::SessionState { route: Some(_), .. }
        ));
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);
        assert_eq!(engine.steps[0].duration_s, OPEN_ENDED_STEP_DURATION_S);

        engine.handle_command(BridgeCommand::Start).await;
        engine
            .handle_command(BridgeCommand::ExtendStep { seconds: 30 })
            .await;
        assert_eq!(engine.steps[0].duration_s, OPEN_ENDED_STEP_DURATION_S);
        let ev = engine.tick_one_second().await;
        assert_eq!(engine.state(), WorkoutExecutionState::Running);

        let (sent_mode, sent_grade) = transport.last_slope_grade_pct().await;
        assert_eq!(sent_mode, WorkoutStepMode::Slope);
        // 8% climb * 50% trainer difficulty = ~4.0% sent to trainer
        assert!(
            (sent_grade - 4.0).abs() <= 0.2,
            "sent_grade was {sent_grade}"
        );

        if let BridgeEvent::Telemetry {
            mode,
            synthetic_route,
            target_grade_pct,
            grade_pct,
            elevation_m,
            text_cue,
            ..
        } = ev
        {
            assert_eq!(mode, WorkoutStepMode::Slope);
            assert!(synthetic_route);
            assert!((target_grade_pct.unwrap_or(0.0) - 4.0).abs() <= 0.2);
            assert!((grade_pct.unwrap_or(0.0) - 8.0).abs() <= 0.3);
            assert!(elevation_m.unwrap_or(0.0) > 1000.0);
            assert_eq!(text_cue, None);
        } else {
            anyhow::bail!("expected SIM mode telemetry");
        }
        Ok(())
    }

    #[tokio::test]
    async fn request_summary_preserves_live_ride_and_guards_unsaved_states() -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store.clone(), notify);

        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: Some("w-preview".to_string()),
                planned_session_id: None,
                name: "Preview Guard Test".to_string(),
                ftp_watts: 250,
                lthr_bpm: Some(170),
                hrmax_bpm: Some(190),
                weight_kg: Some(72.0),
                steps: vec![FlattenedStep {
                    step_index: 0,
                    label: "Steady".to_string(),
                    start_offset_s: 0,
                    duration_s: 10,
                    mode: WorkoutStepMode::Erg,
                    watts_start: Some(200),
                    watts_end: Some(200),
                    grade_pct: None,
                    resistance_pct: None,
                    cadence_rpm: Some(90),
                    text_cue: None,
                    is_work_interval: true,
                }],
                route: None,
            })
            .await;
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);

        // StopAndSave when Armed (no recorded samples) fails without wiping armed workout
        let armed_save = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: None,
                notes: None,
                upload_strava: None,
            })
            .await;
        assert!(matches!(
            &armed_save[0],
            BridgeEvent::Error { code, .. } if code == "NO_ACTIVE_RIDE"
        ));
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);
        assert_eq!(engine.steps.len(), 1);

        engine.handle_command(BridgeCommand::Start).await;
        for _ in 0..4 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.elapsed_s(), 4);

        // RequestRideSummary emits preview without mutating or stopping live ride
        let preview_evts = engine
            .handle_command(BridgeCommand::RequestRideSummary)
            .await;
        assert_eq!(preview_evts.len(), 1);
        match &preview_evts[0] {
            BridgeEvent::RideSummaryPreview {
                summary,
                sample_count,
            } => {
                assert_eq!(*sample_count, 4);
                assert_eq!(summary.name, "Preview Guard Test");
                assert_eq!(summary.duration_s, 4);
                assert!(summary.work_kj >= 0.0);
            }
            other => anyhow::bail!("expected RideSummaryPreview, got {other:?}"),
        }
        assert_eq!(engine.state(), WorkoutExecutionState::Running);
        assert_eq!(engine.elapsed_s(), 4);

        // Manual override + ClearManualTarget restores workout control
        engine
            .handle_command(BridgeCommand::SetManualTarget {
                mode: WorkoutStepMode::Resistance,
                watts: None,
                grade_pct: None,
                resistance_pct: Some(35.0),
            })
            .await;
        assert!(engine.manual_mode_override.is_some());
        engine
            .handle_command(BridgeCommand::ClearManualTarget)
            .await;
        assert!(engine.manual_mode_override.is_none());

        // Complete the remaining 6 seconds
        for _ in 0..6 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.state(), WorkoutExecutionState::Completed);

        // Start from Completed is blocked so recorded samples are never wiped
        let restart_evts = engine.handle_command(BridgeCommand::Start).await;
        assert!(matches!(
            &restart_evts[0],
            BridgeEvent::Error { code, .. } if code == "RIDE_UNSAVED"
        ));
        assert_eq!(engine.state(), WorkoutExecutionState::Completed);
        assert_eq!(engine.sample_count(), 10);

        // ExtendStep from Completed adds cooldown and resumes Running
        let ext_evts = engine
            .handle_command(BridgeCommand::ExtendStep { seconds: 60 })
            .await;
        assert!(matches!(ext_evts[0], BridgeEvent::SessionState { .. }));
        assert_eq!(engine.state(), WorkoutExecutionState::Running);
        assert_eq!(engine.steps[0].duration_s, 70);

        // Saving with custom title and upload_strava preference preserves them in summary JSON
        let saved_evts = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: Some("Custom Renamed Ride".to_string()),
                rpe: Some(8),
                feel: None,
                notes: None,
                upload_strava: Some(false),
            })
            .await;
        assert!(matches!(&saved_evts[0], BridgeEvent::RideSaved { .. }));
        assert_eq!(engine.state(), WorkoutExecutionState::Idle);
        let due = store
            .next_due_upload(Utc::now().timestamp() + 10)?
            .ok_or_else(|| anyhow::anyhow!("missing queued upload"))?;
        let summary_val: serde_json::Value = serde_json::from_str(&due.summary_json)?;
        assert_eq!(summary_val["name"], "Custom Renamed Ride");
        assert_eq!(summary_val["rpe"], 8);
        assert_eq!(summary_val["upload_strava"], false);
        Ok(())
    }

    #[tokio::test]
    async fn completed_workout_continues_on_loaded_route() -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify);

        let route = paincave_core::routes::mont_royal_circuit_preset();
        let payload = RoutePayload {
            name: route.name.clone(),
            points: route.points,
            loop_route: true,
            sim_mode: false,
            trainer_difficulty_pct: 100,
        };
        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: None,
                planned_session_id: None,
                name: "Endurance with Mont-Royal".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: Some(72.0),
                steps: vec![FlattenedStep {
                    step_index: 0,
                    label: "Steady".to_string(),
                    start_offset_s: 0,
                    duration_s: 1,
                    mode: WorkoutStepMode::Erg,
                    watts_start: Some(200),
                    watts_end: Some(200),
                    grade_pct: None,
                    resistance_pct: None,
                    cadence_rpm: None,
                    text_cue: None,
                    is_work_interval: false,
                }],
                route: Some(payload),
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;
        let ride_uuid = engine.ride_uuid.clone();

        engine.tick_one_second().await;
        assert_eq!(engine.state(), WorkoutExecutionState::Completed);
        assert_eq!(engine.ride_uuid, ride_uuid);

        let continuation_events = engine.handle_command(BridgeCommand::ContinueOnRoute).await;
        assert!(
            continuation_events
                .iter()
                .any(|event| matches!(event, BridgeEvent::SessionState { route: Some(_), .. }))
        );
        assert_eq!(engine.state(), WorkoutExecutionState::Running);
        assert_eq!(engine.ride_uuid, ride_uuid);
        assert_eq!(engine.steps.len(), 2);
        assert_eq!(engine.step_index, 1);
        assert_eq!(engine.step_elapsed_s, 0);
        assert_eq!(engine.steps[1].duration_s, OPEN_ENDED_STEP_DURATION_S);
        assert_eq!(engine.steps[1].mode, WorkoutStepMode::Erg);

        let erg_event = engine.tick_one_second().await;
        match erg_event {
            BridgeEvent::Telemetry {
                mode,
                state,
                synthetic_route,
                ..
            } => {
                assert_eq!(state, WorkoutExecutionState::Running);
                assert_eq!(mode, WorkoutStepMode::Erg);
                assert!(synthetic_route);
            }
            other => anyhow::bail!("expected Telemetry, got {other:?}"),
        }

        engine
            .handle_command(BridgeCommand::SetRouteMode {
                sim_mode: true,
                trainer_difficulty_pct: Some(75),
            })
            .await;
        let sim_event = engine.tick_one_second().await;
        match sim_event {
            BridgeEvent::Telemetry { mode, state, .. } => {
                assert_eq!(state, WorkoutExecutionState::Running);
                assert_eq!(mode, WorkoutStepMode::Slope);
                assert_eq!(engine.steps[1].mode, WorkoutStepMode::Slope);
            }
            other => anyhow::bail!("expected Telemetry in SIM mode, got {other:?}"),
        }

        engine.handle_command(BridgeCommand::PrevStep).await;
        assert_eq!(engine.step_index, 1);
        Ok(())
    }

    #[tokio::test]
    async fn completed_workout_without_route_cannot_continue_on_route() -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify);

        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: None,
                planned_session_id: None,
                name: "No Route".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: None,
                steps: vec![FlattenedStep {
                    step_index: 0,
                    label: "Steady".to_string(),
                    start_offset_s: 0,
                    duration_s: 1,
                    mode: WorkoutStepMode::Erg,
                    watts_start: Some(200),
                    watts_end: Some(200),
                    grade_pct: None,
                    resistance_pct: None,
                    cadence_rpm: None,
                    text_cue: None,
                    is_work_interval: false,
                }],
                route: None,
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;
        engine.tick_one_second().await;
        assert_eq!(engine.state(), WorkoutExecutionState::Completed);

        let events = engine.handle_command(BridgeCommand::ContinueOnRoute).await;
        assert!(matches!(
            &events[0],
            BridgeEvent::Error { code, .. } if code == "ROUTE_NOT_LOADED"
        ));
        assert_eq!(engine.state(), WorkoutExecutionState::Completed);
        assert_eq!(engine.steps.len(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn route_supports_erg_sim_and_manual_resistance_physics_switching() -> anyhow::Result<()>
    {
        let store = SqliteStore::open_in_memory()?;
        let transport = Arc::new(crate::transport::mock::MockTransport::new());
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify);

        let route = paincave_core::routes::mont_royal_circuit_preset();
        let payload = RoutePayload {
            name: route.name.clone(),
            points: route.points,
            loop_route: true,
            sim_mode: false,
            trainer_difficulty_pct: 100,
        };
        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: None,
                planned_session_id: None,
                name: "Endurance + Mont-Royal".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: Some(72.0),
                steps: vec![FlattenedStep {
                    step_index: 0,
                    label: "Steady".to_string(),
                    start_offset_s: 0,
                    duration_s: 300,
                    mode: WorkoutStepMode::Erg,
                    watts_start: Some(200),
                    watts_end: Some(200),
                    grade_pct: None,
                    resistance_pct: None,
                    cadence_rpm: None,
                    text_cue: None,
                    is_work_interval: false,
                }],
                route: Some(payload),
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;

        let ev_erg = engine.tick_one_second().await;
        match ev_erg {
            BridgeEvent::Telemetry {
                mode,
                speed_kph,
                distance_m,
                synthetic_route,
                ..
            } => {
                assert_eq!(mode, WorkoutStepMode::Erg);
                assert!(synthetic_route);
                assert!(speed_kph.unwrap_or(0.0) > 5.0, "speed was {speed_kph:?}");
                assert!(distance_m.unwrap_or(0.0) > 1.5, "dist was {distance_m:?}");
            }
            other => anyhow::bail!("expected Telemetry, got {other:?}"),
        }

        // Switch live to SIM mode
        engine
            .handle_command(BridgeCommand::SetRouteMode {
                sim_mode: true,
                trainer_difficulty_pct: Some(75),
            })
            .await;
        let ev_sim = engine.tick_one_second().await;
        match ev_sim {
            BridgeEvent::Telemetry {
                mode, speed_kph, ..
            } => {
                assert_eq!(mode, WorkoutStepMode::Slope);
                assert!(
                    speed_kph.unwrap_or(0.0) > 5.0,
                    "sim speed was {speed_kph:?}"
                );
            }
            other => anyhow::bail!("expected Telemetry in SIM, got {other:?}"),
        }

        // Switch to manual resistance while still advancing along the route
        engine
            .handle_command(BridgeCommand::SetManualTarget {
                mode: WorkoutStepMode::Resistance,
                watts: None,
                grade_pct: None,
                resistance_pct: Some(35.0),
            })
            .await;
        let ev_res = engine.tick_one_second().await;
        match ev_res {
            BridgeEvent::Telemetry {
                mode, speed_kph, ..
            } => {
                assert_eq!(mode, WorkoutStepMode::Resistance);
                assert!(
                    speed_kph.unwrap_or(0.0) > 5.0,
                    "res speed was {speed_kph:?}"
                );
            }
            other => anyhow::bail!("expected Telemetry in Resistance, got {other:?}"),
        }
        Ok(())
    }

    #[tokio::test]
    async fn stop_and_save_error_preserves_ride_samples_and_extend_shifts_offsets()
    -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store.clone(), notify);

        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: None,
                planned_session_id: None,
                name: "Two Step".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: None,
                steps: sample_steps(),
                route: None,
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;
        engine
            .handle_command(BridgeCommand::ExtendStep { seconds: 30 })
            .await;
        assert_eq!(engine.steps[0].duration_s, 50);
        assert_eq!(engine.steps[1].start_offset_s, 50);

        for _ in 0..3 {
            engine.tick_one_second().await;
        }
        store.drop_pending_uploads_for_test()?;

        let save_events = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: None,
                notes: None,
                upload_strava: None,
            })
            .await;
        assert!(save_events.iter().any(|ev| matches!(
            ev,
            BridgeEvent::Error { code, .. } if code == "SAVE_FAILED"
        )));
        assert_eq!(engine.state(), WorkoutExecutionState::Running);
        assert_eq!(engine.samples.len(), 3);
        Ok(())
    }
}
