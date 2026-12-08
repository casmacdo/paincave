//! Persistent WebSocket client for local `trainer-bridge` daemon (`ws://127.0.0.1:8765/ws`).

use paincave_core::protocol::{
    BridgeCommand, BridgeEvent, FlattenedStep, HrvMeasurementPhase, HrvMeasurementStatus,
    LiveHistoryPoint, LiveStreamKind, LiveStreamStatus, OPEN_ENDED_STEP_DURATION_S,
    RideUploadSummary, RoutePayload, SensorStatus, UploadStatus, WorkoutExecutionState,
    WorkoutStepMode,
};
use serde::{Deserialize, Serialize};

pub const DEFAULT_BRIDGE_WS_URL: &str = "ws://127.0.0.1:8765/ws";
pub const SESSION_STORAGE_PREFIX: &str = "paincave_bridge_session_v1:";
pub const MAX_HISTORY_POINTS: usize = 7200;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn normalize_saved_bridge_url(saved: Option<&str>) -> String {
    match saved
        .map(str::trim)
        .filter(|url| url.starts_with("ws://") || url.starts_with("wss://"))
    {
        Some(url) if url != "ws://127.0.0.1:18765/ws" => url.to_owned(),
        _ => DEFAULT_BRIDGE_WS_URL.to_owned(),
    }
}

/// Extracted telemetry frame stored inside reactive frontend state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryView {
    pub ts_ms: i64,
    pub ride_uuid: Option<String>,
    pub workout_name: Option<String>,
    pub state: WorkoutExecutionState,
    pub elapsed_s: u32,
    pub step_index: usize,
    pub total_steps: usize,
    pub step_label: Option<String>,
    pub step_elapsed_s: u32,
    pub step_remaining_s: u32,
    pub mode: WorkoutStepMode,
    pub target_watts: Option<u16>,
    pub target_grade_pct: Option<f64>,
    pub erg_bias_pct: u16,
    pub target_cadence_rpm: Option<u16>,
    pub watts: Option<u16>,
    pub watts_3s: Option<u16>,
    pub cadence_rpm: Option<u8>,
    pub hr_bpm: Option<u8>,
    pub speed_kph: Option<f64>,
    pub synthetic_route: bool,
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    pub elevation_m: Option<f64>,
    pub distance_m: Option<f64>,
    pub grade_pct: Option<f64>,
    pub text_cue: Option<String>,
    pub sensors: SensorStatus,
    pub pending_uploads: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideSavedView {
    pub ride_uuid: String,
    pub upload_status: UploadStatus,
    pub fit_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideSummaryPreviewView {
    pub summary: RideUploadSummary,
    pub sample_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UploadStatusUpdateView {
    pub ride_uuid: String,
    pub upload_status: UploadStatus,
    pub error: Option<String>,
    pub strava_upload_status: Option<String>,
    pub pending_uploads: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PersistedBridgeSession {
    pub loaded_workout_name: Option<String>,
    pub loaded_steps: Vec<FlattenedStep>,
    pub loaded_route: Option<RoutePayload>,
    pub live_history: Vec<LiveHistoryPoint>,
}

/// Complete reactive snapshot exposed to Leptos views.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BridgeClientSnapshot {
    pub connected: bool,
    pub telemetry: Option<TelemetryView>,
    pub hrv_measurement: HrvMeasurementStatus,
    pub live_stream: LiveStreamStatus,
    pub summary_preview: Option<RideSummaryPreviewView>,
    pub last_saved: Option<RideSavedView>,
    pub last_upload_update: Option<UploadStatusUpdateView>,
    pub last_error: Option<String>,
    pub loaded_workout_name: Option<String>,
    pub loaded_steps: Vec<FlattenedStep>,
    pub loaded_route: Option<RoutePayload>,
    pub live_history: Vec<LiveHistoryPoint>,
}

impl BridgeClientSnapshot {
    pub fn is_workout_idle(&self) -> bool {
        self.hrv_measurement.phase != HrvMeasurementPhase::Measuring
            && matches!(
                self.telemetry.as_ref().map(|t| t.state),
                None | Some(WorkoutExecutionState::Idle)
            )
    }

    pub fn has_active_ride(&self) -> bool {
        matches!(
            self.telemetry.as_ref().map(|t| t.state),
            Some(
                WorkoutExecutionState::Running
                    | WorkoutExecutionState::Paused
                    | WorkoutExecutionState::AutoPaused
                    | WorkoutExecutionState::Completed
            )
        )
    }

    pub fn to_persisted(&self) -> Option<PersistedBridgeSession> {
        let has_session = self.loaded_workout_name.is_some()
            || !self.loaded_steps.is_empty()
            || self.loaded_route.is_some()
            || !self.live_history.is_empty();
        if !has_session {
            return None;
        }
        let start = self.live_history.len().saturating_sub(MAX_HISTORY_POINTS);
        Some(PersistedBridgeSession {
            loaded_workout_name: self.loaded_workout_name.clone(),
            loaded_steps: self.loaded_steps.clone(),
            loaded_route: self.loaded_route.clone(),
            live_history: self.live_history[start..].to_vec(),
        })
    }

    pub fn from_persisted(persisted: Option<PersistedBridgeSession>) -> Self {
        match persisted {
            Some(p) => {
                let start = p.live_history.len().saturating_sub(MAX_HISTORY_POINTS);
                Self {
                    loaded_workout_name: p.loaded_workout_name,
                    loaded_steps: p.loaded_steps,
                    loaded_route: p.loaded_route,
                    live_history: p.live_history[start..].to_vec(),
                    ..Self::default()
                }
            }
            None => Self::default(),
        }
    }
}

/// Pure, runtime-agnostic bridge client state machine (testable natively).
#[derive(Debug, Clone, Default)]
pub struct BridgeStateMachine {
    pub snapshot: BridgeClientSnapshot,
    pub pending_commands: Vec<BridgeCommand>,
    pub saw_non_idle_state: bool,
    pub local_load_at_ms: f64,
    pub reconnect_attempt: u32,
}

impl BridgeStateMachine {
    pub fn new(persisted: Option<PersistedBridgeSession>) -> Self {
        Self {
            snapshot: BridgeClientSnapshot::from_persisted(persisted),
            ..Self::default()
        }
    }

    pub fn clear_saved_ride(&mut self) -> bool {
        if self.snapshot.last_saved.is_some() {
            self.snapshot.last_saved = None;
            true
        } else {
            false
        }
    }

    pub fn clear_summary_preview(&mut self) -> bool {
        if self.snapshot.summary_preview.is_some() {
            self.snapshot.summary_preview = None;
            true
        } else {
            false
        }
    }

    pub fn clear_error(&mut self) -> bool {
        if self.snapshot.last_error.is_some() {
            self.snapshot.last_error = None;
            true
        } else {
            false
        }
    }

    pub fn apply_event(&mut self, event: BridgeEvent, now_ms: f64) -> bool {
        let mut persist_dirty = false;
        match event {
            BridgeEvent::SessionState {
                workout_name,
                steps,
                route,
                history,
            } => {
                let is_remote_idle = workout_name.is_none() && steps.is_empty() && route.is_none();
                if !is_remote_idle || self.pending_commands.is_empty() {
                    self.snapshot.loaded_workout_name = workout_name;
                    self.snapshot.loaded_steps = steps;
                    self.snapshot.loaded_route = route;
                    let start = history.len().saturating_sub(MAX_HISTORY_POINTS);
                    self.snapshot.live_history = history[start..].to_vec();
                    persist_dirty = true;
                }
            }
            BridgeEvent::Telemetry {
                ts_ms,
                ride_uuid,
                workout_name,
                state,
                elapsed_s,
                step_index,
                total_steps,
                step_label,
                step_elapsed_s,
                step_remaining_s,
                mode,
                target_watts,
                target_grade_pct,
                erg_bias_pct,
                target_cadence_rpm,
                watts,
                watts_3s,
                cadence_rpm,
                hr_bpm,
                speed_kph,
                synthetic_route,
                lat_deg,
                lon_deg,
                elevation_m,
                distance_m,
                grade_pct,
                text_cue,
                sensors,
                pending_uploads,
            } => {
                self.snapshot.hrv_measurement = sensors.hrv.clone();
                self.snapshot.live_stream = sensors.live_stream.clone();
                if state != WorkoutExecutionState::Idle {
                    self.saw_non_idle_state = true;
                    self.local_load_at_ms = 0.0;
                }

                let tv = TelemetryView {
                    ts_ms,
                    ride_uuid,
                    workout_name: workout_name.clone(),
                    state,
                    elapsed_s,
                    step_index,
                    total_steps,
                    step_label,
                    step_elapsed_s,
                    step_remaining_s,
                    mode,
                    target_watts,
                    target_grade_pct,
                    erg_bias_pct,
                    target_cadence_rpm,
                    watts,
                    watts_3s,
                    cadence_rpm,
                    hr_bpm,
                    speed_kph,
                    synthetic_route,
                    lat_deg,
                    lon_deg,
                    elevation_m,
                    distance_m,
                    grade_pct,
                    text_cue,
                    sensors,
                    pending_uploads,
                };

                if state == WorkoutExecutionState::Idle {
                    let should_clear = self.pending_commands.is_empty()
                        && (self.saw_non_idle_state
                            || (self.local_load_at_ms > 0.0
                                && now_ms - self.local_load_at_ms > 2500.0)
                            || self.local_load_at_ms == 0.0);
                    self.snapshot.telemetry = Some(tv);
                    if should_clear {
                        self.saw_non_idle_state = false;
                        self.snapshot.loaded_workout_name = None;
                        self.snapshot.loaded_steps.clear();
                        self.snapshot.loaded_route = None;
                        self.snapshot.live_history.clear();
                        persist_dirty = true;
                    }
                } else if matches!(
                    state,
                    WorkoutExecutionState::Running | WorkoutExecutionState::AutoPaused
                ) {
                    if let Some(name) = workout_name {
                        self.snapshot.loaded_workout_name = Some(name);
                    }
                    let same_t = self
                        .snapshot
                        .live_history
                        .last()
                        .is_some_and(|p| p.t_s == elapsed_s);
                    if !same_t {
                        self.snapshot.live_history.push(LiveHistoryPoint {
                            t_s: elapsed_s,
                            watts,
                            target_watts,
                            hr_bpm,
                        });
                        if self.snapshot.live_history.len() > MAX_HISTORY_POINTS {
                            let excess = self.snapshot.live_history.len() - MAX_HISTORY_POINTS;
                            self.snapshot.live_history.drain(0..excess);
                        }
                    }
                    self.snapshot.telemetry = Some(tv);
                    persist_dirty = true;
                } else {
                    if let Some(name) = workout_name {
                        self.snapshot.loaded_workout_name = Some(name);
                    }
                    self.snapshot.telemetry = Some(tv);
                }
            }
            BridgeEvent::RideSummaryPreview {
                summary,
                sample_count,
            } => {
                self.snapshot.summary_preview = Some(RideSummaryPreviewView {
                    summary: *summary,
                    sample_count,
                });
            }
            BridgeEvent::RideSaved {
                ride_uuid,
                upload_status,
                fit_bytes,
            } => {
                self.saw_non_idle_state = false;
                self.snapshot.summary_preview = None;
                self.snapshot.last_saved = Some(RideSavedView {
                    ride_uuid,
                    upload_status,
                    fit_bytes,
                });
                self.snapshot.loaded_workout_name = None;
                self.snapshot.loaded_steps.clear();
                self.snapshot.loaded_route = None;
                self.snapshot.live_history.clear();
                persist_dirty = true;
            }
            BridgeEvent::UploadStatusUpdate {
                ride_uuid,
                upload_status,
                error,
                strava_upload_status,
                pending_uploads,
            } => {
                if let Some(ref mut tel) = self.snapshot.telemetry {
                    tel.pending_uploads = pending_uploads;
                }
                if let Some(ref mut saved) = self.snapshot.last_saved
                    && saved.ride_uuid == ride_uuid
                {
                    saved.upload_status = upload_status;
                }
                self.snapshot.last_upload_update = Some(UploadStatusUpdateView {
                    ride_uuid,
                    upload_status,
                    error,
                    strava_upload_status,
                    pending_uploads,
                });
            }
            BridgeEvent::Error { code, message } => {
                let legacy_optional_command_error = code == "INVALID_COMMAND"
                    && message.contains("unknown variant")
                    && [
                        "request_ride_summary",
                        "set_route_mode",
                        "clear_manual_target",
                        "retry_uploads",
                        "continue_on_route",
                    ]
                    .iter()
                    .any(|command| message.contains(command));
                if legacy_optional_command_error {
                    self.snapshot.last_error = None;
                } else {
                    self.snapshot.last_error = Some(format!("{code}: {message}"));
                }
            }
        }
        persist_dirty
    }

    pub fn prepare_send(&mut self, cmd: &BridgeCommand, is_open: bool, now_ms: f64) -> bool {
        let mut persist_dirty = false;
        let is_active = self.snapshot.has_active_ride();
        match cmd {
            BridgeCommand::LoadWorkout {
                name, steps, route, ..
            } => {
                if !is_active {
                    self.local_load_at_ms = now_ms;
                    self.saw_non_idle_state = false;
                    self.snapshot.loaded_workout_name = Some(name.clone());
                    self.snapshot.loaded_steps = steps.clone();
                    self.snapshot.loaded_route = route.clone();
                    self.snapshot.live_history.clear();
                    self.snapshot.last_saved = None;
                    self.snapshot.summary_preview = None;
                    persist_dirty = true;
                }
            }
            BridgeCommand::LoadRoute { name, route, .. } => {
                if !is_active {
                    self.local_load_at_ms = now_ms;
                    self.saw_non_idle_state = false;
                    self.snapshot.loaded_workout_name = Some(name.clone());
                    self.snapshot.loaded_steps.clear();
                    self.snapshot.loaded_route = Some(route.clone());
                    self.snapshot.live_history.clear();
                    self.snapshot.last_saved = None;
                    self.snapshot.summary_preview = None;
                    persist_dirty = true;
                }
            }
            BridgeCommand::Discard => {
                self.saw_non_idle_state = false;
                self.pending_commands.clear();
                self.snapshot.loaded_workout_name = None;
                self.snapshot.loaded_steps.clear();
                self.snapshot.loaded_route = None;
                self.snapshot.live_history.clear();
                self.snapshot.summary_preview = None;
                persist_dirty = true;
            }
            BridgeCommand::StartHrvMeasurement { duration_s } => {
                self.snapshot.hrv_measurement = HrvMeasurementStatus {
                    phase: HrvMeasurementPhase::Measuring,
                    elapsed_s: 0,
                    remaining_s: *duration_s,
                    rr_count: 0,
                    rmssd_ms: None,
                    average_hr_bpm: None,
                    ..HrvMeasurementStatus::default()
                };
                persist_dirty = true;
            }
            BridgeCommand::CancelHrvMeasurement => {
                self.snapshot.hrv_measurement = HrvMeasurementStatus {
                    phase: HrvMeasurementPhase::Cancelled,
                    ..HrvMeasurementStatus::default()
                };
                persist_dirty = true;
            }
            BridgeCommand::StartLiveStreams { streams } => {
                for stream in streams {
                    match stream {
                        LiveStreamKind::HeartRate => {
                            self.snapshot.live_stream.hr_running = true;
                        }
                        LiveStreamKind::RrIntervals => {
                            self.snapshot.live_stream.rr_running = true;
                        }
                        LiveStreamKind::Ecg => {
                            self.snapshot.live_stream.ecg_running = true;
                        }
                        LiveStreamKind::Accelerometer => {
                            self.snapshot.live_stream.acc_running = true;
                        }
                    }
                }
                persist_dirty = true;
            }
            BridgeCommand::StopLiveStreams { streams } => {
                for stream in streams {
                    match stream {
                        LiveStreamKind::HeartRate => {
                            self.snapshot.live_stream.hr_running = false;
                        }
                        LiveStreamKind::RrIntervals => {
                            self.snapshot.live_stream.rr_running = false;
                        }
                        LiveStreamKind::Ecg => {
                            self.snapshot.live_stream.ecg_running = false;
                        }
                        LiveStreamKind::Accelerometer => {
                            self.snapshot.live_stream.acc_running = false;
                        }
                    }
                }
                persist_dirty = true;
            }
            BridgeCommand::Pause => {
                // Mirror the engine: only Running/AutoPaused sessions can be paused.
                if let Some(ref mut telemetry) = self.snapshot.telemetry
                    && matches!(
                        telemetry.state,
                        WorkoutExecutionState::Running | WorkoutExecutionState::AutoPaused
                    )
                {
                    telemetry.state = WorkoutExecutionState::Paused;
                    persist_dirty = true;
                }
            }
            BridgeCommand::Resume => {
                // Mirror the engine: only Paused/AutoPaused sessions can be resumed.
                if let Some(ref mut telemetry) = self.snapshot.telemetry
                    && matches!(
                        telemetry.state,
                        WorkoutExecutionState::Paused | WorkoutExecutionState::AutoPaused
                    )
                {
                    telemetry.state = WorkoutExecutionState::Running;
                    persist_dirty = true;
                }
            }
            BridgeCommand::ContinueOnRoute => {
                if let Some(ref mut telemetry) = self.snapshot.telemetry
                    && telemetry.state == WorkoutExecutionState::Completed
                    && self.snapshot.loaded_route.is_some()
                {
                    telemetry.state = WorkoutExecutionState::Running;
                    telemetry.step_index = telemetry.total_steps;
                    telemetry.step_elapsed_s = 0;
                    telemetry.step_remaining_s = 0;
                    telemetry.total_steps = telemetry.total_steps.saturating_add(1);
                    persist_dirty = true;
                }
            }
            BridgeCommand::SkipStep => {
                if let Some(ref mut telemetry) = self.snapshot.telemetry
                    && telemetry.step_index + 1 < self.snapshot.loaded_steps.len()
                {
                    telemetry.step_index += 1;
                    telemetry.step_elapsed_s = 0;
                    if let Some(step) = self.snapshot.loaded_steps.get(telemetry.step_index) {
                        telemetry.step_label = Some(step.label.clone());
                        telemetry.step_remaining_s =
                            if step.duration_s == OPEN_ENDED_STEP_DURATION_S {
                                0
                            } else {
                                step.duration_s
                            };
                    }
                    telemetry.total_steps = self.snapshot.loaded_steps.len();
                    persist_dirty = true;
                }
            }
            BridgeCommand::PrevStep => {
                if let Some(ref mut telemetry) = self.snapshot.telemetry {
                    if telemetry.step_elapsed_s <= 5 && telemetry.step_index > 0 {
                        telemetry.step_index -= 1;
                    }
                    telemetry.step_elapsed_s = 0;
                    if let Some(step) = self.snapshot.loaded_steps.get(telemetry.step_index) {
                        telemetry.step_label = Some(step.label.clone());
                        telemetry.step_remaining_s =
                            if step.duration_s == OPEN_ENDED_STEP_DURATION_S {
                                0
                            } else {
                                step.duration_s
                            };
                    }
                    telemetry.total_steps = self.snapshot.loaded_steps.len();
                    persist_dirty = true;
                }
            }
            _ => {}
        }

        if !is_open
            && !is_active
            && matches!(
                cmd,
                BridgeCommand::LoadWorkout { .. } | BridgeCommand::LoadRoute { .. }
            )
        {
            self.pending_commands.retain(|c| {
                !matches!(
                    c,
                    BridgeCommand::LoadWorkout { .. } | BridgeCommand::LoadRoute { .. }
                )
            });
            self.pending_commands.push(cmd.clone());
        }
        persist_dirty
    }
}

#[cfg(target_arch = "wasm32")]
pub mod wasm {
    use super::*;
    use crate::state_helpers::bridge_reconnect_delay_ms;
    use leptos::prelude::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{MessageEvent, WebSocket};

    const BRIDGE_URL_STORAGE_KEY: &str = "paincave_bridge_ws_url_v1";

    pub fn load_saved_bridge_url() -> String {
        let saved = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item(BRIDGE_URL_STORAGE_KEY).ok().flatten());
        let normalized = normalize_saved_bridge_url(saved.as_deref());
        if saved.as_deref().is_some_and(|url| url.trim() != normalized)
            && let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
        {
            let _ = storage.set_item(BRIDGE_URL_STORAGE_KEY, &normalized);
        }
        normalized
    }

    pub fn save_bridge_url(url: &str) {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.set_item(BRIDGE_URL_STORAGE_KEY, url.trim());
        }
    }

    fn read_persisted_session(url: &str) -> Option<PersistedBridgeSession> {
        let storage = web_sys::window()?.session_storage().ok().flatten()?;
        let raw = storage
            .get_item(&format!("{SESSION_STORAGE_PREFIX}{url}"))
            .ok()
            .flatten()?;
        serde_json::from_str::<PersistedBridgeSession>(&raw).ok()
    }

    fn write_persisted_session(url: &str, snapshot: &BridgeClientSnapshot) {
        let Some(storage) = web_sys::window().and_then(|w| w.session_storage().ok().flatten())
        else {
            return;
        };
        let key = format!("{SESSION_STORAGE_PREFIX}{url}");
        match snapshot.to_persisted() {
            None => {
                let _ = storage.remove_item(&key);
            }
            Some(payload) => {
                if let Ok(json) = serde_json::to_string(&payload) {
                    let _ = storage.set_item(&key, &json);
                }
            }
        }
    }

    const SESSION_PERSIST_THROTTLE_MS: f64 = 10_000.0;

    struct Inner {
        url: String,
        machine: BridgeStateMachine,
        ws: Option<WebSocket>,
        stopped: bool,
        reconnect_timer: Option<i32>,
        reconnect_closure: Option<Closure<dyn FnMut()>>,
        last_persist_ms: f64,
        signal: RwSignal<BridgeClientSnapshot>,
        _closures: Vec<Closure<dyn FnMut()>>,
        _msg_closure: Option<Closure<dyn FnMut(MessageEvent)>>,
    }

    /// Clonable, Send+Sync handle for communicating with the persistent WebSocket bridge connection.
    #[derive(Clone, Copy)]
    pub struct BridgeHandle {
        inner: StoredValue<Rc<RefCell<Inner>>, LocalStorage>,
        pub snapshot: ReadSignal<BridgeClientSnapshot>,
    }

    fn detach_ws(ws: &WebSocket) {
        ws.set_onopen(None);
        ws.set_onmessage(None);
        ws.set_onclose(None);
        ws.set_onerror(None);
    }

    fn connect_rc(rc: &Rc<RefCell<Inner>>) {
        {
            let mut inner = rc.borrow_mut();
            inner.stopped = false;
            if let Some(ref ws) = inner.ws {
                let st = ws.ready_state();
                if st == WebSocket::OPEN || st == WebSocket::CONNECTING {
                    return;
                }
            }
        }

        let url = rc.borrow().url.clone();
        let Ok(ws) = WebSocket::new(&url) else {
            let (sig, snap) = {
                let mut inner = rc.borrow_mut();
                let loc = crate::i18n::load_initial_locale();
                inner.machine.snapshot.last_error =
                    Some(crate::i18n::tr(loc, "bridge.ws_unavailable").to_owned());
                (inner.signal, inner.machine.snapshot.clone())
            };
            sig.set(snap);
            return;
        };

        let weak_open = Rc::downgrade(rc);
        let ws_open = ws.clone();
        let on_open = Closure::<dyn FnMut()>::new(move || {
            let Some(rc_open) = weak_open.upgrade() else {
                return;
            };
            let (cmds, sig, snap) = {
                let mut inner = rc_open.borrow_mut();
                inner.machine.reconnect_attempt = 0;
                inner.machine.snapshot.connected = true;
                inner.machine.snapshot.last_error = None;
                let cmds = std::mem::take(&mut inner.machine.pending_commands);
                let snap = inner.machine.snapshot.clone();
                (cmds, inner.signal, snap)
            };
            sig.set(snap);

            if ws_open.ready_state() == WebSocket::OPEN {
                for cmd in cmds {
                    if let Ok(json) = serde_json::to_string(&cmd) {
                        let _ = ws_open.send_with_str(&json);
                    }
                }
            }
        });

        let weak_msg = Rc::downgrade(rc);
        let on_msg = Closure::<dyn FnMut(MessageEvent)>::new(move |evt: MessageEvent| {
            let Some(raw) = evt.data().as_string() else {
                return;
            };
            let Ok(event) = serde_json::from_str::<BridgeEvent>(&raw) else {
                return;
            };
            let Some(rc_msg) = weak_msg.upgrade() else {
                return;
            };
            if matches!(
                &event,
                BridgeEvent::RideSaved { .. }
                    | BridgeEvent::UploadStatusUpdate {
                        upload_status: UploadStatus::Uploaded,
                        ..
                    }
            ) {
                crate::api::client::clear_api_get_cache();
            }
            let (sig, snap) = {
                let mut inner = rc_msg.borrow_mut();
                let now_ms = js_sys::Date::now();
                let prev_state = inner.machine.snapshot.telemetry.as_ref().map(|t| t.state);
                let prev_workout = inner.machine.snapshot.loaded_workout_name.clone();
                let is_telemetry = matches!(&event, BridgeEvent::Telemetry { .. });
                let persist_dirty = inner.machine.apply_event(event, now_ms);
                let next_state = inner.machine.snapshot.telemetry.as_ref().map(|t| t.state);
                let state_or_workout_changed = prev_state != next_state
                    || prev_workout != inner.machine.snapshot.loaded_workout_name;
                let url_copy = inner.url.clone();
                let snap = inner.machine.snapshot.clone();
                if persist_dirty {
                    let should_flush = !is_telemetry
                        || state_or_workout_changed
                        || (now_ms - inner.last_persist_ms) >= SESSION_PERSIST_THROTTLE_MS;
                    if should_flush {
                        inner.last_persist_ms = now_ms;
                        write_persisted_session(&url_copy, &snap);
                    }
                }
                (inner.signal, snap)
            };
            sig.set(snap);
        });

        let weak_close = Rc::downgrade(rc);
        let on_close = Closure::<dyn FnMut()>::new(move || {
            let Some(rc_close) = weak_close.upgrade() else {
                return;
            };
            let (should_reconnect, delay_ms, sig, snap) = {
                let mut inner = rc_close.borrow_mut();
                if let Some(old_ws) = inner.ws.take() {
                    detach_ws(&old_ws);
                }
                inner.machine.snapshot.connected = false;
                let delay = bridge_reconnect_delay_ms(inner.machine.reconnect_attempt);
                inner.machine.reconnect_attempt = inner.machine.reconnect_attempt.saturating_add(1);
                let snap = inner.machine.snapshot.clone();
                (!inner.stopped, delay, inner.signal, snap)
            };
            sig.set(snap);

            if should_reconnect && let Some(win) = web_sys::window() {
                {
                    let mut inner = rc_close.borrow_mut();
                    if let Some(prev_tid) = inner.reconnect_timer.take() {
                        win.clear_timeout_with_handle(prev_tid);
                    }
                    inner.reconnect_closure = None;
                }
                let rc_retry = Rc::clone(&rc_close);
                let cb = Closure::<dyn FnMut()>::once(move || {
                    {
                        let mut inner = rc_retry.borrow_mut();
                        inner.reconnect_timer = None;
                    }
                    connect_rc(&rc_retry);
                });
                if let Ok(tid) = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                    cb.as_ref().unchecked_ref(),
                    delay_ms as i32,
                ) {
                    let mut inner = rc_close.borrow_mut();
                    inner.reconnect_timer = Some(tid);
                    inner.reconnect_closure = Some(cb);
                }
            }
        });

        let weak_err = Rc::downgrade(rc);
        let on_err = Closure::<dyn FnMut()>::new(move || {
            let Some(rc_err) = weak_err.upgrade() else {
                return;
            };
            let (sig, snap) = {
                let mut inner = rc_err.borrow_mut();
                let loc = crate::i18n::load_initial_locale();
                inner.machine.snapshot.last_error =
                    Some(crate::i18n::tr(loc, "bridge.conn_error").to_owned());
                (inner.signal, inner.machine.snapshot.clone())
            };
            sig.set(snap);
        });

        ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        ws.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));
        ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        ws.set_onerror(Some(on_err.as_ref().unchecked_ref()));

        let mut inner = rc.borrow_mut();
        if let Some(old_ws) = inner.ws.take() {
            detach_ws(&old_ws);
            let _ = old_ws.close();
        }
        inner.ws = Some(ws);
        inner._closures = vec![on_open, on_close, on_err];
        inner._msg_closure = Some(on_msg);
    }

    impl BridgeHandle {
        pub fn new_deferred() -> Self {
            let url = load_saved_bridge_url();
            let persisted = read_persisted_session(&url);
            let machine = BridgeStateMachine::new(persisted);
            let signal = RwSignal::new(machine.snapshot.clone());
            let snapshot = signal.read_only();

            let rc = Rc::new(RefCell::new(Inner {
                url,
                machine,
                ws: None,
                stopped: true,
                reconnect_timer: None,
                reconnect_closure: None,
                last_persist_ms: 0.0,
                signal,
                _closures: Vec::new(),
                _msg_closure: None,
            }));

            Self {
                inner: StoredValue::new_local(rc),
                snapshot,
            }
        }

        pub fn connect_persistent() -> Self {
            let handle = Self::new_deferred();
            handle.connect();
            handle
        }

        pub fn url(&self) -> String {
            self.inner.with_value(|rc| rc.borrow().url.clone())
        }

        pub fn set_url(&self, next_url: &str) {
            let trimmed = next_url.trim().to_owned();
            if !(trimmed.starts_with("ws://") || trimmed.starts_with("wss://")) {
                return;
            }
            save_bridge_url(&trimmed);
            if self.url() == trimmed {
                return;
            }
            self.disconnect();
            self.inner.with_value(|rc| {
                {
                    let mut inner = rc.borrow_mut();
                    inner.url = trimmed;
                    inner.stopped = false;
                }
                connect_rc(rc);
            });
        }

        pub fn disconnect(&self) {
            self.inner.with_value(|rc| {
                let mut inner = rc.borrow_mut();
                inner.stopped = true;
                if let Some(tid) = inner.reconnect_timer.take()
                    && let Some(win) = web_sys::window()
                {
                    win.clear_timeout_with_handle(tid);
                }
                inner.reconnect_closure = None;
                if let Some(ws) = inner.ws.take() {
                    detach_ws(&ws);
                    let _ = ws.close();
                }
                inner._closures.clear();
                inner._msg_closure = None;
            });
        }

        pub fn connect(&self) {
            self.inner.with_value(connect_rc);
        }

        pub fn reconnect(&self) {
            self.disconnect();
            self.inner.with_value(|rc| {
                let (sig, snap) = {
                    let mut inner = rc.borrow_mut();
                    inner.machine.snapshot.connected = false;
                    inner.machine.snapshot.last_error = None;
                    (inner.signal, inner.machine.snapshot.clone())
                };
                sig.set(snap);
                connect_rc(rc);
            });
        }

        pub fn clear_saved_ride(&self) {
            self.inner.with_value(|rc| {
                let update = {
                    let mut inner = rc.borrow_mut();
                    if inner.machine.clear_saved_ride() {
                        Some((inner.signal, inner.machine.snapshot.clone()))
                    } else {
                        None
                    }
                };
                if let Some((sig, snap)) = update {
                    sig.set(snap);
                }
            });
        }

        pub fn clear_summary_preview(&self) {
            self.inner.with_value(|rc| {
                let update = {
                    let mut inner = rc.borrow_mut();
                    if inner.machine.clear_summary_preview() {
                        Some((inner.signal, inner.machine.snapshot.clone()))
                    } else {
                        None
                    }
                };
                if let Some((sig, snap)) = update {
                    sig.set(snap);
                }
            });
        }

        pub fn clear_error(&self) {
            self.inner.with_value(|rc| {
                let update = {
                    let mut inner = rc.borrow_mut();
                    if inner.machine.clear_error() {
                        Some((inner.signal, inner.machine.snapshot.clone()))
                    } else {
                        None
                    }
                };
                if let Some((sig, snap)) = update {
                    sig.set(snap);
                }
            });
        }

        pub fn send(&self, cmd: BridgeCommand) -> bool {
            let now_ms = js_sys::Date::now();
            let (is_open, ws_opt, snap, sig) = self.inner.with_value(|rc| {
                let mut inner = rc.borrow_mut();
                let is_open = inner
                    .ws
                    .as_ref()
                    .is_some_and(|ws| ws.ready_state() == WebSocket::OPEN);
                let persist_dirty = inner.machine.prepare_send(&cmd, is_open, now_ms);
                let url_copy = inner.url.clone();
                let snap = inner.machine.snapshot.clone();
                if persist_dirty {
                    inner.last_persist_ms = now_ms;
                    write_persisted_session(&url_copy, &snap);
                }
                (is_open, inner.ws.clone(), snap, inner.signal)
            });
            sig.set(snap);

            if is_open
                && let Some(ws) = ws_opt
                && let Ok(json) = serde_json::to_string(&cmd)
            {
                return ws.send_with_str(&json).is_ok();
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paincave_core::protocol::SensorConnectionState;

    #[test]
    fn independent_live_stream_commands_remain_valid_with_hrv() {
        let mut machine = BridgeStateMachine::new(None);
        assert!(machine.prepare_send(
            &BridgeCommand::StartLiveStreams {
                streams: vec![
                    paincave_core::protocol::LiveStreamKind::HeartRate,
                    paincave_core::protocol::LiveStreamKind::RrIntervals,
                    paincave_core::protocol::LiveStreamKind::Ecg,
                    paincave_core::protocol::LiveStreamKind::Accelerometer,
                ],
            },
            true,
            1000.0,
        ));
        assert!(machine.prepare_send(
            &BridgeCommand::StartHrvMeasurement { duration_s: 300 },
            true,
            1001.0,
        ));
        assert!(machine.prepare_send(
            &BridgeCommand::StopLiveStreams {
                streams: vec![paincave_core::protocol::LiveStreamKind::Ecg],
            },
            true,
            1002.0,
        ));
    }

    #[test]
    fn polar_hrv_start_and_cancel_update_snapshot_immediately() {
        let mut machine = BridgeStateMachine::new(None);
        assert!(machine.prepare_send(
            &BridgeCommand::StartHrvMeasurement { duration_s: 300 },
            true,
            1000.0,
        ));
        assert_eq!(
            machine.snapshot.hrv_measurement.phase,
            HrvMeasurementPhase::Measuring
        );
        assert!(!machine.snapshot.is_workout_idle());
        assert_eq!(machine.snapshot.hrv_measurement.remaining_s, 300);

        assert!(machine.prepare_send(&BridgeCommand::CancelHrvMeasurement, true, 1001.0,));
        assert_eq!(
            machine.snapshot.hrv_measurement.phase,
            HrvMeasurementPhase::Cancelled
        );
        assert!(machine.snapshot.is_workout_idle());
    }

    #[test]
    fn prev_step_updates_live_step_snapshot_immediately() {
        let mut machine = BridgeStateMachine::new(None);
        machine.snapshot.loaded_steps = vec![
            FlattenedStep {
                step_index: 0,
                label: "Warmup".to_string(),
                start_offset_s: 0,
                duration_s: 20,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(150),
                watts_end: Some(150),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: Some(90),
                text_cue: None,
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
        ];
        machine.snapshot.telemetry = Some(TelemetryView {
            ts_ms: 21000,
            ride_uuid: Some("ride-prev".to_string()),
            workout_name: Some("Prev Regression".to_string()),
            state: WorkoutExecutionState::Paused,
            elapsed_s: 21,
            step_index: 1,
            total_steps: 2,
            step_label: Some("Threshold".to_string()),
            step_elapsed_s: 1,
            step_remaining_s: 14,
            mode: WorkoutStepMode::Erg,
            target_watts: Some(260),
            target_grade_pct: None,
            erg_bias_pct: 100,
            target_cadence_rpm: Some(90),
            watts: Some(250),
            watts_3s: Some(250),
            cadence_rpm: Some(90),
            hr_bpm: Some(150),
            speed_kph: Some(35.0),
            synthetic_route: false,
            lat_deg: None,
            lon_deg: None,
            elevation_m: None,
            distance_m: None,
            grade_pct: None,
            text_cue: None,
            sensors: SensorStatus {
                trainer: SensorConnectionState::Connected,
                hr: SensorConnectionState::Connected,
                transport: "mock".to_string(),
                hrv: Default::default(),
                live_stream: Default::default(),
            },
            pending_uploads: 0,
        });

        assert!(machine.prepare_send(&BridgeCommand::PrevStep, true, 22000.0));
        let Some(telemetry) = machine.snapshot.telemetry.as_ref() else {
            panic!("telemetry snapshot");
        };
        assert_eq!(telemetry.step_index, 0);
        assert_eq!(telemetry.step_elapsed_s, 0);
        assert_eq!(telemetry.step_remaining_s, 20);
        assert_eq!(telemetry.step_label.as_deref(), Some("Warmup"));

        assert!(machine.prepare_send(&BridgeCommand::Resume, true, 22001.0));
        assert_eq!(
            machine
                .snapshot
                .telemetry
                .as_ref()
                .map(|telemetry| telemetry.state),
            Some(WorkoutExecutionState::Running)
        );

        // Pause/Resume must not optimistically flip states the engine would ignore.
        if let Some(telemetry) = machine.snapshot.telemetry.as_mut() {
            telemetry.state = WorkoutExecutionState::Completed;
        }
        assert!(!machine.prepare_send(&BridgeCommand::Pause, true, 22002.0));
        assert!(!machine.prepare_send(&BridgeCommand::Resume, true, 22003.0));
        assert_eq!(
            machine
                .snapshot
                .telemetry
                .as_ref()
                .map(|telemetry| telemetry.state),
            Some(WorkoutExecutionState::Completed)
        );
    }

    #[test]
    fn saved_mock_bridge_url_falls_back_to_real_ble_bridge() {
        assert_eq!(
            normalize_saved_bridge_url(Some("ws://127.0.0.1:18765/ws")),
            "ws://127.0.0.1:8765/ws"
        );
        assert_eq!(
            normalize_saved_bridge_url(Some("ws://127.0.0.1:8765/ws")),
            "ws://127.0.0.1:8765/ws"
        );
        assert_eq!(normalize_saved_bridge_url(None), "ws://127.0.0.1:8765/ws");
    }

    #[test]
    fn ignores_legacy_optional_command_errors() {
        let mut machine = BridgeStateMachine::new(None);
        machine.apply_event(
            BridgeEvent::Error {
                code: "INVALID_COMMAND".to_owned(),
                message: "unknown variant `set_route_mode`, expected one of `stop_and_save`"
                    .to_owned(),
            },
            1000.0,
        );
        assert!(machine.snapshot.last_error.is_none());

        machine.apply_event(
            BridgeEvent::Error {
                code: "SAVE_FAILED".to_owned(),
                message: "D1 write failed".to_owned(),
            },
            1001.0,
        );
        assert_eq!(
            machine.snapshot.last_error.as_deref(),
            Some("SAVE_FAILED: D1 write failed")
        );
    }

    #[test]
    fn clearing_saved_ride_prevents_modal_from_reopening() {
        let mut machine = BridgeStateMachine::new(None);
        let applied = machine.apply_event(
            BridgeEvent::RideSaved {
                ride_uuid: "ride-123".into(),
                upload_status: UploadStatus::Queued,
                fit_bytes: 2048,
            },
            1000.0,
        );
        assert!(applied);
        assert_eq!(
            machine
                .snapshot
                .last_saved
                .as_ref()
                .map(|s| s.ride_uuid.as_str()),
            Some("ride-123")
        );

        assert!(machine.clear_saved_ride());
        assert!(machine.snapshot.last_saved.is_none());
        assert!(!machine.clear_saved_ride());
    }

    #[test]
    fn offline_load_queues_command_and_resists_stale_idle_for_2500ms() {
        let mut machine = BridgeStateMachine::new(None);
        let cmd = BridgeCommand::LoadWorkout {
            workout_id: Some("w1".into()),
            planned_session_id: None,
            name: "Threshold 2x15".into(),
            ftp_watts: 260,
            lthr_bpm: Some(170),
            hrmax_bpm: Some(190),
            weight_kg: Some(72.0),
            steps: vec![],
            route: None,
        };
        assert!(machine.prepare_send(&cmd, false, 1000.0));
        assert_eq!(machine.pending_commands.len(), 1);
        assert_eq!(
            machine.snapshot.loaded_workout_name.as_deref(),
            Some("Threshold 2x15")
        );

        // Stale remote idle telemetry arrives before 2500ms and while command queued -> preserved
        let dirty = machine.apply_event(
            BridgeEvent::SessionState {
                workout_name: None,
                steps: vec![],
                route: None,
                history: vec![],
            },
            1500.0,
        );
        assert!(!dirty);
        assert_eq!(
            machine.snapshot.loaded_workout_name.as_deref(),
            Some("Threshold 2x15")
        );

        // Simulate flushed onopen + running telemetry
        machine.pending_commands.clear();
        machine.apply_event(
            BridgeEvent::Telemetry {
                ts_ms: 2000,
                ride_uuid: Some("r1".into()),
                workout_name: Some("Threshold 2x15".into()),
                state: WorkoutExecutionState::Running,
                elapsed_s: 10,
                step_index: 0,
                total_steps: 3,
                step_label: Some("Warmup".into()),
                step_elapsed_s: 10,
                step_remaining_s: 170,
                mode: WorkoutStepMode::Erg,
                target_watts: Some(150),
                target_grade_pct: None,
                erg_bias_pct: 100,
                target_cadence_rpm: Some(90),
                watts: Some(152),
                watts_3s: Some(151),
                cadence_rpm: Some(91),
                hr_bpm: Some(122),
                speed_kph: Some(30.0),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: Some(100.0),
                grade_pct: None,
                text_cue: None,
                sensors: SensorStatus {
                    trainer: SensorConnectionState::Connected,
                    hr: SensorConnectionState::Connected,
                    transport: "mock".into(),
                    hrv: Default::default(),
                    live_stream: Default::default(),
                },
                pending_uploads: 0,
            },
            2000.0,
        );
        assert_eq!(machine.snapshot.live_history.len(), 1);
        assert!(!machine.snapshot.is_workout_idle());
        assert!(machine.snapshot.has_active_ride());
    }

    #[test]
    fn active_load_is_not_clobbered_and_upload_status_updates_snapshot() {
        let mut machine = BridgeStateMachine::new(None);
        machine.apply_event(
            BridgeEvent::Telemetry {
                ts_ms: 2000,
                ride_uuid: Some("r-active".into()),
                workout_name: Some("Ongoing Ride".into()),
                state: WorkoutExecutionState::Running,
                elapsed_s: 15,
                step_index: 0,
                total_steps: 1,
                step_label: Some("Main".into()),
                step_elapsed_s: 15,
                step_remaining_s: 45,
                mode: WorkoutStepMode::Erg,
                target_watts: Some(200),
                target_grade_pct: None,
                erg_bias_pct: 100,
                target_cadence_rpm: None,
                watts: Some(200),
                watts_3s: Some(200),
                cadence_rpm: Some(90),
                hr_bpm: Some(150),
                speed_kph: Some(32.0),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: None,
                grade_pct: None,
                text_cue: None,
                sensors: SensorStatus {
                    trainer: SensorConnectionState::Connected,
                    hr: SensorConnectionState::Connected,
                    transport: "mock".into(),
                    hrv: Default::default(),
                    live_stream: Default::default(),
                },
                pending_uploads: 1,
            },
            2000.0,
        );

        let load_other = BridgeCommand::LoadWorkout {
            workout_id: Some("w-other".into()),
            planned_session_id: None,
            name: "Other Workout".into(),
            ftp_watts: 250,
            lthr_bpm: None,
            hrmax_bpm: None,
            weight_kg: None,
            steps: vec![],
            route: None,
        };
        assert!(!machine.prepare_send(&load_other, false, 2100.0));
        assert!(machine.pending_commands.is_empty());
        assert_eq!(
            machine.snapshot.loaded_workout_name.as_deref(),
            Some("Ongoing Ride")
        );
        assert_eq!(machine.snapshot.live_history.len(), 1);

        machine.apply_event(
            BridgeEvent::UploadStatusUpdate {
                ride_uuid: "r-active".into(),
                upload_status: UploadStatus::Uploaded,
                error: None,
                strava_upload_status: Some("uploaded".into()),
                pending_uploads: 0,
            },
            2200.0,
        );
        assert_eq!(
            machine
                .snapshot
                .telemetry
                .as_ref()
                .map(|t| t.pending_uploads),
            Some(0)
        );
        assert_eq!(
            machine
                .snapshot
                .last_upload_update
                .as_ref()
                .map(|u| u.upload_status),
            Some(UploadStatus::Uploaded)
        );
    }
}
