pub mod ble;
pub mod ble_parse;
pub mod mock;

use async_trait::async_trait;

use crate::protocol::{LiveStreamKind, SensorStatus};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RawSensorSample {
    pub watts: Option<u16>,
    pub hr_bpm: Option<u8>,
    pub cadence_rpm: Option<u8>,
    pub speed_kph: Option<f64>,
}

pub(crate) fn push_capped<T>(buf: &mut Vec<T>, item: T, max_len: usize) {
    buf.push(item);
    if buf.len() > max_len {
        let excess = buf.len() - max_len;
        buf.drain(0..excess);
    }
}

pub(crate) fn extend_capped<T>(
    buf: &mut Vec<T>,
    items: impl IntoIterator<Item = T>,
    max_len: usize,
) {
    buf.extend(items);
    if buf.len() > max_len {
        let excess = buf.len() - max_len;
        buf.drain(0..excess);
    }
}

pub(crate) fn min_hrv_rr_count(duration_s: u32) -> usize {
    (duration_s / 2).clamp(30, 120) as usize
}

#[async_trait]
pub trait TrainerTransport: Send + Sync {
    fn transport_name(&self) -> &'static str;

    async fn read_sample(&self) -> (RawSensorSample, SensorStatus);

    async fn start_or_resume(&self) -> Result<(), String> {
        Ok(())
    }

    fn control_sync_epoch(&self) -> u64 {
        0
    }

    async fn set_erg_watts(&self, watts: u16) -> anyhow::Result<()>;

    async fn set_slope_grade(&self, grade_pct: f64) -> anyhow::Result<()>;

    async fn set_resistance_pct(&self, pct: f64) -> anyhow::Result<()>;

    async fn scan_sensors(&self) -> anyhow::Result<()>;

    async fn start_hrv_measurement(&self, _duration_s: u32) -> anyhow::Result<()> {
        Ok(())
    }

    async fn cancel_hrv_measurement(&self) -> anyhow::Result<()> {
        Ok(())
    }

    async fn start_live_streams(&self, _streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        Ok(())
    }

    async fn stop_live_streams(&self, _streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        Ok(())
    }

    async fn inject_fault_cadence_zero(&self, _seconds: u32) -> anyhow::Result<()> {
        Ok(())
    }

    async fn advance_simulated_second(&self) {}
}
