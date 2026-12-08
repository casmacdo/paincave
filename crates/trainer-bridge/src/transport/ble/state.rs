use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::RwLock;
use tokio::task::AbortHandle;
use zbus::Connection;
use zbus::zvariant::OwnedObjectPath;

use crate::protocol::{
    HrvMeasurementPhase, HrvMeasurementStatus, LiveStreamKind, LiveStreamStatus,
    PolarAccelerometerSample as ProtocolAccelerometerSample,
};
use crate::transport::ble_parse::{
    cadence_from_crank_events, parse_cycling_power_measurement,
    parse_heart_rate_measurement_with_rr, parse_indoor_bike_data,
};
use crate::transport::{RawSensorSample, extend_capped, min_hrv_rr_count, push_capped};

pub(super) const SAMPLE_STALE_AFTER: Duration = Duration::from_secs(6);
pub(super) const CRANK_STALE_AFTER: Duration = Duration::from_secs(3);
pub(super) const DEVICE_RECONNECT_INITIAL: Duration = Duration::from_secs(5);
pub(super) const DEVICE_RECONNECT_MAX: Duration = Duration::from_secs(60);
pub(super) const HR_FIRST_PACKET_TIMEOUT: Duration = Duration::from_secs(15);
pub(super) const HR_NOTIFICATION_STALE_AFTER: Duration = Duration::from_secs(12);
pub(super) const LIVE_ECG_HISTORY_SAMPLES: usize = 2600;
pub(super) const LIVE_HR_HISTORY_SAMPLES: usize = 240;
pub(super) const LIVE_RR_HISTORY_SAMPLES: usize = 300;
pub(super) const LIVE_ACC_HISTORY_SAMPLES: usize = 300;
pub(super) const HRV_MAX_RR_INTERVALS: usize = 3000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredBleDevice {
    pub object_path: String,
    pub address: String,
    pub name: String,
    pub connected: bool,
    pub is_ftms: bool,
    pub is_cps: bool,
    pub is_hr: bool,
}

#[derive(Debug, Clone, Default)]
pub(super) struct HrvMeasurementRuntime {
    pub phase: HrvMeasurementPhase,
    pub started_at: Option<Instant>,
    pub duration_s: u32,
    pub rr_intervals_ms: Vec<u16>,
    pub hr_history_bpm: Vec<u8>,
    pub ecg_samples_uv: Vec<i32>,
    pub ecg_available: bool,
    pub ecg_running: bool,
    pub rmssd_ms: Option<u32>,
    pub average_hr_bpm: Option<u8>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct LiveStreamState {
    pub hr_requested: bool,
    pub rr_requested: bool,
    pub ecg_requested: bool,
    pub acc_requested: bool,
    pub ecg_running: bool,
    pub acc_running: bool,
    pub battery_pct: Option<u8>,
    pub recent_hr_bpm: Vec<u8>,
    pub recent_rr_ms: Vec<u16>,
    pub recent_ecg_uv: Vec<i32>,
    pub recent_acc: Vec<ProtocolAccelerometerSample>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum HrConnectionPhase {
    #[default]
    Disconnected,
    Resolving,
    Subscribed,
    Receiving,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HrWatchdogReason {
    NoFirstPacket,
    StalePackets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotifyKind {
    FtmsIndoorBike,
    CyclingPower,
    HeartRate,
    PmdControl,
    PmdData,
    Battery,
}

impl NotifyKind {
    pub(super) fn is_trainer(self) -> bool {
        matches!(self, Self::FtmsIndoorBike | Self::CyclingPower)
    }
}

#[derive(Debug)]
pub(super) struct NotifySubscription {
    pub id: u64,
    pub kind: NotifyKind,
    pub abort_handle: AbortHandle,
}

#[derive(Debug, Clone, Default)]
pub(super) struct DeviceReconnectBackoff {
    failures: u32,
    next_attempt: Option<Instant>,
}

impl DeviceReconnectBackoff {
    pub(super) fn is_ready(&self, now: Instant) -> bool {
        self.next_attempt.is_none_or(|next| now >= next)
    }

    pub(super) fn record_failure(&mut self, now: Instant) -> Duration {
        self.failures = self.failures.saturating_add(1).min(6);
        let multiplier = 1u64 << self.failures.saturating_sub(1);
        let delay = DEVICE_RECONNECT_INITIAL
            .saturating_mul(multiplier as u32)
            .min(DEVICE_RECONNECT_MAX);
        self.next_attempt = Some(now + delay);
        delay
    }

    pub(super) fn record_success(&mut self) {
        self.failures = 0;
        self.next_attempt = None;
    }
}

#[derive(Debug, Default)]
pub(super) struct BleSharedState {
    pub sample: RawSensorSample,
    pub trainer_last_seen: Option<Instant>,
    pub hr_last_seen: Option<Instant>,
    pub hr_subscription_started_at: Option<Instant>,
    pub last_crank_event: Option<(u16, u16)>,
    pub last_crank_changed_at: Option<Instant>,
    pub trainer_connected: bool,
    pub trainer_device_path: Option<String>,
    pub hr_device_path: Option<String>,
    pub hr_device_address: Option<String>,
    pub hr_phase: HrConnectionPhase,
    pub hrv_measurement: HrvMeasurementRuntime,
    pub live_stream: LiveStreamState,
    pub pmd_control_point: Option<(Connection, OwnedObjectPath)>,
    pub pmd_data_path: Option<OwnedObjectPath>,
    pub control_point: Option<(Connection, OwnedObjectPath)>,
    pub subscribed_chars: HashMap<String, NotifySubscription>,
    pub next_subscription_id: u64,
}

fn rr_tail(rr: &[u16]) -> Vec<u16> {
    let start = rr.len().saturating_sub(LIVE_RR_HISTORY_SAMPLES);
    rr[start..].to_vec()
}

impl BleSharedState {
    pub(super) fn snapshot_sample(&self, now: Instant) -> RawSensorSample {
        let mut out = self.sample;
        let trainer_stale = self
            .trainer_last_seen
            .is_none_or(|ts| now.saturating_duration_since(ts) > SAMPLE_STALE_AFTER);
        if trainer_stale {
            out.watts = None;
            out.cadence_rpm = None;
            out.speed_kph = None;
        } else if self.last_crank_event.is_some()
            && self
                .last_crank_changed_at
                .is_some_and(|ts| now.saturating_duration_since(ts) >= CRANK_STALE_AFTER)
        {
            out.cadence_rpm = Some(0);
        }

        let hr_stale = match self.hr_phase {
            HrConnectionPhase::Receiving => self
                .hr_last_seen
                .is_none_or(|ts| now.saturating_duration_since(ts) > SAMPLE_STALE_AFTER),
            HrConnectionPhase::Disconnected => trainer_stale,
            HrConnectionPhase::Resolving | HrConnectionPhase::Subscribed => true,
        };
        if hr_stale {
            out.hr_bpm = None;
        }
        out
    }

    pub(super) fn hr_status_is_connected(&self, now: Instant) -> bool {
        self.hr_phase == HrConnectionPhase::Receiving
            && self
                .hr_last_seen
                .is_some_and(|ts| now.saturating_duration_since(ts) <= SAMPLE_STALE_AFTER)
    }

    pub(super) fn hr_watchdog_reason(&self, now: Instant) -> Option<HrWatchdogReason> {
        match self.hr_phase {
            HrConnectionPhase::Subscribed | HrConnectionPhase::Resolving => self
                .hr_subscription_started_at
                .is_some_and(|started| {
                    now.saturating_duration_since(started) >= HR_FIRST_PACKET_TIMEOUT
                })
                .then_some(HrWatchdogReason::NoFirstPacket),
            HrConnectionPhase::Receiving => self
                .hr_last_seen
                .is_some_and(|seen| {
                    now.saturating_duration_since(seen) >= HR_NOTIFICATION_STALE_AFTER
                })
                .then_some(HrWatchdogReason::StalePackets),
            HrConnectionPhase::Disconnected => None,
        }
    }

    pub(super) fn start_hrv_measurement(&mut self, duration_s: u32) {
        self.hrv_measurement = HrvMeasurementRuntime {
            phase: HrvMeasurementPhase::Measuring,
            started_at: Some(Instant::now()),
            duration_s,
            rr_intervals_ms: Vec::new(),
            hr_history_bpm: Vec::new(),
            ecg_samples_uv: Vec::new(),
            ecg_available: false,
            ecg_running: false,
            rmssd_ms: None,
            average_hr_bpm: None,
        };
    }

    pub(super) fn cancel_hrv_measurement(&mut self) {
        self.hrv_measurement.phase = HrvMeasurementPhase::Cancelled;
        self.hrv_measurement.started_at = None;
        self.hrv_measurement.rr_intervals_ms.clear();
        self.hrv_measurement.hr_history_bpm.clear();
        self.hrv_measurement.ecg_samples_uv.clear();
        self.hrv_measurement.ecg_available = false;
        self.hrv_measurement.ecg_running = false;
        self.hrv_measurement.rmssd_ms = None;
        self.hrv_measurement.average_hr_bpm = None;
    }

    pub(super) fn hrv_status(&mut self, now: Instant) -> HrvMeasurementStatus {
        let measurement = &mut self.hrv_measurement;
        match measurement.phase {
            HrvMeasurementPhase::Idle => HrvMeasurementStatus::default(),
            HrvMeasurementPhase::Cancelled => HrvMeasurementStatus {
                phase: HrvMeasurementPhase::Cancelled,
                ..HrvMeasurementStatus::default()
            },
            HrvMeasurementPhase::Complete => HrvMeasurementStatus {
                phase: HrvMeasurementPhase::Complete,
                elapsed_s: measurement.duration_s,
                remaining_s: 0,
                rr_count: measurement.rr_intervals_ms.len() as u32,
                rmssd_ms: measurement.rmssd_ms,
                average_hr_bpm: measurement.average_hr_bpm,
                recent_hr_bpm: measurement.hr_history_bpm.clone(),
                recent_rr_ms: rr_tail(&measurement.rr_intervals_ms),
                recent_ecg_uv: Vec::new(),
                ecg_available: measurement.ecg_available,
                ecg_running: measurement.ecg_running,
            },
            HrvMeasurementPhase::InsufficientData => HrvMeasurementStatus {
                phase: HrvMeasurementPhase::InsufficientData,
                elapsed_s: measurement.duration_s,
                remaining_s: 0,
                rr_count: measurement.rr_intervals_ms.len() as u32,
                rmssd_ms: None,
                average_hr_bpm: None,
                recent_hr_bpm: measurement.hr_history_bpm.clone(),
                recent_rr_ms: rr_tail(&measurement.rr_intervals_ms),
                recent_ecg_uv: Vec::new(),
                ecg_available: measurement.ecg_available,
                ecg_running: measurement.ecg_running,
            },
            HrvMeasurementPhase::Measuring => {
                let elapsed = measurement.started_at.map_or(0, |started| {
                    now.saturating_duration_since(started)
                        .as_secs()
                        .min(u64::from(u32::MAX)) as u32
                });
                let elapsed = elapsed.min(measurement.duration_s);
                if elapsed >= measurement.duration_s {
                    let min_rr = min_hrv_rr_count(measurement.duration_s);
                    let rr = &measurement.rr_intervals_ms;
                    // Clear ECG waveform buffer once terminal so 18 KB isn't re-broadcast forever.
                    measurement.ecg_samples_uv.clear();
                    if rr.len() >= min_rr {
                        let mut squared_sum = 0u64;
                        for pair in rr.windows(2) {
                            let diff = i32::from(pair[1]) - i32::from(pair[0]);
                            squared_sum = squared_sum.saturating_add((diff * diff) as u64);
                        }
                        let rmssd = if rr.len() >= 2 {
                            ((squared_sum as f64 / (rr.len() - 1) as f64).sqrt()).round() as u32
                        } else {
                            0
                        };
                        let mean_rr =
                            rr.iter().map(|v| u32::from(*v)).sum::<u32>() as f64 / rr.len() as f64;
                        let average_hr = if mean_rr > 0.0 {
                            (60000.0 / mean_rr).round() as u16
                        } else {
                            0
                        };
                        measurement.rmssd_ms = Some(rmssd);
                        measurement.average_hr_bpm =
                            Some(average_hr.clamp(25, u16::from(u8::MAX)) as u8);
                        measurement.phase = HrvMeasurementPhase::Complete;
                        HrvMeasurementStatus {
                            phase: HrvMeasurementPhase::Complete,
                            elapsed_s: measurement.duration_s,
                            remaining_s: 0,
                            rr_count: rr.len() as u32,
                            rmssd_ms: measurement.rmssd_ms,
                            average_hr_bpm: measurement.average_hr_bpm,
                            recent_hr_bpm: measurement.hr_history_bpm.clone(),
                            recent_rr_ms: rr_tail(rr),
                            recent_ecg_uv: Vec::new(),
                            ecg_available: measurement.ecg_available,
                            ecg_running: measurement.ecg_running,
                        }
                    } else {
                        measurement.phase = HrvMeasurementPhase::InsufficientData;
                        HrvMeasurementStatus {
                            phase: HrvMeasurementPhase::InsufficientData,
                            elapsed_s: measurement.duration_s,
                            remaining_s: 0,
                            rr_count: rr.len() as u32,
                            rmssd_ms: None,
                            average_hr_bpm: None,
                            recent_hr_bpm: measurement.hr_history_bpm.clone(),
                            recent_rr_ms: rr_tail(rr),
                            recent_ecg_uv: Vec::new(),
                            ecg_available: measurement.ecg_available,
                            ecg_running: measurement.ecg_running,
                        }
                    }
                } else {
                    HrvMeasurementStatus {
                        phase: HrvMeasurementPhase::Measuring,
                        elapsed_s: elapsed,
                        remaining_s: measurement.duration_s.saturating_sub(elapsed),
                        rr_count: measurement.rr_intervals_ms.len() as u32,
                        rmssd_ms: None,
                        average_hr_bpm: None,
                        recent_hr_bpm: measurement.hr_history_bpm.clone(),
                        recent_rr_ms: rr_tail(&measurement.rr_intervals_ms),
                        recent_ecg_uv: measurement.ecg_samples_uv.clone(),
                        ecg_available: measurement.ecg_available,
                        ecg_running: measurement.ecg_running,
                    }
                }
            }
        }
    }

    pub(super) fn set_live_streams(&mut self, streams: &[LiveStreamKind], active: bool) {
        for stream in streams {
            match stream {
                LiveStreamKind::HeartRate => self.live_stream.hr_requested = active,
                LiveStreamKind::RrIntervals => self.live_stream.rr_requested = active,
                LiveStreamKind::Ecg => self.live_stream.ecg_requested = active,
                LiveStreamKind::Accelerometer => self.live_stream.acc_requested = active,
            }
        }
    }

    pub(super) fn live_stream_status(&self) -> LiveStreamStatus {
        LiveStreamStatus {
            hr_running: self.live_stream.hr_requested
                && self.hr_phase == HrConnectionPhase::Receiving,
            rr_running: self.live_stream.rr_requested
                && self.hr_phase == HrConnectionPhase::Receiving,
            ecg_running: self.live_stream.ecg_running,
            acc_running: self.live_stream.acc_running,
            battery_pct: self.live_stream.battery_pct,
            recent_hr_bpm: self.live_stream.recent_hr_bpm.clone(),
            recent_rr_ms: self.live_stream.recent_rr_ms.clone(),
            recent_ecg_uv: self.live_stream.recent_ecg_uv.clone(),
            recent_acc: self.live_stream.recent_acc.clone(),
        }
    }
}

pub(super) fn clear_trainer_state(state: &mut BleSharedState) {
    state.trainer_connected = false;
    state.trainer_device_path = None;
    state.trainer_last_seen = None;
    state.last_crank_event = None;
    state.last_crank_changed_at = None;
    state.control_point = None;
    state.sample.watts = None;
    state.sample.cadence_rpm = None;
    state.sample.speed_kph = None;
}

pub(super) fn clear_hr_state(state: &mut BleSharedState) {
    state.hr_phase = HrConnectionPhase::Disconnected;
    state.hr_device_path = None;
    state.hr_device_address = None;
    state.hr_last_seen = None;
    state.hr_subscription_started_at = None;
    state.sample.hr_bpm = None;
    state.pmd_control_point = None;
    state.pmd_data_path = None;
    state.hrv_measurement.ecg_running = false;
    state.hrv_measurement.ecg_available = false;
    state.live_stream.battery_pct = None;
    state.live_stream.ecg_running = false;
    state.live_stream.acc_running = false;
    state.live_stream.recent_hr_bpm.clear();
    state.live_stream.recent_rr_ms.clear();
    state.live_stream.recent_ecg_uv.clear();
    state.live_stream.recent_acc.clear();
}

pub(super) fn clear_device_subscriptions(
    state: &mut BleSharedState,
    device_path: Option<&str>,
    trainer_only: bool,
) {
    let Some(device_path) = device_path else {
        return;
    };
    let prefix = format!("{device_path}/");
    let keys = state
        .subscribed_chars
        .iter()
        .filter(|(path, sub)| path.starts_with(&prefix) && sub.kind.is_trainer() == trainer_only)
        .map(|(path, _)| path.clone())
        .collect::<Vec<_>>();
    for key in keys {
        if let Some(subscription) = state.subscribed_chars.remove(&key) {
            subscription.abort_handle.abort();
        }
    }
}

pub(super) async fn clear_all_ble_state(state: &Arc<RwLock<BleSharedState>>) {
    let mut guard = state.write().await;
    for (_, subscription) in guard.subscribed_chars.drain() {
        subscription.abort_handle.abort();
    }
    clear_trainer_state(&mut guard);
    clear_hr_state(&mut guard);
}

pub(super) fn apply_notify_bytes_to_state(
    guard: &mut BleSharedState,
    kind: NotifyKind,
    bytes: &[u8],
    logged_first: &mut bool,
    device_name: &str,
    now: Instant,
) {
    match kind {
        NotifyKind::FtmsIndoorBike => {
            if let Ok(parsed) = parse_indoor_bike_data(bytes) {
                if let Some(w) = parsed.watts {
                    guard.sample.watts = Some(w);
                }
                if let Some(cad) = parsed.cadence_rpm {
                    guard.sample.cadence_rpm = Some(cad);
                }
                if let Some(spd) = parsed.speed_kph {
                    guard.sample.speed_kph = Some(spd);
                }
                if let Some(hr) = parsed.hr_bpm
                    && guard
                        .hr_last_seen
                        .is_none_or(|ts| now.saturating_duration_since(ts) > SAMPLE_STALE_AFTER)
                {
                    guard.sample.hr_bpm = Some(hr);
                }
                guard.trainer_last_seen = Some(now);
                guard.trainer_connected = true;
                if !*logged_first {
                    *logged_first = true;
                    tracing::info!(
                        device = %device_name,
                        watts = ?parsed.watts,
                        cadence = ?parsed.cadence_rpm,
                        speed_kph = ?parsed.speed_kph,
                        "Receiving FTMS Indoor Bike Data telemetry"
                    );
                }
            }
        }
        NotifyKind::CyclingPower => {
            if let Some(parsed) = parse_cycling_power_measurement(bytes) {
                guard.sample.watts = Some(parsed.watts);
                if let (Some(revs), Some(event_time)) =
                    (parsed.crank_revolutions, parsed.crank_event_time)
                {
                    let current = (revs, event_time);
                    if let Some(previous) = guard.last_crank_event {
                        if let Some(rpm) = cadence_from_crank_events(previous, current) {
                            guard.sample.cadence_rpm = Some(rpm);
                            guard.last_crank_changed_at = Some(now);
                        } else if guard.last_crank_changed_at.is_some_and(|changed_at| {
                            now.saturating_duration_since(changed_at) >= CRANK_STALE_AFTER
                        }) {
                            guard.sample.cadence_rpm = Some(0);
                        }
                    } else {
                        guard.last_crank_changed_at = Some(now);
                    }
                    guard.last_crank_event = Some(current);
                }
                guard.trainer_last_seen = Some(now);
                guard.trainer_connected = true;
                if !*logged_first {
                    *logged_first = true;
                    tracing::info!(
                        device = %device_name,
                        watts = parsed.watts,
                        cadence = ?guard.sample.cadence_rpm,
                        "Receiving BLE Cycling Power telemetry"
                    );
                }
            }
        }
        NotifyKind::HeartRate => {
            if let Some(measurement) = parse_heart_rate_measurement_with_rr(bytes) {
                guard.sample.hr_bpm = Some(measurement.bpm);
                guard.hr_last_seen = Some(now);
                guard.hr_phase = HrConnectionPhase::Receiving;
                if guard.live_stream.hr_requested {
                    push_capped(
                        &mut guard.live_stream.recent_hr_bpm,
                        measurement.bpm,
                        LIVE_HR_HISTORY_SAMPLES,
                    );
                }
                if guard.live_stream.rr_requested && !measurement.rr_intervals_ms.is_empty() {
                    extend_capped(
                        &mut guard.live_stream.recent_rr_ms,
                        measurement.rr_intervals_ms.iter().copied(),
                        LIVE_RR_HISTORY_SAMPLES,
                    );
                }
                if guard.hrv_measurement.phase == HrvMeasurementPhase::Measuring {
                    push_capped(
                        &mut guard.hrv_measurement.hr_history_bpm,
                        measurement.bpm,
                        LIVE_HR_HISTORY_SAMPLES,
                    );
                    extend_capped(
                        &mut guard.hrv_measurement.rr_intervals_ms,
                        measurement.rr_intervals_ms,
                        HRV_MAX_RR_INTERVALS,
                    );
                }
                if !*logged_first {
                    *logged_first = true;
                    tracing::info!(
                        device = %device_name,
                        hr_bpm = measurement.bpm,
                        "Receiving BLE Heart Rate telemetry"
                    );
                }
            }
        }
        NotifyKind::PmdControl | NotifyKind::PmdData | NotifyKind::Battery => {}
    }
}
