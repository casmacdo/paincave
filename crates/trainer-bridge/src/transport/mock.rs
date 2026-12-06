use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::Mutex;

use crate::protocol::{
    HrvMeasurementPhase, HrvMeasurementStatus, LiveStreamKind, LiveStreamStatus,
    PolarAccelerometerSample, SensorConnectionState, SensorStatus, WorkoutStepMode,
};
use crate::transport::{RawSensorSample, TrainerTransport};

#[derive(Debug)]
struct MockState {
    mode: WorkoutStepMode,
    target_watts: u16,
    target_grade_pct: f64,
    resistance_pct: f64,
    current_watts: f64,
    current_hr: f64,
    tick: u32,
    cadence_zero_ticks_remaining: u32,
    hrv_phase: HrvMeasurementPhase,
    hrv_elapsed_s: u32,
    hrv_duration_s: u32,
    hrv_rr_count: u32,
    hrv_hr_history_bpm: Vec<u8>,
    hrv_rr_history_ms: Vec<u16>,
    hrv_ecg_samples_uv: Vec<i32>,
    live_hr_requested: bool,
    live_rr_requested: bool,
    live_ecg_requested: bool,
    live_acc_requested: bool,
    live_hr_history_bpm: Vec<u8>,
    live_rr_history_ms: Vec<u16>,
    live_ecg_samples_uv: Vec<i32>,
    live_acc_samples: Vec<PolarAccelerometerSample>,
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            mode: WorkoutStepMode::Erg,
            target_watts: 140,
            target_grade_pct: 0.0,
            resistance_pct: 20.0,
            current_watts: 130.0,
            current_hr: 112.0,
            tick: 0,
            cadence_zero_ticks_remaining: 0,
            hrv_phase: HrvMeasurementPhase::Idle,
            hrv_elapsed_s: 0,
            hrv_duration_s: 0,
            hrv_rr_count: 0,
            hrv_hr_history_bpm: Vec::new(),
            hrv_rr_history_ms: Vec::new(),
            hrv_ecg_samples_uv: Vec::new(),
            live_hr_requested: false,
            live_rr_requested: false,
            live_ecg_requested: false,
            live_acc_requested: false,
            live_hr_history_bpm: Vec::new(),
            live_rr_history_ms: Vec::new(),
            live_ecg_samples_uv: Vec::new(),
            live_acc_samples: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MockTransport {
    state: Arc<Mutex<MockState>>,
}

impl MockTransport {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub async fn last_slope_grade_pct(&self) -> (WorkoutStepMode, f64) {
        let guard = self.state.lock().await;
        (guard.mode, guard.target_grade_pct)
    }
}

#[async_trait]
impl TrainerTransport for MockTransport {
    fn transport_name(&self) -> &'static str {
        "mock"
    }

    async fn read_sample(&self) -> (RawSensorSample, SensorStatus) {
        let guard = self.state.lock().await;
        let cadence = if guard.cadence_zero_ticks_remaining > 0 {
            0
        } else {
            let wobble = ((guard.tick % 5) as i16 - 2) as i16;
            (90 + wobble).clamp(60, 120) as u8
        };

        let watts = if cadence == 0 {
            0
        } else {
            let noise = ((guard.tick * 7) % 9) as f64 - 4.0;
            (guard.current_watts + noise).max(0.0).round() as u16
        };

        let hr = guard.current_hr.clamp(55.0, 205.0).round() as u8;
        let speed_kph = if cadence == 0 {
            0.0
        } else {
            ((20.0 + (f64::from(watts) / 280.0) * 18.0) * 10.0).round() / 10.0
        };

        let sample = RawSensorSample {
            watts: Some(watts),
            hr_bpm: Some(hr),
            cadence_rpm: Some(cadence),
            speed_kph: Some(speed_kph),
        };
        let status = SensorStatus {
            trainer: SensorConnectionState::Connected,
            hr: SensorConnectionState::Connected,
            transport: "mock".to_string(),
            hrv: HrvMeasurementStatus {
                phase: guard.hrv_phase,
                elapsed_s: guard.hrv_elapsed_s,
                remaining_s: guard.hrv_duration_s.saturating_sub(guard.hrv_elapsed_s),
                rr_count: guard.hrv_rr_count,
                rmssd_ms: (guard.hrv_phase == HrvMeasurementPhase::Complete).then_some(52),
                average_hr_bpm: (guard.hrv_phase == HrvMeasurementPhase::Complete).then_some(58),
                recent_hr_bpm: guard.hrv_hr_history_bpm.clone(),
                recent_rr_ms: guard.hrv_rr_history_ms.clone(),
                recent_ecg_uv: guard.hrv_ecg_samples_uv.clone(),
                ecg_available: guard.hrv_phase == HrvMeasurementPhase::Measuring
                    || guard.hrv_phase == HrvMeasurementPhase::Complete,
                ecg_running: guard.hrv_phase == HrvMeasurementPhase::Measuring,
            },
            live_stream: LiveStreamStatus {
                hr_running: guard.live_hr_requested,
                rr_running: guard.live_rr_requested,
                ecg_running: guard.live_ecg_requested,
                acc_running: guard.live_acc_requested,
                battery_pct: Some(80),
                recent_hr_bpm: guard.live_hr_history_bpm.clone(),
                recent_rr_ms: guard.live_rr_history_ms.clone(),
                recent_ecg_uv: guard.live_ecg_samples_uv.clone(),
                recent_acc: guard.live_acc_samples.clone(),
            },
        };
        (sample, status)
    }

    async fn set_erg_watts(&self, watts: u16) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.mode = WorkoutStepMode::Erg;
        guard.target_watts = watts;
        Ok(())
    }

    async fn set_slope_grade(&self, grade_pct: f64) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.mode = WorkoutStepMode::Slope;
        guard.target_grade_pct = grade_pct;
        Ok(())
    }

    async fn set_resistance_pct(&self, pct: f64) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.mode = WorkoutStepMode::Resistance;
        guard.resistance_pct = pct;
        Ok(())
    }

    async fn scan_sensors(&self) -> anyhow::Result<()> {
        Ok(())
    }

    async fn inject_fault_cadence_zero(&self, seconds: u32) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.cadence_zero_ticks_remaining = seconds;
        Ok(())
    }

    async fn start_hrv_measurement(&self, duration_s: u32) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.hrv_phase = HrvMeasurementPhase::Measuring;
        guard.hrv_elapsed_s = 0;
        guard.hrv_duration_s = duration_s;
        guard.hrv_rr_count = 0;
        guard.hrv_hr_history_bpm.clear();
        guard.hrv_rr_history_ms.clear();
        guard.hrv_ecg_samples_uv.clear();
        Ok(())
    }

    async fn cancel_hrv_measurement(&self) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.hrv_phase = HrvMeasurementPhase::Cancelled;
        guard.hrv_elapsed_s = 0;
        guard.hrv_rr_count = 0;
        guard.hrv_hr_history_bpm.clear();
        guard.hrv_rr_history_ms.clear();
        guard.hrv_ecg_samples_uv.clear();
        Ok(())
    }

    async fn start_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        for stream in streams {
            match stream {
                LiveStreamKind::HeartRate => guard.live_hr_requested = true,
                LiveStreamKind::RrIntervals => guard.live_rr_requested = true,
                LiveStreamKind::Ecg => guard.live_ecg_requested = true,
                LiveStreamKind::Accelerometer => guard.live_acc_requested = true,
            }
        }
        Ok(())
    }

    async fn stop_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        for stream in streams {
            match stream {
                LiveStreamKind::HeartRate => guard.live_hr_requested = false,
                LiveStreamKind::RrIntervals => guard.live_rr_requested = false,
                LiveStreamKind::Ecg => guard.live_ecg_requested = false,
                LiveStreamKind::Accelerometer => guard.live_acc_requested = false,
            }
        }
        Ok(())
    }

    async fn read_hrv_status(&self) -> HrvMeasurementStatus {
        let guard = self.state.lock().await;
        HrvMeasurementStatus {
            phase: guard.hrv_phase,
            elapsed_s: guard.hrv_elapsed_s,
            remaining_s: guard.hrv_duration_s.saturating_sub(guard.hrv_elapsed_s),
            rr_count: guard.hrv_rr_count,
            rmssd_ms: (guard.hrv_phase == HrvMeasurementPhase::Complete).then_some(52),
            average_hr_bpm: (guard.hrv_phase == HrvMeasurementPhase::Complete).then_some(58),
            recent_hr_bpm: guard.hrv_hr_history_bpm.clone(),
            recent_rr_ms: guard.hrv_rr_history_ms.clone(),
            recent_ecg_uv: guard.hrv_ecg_samples_uv.clone(),
            ecg_available: guard.hrv_phase == HrvMeasurementPhase::Measuring
                || guard.hrv_phase == HrvMeasurementPhase::Complete,
            ecg_running: guard.hrv_phase == HrvMeasurementPhase::Measuring,
        }
    }

    async fn advance_simulated_second(&self) {
        let mut guard = self.state.lock().await;
        guard.tick = guard.tick.saturating_add(1);

        if guard.hrv_phase == HrvMeasurementPhase::Measuring {
            guard.hrv_elapsed_s = guard.hrv_elapsed_s.saturating_add(1);
            guard.hrv_rr_count = guard.hrv_rr_count.saturating_add(1);
            if guard.hrv_elapsed_s >= guard.hrv_duration_s {
                guard.hrv_phase = if guard.hrv_rr_count >= 120 {
                    HrvMeasurementPhase::Complete
                } else {
                    HrvMeasurementPhase::InsufficientData
                };
            }
        }

        let desired_watts = if guard.cadence_zero_ticks_remaining > 0 {
            guard.cadence_zero_ticks_remaining -= 1;
            0.0
        } else {
            match guard.mode {
                WorkoutStepMode::Erg => f64::from(guard.target_watts),
                WorkoutStepMode::Slope => (180.0 + guard.target_grade_pct * 18.0).max(80.0),
                WorkoutStepMode::Resistance => (80.0 + guard.resistance_pct * 3.0).max(60.0),
            }
        };

        // First-order KICKR flywheel lag (~2s tau)
        guard.current_watts += (desired_watts - guard.current_watts) * 0.55;

        // First-order HR kinetics
        let target_hr = 96.0 + (guard.current_watts / 260.0) * 68.0;
        let hr_alpha = if target_hr > guard.current_hr {
            1.0 / 26.0
        } else {
            1.0 / 32.0
        };
        guard.current_hr += (target_hr - guard.current_hr) * hr_alpha;

        if guard.live_hr_requested {
            let hr_sample = guard.current_hr.round().clamp(55.0, 205.0) as u8;
            guard.live_hr_history_bpm.push(hr_sample);
            if guard.live_hr_history_bpm.len() > 240 {
                let excess = guard.live_hr_history_bpm.len() - 240;
                guard.live_hr_history_bpm.drain(0..excess);
            }
        }
        if guard.live_rr_requested {
            let rr_sample = 900 + (guard.tick % 201) as u16;
            guard.live_rr_history_ms.push(rr_sample);
            if guard.live_rr_history_ms.len() > 300 {
                let excess = guard.live_rr_history_ms.len() - 300;
                guard.live_rr_history_ms.drain(0..excess);
            }
        }
        if guard.live_ecg_requested {
            let mut ecg_samples = Vec::with_capacity(130);
            for sample_index in 0..130usize {
                let angle = (sample_index as f64 / 130.0) * std::f64::consts::TAU;
                let baseline = (angle * 1.0).sin() * 35.0;
                let beat_phase = sample_index % 65;
                let spike = if beat_phase == 10 {
                    900.0
                } else if beat_phase == 11 {
                    -300.0
                } else if (38..=42).contains(&beat_phase) {
                    180.0
                } else {
                    0.0
                };
                ecg_samples.push((baseline + spike).round() as i32);
            }
            guard.live_ecg_samples_uv.extend(ecg_samples);
            if guard.live_ecg_samples_uv.len() > 2600 {
                let excess = guard.live_ecg_samples_uv.len() - 2600;
                guard.live_ecg_samples_uv.drain(0..excess);
            }
        }
        if guard.live_acc_requested {
            let tick = guard.tick as f64;
            let sample = PolarAccelerometerSample {
                x_mg: ((tick.sin() * 500.0).round() as i16),
                y_mg: ((tick.cos() * 300.0).round() as i16),
                z_mg: 1000,
            };
            guard.live_acc_samples.push(sample);
            if guard.live_acc_samples.len() > 300 {
                let excess = guard.live_acc_samples.len() - 300;
                guard.live_acc_samples.drain(0..excess);
            }
        }

        if guard.hrv_phase == HrvMeasurementPhase::Measuring {
            let hr_sample = guard.current_hr.round().clamp(55.0, 205.0) as u8;
            let rr_sample = 900 + (guard.tick % 201) as u16;
            let mut ecg_samples = Vec::with_capacity(130);
            for sample_index in 0..130usize {
                let angle = (sample_index as f64 / 130.0) * std::f64::consts::TAU;
                let baseline = (angle * 1.0).sin() * 35.0;
                let beat_phase = sample_index % 65;
                let spike = if beat_phase == 10 {
                    900.0
                } else if beat_phase == 11 {
                    -300.0
                } else if (38..=42).contains(&beat_phase) {
                    180.0
                } else {
                    0.0
                };
                ecg_samples.push((baseline + spike).round() as i32);
            }

            guard.hrv_hr_history_bpm.push(hr_sample);
            if guard.hrv_hr_history_bpm.len() > 240 {
                let excess = guard.hrv_hr_history_bpm.len() - 240;
                guard.hrv_hr_history_bpm.drain(0..excess);
            }
            guard.hrv_rr_history_ms.push(rr_sample);
            if guard.hrv_rr_history_ms.len() > 300 {
                let excess = guard.hrv_rr_history_ms.len() - 300;
                guard.hrv_rr_history_ms.drain(0..excess);
            }
            guard.hrv_ecg_samples_uv.extend(ecg_samples);
            if guard.hrv_ecg_samples_uv.len() > 2600 {
                let excess = guard.hrv_ecg_samples_uv.len() - 2600;
                guard.hrv_ecg_samples_uv.drain(0..excess);
            }
        }
    }
}
