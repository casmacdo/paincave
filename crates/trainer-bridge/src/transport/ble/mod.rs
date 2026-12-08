mod bluez;
mod polar_pmd;
mod state;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use async_trait::async_trait;
use tokio::sync::{Notify, RwLock, mpsc, watch};

use crate::protocol::{HrvMeasurementPhase, LiveStreamKind, SensorConnectionState, SensorStatus};
use crate::transport::ble::bluez::{ble_supervisor_loop, gatt_write_value};
use crate::transport::ble::polar_pmd::{PmdCommand, pmd_writer_loop};
use crate::transport::ble::state::BleSharedState;
use crate::transport::ble_parse::{
    encode_request_control, encode_set_indoor_bike_simulation, encode_set_resistance_pct,
    encode_set_target_power, encode_start_or_resume,
};
use crate::transport::{RawSensorSample, TrainerTransport};

pub use bluez::probe_ble_devices;
pub use state::DiscoveredBleDevice;

#[derive(Debug, Clone, PartialEq, Eq)]
enum FtmsControlCmd {
    StartOrResume(Vec<u8>),
    Target(Vec<u8>),
}

impl FtmsControlCmd {
    fn payload(&self) -> &[u8] {
        match self {
            Self::StartOrResume(bytes) | Self::Target(bytes) => bytes,
        }
    }
}

pub struct BleTransport {
    state: Arc<RwLock<BleSharedState>>,
    scan_notify: Arc<Notify>,
    cp_tx: mpsc::Sender<FtmsControlCmd>,
    pmd_tx: mpsc::Sender<PmdCommand>,
    control_epoch: Arc<AtomicU64>,
    _default_shutdown_tx: Option<watch::Sender<bool>>,
}

impl BleTransport {
    pub fn new() -> Self {
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let mut transport = Self::new_with_shutdown(shutdown_rx);
        transport._default_shutdown_tx = Some(shutdown_tx);
        transport
    }

    pub fn new_with_shutdown(shutdown_rx: watch::Receiver<bool>) -> Self {
        let state = Arc::new(RwLock::new(BleSharedState::default()));
        let scan_notify = Arc::new(Notify::new());
        let (cp_tx, cp_rx) = mpsc::channel::<FtmsControlCmd>(32);
        let (pmd_tx, pmd_rx) = mpsc::channel::<PmdCommand>(32);
        let control_epoch = Arc::new(AtomicU64::new(0));

        let state_bg = Arc::clone(&state);
        let notify_bg = Arc::clone(&scan_notify);
        let epoch_bg = Arc::clone(&control_epoch);
        let shutdown_bg = shutdown_rx.clone();
        tokio::spawn(async move {
            ble_supervisor_loop(state_bg, notify_bg, epoch_bg, shutdown_bg).await;
        });

        let state_cp = Arc::clone(&state);
        let epoch_cp = Arc::clone(&control_epoch);
        let shutdown_cp = shutdown_rx.clone();
        tokio::spawn(async move {
            ble_control_writer_loop(state_cp, cp_rx, epoch_cp, shutdown_cp).await;
        });

        let state_pmd = Arc::clone(&state);
        tokio::spawn(async move {
            pmd_writer_loop(state_pmd, pmd_rx, shutdown_rx).await;
        });

        Self {
            state,
            scan_notify,
            cp_tx,
            pmd_tx,
            control_epoch,
            _default_shutdown_tx: None,
        }
    }

    async fn enqueue_control_cmd(&self, cmd: FtmsControlCmd) -> anyhow::Result<()> {
        if self.state.read().await.control_point.is_none() {
            return Err(anyhow::anyhow!("BLE FTMS control point is not connected"));
        }
        self.cp_tx
            .try_send(cmd)
            .map_err(|_| anyhow::anyhow!("BLE FTMS control queue is full or closed"))?;
        Ok(())
    }

    async fn write_control_point(&self, payload: Vec<u8>) -> anyhow::Result<()> {
        self.enqueue_control_cmd(FtmsControlCmd::Target(payload))
            .await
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
    mut cp_rx: mpsc::Receiver<FtmsControlCmd>,
    control_epoch: Arc<AtomicU64>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let mut pending: Option<FtmsControlCmd> = None;
    loop {
        let mut cmd = if let Some(next) = pending.take() {
            next
        } else {
            tokio::select! {
                changed = shutdown_rx.changed() => {
                    if changed.is_err() || *shutdown_rx.borrow() {
                        break;
                    }
                    continue;
                }
                maybe_cmd = cp_rx.recv() => {
                    let Some(cmd) = maybe_cmd else { break; };
                    cmd
                }
            }
        };

        // Coalesce consecutive Target commands so stale targets are skipped while
        // preserving StartOrResume ordering.
        if matches!(cmd, FtmsControlCmd::Target(_)) {
            while let Ok(next) = cp_rx.try_recv() {
                match next {
                    FtmsControlCmd::Target(_) => cmd = next,
                    FtmsControlCmd::StartOrResume(_) => {
                        pending = Some(next);
                        break;
                    }
                }
            }
        }

        if let Err(err) = write_control_point_inner(&state, cmd.payload()).await {
            tracing::warn!(error = %err, "BLE FTMS control write failed");
            control_epoch.fetch_add(1, Ordering::Release);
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

    async fn start_or_resume(&self) -> Result<(), String> {
        let payload = encode_start_or_resume().map_err(|err| err.to_string())?;
        self.enqueue_control_cmd(FtmsControlCmd::StartOrResume(payload))
            .await
            .map_err(|err| err.to_string())
    }

    fn control_sync_epoch(&self) -> u64 {
        self.control_epoch.load(Ordering::Acquire)
    }

    async fn read_sample(&self) -> (RawSensorSample, SensorStatus) {
        let now = Instant::now();
        let mut guard = self.state.write().await;
        let hrv = guard.hrv_status(now);
        let live_stream = guard.live_stream_status();
        let is_terminal = matches!(
            hrv.phase,
            HrvMeasurementPhase::Complete | HrvMeasurementPhase::InsufficientData
        );
        let should_stop_pmd =
            is_terminal && guard.hrv_measurement.ecg_running && !guard.live_stream.ecg_requested;
        if should_stop_pmd {
            guard.hrv_measurement.ecg_running = false;
            guard.live_stream.ecg_running = false;
        } else if is_terminal {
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
        if should_stop_pmd {
            let _ = self.pmd_tx.try_send(PmdCommand::StopEcgIfUnused);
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
        {
            let mut guard = self.state.write().await;
            guard.start_hrv_measurement(duration_s);
        }
        let _ = self.pmd_tx.try_send(PmdCommand::StartHrvEcg);
        Ok(())
    }

    async fn cancel_hrv_measurement(&self) -> anyhow::Result<()> {
        let keep_ecg = {
            let mut guard = self.state.write().await;
            guard.cancel_hrv_measurement();
            let keep_ecg = guard.live_stream.ecg_requested;
            if !keep_ecg {
                guard.live_stream.ecg_running = false;
            }
            keep_ecg
        };
        if !keep_ecg {
            let _ = self.pmd_tx.try_send(PmdCommand::StopEcgIfUnused);
        }
        Ok(())
    }

    async fn start_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let (wants_ecg, wants_acc) = {
            let mut guard = self.state.write().await;
            guard.set_live_streams(streams, true);
            (
                streams.contains(&LiveStreamKind::Ecg),
                streams.contains(&LiveStreamKind::Accelerometer),
            )
        };
        if wants_ecg {
            let _ = self.pmd_tx.try_send(PmdCommand::StartLiveEcg);
        }
        if wants_acc {
            let _ = self.pmd_tx.try_send(PmdCommand::StartLiveAcc);
        }
        Ok(())
    }

    async fn stop_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let (wants_ecg, wants_acc) = {
            let mut guard = self.state.write().await;
            guard.set_live_streams(streams, false);
            (
                streams.contains(&LiveStreamKind::Ecg),
                streams.contains(&LiveStreamKind::Accelerometer),
            )
        };
        if wants_ecg {
            let _ = self.pmd_tx.try_send(PmdCommand::StopEcgIfUnused);
        }
        if wants_acc {
            let _ = self.pmd_tx.try_send(PmdCommand::StopLiveAcc);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;
    use std::time::{Duration, Instant};
    use tokio::sync::{Notify, RwLock, mpsc};
    use zbus::zvariant::Value;

    use super::bluez::extract_byte_array;
    use super::polar_pmd::PmdCommand;
    use super::state::{
        BleSharedState, CRANK_STALE_AFTER, DeviceReconnectBackoff, HR_FIRST_PACKET_TIMEOUT,
        HR_NOTIFICATION_STALE_AFTER, HRV_MAX_RR_INTERVALS, HrConnectionPhase, HrWatchdogReason,
        HrvMeasurementRuntime, LIVE_RR_HISTORY_SAMPLES, NotifyKind, SAMPLE_STALE_AFTER,
        apply_notify_bytes_to_state, clear_hr_state, clear_trainer_state,
    };
    use super::{BleTransport, FtmsControlCmd};
    use crate::protocol::{HrvMeasurementPhase, LiveStreamKind};
    use crate::transport::TrainerTransport;

    fn test_transport_with_channels() -> (
        BleTransport,
        mpsc::Receiver<FtmsControlCmd>,
        mpsc::Receiver<PmdCommand>,
    ) {
        let (cp_tx, cp_rx) = mpsc::channel(16);
        let (pmd_tx, pmd_rx) = mpsc::channel(16);
        let transport = BleTransport {
            state: Arc::new(RwLock::new(BleSharedState::default())),
            scan_notify: Arc::new(Notify::new()),
            cp_tx,
            pmd_tx,
            control_epoch: Arc::new(AtomicU64::new(0)),
            _default_shutdown_tx: None,
        };
        (transport, cp_rx, pmd_rx)
    }

    #[tokio::test]
    async fn control_write_is_retryable_when_ftms_control_point_is_missing() {
        let (transport, mut cp_rx, _pmd_rx) = test_transport_with_channels();

        match transport.write_control_point(vec![0x05, 0xc8, 0x00]).await {
            Ok(()) => panic!("missing FTMS control point unexpectedly wrote successfully"),
            Err(err) => assert!(err.to_string().contains("control point")),
        }
        assert!(cp_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn cancel_hrv_measurement_stops_ecg_unless_live_stream_requested() -> anyhow::Result<()> {
        let (transport, _cp_rx, mut pmd_rx) = test_transport_with_channels();
        {
            let mut guard = transport.state.write().await;
            guard.hrv_measurement.phase = HrvMeasurementPhase::Measuring;
            guard.hrv_measurement.ecg_running = true;
            guard.live_stream.ecg_running = true;
            guard.live_stream.ecg_requested = false;
        }

        transport.cancel_hrv_measurement().await?;
        {
            let guard = transport.state.read().await;
            assert!(!guard.live_stream.ecg_running);
            assert!(!guard.hrv_measurement.ecg_running);
        }
        assert_eq!(pmd_rx.try_recv().ok(), Some(PmdCommand::StopEcgIfUnused));

        // When live ECG stream IS requested, cancelling HRV keeps live ECG running.
        {
            let mut guard = transport.state.write().await;
            guard.hrv_measurement.phase = HrvMeasurementPhase::Measuring;
            guard.hrv_measurement.ecg_running = true;
            guard.live_stream.ecg_running = true;
            guard.live_stream.ecg_requested = true;
        }
        transport.cancel_hrv_measurement().await?;
        {
            let guard = transport.state.read().await;
            assert!(guard.live_stream.ecg_running);
            assert!(!guard.hrv_measurement.ecg_running);
        }
        assert!(pmd_rx.try_recv().is_err());
        Ok(())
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
                ecg_samples_uv: vec![100; 500],
                ecg_available: true,
                ecg_running: true,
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
        // Terminal state clears ECG buffer so 18 KB isn't re-broadcast forever
        assert!(status.recent_ecg_uv.is_empty());
        assert!(state.hrv_measurement.ecg_samples_uv.is_empty());
    }

    #[test]
    fn hrv_60s_completes_with_scaled_min_rr_and_retains_up_to_3000_rr_intervals() {
        let t0 = Instant::now();
        let mut state = BleSharedState {
            hrv_measurement: HrvMeasurementRuntime {
                phase: HrvMeasurementPhase::Measuring,
                started_at: Some(t0),
                duration_s: 60,
                rr_intervals_ms: vec![950; 35],
                ..HrvMeasurementRuntime::default()
            },
            ..BleSharedState::default()
        };
        let status = state.hrv_status(t0 + Duration::from_secs(60));
        assert_eq!(status.phase, HrvMeasurementPhase::Complete);
        assert_eq!(status.rr_count, 35);

        // Retaining up to 3,000 RR intervals slices telemetry tail to LIVE_RR_HISTORY_SAMPLES
        let mut big_state = BleSharedState {
            hrv_measurement: HrvMeasurementRuntime {
                phase: HrvMeasurementPhase::Measuring,
                started_at: Some(t0),
                duration_s: 300,
                rr_intervals_ms: vec![900; HRV_MAX_RR_INTERVALS],
                ..HrvMeasurementRuntime::default()
            },
            ..BleSharedState::default()
        };
        let big_status = big_state.hrv_status(t0 + Duration::from_secs(300));
        assert_eq!(big_status.rr_count, HRV_MAX_RR_INTERVALS as u32);
        assert_eq!(big_status.recent_rr_ms.len(), LIVE_RR_HISTORY_SAMPLES);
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
        state.hrv_measurement.ecg_running = true;
        state.hrv_measurement.ecg_available = true;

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
        assert!(state.pmd_control_point.is_none());
        assert!(state.pmd_data_path.is_none());
        assert!(!state.hrv_measurement.ecg_running);
        assert!(!state.hrv_measurement.ecg_available);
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
