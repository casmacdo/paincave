use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::StreamExt;
use tokio::sync::{Notify, RwLock, watch};
use tokio::task::AbortHandle;
use zbus::Connection;
use zbus::fdo::{ObjectManagerProxy, PropertiesProxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::protocol::{
    HrvMeasurementPhase, HrvMeasurementStatus, LiveStreamKind, LiveStreamStatus,
    PolarAccelerometerSample as ProtocolAccelerometerSample, SensorConnectionState, SensorStatus,
};
use crate::transport::ble_parse::{
    CYCLING_POWER_MEASUREMENT_UUID, CYCLING_POWER_SERVICE_UUID, FTMS_CONTROL_POINT_UUID,
    FTMS_INDOOR_BIKE_DATA_UUID, FTMS_SERVICE_UUID, HR_MEASUREMENT_UUID, HR_SERVICE_UUID,
    cadence_from_crank_events, encode_request_control, encode_set_indoor_bike_simulation,
    encode_set_resistance_pct, encode_set_target_power, encode_start_or_resume,
    parse_cycling_power_measurement, parse_heart_rate_measurement_with_rr, parse_indoor_bike_data,
    parse_polar_acc_frame, parse_polar_ecg_frame,
};
use crate::transport::{RawSensorSample, TrainerTransport};

const BLUEZ_SERVICE: &str = "org.bluez";
const ADAPTER_IFACE: &str = "org.bluez.Adapter1";
const DEVICE_IFACE: &str = "org.bluez.Device1";
const GATT_CHAR_IFACE: &str = "org.bluez.GattCharacteristic1";
const BATTERY_IFACE: &str = "org.bluez.Battery1";
const SAMPLE_STALE_AFTER: Duration = Duration::from_secs(6);
const CRANK_STALE_AFTER: Duration = Duration::from_secs(3);
const DISCOVERY_INTERVAL: Duration = Duration::from_secs(30);
const DEVICE_CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const DEVICE_SERVICES_TIMEOUT: Duration = Duration::from_secs(12);
const DEVICE_RECONNECT_INITIAL: Duration = Duration::from_secs(5);
const DEVICE_RECONNECT_MAX: Duration = Duration::from_secs(60);
const HR_FIRST_PACKET_TIMEOUT: Duration = Duration::from_secs(15);
const HR_NOTIFICATION_STALE_AFTER: Duration = Duration::from_secs(12);
const PMD_CONTROL_POINT_UUID: &str = "fb005c81-02e7-f387-1cad-8acd2d8df0c8";
const PMD_DATA_UUID: &str = "fb005c82-02e7-f387-1cad-8acd2d8df0c8";
const BATTERY_LEVEL_UUID: &str = "00002a19-0000-1000-8000-00805f9b34fb";
const ECG_SAMPLE_RATE_HZ: u32 = 130;
const LIVE_ECG_HISTORY_SAMPLES: usize = 2600;
const LIVE_HR_HISTORY_SAMPLES: usize = 240;
const LIVE_RR_HISTORY_SAMPLES: usize = 300;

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
struct HrvMeasurementRuntime {
    phase: HrvMeasurementPhase,
    started_at: Option<Instant>,
    duration_s: u32,
    rr_intervals_ms: Vec<u16>,
    hr_history_bpm: Vec<u8>,
    ecg_samples_uv: Vec<i32>,
    ecg_available: bool,
    ecg_running: bool,
    rmssd_ms: Option<u32>,
    average_hr_bpm: Option<u8>,
}

#[derive(Debug, Clone, Default)]
struct LiveStreamState {
    hr_requested: bool,
    rr_requested: bool,
    ecg_requested: bool,
    acc_requested: bool,
    ecg_running: bool,
    acc_running: bool,
    battery_pct: Option<u8>,
    recent_hr_bpm: Vec<u8>,
    recent_rr_ms: Vec<u16>,
    recent_ecg_uv: Vec<i32>,
    recent_acc: Vec<ProtocolAccelerometerSample>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum HrConnectionPhase {
    #[default]
    Disconnected,
    Resolving,
    Subscribed,
    Receiving,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HrWatchdogReason {
    NoFirstPacket,
    StalePackets,
}

#[derive(Debug, Default)]
struct BleSharedState {
    sample: RawSensorSample,
    trainer_last_seen: Option<Instant>,
    hr_last_seen: Option<Instant>,
    hr_subscription_started_at: Option<Instant>,
    last_crank_event: Option<(u16, u16)>,
    last_crank_changed_at: Option<Instant>,
    trainer_connected: bool,
    trainer_device_path: Option<String>,
    hr_device_path: Option<String>,
    hr_device_address: Option<String>,
    hr_phase: HrConnectionPhase,
    hrv_measurement: HrvMeasurementRuntime,
    live_stream: LiveStreamState,
    pmd_control_point: Option<(Connection, OwnedObjectPath)>,
    pmd_data_path: Option<OwnedObjectPath>,
    control_point: Option<(Connection, OwnedObjectPath)>,
    subscribed_chars: HashMap<String, NotifySubscription>,
    next_subscription_id: u64,
}

impl BleSharedState {
    fn snapshot_sample(&self, now: Instant) -> RawSensorSample {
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

    fn hr_status_is_connected(&self, now: Instant) -> bool {
        self.hr_phase == HrConnectionPhase::Receiving
            && self
                .hr_last_seen
                .is_some_and(|ts| now.saturating_duration_since(ts) <= SAMPLE_STALE_AFTER)
    }

    fn hr_watchdog_reason(&self, now: Instant) -> Option<HrWatchdogReason> {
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

    fn start_hrv_measurement(&mut self, duration_s: u32) {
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

    fn cancel_hrv_measurement(&mut self) {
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

    fn hrv_status(&mut self, now: Instant) -> HrvMeasurementStatus {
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
                recent_rr_ms: measurement.rr_intervals_ms.clone(),
                recent_ecg_uv: measurement.ecg_samples_uv.clone(),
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
                recent_rr_ms: measurement.rr_intervals_ms.clone(),
                recent_ecg_uv: measurement.ecg_samples_uv.clone(),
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
                    let rr = &measurement.rr_intervals_ms;
                    if rr.len() >= 120 {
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
                            recent_rr_ms: rr.clone(),
                            recent_ecg_uv: measurement.ecg_samples_uv.clone(),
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
                            recent_rr_ms: rr.clone(),
                            recent_ecg_uv: measurement.ecg_samples_uv.clone(),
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
                        recent_rr_ms: measurement.rr_intervals_ms.clone(),
                        recent_ecg_uv: measurement.ecg_samples_uv.clone(),
                        ecg_available: measurement.ecg_available,
                        ecg_running: measurement.ecg_running,
                    }
                }
            }
        }
    }

    fn set_live_streams(&mut self, streams: &[LiveStreamKind], active: bool) {
        for stream in streams {
            match stream {
                LiveStreamKind::HeartRate => self.live_stream.hr_requested = active,
                LiveStreamKind::RrIntervals => self.live_stream.rr_requested = active,
                LiveStreamKind::Ecg => self.live_stream.ecg_requested = active,
                LiveStreamKind::Accelerometer => self.live_stream.acc_requested = active,
            }
        }
    }

    fn live_stream_status(&self) -> LiveStreamStatus {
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

#[derive(Debug)]
struct NotifySubscription {
    id: u64,
    kind: NotifyKind,
    abort_handle: AbortHandle,
}

#[derive(Debug, Clone, Default)]
struct DeviceReconnectBackoff {
    failures: u32,
    next_attempt: Option<Instant>,
}

impl DeviceReconnectBackoff {
    fn is_ready(&self, now: Instant) -> bool {
        self.next_attempt.is_none_or(|next| now >= next)
    }

    fn record_failure(&mut self, now: Instant) -> Duration {
        self.failures = self.failures.saturating_add(1).min(6);
        let multiplier = 1u64 << self.failures.saturating_sub(1);
        let delay = DEVICE_RECONNECT_INITIAL
            .saturating_mul(multiplier as u32)
            .min(DEVICE_RECONNECT_MAX);
        self.next_attempt = Some(now + delay);
        delay
    }

    fn record_success(&mut self) {
        self.failures = 0;
        self.next_attempt = None;
    }
}

pub struct BleTransport {
    state: Arc<RwLock<BleSharedState>>,
    scan_notify: Arc<Notify>,
    cp_tx: watch::Sender<Option<(u64, Vec<u8>)>>,
    cp_seq: Arc<AtomicU64>,
}

impl BleTransport {
    pub fn new() -> Self {
        let state = Arc::new(RwLock::new(BleSharedState::default()));
        let scan_notify = Arc::new(Notify::new());
        let (cp_tx, cp_rx) = watch::channel(None);
        let cp_seq = Arc::new(AtomicU64::new(0));

        let state_bg = Arc::clone(&state);
        let notify_bg = Arc::clone(&scan_notify);
        tokio::spawn(async move {
            ble_supervisor_loop(state_bg, notify_bg).await;
        });

        let state_cp = Arc::clone(&state);
        tokio::spawn(async move {
            ble_control_writer_loop(state_cp, cp_rx).await;
        });

        Self {
            state,
            scan_notify,
            cp_tx,
            cp_seq,
        }
    }

    async fn write_control_point(&self, payload: Vec<u8>) -> anyhow::Result<()> {
        if self.state.read().await.control_point.is_none() {
            return Err(anyhow::anyhow!("BLE FTMS control point is not connected"));
        }
        let seq = self.cp_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.cp_tx.send(Some((seq, payload)));
        Ok(())
    }
}

async fn write_control_point_inner(
    state: &Arc<RwLock<BleSharedState>>,
    payload: &[u8],
) -> anyhow::Result<()> {
    let cp = {
        let guard = state.read().await;
        guard.control_point.clone()
    };

    let Some((conn, path)) = cp else {
        return Err(anyhow::anyhow!("BLE FTMS control point is not connected"));
    };

    if let Err(first_err) = gatt_write_value(&conn, &path, payload).await {
        tracing::warn!(error = %first_err, "FTMS write failed; re-requesting control and retrying");
        let req = encode_request_control()?;
        let _ = gatt_write_value(&conn, &path, &req).await;
        gatt_write_value(&conn, &path, payload).await?;
    }
    Ok(())
}

async fn ble_control_writer_loop(
    state: Arc<RwLock<BleSharedState>>,
    mut cp_rx: watch::Receiver<Option<(u64, Vec<u8>)>>,
) {
    while cp_rx.changed().await.is_ok() {
        let Some((_seq, payload)) = cp_rx.borrow_and_update().clone() else {
            continue;
        };
        if let Err(err) = write_control_point_inner(&state, &payload).await {
            tracing::warn!(error = %err, "BLE FTMS control write failed");
        }
    }
}

impl Default for BleTransport {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl TrainerTransport for BleTransport {
    fn transport_name(&self) -> &'static str {
        "ble"
    }

    async fn read_sample(&self) -> (RawSensorSample, SensorStatus) {
        let now = Instant::now();
        let mut guard = self.state.write().await;
        let hrv = guard.hrv_status(now);
        let live_stream = guard.live_stream_status();
        let should_stop_pmd = matches!(
            hrv.phase,
            HrvMeasurementPhase::Complete | HrvMeasurementPhase::InsufficientData
        ) && guard.hrv_measurement.ecg_running
            && !guard.live_stream.ecg_requested;
        let pmd_control = should_stop_pmd
            .then(|| guard.pmd_control_point.clone())
            .flatten();
        if should_stop_pmd {
            guard.hrv_measurement.ecg_running = false;
            guard.live_stream.ecg_running = false;
        } else if matches!(
            hrv.phase,
            HrvMeasurementPhase::Complete | HrvMeasurementPhase::InsufficientData
        ) {
            guard.hrv_measurement.ecg_running = false;
        }
        let status = SensorStatus {
            trainer: if guard.trainer_connected {
                SensorConnectionState::Connected
            } else {
                SensorConnectionState::Disconnected
            },
            hr: if guard.hr_status_is_connected(now) {
                SensorConnectionState::Connected
            } else {
                SensorConnectionState::Disconnected
            },
            transport: "ble".to_string(),
            hrv,
            live_stream,
        };
        let sample = guard.snapshot_sample(now);
        drop(guard);
        if let Some((conn, control_path)) = pmd_control {
            let stop_payload = [0x03, 0x00];
            let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
        }
        (sample, status)
    }

    async fn set_erg_watts(&self, watts: u16) -> anyhow::Result<()> {
        let payload = encode_set_target_power(watts)?;
        self.write_control_point(payload).await
    }

    async fn set_slope_grade(&self, grade_pct: f64) -> anyhow::Result<()> {
        let payload = encode_set_indoor_bike_simulation(grade_pct)?;
        self.write_control_point(payload).await
    }

    async fn set_resistance_pct(&self, pct: f64) -> anyhow::Result<()> {
        let payload = encode_set_resistance_pct(pct)?;
        self.write_control_point(payload).await
    }

    async fn scan_sensors(&self) -> anyhow::Result<()> {
        self.scan_notify.notify_one();
        Ok(())
    }

    async fn start_hrv_measurement(&self, duration_s: u32) -> anyhow::Result<()> {
        let (control, data) = {
            let mut guard = self.state.write().await;
            guard.start_hrv_measurement(duration_s);
            (guard.pmd_control_point.clone(), guard.pmd_data_path.clone())
        };
        if let Some((conn, control_path)) = control {
            let already_running = {
                let guard = self.state.read().await;
                guard.live_stream.ecg_running
            };
            if !already_running {
                let stop_payload = [0x03, 0x00];
                let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                tokio::time::sleep(Duration::from_millis(250)).await;
                let start_payload = [
                    0x02,
                    0x00,
                    0x00,
                    0x01,
                    (ECG_SAMPLE_RATE_HZ & 0xff) as u8,
                    ((ECG_SAMPLE_RATE_HZ >> 8) & 0xff) as u8,
                    0x01,
                    0x01,
                    0x0e,
                    0x00,
                ];
                if gatt_write_value(&conn, &control_path, &start_payload)
                    .await
                    .is_ok()
                {
                    let mut guard = self.state.write().await;
                    guard.hrv_measurement.ecg_available = true;
                    guard.hrv_measurement.ecg_running = true;
                    guard.live_stream.ecg_running = true;
                }
            } else {
                let mut guard = self.state.write().await;
                guard.hrv_measurement.ecg_available = true;
                guard.hrv_measurement.ecg_running = true;
            }
        }
        if data.is_none() {
            tracing::warn!("Polar PMD ECG data characteristic unavailable");
        }
        Ok(())
    }

    async fn cancel_hrv_measurement(&self) -> anyhow::Result<()> {
        let mut guard = self.state.write().await;
        guard.cancel_hrv_measurement();
        let keep_ecg = guard.live_stream.ecg_requested || guard.live_stream.ecg_running;
        if !keep_ecg && let Some((conn, control_path)) = guard.pmd_control_point.clone() {
            let stop_payload = [0x03, 0x00];
            let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
            guard.live_stream.ecg_running = false;
        }
        Ok(())
    }

    async fn read_hrv_status(&self) -> HrvMeasurementStatus {
        let mut guard = self.state.write().await;
        guard.hrv_status(Instant::now())
    }

    async fn start_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let (control, wants_ecg, wants_acc) = {
            let mut guard = self.state.write().await;
            guard.set_live_streams(streams, true);
            let wants_ecg = streams.contains(&LiveStreamKind::Ecg);
            let wants_acc = streams.contains(&LiveStreamKind::Accelerometer);
            (guard.pmd_control_point.clone(), wants_ecg, wants_acc)
        };
        let mut ecg_started = false;
        let mut acc_started = false;
        if let Some((conn, control_path)) = control {
            if wants_ecg {
                let already_running = {
                    let guard = self.state.read().await;
                    guard.live_stream.ecg_running || guard.hrv_measurement.ecg_running
                };
                if !already_running {
                    let stop_payload = [0x03, 0x00];
                    let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let start_payload = [
                        0x02,
                        0x00,
                        0x00,
                        0x01,
                        (ECG_SAMPLE_RATE_HZ & 0xff) as u8,
                        ((ECG_SAMPLE_RATE_HZ >> 8) & 0xff) as u8,
                        0x01,
                        0x01,
                        0x0e,
                        0x00,
                    ];
                    ecg_started = gatt_write_value(&conn, &control_path, &start_payload)
                        .await
                        .is_ok();
                } else {
                    ecg_started = true;
                }
            }
            if wants_acc {
                let already_running = {
                    let guard = self.state.read().await;
                    guard.live_stream.acc_running
                };
                if !already_running {
                    let stop_payload = [0x03, 0x02];
                    let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let start_payload = [
                        0x02, 0x02, 0x00, 0x01, 0x64, 0x00, 0x01, 0x01, 0x10, 0x00, 0x02, 0x01,
                        0x08, 0x00,
                    ];
                    acc_started = gatt_write_value(&conn, &control_path, &start_payload)
                        .await
                        .is_ok();
                } else {
                    acc_started = true;
                }
            }
        }
        let mut guard = self.state.write().await;
        if wants_ecg {
            guard.live_stream.ecg_running = ecg_started;
        }
        if wants_acc {
            guard.live_stream.acc_running = acc_started;
        }
        Ok(())
    }

    async fn stop_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let (control, wants_ecg, wants_acc) = {
            let mut guard = self.state.write().await;
            guard.set_live_streams(streams, false);
            let wants_ecg = streams.contains(&LiveStreamKind::Ecg);
            let wants_acc = streams.contains(&LiveStreamKind::Accelerometer);
            (guard.pmd_control_point.clone(), wants_ecg, wants_acc)
        };
        if let Some((conn, control_path)) = control {
            if wants_ecg {
                let keep_ecg = {
                    let guard = self.state.read().await;
                    guard.hrv_measurement.ecg_running || guard.live_stream.ecg_requested
                };
                if !keep_ecg {
                    let stop_payload = [0x03, 0x00];
                    let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                    let mut guard = self.state.write().await;
                    guard.live_stream.ecg_running = false;
                }
            }
            if wants_acc {
                let stop_payload = [0x03, 0x02];
                let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                let mut guard = self.state.write().await;
                guard.live_stream.acc_running = false;
            }
        }
        Ok(())
    }
}

pub async fn probe_ble_devices(seconds: u64) -> anyhow::Result<Vec<DiscoveredBleDevice>> {
    let conn = Connection::system().await?;
    let obj_mgr = ObjectManagerProxy::builder(&conn)
        .destination(BLUEZ_SERVICE)?
        .path("/")?
        .build()
        .await?;

    let initial_objects = obj_mgr.get_managed_objects().await?;
    let adapter_path = find_first_adapter(&initial_objects).ok_or_else(|| {
        anyhow::anyhow!("No BlueZ Bluetooth adapter found on D-Bus (org.bluez.Adapter1)")
    })?;

    let adapter_proxy = zbus::Proxy::new(&conn, BLUEZ_SERVICE, adapter_path, ADAPTER_IFACE).await?;
    let _ = adapter_proxy.call::<_, _, ()>("StartDiscovery", &()).await;

    tokio::time::sleep(Duration::from_secs(seconds.clamp(1, 30))).await;

    let _ = adapter_proxy.call::<_, _, ()>("StopDiscovery", &()).await;
    let objects = obj_mgr.get_managed_objects().await?;
    let mut devices = extract_relevant_devices(&objects);
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.is_ftms.cmp(&a.is_ftms))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(devices)
}

async fn clear_all_ble_state(state: &Arc<RwLock<BleSharedState>>) {
    let mut guard = state.write().await;
    for (_, subscription) in guard.subscribed_chars.drain() {
        subscription.abort_handle.abort();
    }
    clear_trainer_state(&mut guard);
    clear_hr_state(&mut guard);
}

async fn ble_supervisor_loop(state: Arc<RwLock<BleSharedState>>, scan_notify: Arc<Notify>) {
    let mut backoff_s = 2u64;
    loop {
        let conn = match Connection::system().await {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!(error = %err, backoff_s, "System D-Bus unavailable for BLE transport");
                clear_all_ble_state(&state).await;
                tokio::time::sleep(Duration::from_secs(backoff_s)).await;
                backoff_s = (backoff_s * 2).min(15);
                continue;
            }
        };

        let mut healthy = false;
        if let Err(err) = run_ble_session(&conn, &state, &scan_notify, &mut healthy).await {
            tracing::warn!(error = %err, backoff_s, "BLE supervisor cycle error");
            clear_all_ble_state(&state).await;
            if healthy {
                backoff_s = 2;
            }
            tokio::time::sleep(Duration::from_secs(backoff_s)).await;
            backoff_s = (backoff_s * 2).min(15);
        } else {
            backoff_s = 2;
        }
    }
}

fn is_device_connected_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    device_path: Option<&str>,
) -> bool {
    let Some(path_str) = device_path else {
        return false;
    };
    let Ok(obj_path) = OwnedObjectPath::try_from(path_str) else {
        return false;
    };
    let Ok(dev_iface) = zbus::names::InterfaceName::try_from(DEVICE_IFACE) else {
        return false;
    };
    objects
        .get(&obj_path)
        .and_then(|ifaces| ifaces.get(&dev_iface))
        .and_then(|props| props.get("Connected"))
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

fn battery_percentage_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    device_path: Option<&str>,
) -> Option<u8> {
    let path_str = device_path?;
    let obj_path = OwnedObjectPath::try_from(path_str).ok()?;
    let battery_iface = zbus::names::InterfaceName::try_from(BATTERY_IFACE).ok()?;
    let percentage = objects
        .get(&obj_path)?
        .get(&battery_iface)?
        .get("Percentage")?
        .downcast_ref::<u8>()
        .ok();
    percentage.map(|value| value.min(100))
}

fn is_device_services_resolved_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    device_path: Option<&str>,
) -> bool {
    let Some(path_str) = device_path else {
        return false;
    };
    let Ok(obj_path) = OwnedObjectPath::try_from(path_str) else {
        return false;
    };
    let Ok(dev_iface) = zbus::names::InterfaceName::try_from(DEVICE_IFACE) else {
        return false;
    };
    objects
        .get(&obj_path)
        .and_then(|ifaces| ifaces.get(&dev_iface))
        .and_then(|props| props.get("ServicesResolved"))
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

fn is_adapter_powered_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    adapter_path: &OwnedObjectPath,
) -> bool {
    let Ok(adapter_iface) = zbus::names::InterfaceName::try_from(ADAPTER_IFACE) else {
        return false;
    };
    objects
        .get(adapter_path)
        .and_then(|ifaces| ifaces.get(&adapter_iface))
        .and_then(|props| props.get("Powered"))
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

async fn get_managed_objects_bounded(
    obj_mgr: &ObjectManagerProxy<'_>,
) -> anyhow::Result<zbus::fdo::ManagedObjects> {
    tokio::time::timeout(Duration::from_secs(10), obj_mgr.get_managed_objects())
        .await
        .map_err(|_| anyhow::anyhow!("BlueZ GetManagedObjects timed out after 10s"))?
        .map_err(Into::into)
}

async fn run_ble_session(
    conn: &Connection,
    state: &Arc<RwLock<BleSharedState>>,
    scan_notify: &Arc<Notify>,
    healthy: &mut bool,
) -> anyhow::Result<()> {
    let obj_mgr = ObjectManagerProxy::builder(conn)
        .destination(BLUEZ_SERVICE)?
        .path("/")?
        .build()
        .await?;

    let mut cycle: u32 = 0;
    let mut manual_scan_requested = false;
    let mut next_discovery_at = Instant::now();
    let mut adapter_recovery_until: Option<Instant> = None;
    let mut adapter_stable = false;
    let mut adapter_was_powered: Option<bool> = None;
    let mut reconnect_backoff: HashMap<String, DeviceReconnectBackoff> = HashMap::new();

    loop {
        let mut objects = get_managed_objects_bounded(&obj_mgr).await?;
        *healthy = true;
        let Some(adapter_path) = find_first_adapter(&objects) else {
            tracing::debug!("No BlueZ adapter available yet");
            adapter_stable = false;
            adapter_recovery_until = None;
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        };
        let now = Instant::now();
        let adapter_powered = is_adapter_powered_in_objects(&objects, &adapter_path);
        if !adapter_powered {
            if adapter_was_powered != Some(false) {
                reconnect_backoff.clear();
            }
            adapter_was_powered = Some(false);
            adapter_stable = false;
            adapter_recovery_until = None;
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        }
        if adapter_was_powered != Some(true) {
            reconnect_backoff.clear();
        }
        adapter_was_powered = Some(true);
        if !adapter_stable {
            if let Some(recovery_until) = adapter_recovery_until {
                if now < recovery_until {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
                adapter_stable = true;
                adapter_recovery_until = None;
            } else {
                adapter_recovery_until = Some(now + Duration::from_secs(5));
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        }

        // Reconcile actual BlueZ connection state on every cycle so disconnects are detected immediately
        let (need_trainer, need_hr) = {
            let mut guard = state.write().await;
            if let Some(percentage) =
                battery_percentage_in_objects(&objects, guard.hr_device_path.as_deref())
            {
                guard.live_stream.battery_pct = Some(percentage);
            }
            if guard.trainer_connected
                && !is_device_connected_in_objects(&objects, guard.trainer_device_path.as_deref())
            {
                tracing::info!("FTMS trainer disconnected in BlueZ");
                let device_path = guard.trainer_device_path.clone();
                clear_device_subscriptions(&mut guard, device_path.as_deref(), true);
                clear_trainer_state(&mut guard);
            }
            if guard.hr_phase != HrConnectionPhase::Disconnected
                && (!is_device_connected_in_objects(&objects, guard.hr_device_path.as_deref())
                    || !is_device_services_resolved_in_objects(
                        &objects,
                        guard.hr_device_path.as_deref(),
                    ))
            {
                tracing::info!(
                    device_connected =
                        is_device_connected_in_objects(&objects, guard.hr_device_path.as_deref()),
                    gatt_resolved = is_device_services_resolved_in_objects(
                        &objects,
                        guard.hr_device_path.as_deref(),
                    ),
                    "BLE Heart Rate GATT readiness lost"
                );
                let device_path = guard.hr_device_path.clone();
                clear_device_subscriptions(&mut guard, device_path.as_deref(), false);
                clear_hr_state(&mut guard);
            }
            (
                !guard.trainer_connected,
                guard.hr_phase == HrConnectionPhase::Disconnected,
            )
        };

        let hr_watchdog = {
            let guard = state.read().await;
            guard.hr_watchdog_reason(now).map(|reason| {
                (
                    reason,
                    guard.hr_device_path.clone(),
                    guard.hr_device_address.clone(),
                )
            })
        };
        if let Some((reason, device_path, device_address)) = hr_watchdog {
            tracing::warn!(
                reason = ?reason,
                "Heart Rate GATT watchdog recovery triggered"
            );
            {
                let mut guard = state.write().await;
                clear_device_subscriptions(&mut guard, device_path.as_deref(), false);
                clear_hr_state(&mut guard);
            }
            if let Some(path) = device_path
                && let Ok(dev_proxy) =
                    zbus::Proxy::new(conn, BLUEZ_SERVICE, path.as_str(), DEVICE_IFACE).await
            {
                let _ = tokio::time::timeout(
                    Duration::from_secs(3),
                    dev_proxy.call::<_, _, ()>("Disconnect", &()),
                )
                .await;
            }
            if let Some(reconnect_key) = device_address.filter(|key| !key.is_empty()) {
                reconnect_backoff
                    .entry(reconnect_key)
                    .or_default()
                    .record_failure(now);
            }
        }

        if need_trainer || need_hr {
            let known_before = extract_relevant_devices(&objects);
            let missing_trainer =
                need_trainer && !known_before.iter().any(|d| d.is_ftms || d.is_cps);
            let missing_hr = need_hr && !known_before.iter().any(|d| d.is_hr);
            let run_discovery = manual_scan_requested
                || missing_trainer
                || missing_hr
                || (cycle.is_multiple_of(8) && (need_trainer || need_hr));
            manual_scan_requested = false;

            if run_discovery
                && Instant::now() >= next_discovery_at
                && let Ok(adapter) =
                    zbus::Proxy::new(conn, BLUEZ_SERVICE, adapter_path.clone(), ADAPTER_IFACE).await
            {
                next_discovery_at = Instant::now() + DISCOVERY_INTERVAL;
                let discovery_started = adapter
                    .call::<_, _, ()>("StartDiscovery", &())
                    .await
                    .is_ok();
                tokio::time::sleep(Duration::from_secs(3)).await;
                // Stop discovery before initiating GATT connections to avoid BlueZ
                // le-connection-abort-by-local / InProgress errors on combo BT adapters.
                if discovery_started {
                    let _ = adapter.call::<_, _, ()>("StopDiscovery", &()).await;
                }
                objects = get_managed_objects_bounded(&obj_mgr).await?;
            }

            let mut candidates = extract_relevant_devices(&objects);
            candidates.sort_by(|a, b| b.is_ftms.cmp(&a.is_ftms).then_with(|| a.name.cmp(&b.name)));
            for dev in candidates {
                let (still_need_trainer, still_need_hr) = {
                    let guard = state.read().await;
                    (
                        !guard.trainer_connected,
                        guard.hr_phase == HrConnectionPhase::Disconnected,
                    )
                };
                let want_trainer = still_need_trainer && (dev.is_ftms || dev.is_cps);
                let want_hr = still_need_hr && dev.is_hr;
                if !want_trainer && !want_hr {
                    continue;
                }
                let reconnect_key = if dev.address.is_empty() {
                    dev.object_path.clone()
                } else {
                    dev.address.clone()
                };
                let retry_ready = reconnect_backoff
                    .entry(reconnect_key.clone())
                    .or_default()
                    .is_ready(now);
                if !retry_ready {
                    continue;
                }
                if let Err(err) = ensure_device_connected(conn, &dev).await {
                    let retry_delay = reconnect_backoff
                        .entry(reconnect_key.clone())
                        .or_default()
                        .record_failure(now);
                    tracing::warn!(
                        device = %dev.name,
                        address = %dev.address,
                        error = %err,
                        retry_in_s = retry_delay.as_secs(),
                        "BLE connect failed"
                    );
                    continue;
                }
                reconnect_backoff
                    .entry(reconnect_key)
                    .or_default()
                    .record_success();
                let post_connect_objects = get_managed_objects_bounded(&obj_mgr).await?;
                bind_device_characteristics(
                    conn,
                    &dev,
                    &post_connect_objects,
                    state,
                    want_trainer,
                    want_hr,
                )
                .await;
            }
        }

        cycle = cycle.wrapping_add(1);
        tokio::select! {
            _ = scan_notify.notified() => {
                tracing::info!("Manual BLE sensor rescan requested");
                manual_scan_requested = true;
                next_discovery_at = Instant::now();
                reconnect_backoff.clear();
            }
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
        }
    }
}

async fn ensure_device_connected(
    conn: &Connection,
    dev: &DiscoveredBleDevice,
) -> anyhow::Result<()> {
    let props = PropertiesProxy::builder(conn)
        .destination(BLUEZ_SERVICE)?
        .path(dev.object_path.as_str())?
        .build()
        .await?;
    let iface_name: zbus::names::InterfaceName<'_> = DEVICE_IFACE.try_into()?;
    let dev_proxy =
        zbus::Proxy::new(conn, BLUEZ_SERVICE, dev.object_path.as_str(), DEVICE_IFACE).await?;

    let already_connected = props
        .get(iface_name.clone(), "Connected")
        .await
        .ok()
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(dev.connected);

    if already_connected {
        let resolved = props
            .get(iface_name.clone(), "ServicesResolved")
            .await
            .ok()
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if resolved {
            return Ok(());
        }
    } else {
        match tokio::time::timeout(
            DEVICE_CONNECT_TIMEOUT,
            dev_proxy.call::<_, _, ()>("Connect", &()),
        )
        .await
        {
            Ok(Ok(())) => {}
            Ok(Err(err)) => anyhow::bail!("Connect failed: {err}"),
            Err(_) => anyhow::bail!("Timed out waiting for BlueZ Connect"),
        }
    }

    let service_deadline = tokio::time::Instant::now() + DEVICE_SERVICES_TIMEOUT;
    loop {
        let is_conn = props
            .get(iface_name.clone(), "Connected")
            .await
            .ok()
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if !is_conn {
            anyhow::bail!("Device disconnected while resolving GATT services");
        }
        let resolved = props
            .get(iface_name.clone(), "ServicesResolved")
            .await
            .ok()
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if resolved {
            return Ok(());
        }
        if tokio::time::Instant::now() >= service_deadline {
            let _ = tokio::time::timeout(
                Duration::from_secs(3),
                dev_proxy.call::<_, _, ()>("Disconnect", &()),
            )
            .await;
            anyhow::bail!("Timed out waiting for BlueZ ServicesResolved=true");
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn bind_device_characteristics(
    conn: &Connection,
    dev: &DiscoveredBleDevice,
    objects: &zbus::fdo::ManagedObjects,
    state: &Arc<RwLock<BleSharedState>>,
    want_trainer: bool,
    want_hr: bool,
) {
    let chars = find_device_characteristics(objects, &dev.object_path);

    if want_trainer && (dev.is_ftms || dev.is_cps) {
        if dev.is_ftms
            && let Some(cp_path) = chars.get(FTMS_CONTROL_POINT_UUID)
        {
            let mut cp_ok = false;
            if let Ok(cp_proxy) =
                zbus::Proxy::new(conn, BLUEZ_SERVICE, cp_path.clone(), GATT_CHAR_IFACE).await
            {
                let _ = cp_proxy.call::<_, _, ()>("StartNotify", &()).await;
            }
            if let Ok(req) = encode_request_control() {
                cp_ok = gatt_write_value(conn, cp_path, &req).await.is_ok();
            }
            if let Ok(start) = encode_start_or_resume() {
                let _ = gatt_write_value(conn, cp_path, &start).await;
            }
            let mut guard = state.write().await;
            guard.control_point = Some((conn.clone(), cp_path.clone()));
            guard.trainer_connected = true;
            guard.trainer_device_path = Some(dev.object_path.clone());
            tracing::info!(
                device = %dev.name,
                address = %dev.address,
                control_acquired = cp_ok,
                "Connected FTMS trainer control point"
            );
        }

        if let Some(ibd_path) = chars.get(FTMS_INDOOR_BIKE_DATA_UUID) {
            spawn_notify_listener(
                conn.clone(),
                ibd_path.clone(),
                dev.object_path.clone(),
                dev.name.clone(),
                NotifyKind::FtmsIndoorBike,
                Arc::clone(state),
            )
            .await;
        } else if let Some(cps_path) = chars.get(CYCLING_POWER_MEASUREMENT_UUID) {
            spawn_notify_listener(
                conn.clone(),
                cps_path.clone(),
                dev.object_path.clone(),
                dev.name.clone(),
                NotifyKind::CyclingPower,
                Arc::clone(state),
            )
            .await;
        }
    }

    if want_hr && dev.is_hr {
        if let Some(hr_path) = chars.get(HR_MEASUREMENT_UUID) {
            let now = Instant::now();
            {
                let mut guard = state.write().await;
                guard.hr_phase = HrConnectionPhase::Resolving;
                guard.hr_device_path = Some(dev.object_path.clone());
                guard.hr_device_address = Some(dev.address.clone());
                guard.hr_subscription_started_at = Some(now);
                guard.hr_last_seen = None;
                guard.sample.hr_bpm = None;
            }
            spawn_notify_listener(
                conn.clone(),
                hr_path.clone(),
                dev.object_path.clone(),
                dev.name.clone(),
                NotifyKind::HeartRate,
                Arc::clone(state),
            )
            .await;
        } else {
            let mut guard = state.write().await;
            clear_hr_state(&mut guard);
            tracing::warn!(
                device = %dev.name,
                address = %dev.address,
                "Heart Rate GATT characteristic missing after resolved connection"
            );
        }
    }

    if want_hr && dev.is_hr {
        if let (Some(control_path), Some(data_path)) =
            (chars.get(PMD_CONTROL_POINT_UUID), chars.get(PMD_DATA_UUID))
        {
            let mut guard = state.write().await;
            guard.pmd_control_point = Some((conn.clone(), control_path.clone()));
            guard.pmd_data_path = Some(data_path.clone());
        }
        if let Some(control_path) = chars.get(PMD_CONTROL_POINT_UUID) {
            spawn_pmd_control_listener(conn.clone(), control_path.clone(), Arc::clone(state)).await;
        }
        if let Some(data_path) = chars.get(PMD_DATA_UUID) {
            spawn_pmd_data_listener(conn.clone(), data_path.clone(), Arc::clone(state)).await;
        }
        if let Some(battery_path) = chars.get(BATTERY_LEVEL_UUID) {
            spawn_battery_listener(conn.clone(), battery_path.clone(), Arc::clone(state)).await;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotifyKind {
    FtmsIndoorBike,
    CyclingPower,
    HeartRate,
}

impl NotifyKind {
    fn is_trainer(self) -> bool {
        matches!(self, Self::FtmsIndoorBike | Self::CyclingPower)
    }
}

fn clear_trainer_state(state: &mut BleSharedState) {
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

fn clear_hr_state(state: &mut BleSharedState) {
    state.hr_phase = HrConnectionPhase::Disconnected;
    state.hr_device_path = None;
    state.hr_device_address = None;
    state.hr_last_seen = None;
    state.hr_subscription_started_at = None;
    state.sample.hr_bpm = None;
    state.live_stream.battery_pct = None;
    state.live_stream.ecg_running = false;
    state.live_stream.acc_running = false;
    state.live_stream.recent_hr_bpm.clear();
    state.live_stream.recent_rr_ms.clear();
    state.live_stream.recent_ecg_uv.clear();
    state.live_stream.recent_acc.clear();
}

fn clear_device_subscriptions(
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

async fn spawn_notify_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    device_path: String,
    device_name: String,
    kind: NotifyKind,
    state: Arc<RwLock<BleSharedState>>,
) {
    let key = char_path.as_str().to_string();
    let mut guard = state.write().await;
    if guard.subscribed_chars.contains_key(&key) {
        return;
    }

    guard.next_subscription_id = guard.next_subscription_id.wrapping_add(1);
    let subscription_id = guard.next_subscription_id;
    let listener_state = Arc::clone(&state);
    let listener_key = key.clone();
    let handle = tokio::spawn(async move {
        if let Err(err) = run_notify_listener(
            &conn,
            &char_path,
            &device_path,
            &device_name,
            kind,
            &listener_state,
        )
        .await
        {
            tracing::warn!(
                device = %device_name,
                characteristic = %listener_key,
                error = %err,
                "BLE GATT notify stream ended"
            );
        }
        let mut guard = listener_state.write().await;
        let is_current = guard
            .subscribed_chars
            .get(&listener_key)
            .is_some_and(|subscription| subscription.id == subscription_id);
        if !is_current {
            return;
        }
        guard.subscribed_chars.remove(&listener_key);
        if kind.is_trainer() {
            clear_trainer_state(&mut guard);
        } else {
            clear_hr_state(&mut guard);
        }
    });
    guard.subscribed_chars.insert(
        key,
        NotifySubscription {
            id: subscription_id,
            kind,
            abort_handle: handle.abort_handle(),
        },
    );
}

fn apply_notify_bytes_to_state(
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
                    guard.live_stream.recent_hr_bpm.push(measurement.bpm);
                    if guard.live_stream.recent_hr_bpm.len() > LIVE_HR_HISTORY_SAMPLES {
                        let excess =
                            guard.live_stream.recent_hr_bpm.len() - LIVE_HR_HISTORY_SAMPLES;
                        guard.live_stream.recent_hr_bpm.drain(0..excess);
                    }
                }
                if guard.live_stream.rr_requested && !measurement.rr_intervals_ms.is_empty() {
                    guard
                        .live_stream
                        .recent_rr_ms
                        .extend(measurement.rr_intervals_ms.iter().copied());
                    if guard.live_stream.recent_rr_ms.len() > LIVE_RR_HISTORY_SAMPLES {
                        let excess = guard.live_stream.recent_rr_ms.len() - LIVE_RR_HISTORY_SAMPLES;
                        guard.live_stream.recent_rr_ms.drain(0..excess);
                    }
                }
                if guard.hrv_measurement.phase == HrvMeasurementPhase::Measuring {
                    guard.hrv_measurement.hr_history_bpm.push(measurement.bpm);
                    if guard.hrv_measurement.hr_history_bpm.len() > LIVE_HR_HISTORY_SAMPLES {
                        let excess =
                            guard.hrv_measurement.hr_history_bpm.len() - LIVE_HR_HISTORY_SAMPLES;
                        guard.hrv_measurement.hr_history_bpm.drain(0..excess);
                    }
                    guard
                        .hrv_measurement
                        .rr_intervals_ms
                        .extend(measurement.rr_intervals_ms);
                    if guard.hrv_measurement.rr_intervals_ms.len() > LIVE_RR_HISTORY_SAMPLES {
                        let excess =
                            guard.hrv_measurement.rr_intervals_ms.len() - LIVE_RR_HISTORY_SAMPLES;
                        guard.hrv_measurement.rr_intervals_ms.drain(0..excess);
                    }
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
    }
}

async fn apply_notify_bytes(
    state: &Arc<RwLock<BleSharedState>>,
    kind: NotifyKind,
    bytes: &[u8],
    logged_first: &mut bool,
    device_name: &str,
) {
    let mut guard = state.write().await;
    apply_notify_bytes_to_state(
        &mut guard,
        kind,
        bytes,
        logged_first,
        device_name,
        Instant::now(),
    );
}

async fn run_notify_listener(
    conn: &Connection,
    char_path: &OwnedObjectPath,
    device_path: &str,
    device_name: &str,
    kind: NotifyKind,
    state: &Arc<RwLock<BleSharedState>>,
) -> anyhow::Result<()> {
    let props = PropertiesProxy::builder(conn)
        .destination(BLUEZ_SERVICE)?
        .path(char_path.clone())?
        .build()
        .await?;
    let mut stream = props.receive_properties_changed().await?;

    let char_proxy =
        zbus::Proxy::new(conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await?;
    char_proxy.call::<_, _, ()>("StartNotify", &()).await?;

    {
        let mut guard = state.write().await;
        if kind.is_trainer() {
            guard.trainer_connected = true;
            guard.trainer_device_path = Some(device_path.to_string());
            guard.trainer_last_seen = Some(Instant::now());
        } else {
            guard.hr_phase = HrConnectionPhase::Subscribed;
            guard.hr_device_path = Some(device_path.to_string());
            guard.hr_subscription_started_at = Some(Instant::now());
            guard.hr_last_seen = None;
        }
    }
    tracing::info!(
        device = %device_name,
        characteristic = %char_path.as_str(),
        "Subscribed BLE GATT notifications"
    );

    let mut logged_first = false;
    if let Ok(char_iface) = zbus::names::InterfaceName::try_from(GATT_CHAR_IFACE)
        && let Ok(initial_val) = props.get(char_iface, "Value").await
    {
        let initial_bytes = extract_byte_array(&Value::from(initial_val));
        if !initial_bytes.is_empty() {
            apply_notify_bytes(state, kind, &initial_bytes, &mut logged_first, device_name).await;
        }
    }

    while let Some(signal) = stream.next().await {
        let Ok(args) = signal.args() else {
            continue;
        };
        let changed = args.changed_properties();
        let Some(val) = changed.get("Value") else {
            continue;
        };
        let bytes = extract_byte_array(val);
        if bytes.is_empty() {
            continue;
        }
        apply_notify_bytes(state, kind, &bytes, &mut logged_first, device_name).await;
    }

    Ok(())
}

async fn spawn_pmd_control_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    _state: Arc<RwLock<BleSharedState>>,
) {
    let props_builder = match PropertiesProxy::builder(&conn).destination(BLUEZ_SERVICE) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props_builder = match props_builder.path(char_path.clone()) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props = match props_builder.build().await {
        Ok(props) => props,
        Err(_) => return,
    };
    let mut stream = match props.receive_properties_changed().await {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let char_proxy =
        match zbus::Proxy::new(&conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await {
            Ok(proxy) => proxy,
            Err(_) => return,
        };
    if char_proxy
        .call::<_, _, ()>("StartNotify", &())
        .await
        .is_err()
    {
        return;
    }
    tokio::spawn(async move { while let Some(_signal) = stream.next().await {} });
}

async fn spawn_pmd_data_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    state: Arc<RwLock<BleSharedState>>,
) {
    let props_builder = match PropertiesProxy::builder(&conn).destination(BLUEZ_SERVICE) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props_builder = match props_builder.path(char_path.clone()) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props = match props_builder.build().await {
        Ok(props) => props,
        Err(_) => return,
    };
    let mut stream = match props.receive_properties_changed().await {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let char_proxy =
        match zbus::Proxy::new(&conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await {
            Ok(proxy) => proxy,
            Err(_) => return,
        };
    if char_proxy
        .call::<_, _, ()>("StartNotify", &())
        .await
        .is_err()
    {
        return;
    }
    tokio::spawn(async move {
        while let Some(signal) = stream.next().await {
            let Ok(args) = signal.args() else {
                continue;
            };
            let Some(val) = args.changed_properties().get("Value") else {
                continue;
            };
            let bytes = extract_byte_array(val);
            let mut guard = state.write().await;
            if let Some(samples) = parse_polar_ecg_frame(&bytes) {
                guard.live_stream.ecg_running =
                    guard.live_stream.ecg_requested || guard.hrv_measurement.ecg_running;
                if guard.live_stream.ecg_requested
                    || guard.hrv_measurement.phase == HrvMeasurementPhase::Measuring
                {
                    guard
                        .live_stream
                        .recent_ecg_uv
                        .extend(samples.iter().copied());
                    if guard.live_stream.recent_ecg_uv.len() > LIVE_ECG_HISTORY_SAMPLES {
                        let excess =
                            guard.live_stream.recent_ecg_uv.len() - LIVE_ECG_HISTORY_SAMPLES;
                        guard.live_stream.recent_ecg_uv.drain(0..excess);
                    }
                }
                if guard.hrv_measurement.phase == HrvMeasurementPhase::Measuring {
                    guard.hrv_measurement.ecg_available = true;
                    guard.hrv_measurement.ecg_samples_uv.extend(samples);
                    if guard.hrv_measurement.ecg_samples_uv.len() > LIVE_ECG_HISTORY_SAMPLES {
                        let excess =
                            guard.hrv_measurement.ecg_samples_uv.len() - LIVE_ECG_HISTORY_SAMPLES;
                        guard.hrv_measurement.ecg_samples_uv.drain(0..excess);
                    }
                }
                continue;
            }
            if let Some(samples) = parse_polar_acc_frame(&bytes) {
                guard.live_stream.acc_running = guard.live_stream.acc_requested;
                if guard.live_stream.acc_requested {
                    guard
                        .live_stream
                        .recent_acc
                        .extend(
                            samples
                                .into_iter()
                                .map(|sample| ProtocolAccelerometerSample {
                                    x_mg: sample.x_mg,
                                    y_mg: sample.y_mg,
                                    z_mg: sample.z_mg,
                                }),
                        );
                    if guard.live_stream.recent_acc.len() > 300 {
                        let excess = guard.live_stream.recent_acc.len() - 300;
                        guard.live_stream.recent_acc.drain(0..excess);
                    }
                }
            }
        }
    });
}

async fn spawn_battery_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    state: Arc<RwLock<BleSharedState>>,
) {
    let props_builder = match PropertiesProxy::builder(&conn).destination(BLUEZ_SERVICE) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props_builder = match props_builder.path(char_path.clone()) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props = match props_builder.build().await {
        Ok(props) => props,
        Err(_) => return,
    };
    let mut stream = match props.receive_properties_changed().await {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let char_proxy =
        match zbus::Proxy::new(&conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await {
            Ok(proxy) => proxy,
            Err(_) => return,
        };
    let _ = char_proxy.call::<_, _, ()>("StartNotify", &()).await;

    if let Ok(char_iface) = zbus::names::InterfaceName::try_from(GATT_CHAR_IFACE)
        && let Ok(initial_val) = props.get(char_iface, "Value").await
    {
        let bytes = extract_byte_array(&Value::from(initial_val));
        if let Some(&battery_pct) = bytes.first() {
            let mut guard = state.write().await;
            guard.live_stream.battery_pct = Some(battery_pct.min(100));
        }
    }

    tokio::spawn(async move {
        while let Some(signal) = stream.next().await {
            let Ok(args) = signal.args() else {
                continue;
            };
            let Some(val) = args.changed_properties().get("Value") else {
                continue;
            };
            let bytes = extract_byte_array(val);
            if let Some(&battery_pct) = bytes.first() {
                let mut guard = state.write().await;
                guard.live_stream.battery_pct = Some(battery_pct.min(100));
            }
        }
    });
}

async fn gatt_write_value(
    conn: &Connection,
    char_path: &OwnedObjectPath,
    payload: &[u8],
) -> anyhow::Result<()> {
    let char_proxy =
        zbus::Proxy::new(conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await?;
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("type", Value::from("request"));
    tokio::time::timeout(
        Duration::from_secs(2),
        char_proxy.call::<_, _, ()>("WriteValue", &(payload, options)),
    )
    .await??;
    Ok(())
}

fn find_first_adapter(objects: &zbus::fdo::ManagedObjects) -> Option<OwnedObjectPath> {
    let iface: zbus::names::InterfaceName<'_> = ADAPTER_IFACE.try_into().ok()?;
    objects
        .iter()
        .find(|(_, ifaces)| ifaces.contains_key(&iface))
        .map(|(path, _)| path.clone())
}

fn extract_relevant_devices(objects: &zbus::fdo::ManagedObjects) -> Vec<DiscoveredBleDevice> {
    let Ok(dev_iface) = zbus::names::InterfaceName::try_from(DEVICE_IFACE) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (path, ifaces) in objects {
        let Some(props) = ifaces.get(&dev_iface) else {
            continue;
        };
        let uuids = extract_string_array(props.get("UUIDs"))
            .into_iter()
            .map(|u| u.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let is_ftms = uuids.iter().any(|u| u == FTMS_SERVICE_UUID);
        let is_cps = uuids.iter().any(|u| u == CYCLING_POWER_SERVICE_UUID);
        let is_hr = uuids.iter().any(|u| u == HR_SERVICE_UUID);
        if !is_ftms && !is_cps && !is_hr {
            continue;
        }

        let address = extract_string(props.get("Address")).unwrap_or_default();
        let name = extract_string(props.get("Name"))
            .or_else(|| extract_string(props.get("Alias")))
            .unwrap_or_else(|| address.clone());
        let connected = props
            .get("Connected")
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);

        out.push(DiscoveredBleDevice {
            object_path: path.as_str().to_string(),
            address,
            name,
            connected,
            is_ftms,
            is_cps,
            is_hr,
        });
    }
    out
}

fn find_device_characteristics(
    objects: &zbus::fdo::ManagedObjects,
    device_path: &str,
) -> HashMap<String, OwnedObjectPath> {
    let mut map = HashMap::new();
    let Ok(char_iface) = zbus::names::InterfaceName::try_from(GATT_CHAR_IFACE) else {
        return map;
    };

    let prefix = format!("{device_path}/");
    for (path, ifaces) in objects {
        if !path.as_str().starts_with(&prefix) {
            continue;
        }
        let Some(props) = ifaces.get(&char_iface) else {
            continue;
        };
        if let Some(uuid) = extract_string(props.get("UUID")) {
            map.insert(uuid.to_ascii_lowercase(), path.clone());
        }
    }
    map
}

fn extract_string(val: Option<&OwnedValue>) -> Option<String> {
    let v = val?;
    let s: &str = v.downcast_ref().ok()?;
    Some(s.to_string())
}

fn extract_string_array(val: Option<&OwnedValue>) -> Vec<String> {
    let Some(v) = val else {
        return Vec::new();
    };
    Vec::<String>::try_from(v.clone()).unwrap_or_default()
}

fn extract_byte_array(val: &Value<'_>) -> Vec<u8> {
    match val {
        Value::Array(arr) => arr
            .iter()
            .filter_map(|item| match item {
                Value::U8(b) => Some(*b),
                _ => None,
            })
            .collect(),
        Value::Value(inner) => extract_byte_array(inner),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;
    use std::time::{Duration, Instant};
    use tokio::sync::{Notify, RwLock, watch};

    use super::{
        BleSharedState, BleTransport, CRANK_STALE_AFTER, DeviceReconnectBackoff,
        HR_FIRST_PACKET_TIMEOUT, HR_NOTIFICATION_STALE_AFTER, HrConnectionPhase, HrWatchdogReason,
        HrvMeasurementPhase, HrvMeasurementRuntime, LiveStreamKind, NotifyKind, SAMPLE_STALE_AFTER,
        apply_notify_bytes_to_state, clear_hr_state, clear_trainer_state, extract_byte_array,
    };
    use zbus::zvariant::Value;

    #[tokio::test]
    async fn control_write_is_retryable_when_ftms_control_point_is_missing() {
        let (cp_tx, mut cp_rx) = watch::channel(None);
        let transport = BleTransport {
            state: Arc::new(RwLock::new(BleSharedState::default())),
            scan_notify: Arc::new(Notify::new()),
            cp_tx,
            cp_seq: Arc::new(AtomicU64::new(0)),
        };

        match transport.write_control_point(vec![0x05, 0xc8, 0x00]).await {
            Ok(()) => panic!("missing FTMS control point unexpectedly wrote successfully"),
            Err(err) => assert!(err.to_string().contains("control point")),
        }
        assert!(cp_rx.borrow_and_update().is_none());
    }

    #[test]
    fn extract_byte_array_unwraps_direct_and_variant_arrays() {
        let direct = Value::from(vec![68u8, 0, 120, 0]);
        assert_eq!(extract_byte_array(&direct), vec![68, 0, 120, 0]);

        let wrapped = Value::Value(Box::new(Value::from(vec![0x06u8, 142])));
        assert_eq!(extract_byte_array(&wrapped), vec![0x06, 142]);
    }

    #[test]
    fn reconnect_backoff_caps_and_resets() {
        let now = Instant::now();
        let mut backoff = DeviceReconnectBackoff::default();
        assert!(backoff.is_ready(now));

        assert_eq!(backoff.record_failure(now), Duration::from_secs(5));
        assert!(!backoff.is_ready(now));
        assert!(backoff.is_ready(now + Duration::from_secs(5)));

        assert_eq!(
            backoff.record_failure(now + Duration::from_secs(5)),
            Duration::from_secs(10)
        );
        for _ in 0..8 {
            backoff.record_failure(now + Duration::from_secs(100));
        }
        assert_eq!(
            backoff.record_failure(now + Duration::from_secs(100)),
            Duration::from_secs(60)
        );

        backoff.record_success();
        assert!(backoff.is_ready(now));
    }

    #[test]
    fn heart_rate_watchdog_requires_a_valid_first_packet_and_fresh_packets() {
        let t0 = Instant::now();
        let mut state = BleSharedState {
            hr_phase: HrConnectionPhase::Subscribed,
            hr_subscription_started_at: Some(t0),
            ..BleSharedState::default()
        };
        assert_eq!(state.hr_watchdog_reason(t0), None);
        assert_eq!(
            state.hr_watchdog_reason(t0 + HR_FIRST_PACKET_TIMEOUT),
            Some(HrWatchdogReason::NoFirstPacket)
        );

        state.hr_phase = HrConnectionPhase::Receiving;
        state.hr_subscription_started_at = None;
        state.hr_last_seen = Some(t0);
        assert_eq!(state.hr_watchdog_reason(t0), None);
        assert_eq!(
            state.hr_watchdog_reason(t0 + HR_NOTIFICATION_STALE_AFTER),
            Some(HrWatchdogReason::StalePackets)
        );
    }

    #[test]
    fn valid_heart_rate_packet_is_the_only_hr_connected_transition() {
        let t0 = Instant::now();
        let mut state = BleSharedState {
            hr_phase: HrConnectionPhase::Subscribed,
            hr_subscription_started_at: Some(t0),
            ..BleSharedState::default()
        };

        assert!(!state.hr_status_is_connected(t0));
        let mut logged_first = false;
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::HeartRate,
            &[0x06, 152],
            &mut logged_first,
            "Polar H10",
            t0,
        );
        assert_eq!(state.hr_phase, HrConnectionPhase::Receiving);
        assert!(state.hr_status_is_connected(t0));
        assert_eq!(state.sample.hr_bpm, Some(152));
    }

    #[test]
    fn resting_hrv_completes_with_rmssd_and_averages_hr() {
        let t0 = Instant::now();
        let rr = (0..120)
            .map(|index| if index % 2 == 0 { 1000 } else { 900 })
            .collect();
        let mut state = BleSharedState {
            hrv_measurement: HrvMeasurementRuntime {
                phase: HrvMeasurementPhase::Measuring,
                started_at: Some(t0),
                duration_s: 300,
                rr_intervals_ms: rr,
                hr_history_bpm: Vec::new(),
                ecg_samples_uv: Vec::new(),
                ecg_available: false,
                ecg_running: false,
                rmssd_ms: None,
                average_hr_bpm: None,
            },
            ..BleSharedState::default()
        };

        let status = state.hrv_status(t0 + Duration::from_secs(300));
        assert_eq!(status.phase, HrvMeasurementPhase::Complete);
        assert_eq!(status.rr_count, 120);
        assert_eq!(status.rmssd_ms, Some(100));
        assert_eq!(status.average_hr_bpm, Some(63));
    }

    #[test]
    fn live_ecg_stream_and_hrv_ecg_share_pm_demand() {
        let mut state = BleSharedState::default();
        state.set_live_streams(&[LiveStreamKind::Ecg], true);
        state.hrv_measurement.ecg_running = true;
        assert!(state.live_stream.ecg_requested);
        assert!(state.hrv_measurement.ecg_running);

        state.set_live_streams(&[LiveStreamKind::Ecg], false);
        assert!(!state.live_stream.ecg_requested);
        assert!(state.hrv_measurement.ecg_running);
    }

    #[test]
    fn resting_hrv_reports_insufficient_data_without_enough_rr_intervals() {
        let t0 = Instant::now();
        let mut state = BleSharedState {
            hrv_measurement: HrvMeasurementRuntime {
                phase: HrvMeasurementPhase::Measuring,
                started_at: Some(t0),
                duration_s: 300,
                rr_intervals_ms: vec![1000; 119],
                hr_history_bpm: Vec::new(),
                ecg_samples_uv: Vec::new(),
                ecg_available: false,
                ecg_running: false,
                rmssd_ms: None,
                average_hr_bpm: None,
            },
            ..BleSharedState::default()
        };

        let status = state.hrv_status(t0 + Duration::from_secs(300));
        assert_eq!(status.phase, HrvMeasurementPhase::InsufficientData);
        assert_eq!(status.rmssd_ms, None);
    }

    #[test]
    fn disconnect_clears_stale_sensor_samples() {
        let mut state = BleSharedState {
            trainer_connected: true,
            hr_phase: HrConnectionPhase::Receiving,
            ..BleSharedState::default()
        };
        state.sample.watts = Some(240);
        state.sample.cadence_rpm = Some(92);
        state.sample.speed_kph = Some(33.5);
        state.sample.hr_bpm = Some(158);
        state.live_stream.battery_pct = Some(100);

        clear_trainer_state(&mut state);
        assert!(!state.trainer_connected);
        assert_eq!(state.sample.watts, None);
        assert_eq!(state.sample.cadence_rpm, None);
        assert_eq!(state.sample.speed_kph, None);
        assert_eq!(state.sample.hr_bpm, Some(158));

        clear_hr_state(&mut state);
        assert_eq!(state.hr_phase, HrConnectionPhase::Disconnected);
        assert_eq!(state.sample.hr_bpm, None);
        assert_eq!(state.live_stream.battery_pct, None);
    }

    #[test]
    fn cycling_power_cadence_holds_between_ticks_and_zeros_after_stale_timeout() {
        let mut state = BleSharedState::default();
        let mut logged_first = false;
        let t0 = Instant::now();

        let p1 = [0x20, 0x00, 0xc8, 0x00, 10, 0, 0, 0];
        let p2 = [0x20, 0x00, 0xc8, 0x00, 11, 0, 0, 4]; // +1 rev in 1024 ticks = 60 rpm
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::CyclingPower,
            &p1,
            &mut logged_first,
            "PowerMeter",
            t0,
        );
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::CyclingPower,
            &p2,
            &mut logged_first,
            "PowerMeter",
            t0 + Duration::from_secs(1),
        );
        assert_eq!(state.sample.watts, Some(200));
        assert_eq!(state.sample.cadence_rpm, Some(60));

        // Repeated crank event 250ms later must NOT drop cadence to 0
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::CyclingPower,
            &p2,
            &mut logged_first,
            "PowerMeter",
            t0 + Duration::from_millis(1250),
        );
        assert_eq!(state.sample.cadence_rpm, Some(60));

        // Repeated crank event after CRANK_STALE_AFTER drops cadence cleanly to 0
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::CyclingPower,
            &p2,
            &mut logged_first,
            "PowerMeter",
            t0 + Duration::from_secs(1) + CRANK_STALE_AFTER,
        );
        assert_eq!(state.sample.cadence_rpm, Some(0));
    }

    #[test]
    fn snapshot_sample_clears_stale_trainer_and_hr_readings() {
        let t0 = Instant::now();
        let mut state = BleSharedState {
            trainer_last_seen: Some(t0),
            hr_last_seen: Some(t0 + Duration::from_secs(4)),
            hr_phase: HrConnectionPhase::Receiving,
            last_crank_event: Some((10, 0)),
            last_crank_changed_at: Some(t0),
            trainer_connected: true,
            ..BleSharedState::default()
        };
        state.sample.watts = Some(210);
        state.sample.cadence_rpm = Some(90);
        state.sample.speed_kph = Some(32.0);
        state.sample.hr_bpm = Some(152);

        // At +3s (CRANK_STALE_AFTER), trainer still fresh but cadence zeroes
        let at_3s = state.snapshot_sample(t0 + CRANK_STALE_AFTER);
        assert_eq!(at_3s.watts, Some(210));
        assert_eq!(at_3s.cadence_rpm, Some(0));
        assert_eq!(at_3s.hr_bpm, Some(152));

        // At +7s (trainer stale >6s, HR still within 6s from t0+4s)
        let at_7s = state.snapshot_sample(t0 + SAMPLE_STALE_AFTER + Duration::from_secs(1));
        assert_eq!(at_7s.watts, None);
        assert_eq!(at_7s.cadence_rpm, None);
        assert_eq!(at_7s.speed_kph, None);
        assert_eq!(at_7s.hr_bpm, Some(152));

        // At +11s (both trainer and HR stale)
        let at_11s = state.snapshot_sample(t0 + SAMPLE_STALE_AFTER + Duration::from_secs(5));
        assert_eq!(at_11s.hr_bpm, None);
    }
}
