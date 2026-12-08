#[cfg(feature = "full")]
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[cfg(feature = "full")]
use crate::physiology::mmp::MMP_DURATIONS;

/// Sentinel duration (`u32::MAX`) used for open-ended route simulation/ERG steps.
pub const OPEN_ENDED_STEP_DURATION_S: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WorkoutStepMode {
    Erg,
    Slope,
    Resistance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SensorConnectionState {
    Disconnected,
    Scanning,
    Connecting,
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum HrvMeasurementPhase {
    #[default]
    Idle,
    Measuring,
    Complete,
    Cancelled,
    InsufficientData,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct HrvMeasurementStatus {
    #[serde(default)]
    pub phase: HrvMeasurementPhase,
    #[serde(default)]
    pub elapsed_s: u32,
    #[serde(default)]
    pub remaining_s: u32,
    #[serde(default)]
    pub rr_count: u32,
    #[serde(default)]
    pub rmssd_ms: Option<u32>,
    #[serde(default)]
    pub average_hr_bpm: Option<u8>,
    #[serde(default)]
    pub recent_hr_bpm: Vec<u8>,
    #[serde(default)]
    pub recent_rr_ms: Vec<u16>,
    #[serde(default)]
    pub recent_ecg_uv: Vec<i32>,
    #[serde(default)]
    pub ecg_available: bool,
    #[serde(default)]
    pub ecg_running: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LiveStreamKind {
    HeartRate,
    RrIntervals,
    Ecg,
    Accelerometer,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct PolarAccelerometerSample {
    #[serde(default)]
    pub x_mg: i16,
    #[serde(default)]
    pub y_mg: i16,
    #[serde(default)]
    pub z_mg: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct LiveStreamStatus {
    #[serde(default)]
    pub hr_running: bool,
    #[serde(default)]
    pub rr_running: bool,
    #[serde(default)]
    pub ecg_running: bool,
    #[serde(default)]
    pub acc_running: bool,
    #[serde(default)]
    pub battery_pct: Option<u8>,
    #[serde(default)]
    pub recent_hr_bpm: Vec<u8>,
    #[serde(default)]
    pub recent_rr_ms: Vec<u16>,
    #[serde(default)]
    pub recent_ecg_uv: Vec<i32>,
    #[serde(default)]
    pub recent_acc: Vec<PolarAccelerometerSample>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WorkoutExecutionState {
    Idle,
    Armed,
    Running,
    Paused,
    AutoPaused,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum UploadStatus {
    Queued,
    Uploaded,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum IntervalStatus {
    Completed,
    Partial,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RoutePoint {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub elevation_m: f64,
}

impl RoutePoint {
    pub fn validate(&self) -> Result<(), String> {
        if !self.lat_deg.is_finite() || !(-90.0..=90.0).contains(&self.lat_deg) {
            return Err(format!("lat_deg {} out of range [-90, 90]", self.lat_deg));
        }
        if !self.lon_deg.is_finite() || !(-180.0..=180.0).contains(&self.lon_deg) {
            return Err(format!("lon_deg {} out of range [-180, 180]", self.lon_deg));
        }
        if self.lat_deg.abs() < 1e-6 && self.lon_deg.abs() < 1e-6 {
            return Err("GPS coordinate cannot be Null Island (0, 0)".to_string());
        }
        if !self.elevation_m.is_finite() || !(-500.0..=9000.0).contains(&self.elevation_m) {
            return Err(format!(
                "elevation_m {} out of range [-500, 9000]",
                self.elevation_m
            ));
        }
        Ok(())
    }
}

fn default_true() -> bool {
    true
}

fn default_hrv_duration_s() -> u32 {
    300
}

fn default_trainer_difficulty_pct() -> u8 {
    100
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RoutePayload {
    pub name: String,
    pub points: Vec<RoutePoint>,
    #[serde(default = "default_true")]
    pub loop_route: bool,
    #[serde(default)]
    pub sim_mode: bool,
    #[serde(default = "default_trainer_difficulty_pct")]
    pub trainer_difficulty_pct: u8,
}

impl RoutePayload {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() || self.name.chars().count() > 160 {
            return Err("route name must be 1..=160 characters".to_string());
        }
        if self.points.len() < 2 || self.points.len() > 2000 {
            return Err("route points must have 2..=2000 entries".to_string());
        }
        if !(10..=100).contains(&self.trainer_difficulty_pct) {
            return Err("trainer_difficulty_pct must be within 10..=100".to_string());
        }
        for pt in &self.points {
            pt.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct FlattenedStep {
    pub step_index: usize,
    pub label: String,
    pub start_offset_s: u32,
    pub duration_s: u32,
    pub mode: WorkoutStepMode,
    pub watts_start: Option<u16>,
    pub watts_end: Option<u16>,
    pub grade_pct: Option<f64>,
    pub resistance_pct: Option<f64>,
    pub cadence_rpm: Option<u16>,
    pub text_cue: Option<String>,
    pub is_work_interval: bool,
}

impl FlattenedStep {
    pub fn validate(&self) -> Result<(), String> {
        if self.label.trim().is_empty() || self.label.chars().count() > 160 {
            return Err("flattened step label must be 1..=160 characters".to_string());
        }
        if self.duration_s == 0 {
            return Err("flattened step duration_s must be positive".to_string());
        }
        if let Some(ws) = self.watts_start
            && ws > 2500
        {
            return Err("watts_start must be <= 2500".to_string());
        }
        if let Some(we) = self.watts_end
            && we > 2500
        {
            return Err("watts_end must be <= 2500".to_string());
        }
        if let Some(g) = self.grade_pct
            && (!g.is_finite() || !(-30.0..=30.0).contains(&g))
        {
            return Err("grade_pct must be finite within -30..=30".to_string());
        }
        if let Some(r) = self.resistance_pct
            && (!r.is_finite() || !(0.0..=100.0).contains(&r))
        {
            return Err("resistance_pct must be finite within 0..=100".to_string());
        }
        if let Some(cad) = self.cadence_rpm
            && !(40..=140).contains(&cad)
        {
            return Err("cadence_rpm must be within 40..=140".to_string());
        }
        if let Some(cue) = &self.text_cue
            && cue.chars().count() > 500
        {
            return Err("text_cue max length is 500".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeCommand {
    ScanSensors,
    StartHrvMeasurement {
        #[serde(default = "default_hrv_duration_s")]
        duration_s: u32,
    },
    CancelHrvMeasurement,
    StartLiveStreams {
        streams: Vec<LiveStreamKind>,
    },
    StopLiveStreams {
        streams: Vec<LiveStreamKind>,
    },
    LoadWorkout {
        #[serde(default)]
        workout_id: Option<String>,
        #[serde(default)]
        planned_session_id: Option<String>,
        name: String,
        ftp_watts: u16,
        #[serde(default)]
        lthr_bpm: Option<u16>,
        #[serde(default)]
        hrmax_bpm: Option<u16>,
        #[serde(default)]
        weight_kg: Option<f64>,
        steps: Vec<FlattenedStep>,
        #[serde(default)]
        route: Option<RoutePayload>,
    },
    LoadRoute {
        name: String,
        ftp_watts: u16,
        #[serde(default)]
        lthr_bpm: Option<u16>,
        #[serde(default)]
        hrmax_bpm: Option<u16>,
        #[serde(default)]
        weight_kg: Option<f64>,
        route: RoutePayload,
    },
    Start,
    Pause,
    Resume,
    ContinueOnRoute,
    SkipStep,
    PrevStep,
    ExtendStep {
        seconds: i32,
    },
    SetErgBias {
        bias_pct: u16,
    },
    SetManualTarget {
        mode: WorkoutStepMode,
        #[serde(default)]
        watts: Option<u16>,
        #[serde(default)]
        grade_pct: Option<f64>,
        #[serde(default)]
        resistance_pct: Option<f64>,
    },
    SetRouteMode {
        sim_mode: bool,
        #[serde(default)]
        trainer_difficulty_pct: Option<u8>,
    },
    ClearManualTarget,
    RequestRideSummary,
    RetryUploads,
    StopAndSave {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        rpe: Option<u8>,
        #[serde(default)]
        feel: Option<u8>,
        #[serde(default)]
        notes: Option<String>,
        #[serde(default)]
        upload_strava: Option<bool>,
    },
    Discard,
    InjectMockFault {
        cadence_zero_seconds: u32,
    },
}

impl BridgeCommand {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::LoadWorkout {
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
                if workout_id
                    .as_ref()
                    .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 128)
                {
                    return Err("workout_id must be 1..=128 characters".to_string());
                }
                if planned_session_id
                    .as_ref()
                    .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 128)
                {
                    return Err("planned_session_id must be 1..=128 characters".to_string());
                }
                validate_athlete_load_params(name, *ftp_watts, *lthr_bpm, *hrmax_bpm, *weight_kg)?;
                if steps.is_empty() || steps.len() > crate::workout::MAX_FLATTENED_STEPS {
                    return Err(format!(
                        "steps must contain 1..={} entries",
                        crate::workout::MAX_FLATTENED_STEPS
                    ));
                }
                for step in steps {
                    step.validate()?;
                }
                if let Some(r) = route {
                    r.validate()?;
                }
            }
            Self::LoadRoute {
                name,
                ftp_watts,
                lthr_bpm,
                hrmax_bpm,
                weight_kg,
                route,
            } => {
                validate_athlete_load_params(name, *ftp_watts, *lthr_bpm, *hrmax_bpm, *weight_kg)?;
                route.validate()?;
            }
            Self::ExtendStep { seconds } => {
                if !(-300..=1800).contains(seconds) {
                    return Err("extend_step seconds must be within -300..=1800".to_string());
                }
            }
            Self::SetErgBias { bias_pct } => {
                if !(50..=150).contains(bias_pct) {
                    return Err("bias_pct must be within 50..=150".to_string());
                }
            }
            Self::SetManualTarget {
                watts,
                grade_pct,
                resistance_pct,
                ..
            } => {
                if let Some(w) = watts
                    && *w > 2000
                {
                    return Err("watts must be <= 2000".to_string());
                }
                if let Some(g) = grade_pct
                    && (!g.is_finite() || !(-10.0..=20.0).contains(g))
                {
                    return Err("grade_pct must be within -10..=20".to_string());
                }
                if let Some(r) = resistance_pct
                    && (!r.is_finite() || !(0.0..=100.0).contains(r))
                {
                    return Err("resistance_pct must be within 0..=100".to_string());
                }
            }
            Self::SetRouteMode {
                trainer_difficulty_pct,
                ..
            } => {
                if let Some(diff) = trainer_difficulty_pct
                    && !(10..=100).contains(diff)
                {
                    return Err("trainer_difficulty_pct must be within 10..=100".to_string());
                }
            }
            Self::StopAndSave {
                name,
                rpe,
                feel,
                notes,
                ..
            } => {
                if let Some(title) = name
                    && (title.trim().is_empty() || title.chars().count() > 200)
                {
                    return Err("name must be 1..=200 characters".to_string());
                }
                if let Some(r) = rpe
                    && !(1..=10).contains(r)
                {
                    return Err("rpe must be within 1..=10".to_string());
                }
                if let Some(f) = feel
                    && !(1..=5).contains(f)
                {
                    return Err("feel must be within 1..=5".to_string());
                }
                if let Some(n) = notes
                    && n.chars().count() > 2000
                {
                    return Err("notes max length is 2000".to_string());
                }
            }
            Self::InjectMockFault {
                cadence_zero_seconds,
            } => {
                if !(1..=60).contains(cadence_zero_seconds) {
                    return Err("cadence_zero_seconds must be within 1..=60".to_string());
                }
            }
            Self::StartLiveStreams { streams } | Self::StopLiveStreams { streams } => {
                if streams.is_empty() || streams.len() > 4 {
                    return Err("streams must contain 1..=4 entries".to_string());
                }
                let mut unique = std::collections::HashSet::new();
                for stream in streams {
                    if !unique.insert(*stream) {
                        return Err("streams cannot contain duplicates".to_string());
                    }
                }
            }
            Self::StartHrvMeasurement { duration_s } => {
                if !(60..=900).contains(duration_s) {
                    return Err("duration_s must be within 60..=900".to_string());
                }
            }
            Self::ScanSensors
            | Self::Start
            | Self::Pause
            | Self::Resume
            | Self::ContinueOnRoute
            | Self::SkipStep
            | Self::PrevStep
            | Self::ClearManualTarget
            | Self::RequestRideSummary
            | Self::RetryUploads
            | Self::CancelHrvMeasurement
            | Self::Discard => {}
        }
        Ok(())
    }
}

fn validate_athlete_load_params(
    name: &str,
    ftp_watts: u16,
    lthr_bpm: Option<u16>,
    hrmax_bpm: Option<u16>,
    weight_kg: Option<f64>,
) -> Result<(), String> {
    if name.trim().is_empty() || name.chars().count() > 160 {
        return Err("name must be 1..=160 characters".to_string());
    }
    if !(50..=600).contains(&ftp_watts) {
        return Err("ftp_watts must be within 50..=600".to_string());
    }
    if let Some(lthr) = lthr_bpm
        && !(100..=230).contains(&lthr)
    {
        return Err("lthr_bpm must be within 100..=230".to_string());
    }
    if let Some(hrmax) = hrmax_bpm
        && !(120..=240).contains(&hrmax)
    {
        return Err("hrmax_bpm must be within 120..=240".to_string());
    }
    if let (Some(lthr), Some(hrmax)) = (lthr_bpm, hrmax_bpm)
        && lthr > hrmax
    {
        return Err("lthr_bpm cannot exceed hrmax_bpm".to_string());
    }
    if let Some(w) = weight_kg
        && (!w.is_finite() || !(35.0..=200.0).contains(&w))
    {
        return Err("weight_kg must be within 35..=200".to_string());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct SensorStatus {
    pub trainer: SensorConnectionState,
    pub hr: SensorConnectionState,
    pub transport: String,
    #[serde(default)]
    pub hrv: HrvMeasurementStatus,
    #[serde(default)]
    pub live_stream: LiveStreamStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct LiveHistoryPoint {
    pub t_s: u32,
    pub watts: Option<u16>,
    pub target_watts: Option<u16>,
    pub hr_bpm: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum BridgeEvent {
    Telemetry {
        ts_ms: i64,
        ride_uuid: Option<String>,
        workout_name: Option<String>,
        state: WorkoutExecutionState,
        elapsed_s: u32,
        step_index: usize,
        total_steps: usize,
        step_label: Option<String>,
        step_elapsed_s: u32,
        step_remaining_s: u32,
        mode: WorkoutStepMode,
        target_watts: Option<u16>,
        target_grade_pct: Option<f64>,
        erg_bias_pct: u16,
        #[serde(default)]
        target_cadence_rpm: Option<u16>,
        watts: Option<u16>,
        watts_3s: Option<u16>,
        cadence_rpm: Option<u8>,
        hr_bpm: Option<u8>,
        speed_kph: Option<f64>,
        #[serde(default)]
        synthetic_route: bool,
        #[serde(default)]
        lat_deg: Option<f64>,
        #[serde(default)]
        lon_deg: Option<f64>,
        #[serde(default)]
        elevation_m: Option<f64>,
        #[serde(default)]
        distance_m: Option<f64>,
        #[serde(default)]
        grade_pct: Option<f64>,
        #[serde(default)]
        bearing_deg: Option<f64>,
        text_cue: Option<String>,
        sensors: SensorStatus,
        pending_uploads: usize,
    },
    RoutePosition {
        ts_ms: i64,
        lat_deg: f64,
        lon_deg: f64,
        elevation_m: f64,
        distance_m: f64,
        grade_pct: f64,
        bearing_deg: f64,
        speed_kph: f64,
    },
    SessionState {
        workout_name: Option<String>,
        steps: Vec<FlattenedStep>,
        #[serde(default)]
        route: Option<RoutePayload>,
        #[serde(default)]
        history: Vec<LiveHistoryPoint>,
    },
    RideSummaryPreview {
        summary: Box<RideUploadSummary>,
        sample_count: usize,
    },
    RideSaved {
        ride_uuid: String,
        upload_status: UploadStatus,
        fit_bytes: usize,
    },
    UploadStatusUpdate {
        ride_uuid: String,
        upload_status: UploadStatus,
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        strava_upload_status: Option<String>,
        pending_uploads: usize,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct TelemetrySample {
    pub t_s: u32,
    pub watts: Option<u16>,
    pub hr_bpm: Option<u8>,
    pub cadence_rpm: Option<u8>,
    #[serde(default)]
    pub speed_kph: Option<f64>,
    #[serde(default)]
    pub target_watts: Option<u16>,
    #[serde(default)]
    pub step_index: Option<usize>,
    #[serde(default)]
    pub erg_bias_pct: Option<u16>,
    #[serde(default)]
    pub synthetic_route: bool,
    #[serde(default)]
    pub lat_deg: Option<f64>,
    #[serde(default)]
    pub lon_deg: Option<f64>,
    #[serde(default)]
    pub elevation_m: Option<f64>,
    #[serde(default)]
    pub distance_m: Option<f64>,
    #[serde(default)]
    pub grade_pct: Option<f64>,
    #[serde(default)]
    pub bearing_deg: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct AthleteThresholds {
    pub ftp_watts: u16,
    #[serde(default)]
    pub lthr_bpm: Option<u16>,
    #[serde(default)]
    pub hrmax_bpm: Option<u16>,
    #[serde(default)]
    pub weight_kg: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(default)]
pub struct PowerZoneSeconds {
    pub z1: u32,
    pub z2: u32,
    pub z3: u32,
    pub z4: u32,
    pub z5: u32,
    pub z6: u32,
    pub z7: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(default)]
pub struct HrZoneSeconds {
    pub z1: u32,
    pub z2: u32,
    pub z3: u32,
    pub z4: u32,
    pub z5: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(default)]
pub struct QualityFlags {
    pub power_dropouts_s: u32,
    pub hr_dropouts_s: u32,
    pub erg_smoothing_detected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct IntervalExecution {
    pub step_index: usize,
    pub label: String,
    pub mode: WorkoutStepMode,
    pub is_work_interval: bool,
    pub planned_duration_s: u32,
    pub actual_duration_s: u32,
    pub target_watts: Option<u16>,
    pub actual_avg_watts: Option<u16>,
    pub pct_of_target: Option<f64>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub hr_drift_bpm: Option<i32>,
    pub avg_cadence: Option<u16>,
    pub erg_bias_pct: u16,
    pub status: IntervalStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct MmpPoint {
    pub duration_s: u32,
    pub watts: u16,
    pub w_per_kg: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct RideUploadSummary {
    pub ride_uuid: String,
    pub name: String,
    pub source: String,
    #[serde(default)]
    pub workout_id: Option<String>,
    #[serde(default)]
    pub planned_session_id: Option<String>,
    pub started_at: String,
    pub ride_day: String,

    pub duration_s: u32,
    pub elapsed_s: u32,
    pub work_kj: f64,
    #[serde(default)]
    pub distance_m: Option<f64>,
    #[serde(default)]
    pub elevation_gain_m: Option<f64>,
    #[serde(default)]
    pub elevation_loss_m: Option<f64>,
    pub avg_power: Option<u16>,
    pub np_watts: Option<u16>,
    pub intensity_factor: Option<f64>,
    pub tss: f64,
    pub variability_index: Option<f64>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub efficiency_factor: Option<f64>,
    pub pw_hr_decoupling: Option<f64>,
    pub hrr_60s: Option<i32>,
    pub time_gt_90_hrmax_s: u32,
    pub avg_cadence: Option<u16>,
    pub compliance_pct: Option<f64>,

    pub power_zones: PowerZoneSeconds,
    pub hr_zones: HrZoneSeconds,
    pub quality_flags: QualityFlags,

    pub ftp_snapshot: u16,
    #[serde(default)]
    pub lthr_snapshot: Option<u16>,
    #[serde(default)]
    pub hrmax_snapshot: Option<u16>,
    #[serde(default)]
    pub weight_kg_snapshot: Option<f64>,

    #[serde(default)]
    pub rpe: Option<u8>,
    #[serde(default)]
    pub feel: Option<u8>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub upload_strava: Option<bool>,

    #[serde(default)]
    pub intervals: Vec<IntervalExecution>,
    #[serde(default)]
    pub peaks: Vec<MmpPoint>,
}

#[cfg(feature = "full")]
impl RideUploadSummary {
    pub fn validate(&self) -> Result<(), String> {
        if uuid::Uuid::parse_str(&self.ride_uuid).is_err() {
            return Err("ride_uuid must be a valid UUID".to_string());
        }
        let trimmed_name = self.name.trim();
        if trimmed_name.is_empty() || trimmed_name.chars().count() > 200 {
            return Err("name must be 1..=200 characters".to_string());
        }
        if !matches!(
            self.source.as_str(),
            "indoor_bridge" | "manual_fit" | "external_sync"
        ) {
            return Err("invalid ride source".to_string());
        }
        if self
            .workout_id
            .as_ref()
            .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 128)
        {
            return Err("workout_id must be 1..=128 characters".to_string());
        }
        if self
            .planned_session_id
            .as_ref()
            .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 128)
        {
            return Err("planned_session_id must be 1..=128 characters".to_string());
        }
        if self.started_at.len() < 10
            || self.started_at.len() > 64
            || !is_valid_iso_day(&self.started_at[..10])
        {
            return Err(
                "started_at must be a valid ISO-8601 timestamp (10..=64 chars)".to_string(),
            );
        }
        if !is_valid_iso_day(&self.ride_day) {
            return Err("ride_day must match YYYY-MM-DD".to_string());
        }
        if !self.work_kj.is_finite() || self.work_kj < 0.0 {
            return Err("work_kj must be non-negative".to_string());
        }
        if let Some(if_val) = self.intensity_factor
            && (!if_val.is_finite() || if_val < 0.0)
        {
            return Err("intensity_factor must be non-negative and finite".to_string());
        }
        if let Some(vi) = self.variability_index
            && (!vi.is_finite() || vi < 0.0)
        {
            return Err("variability_index must be non-negative and finite".to_string());
        }
        if let Some(ef) = self.efficiency_factor
            && (!ef.is_finite() || ef < 0.0)
        {
            return Err("efficiency_factor must be non-negative and finite".to_string());
        }
        if let Some(dec) = self.pw_hr_decoupling
            && !dec.is_finite()
        {
            return Err("pw_hr_decoupling must be finite".to_string());
        }
        if !self.tss.is_finite() || self.tss < 0.0 {
            return Err("tss must be non-negative".to_string());
        }
        if let Some(d) = self.distance_m
            && (!d.is_finite() || d < 0.0)
        {
            return Err("distance_m must be non-negative".to_string());
        }
        if let Some(g) = self.elevation_gain_m
            && (!g.is_finite() || g < 0.0)
        {
            return Err("elevation_gain_m must be non-negative".to_string());
        }
        if let Some(l) = self.elevation_loss_m
            && (!l.is_finite() || l < 0.0)
        {
            return Err("elevation_loss_m must be non-negative".to_string());
        }
        if let Some(c) = self.compliance_pct
            && (!c.is_finite() || !(0.0..=100.0).contains(&c))
        {
            return Err("compliance_pct must be within 0..=100".to_string());
        }
        if !(50..=600).contains(&self.ftp_snapshot) {
            return Err("ftp_snapshot must be within 50..=600".to_string());
        }
        if let Some(lthr) = self.lthr_snapshot
            && !(100..=230).contains(&lthr)
        {
            return Err("lthr_snapshot must be within 100..=230".to_string());
        }
        if let Some(hrmax) = self.hrmax_snapshot
            && !(120..=240).contains(&hrmax)
        {
            return Err("hrmax_snapshot must be within 120..=240".to_string());
        }
        if let (Some(lthr), Some(hrmax)) = (self.lthr_snapshot, self.hrmax_snapshot)
            && lthr > hrmax
        {
            return Err("lthr_snapshot cannot exceed hrmax_snapshot".to_string());
        }
        if let Some(w) = self.weight_kg_snapshot
            && (!w.is_finite() || !(35.0..=200.0).contains(&w))
        {
            return Err("weight_kg_snapshot must be within 35..=200".to_string());
        }
        if let Some(rpe) = self.rpe
            && !(1..=10).contains(&rpe)
        {
            return Err("rpe must be within 1..=10".to_string());
        }
        if let Some(feel) = self.feel
            && !(1..=5).contains(&feel)
        {
            return Err("feel must be within 1..=5".to_string());
        }
        if self.notes.chars().count() > 2000 {
            return Err("notes max length is 2000".to_string());
        }
        if self.intervals.len() > crate::workout::MAX_FLATTENED_STEPS {
            return Err(format!(
                "intervals max count is {}",
                crate::workout::MAX_FLATTENED_STEPS
            ));
        }
        for iv in &self.intervals {
            if iv.label.trim().is_empty()
                || iv.label.chars().count() > 160
                || iv.planned_duration_s == 0
            {
                return Err("invalid interval execution".to_string());
            }
            if let Some(pct) = iv.pct_of_target
                && (!pct.is_finite() || pct < 0.0)
            {
                return Err("interval pct_of_target must be non-negative and finite".to_string());
            }
            if !(50..=150).contains(&iv.erg_bias_pct) {
                return Err("interval erg_bias_pct must be within 50..=150".to_string());
            }
        }
        if self.peaks.len() > MMP_DURATIONS.len() {
            return Err("peaks exceeds allowed MMP duration count".to_string());
        }
        let mut seen_durations = HashSet::with_capacity(self.peaks.len());
        for pk in &self.peaks {
            if !MMP_DURATIONS.contains(&pk.duration_s) {
                return Err(format!("invalid MMP duration {}", pk.duration_s));
            }
            if !seen_durations.insert(pk.duration_s) {
                return Err(format!("duplicate MMP duration {}", pk.duration_s));
            }
            if let Some(wpk) = pk.w_per_kg
                && (!wpk.is_finite() || wpk < 0.0)
            {
                return Err("w_per_kg must be non-negative".to_string());
            }
        }
        Ok(())
    }
}

pub fn is_valid_iso_day(day: &str) -> bool {
    let bytes = day.as_bytes();
    if !(bytes.len() == 10
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit))
    {
        return false;
    }
    let bytes = day.as_bytes();
    let year = parse_four(bytes, 0);
    let month = parse_two(bytes, 5);
    let day_num = parse_two(bytes, 8);
    let (Some(year), Some(month), Some(day_num)) = (year, month, day_num) else {
        return false;
    };
    if !(1970..=2100).contains(&year) || !(1..=12).contains(&month) {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    (1..=days[(month - 1) as usize]).contains(&day_num)
}

fn parse_four(bytes: &[u8], offset: usize) -> Option<u32> {
    if offset + 4 > bytes.len() {
        return None;
    }
    let mut value = 0u32;
    for &byte in &bytes[offset..offset + 4] {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u32::from(byte - b'0');
    }
    Some(value)
}

fn parse_two(bytes: &[u8], offset: usize) -> Option<u32> {
    if offset + 2 > bytes.len() {
        return None;
    }
    let tens = bytes[offset];
    let ones = bytes[offset + 1];
    if !tens.is_ascii_digit() || !ones.is_ascii_digit() {
        return None;
    }
    Some(u32::from(tens - b'0') * 10 + u32::from(ones - b'0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_telemetry_json_deserializes_with_default_route_fields() -> Result<(), serde_json::Error>
    {
        let sample: TelemetrySample = serde_json::from_str(
            r#"{"t_s":12,"watts":200,"hr_bpm":145,"cadence_rpm":90,"speed_kph":32.4}"#,
        )?;
        assert!(!sample.synthetic_route);
        assert_eq!(sample.lat_deg, None);
        assert_eq!(sample.lon_deg, None);
        assert_eq!(sample.elevation_m, None);
        assert_eq!(sample.distance_m, None);
        assert_eq!(sample.grade_pct, None);
        assert_eq!(sample.bearing_deg, None);
        Ok(())
    }

    #[test]
    fn route_position_event_serializes_for_websocket_consumers() -> Result<(), serde_json::Error> {
        let event = BridgeEvent::RoutePosition {
            ts_ms: 1_700_000_000_000,
            lat_deg: 45.0,
            lon_deg: 6.0,
            elevation_m: 100.0,
            distance_m: 25.0,
            grade_pct: 4.0,
            bearing_deg: 270.0,
            speed_kph: 32.0,
        };
        let value = serde_json::to_value(event)?;
        assert_eq!(value["type"], "route_position");
        assert_eq!(value["bearing_deg"], 270.0);
        assert_eq!(value["distance_m"], 25.0);
        Ok(())
    }

    #[test]
    fn legacy_stop_and_save_and_summary_deserialize_with_defaults() -> Result<(), serde_json::Error>
    {
        let cmd: BridgeCommand =
            serde_json::from_str(r#"{"type":"stop_and_save","rpe":7,"feel":4,"notes":"good"}"#)?;
        assert!(matches!(
            cmd,
            BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: Some(4),
                notes: Some(_),
                upload_strava: None,
            }
        ));
        assert!(cmd.validate().is_ok());

        let summary_json = r#"{
            "ride_uuid":"550e8400-e29b-41d4-a716-446655440000",
            "name":"Legacy Ride",
            "source":"indoor_bridge",
            "started_at":"2026-05-12T07:30:00Z",
            "ride_day":"2026-05-12",
            "duration_s":600,
            "elapsed_s":600,
            "work_kj":120.0,
            "avg_power":200,
            "np_watts":205,
            "intensity_factor":0.8,
            "tss":10.7,
            "variability_index":1.02,
            "avg_hr":145,
            "max_hr":165,
            "efficiency_factor":1.41,
            "pw_hr_decoupling":1.2,
            "hrr_60s":18,
            "time_gt_90_hrmax_s":0,
            "avg_cadence":90,
            "compliance_pct":98.0,
            "power_zones":{"z1":100,"z2":200,"z3":300,"z4":0,"z5":0,"z6":0,"z7":0},
            "hr_zones":{"z1":100,"z2":300,"z3":200,"z4":0,"z5":0},
            "quality_flags":{"power_dropouts_s":0,"hr_dropouts_s":0,"erg_smoothing_detected":false},
            "ftp_snapshot":255
        }"#;
        let summary: RideUploadSummary = serde_json::from_str(summary_json)?;
        assert_eq!(summary.distance_m, None);
        assert_eq!(summary.elevation_gain_m, None);
        assert_eq!(summary.elevation_loss_m, None);
        assert_eq!(summary.upload_strava, None);
        assert!(summary.validate().is_ok());
        Ok(())
    }

    #[test]
    fn resting_hrv_commands_validate_duration_bounds() {
        assert!(
            BridgeCommand::StartHrvMeasurement { duration_s: 300 }
                .validate()
                .is_ok()
        );
        assert!(
            BridgeCommand::StartHrvMeasurement { duration_s: 59 }
                .validate()
                .is_err()
        );
        assert!(
            BridgeCommand::StartHrvMeasurement { duration_s: 901 }
                .validate()
                .is_err()
        );
        assert!(BridgeCommand::CancelHrvMeasurement.validate().is_ok());
    }

    #[test]
    fn continue_on_route_command_round_trips_and_validates() -> Result<(), serde_json::Error> {
        let cmd: BridgeCommand = serde_json::from_str(r#"{"type":"continue_on_route"}"#)?;
        assert_eq!(cmd, BridgeCommand::ContinueOnRoute);
        assert!(cmd.validate().is_ok());

        let encoded = serde_json::to_string(&cmd)?;
        assert_eq!(encoded, r#"{"type":"continue_on_route"}"#);
        Ok(())
    }

    #[test]
    fn live_stream_commands_validate_unique_supported_streams() {
        assert!(
            BridgeCommand::StartLiveStreams {
                streams: vec![
                    LiveStreamKind::HeartRate,
                    LiveStreamKind::RrIntervals,
                    LiveStreamKind::Ecg,
                    LiveStreamKind::Accelerometer,
                ],
            }
            .validate()
            .is_ok()
        );
        assert!(
            BridgeCommand::StopLiveStreams {
                streams: vec![LiveStreamKind::Ecg, LiveStreamKind::Ecg],
            }
            .validate()
            .is_err()
        );
    }
}
