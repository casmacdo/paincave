//! Same-origin REST client and shared DTOs for PainCave Cloudflare Worker endpoints.

#[cfg(target_arch = "wasm32")]
use paincave_core::protocol::RideUploadSummary;
use paincave_core::protocol::{
    FlattenedStep, HrZoneSeconds, PowerZoneSeconds, QualityFlags, RoutePayload, RoutePoint,
};
use paincave_core::workout::AnyWorkoutSpec;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// URL path to initiate Strava OAuth connection.
pub fn strava_connect_url() -> &'static str {
    "/api/strava/connect"
}

/// URL path to download a cycling workout in Zwift `.zwo` format.
pub fn workout_export_zwo_url(id: &str) -> String {
    format!("/api/workouts/{}/export.zwo", url_encode_component(id))
}

/// URL path to download a cycling workout in `.erg` format.
pub fn workout_export_erg_url(id: &str) -> String {
    format!("/api/workouts/{}/export.erg", url_encode_component(id))
}

/// URL path to download any workout (cycling/running/strength) in Garmin `.FIT` format.
pub fn workout_export_fit_url(id: &str) -> String {
    format!("/api/workouts/{}/export.fit", url_encode_component(id))
}

/// URL path to download a raw recorded `.FIT` file from R2.
pub fn ride_fit_download_url(ride_uuid: &str) -> String {
    format!("/api/rides/{}/fit", url_encode_component(ride_uuid))
}

/// URL path for `/api/calendar` query window.
pub fn calendar_query_url(start: &str, end: &str) -> String {
    format!(
        "/api/calendar?start={}&end={}",
        url_encode_component(start),
        url_encode_component(end)
    )
}

/// Minimal RFC-3986 percent encoder for URL path segments and query parameters.
pub fn url_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(char::from(*byte));
        } else {
            out.push('%');
            let hi = (byte >> 4) & 0x0f;
            let lo = byte & 0x0f;
            out.push(
                char::from_digit(u32::from(hi), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
            out.push(
                char::from_digit(u32::from(lo), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
        }
    }
    out
}

/// Extract a human-readable error message from a JSON or plain-text API error response.
pub fn extract_api_error(body: &str, status_text: &str, status: u16) -> String {
    let trimmed = body.trim();
    if !trimmed.is_empty()
        && let Ok(val) = serde_json::from_str::<Value>(trimmed)
    {
        if let Some(msg) = val
            .get("error")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            return msg.to_owned();
        }
        if let Some(msg) = val
            .get("message")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            return msg.to_owned();
        }
    }
    if !trimmed.is_empty() && trimmed.len() <= 240 {
        return trimmed.to_owned();
    }
    if !status_text.trim().is_empty() {
        return format!("{status_text} ({status})");
    }
    format!("Request failed ({status})")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AuthProvidersInfo {
    pub google: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AuthUserSummary {
    pub id: String,
    pub name: String,
    pub email: String,
    pub image: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AuthState {
    pub authenticated: bool,
    pub configured: bool,
    pub auth_mode: Option<String>,
    pub user: Option<AuthUserSummary>,
    pub has_owner: Option<bool>,
    pub owner_email_restricted: Option<bool>,
    pub allow_registration: Option<bool>,
    pub local_preview: Option<bool>,
    pub providers: Option<AuthProvidersInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AthleteFeatures {
    pub indoor_trainer: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AthleteProfile {
    pub user_id: Option<String>,
    pub id: Option<i64>,
    pub display_name: String,
    pub timezone: String,
    pub units: String,
    pub primary_sports: Vec<String>,
    pub features: Option<AthleteFeatures>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UpdateProfilePayload {
    pub display_name: Option<String>,
    pub timezone: Option<String>,
    pub units: Option<String>,
    pub primary_sports: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AthleteThreshold {
    pub id: String,
    pub effective_from: String,
    pub ftp_watts: Option<u16>,
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub weight_kg: Option<f64>,
    pub cp_watts: Option<u16>,
    pub w_prime_j: Option<u32>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateThresholdPayload {
    pub effective_from: String,
    pub ftp_watts: Option<u16>,
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub weight_kg: Option<f64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProfileResponse {
    pub profile: AthleteProfile,
    pub latest_thresholds: Option<AthleteThreshold>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThresholdsResponse {
    pub thresholds: Vec<AthleteThreshold>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeviceTokenRecord {
    pub token_hash: String,
    pub label: String,
    pub scope: String,
    pub last_used_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeviceTokensResponse {
    pub tokens: Vec<DeviceTokenRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CreatedDeviceToken {
    pub token: String,
    pub token_hash: String,
    pub label: String,
    pub scope: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrainingBlockRecord {
    pub id: String,
    pub name: String,
    pub phase: String,
    pub start_date: String,
    pub end_date: Option<String>,
    pub weekly_hours_target: f64,
    pub target_event: Option<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrainingBlocksResponse {
    pub blocks: Vec<TrainingBlockRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpsertBlockPayload {
    pub name: String,
    pub phase: String,
    pub start_date: String,
    pub end_date: Option<String>,
    pub weekly_hours_target: f64,
    pub target_event: Option<String>,
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AthleteNoteRecord {
    pub id: String,
    pub category: String,
    pub sport: Option<String>,
    pub content: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NotesResponse {
    pub notes: Vec<AthleteNoteRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkoutRecord {
    pub id: String,
    pub sport: Option<String>,
    pub name: String,
    pub description: String,
    pub category: String,
    pub spec: Option<Value>,
    pub spec_json: Option<String>,
    pub duration_s: u32,
    pub predicted_np: Option<f64>,
    pub predicted_if: Option<f64>,
    pub predicted_tss: Option<f64>,
    pub created_by: String,
    pub updated_at: String,
}

impl WorkoutRecord {
    /// Parse the workout into `AnyWorkoutSpec` regardless of whether `spec` or `spec_json` is populated.
    pub fn parsed_spec(&self) -> Option<AnyWorkoutSpec> {
        if let Some(ref val) = self.spec
            && let Ok(spec) = serde_json::from_value::<AnyWorkoutSpec>(val.clone())
        {
            return Some(spec);
        }
        if let Some(ref raw) = self.spec_json
            && let Ok(spec) = serde_json::from_str::<AnyWorkoutSpec>(raw)
        {
            return Some(spec);
        }
        None
    }

    pub fn effective_sport(&self) -> &str {
        self.sport.as_deref().unwrap_or("cycling")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkoutsResponse {
    pub workouts: Vec<WorkoutRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkoutResponse {
    pub workout: WorkoutRecord,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CreateWorkoutResponse {
    pub workout: WorkoutRecord,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FlattenedWorkoutResponse {
    pub workout_id: String,
    pub name: String,
    pub ftp_watts: u16,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub weight_kg: Option<f64>,
    pub steps: Vec<FlattenedStep>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PlannedSessionRecord {
    pub id: String,
    pub scheduled_date: String,
    pub workout_id: String,
    pub status: String,
    pub coach_rationale: String,
    pub completed_ride_uuid: Option<String>,
    pub workout_name: String,
    pub workout_sport: Option<String>,
    pub workout_category: String,
    #[serde(alias = "workout_duration_s")]
    pub planned_duration_s: u32,
    pub predicted_if: Option<f64>,
    #[serde(alias = "workout_predicted_tss")]
    pub predicted_tss: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CalendarResponse {
    pub planned_sessions: Vec<PlannedSessionRecord>,
    pub completed_rides: Vec<RideRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScheduleSessionPayload {
    pub scheduled_date: String,
    pub workout_id: String,
    pub coach_rationale: Option<String>,
    pub replace_existing: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ScheduleSessionResponse {
    pub session: PlannedSessionRecord,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateCalendarSessionPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coach_rationale: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideRecord {
    pub ride_uuid: String,
    pub sport: Option<String>,
    pub name: String,
    pub source: String,
    pub workout_id: Option<String>,
    pub started_at: String,
    pub ride_day: String,
    pub r2_fit_key: String,
    pub fit_bytes: u64,
    pub duration_s: u32,
    pub distance_m: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub gap_s_per_km: Option<f64>,
    pub pa_hr_decoupling: Option<f64>,
    pub work_kj: f64,
    pub avg_power: Option<f64>,
    pub np_watts: Option<f64>,
    pub intensity_factor: Option<f64>,
    pub tss: f64,
    pub variability_index: Option<f64>,
    pub avg_hr: Option<f64>,
    pub max_hr: Option<f64>,
    pub efficiency_factor: Option<f64>,
    pub pw_hr_decoupling: Option<f64>,
    pub hrr_60s: Option<f64>,
    pub time_gt_90_hrmax_s: f64,
    pub avg_cadence: Option<f64>,
    pub compliance_pct: Option<f64>,
    pub power_zones: Option<PowerZoneSeconds>,
    pub hr_zones: Option<HrZoneSeconds>,
    pub quality_flags: Option<QualityFlags>,
    pub ftp_snapshot: Option<u16>,
    pub lthr_snapshot: Option<u16>,
    pub weight_kg_snapshot: Option<f64>,
    pub rpe: Option<u8>,
    pub feel: Option<u8>,
    pub notes: String,
    pub strava_upload_status: String,
    pub strava_error: Option<String>,
}

impl RideRecord {
    /// Returns true when a non-empty raw FIT object exists in R2 for download/timeseries/route extraction.
    pub fn has_fit_file(&self) -> bool {
        self.fit_bytes > 0 && !self.r2_fit_key.trim().is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RidesResponse {
    pub rides: Vec<RideRecord>,
    pub total: usize,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideIntervalDetail {
    pub step_index: usize,
    pub label: String,
    pub mode: Option<String>,
    pub is_work_interval: Option<bool>,
    pub planned_duration_s: Option<u32>,
    pub actual_duration_s: Option<u32>,
    pub target_watts: Option<f64>,
    pub actual_avg_watts: Option<f64>,
    pub pct_of_target: Option<f64>,
    pub avg_hr: Option<f64>,
    pub max_hr: Option<f64>,
    pub hr_drift_bpm: Option<f64>,
    pub avg_cadence: Option<f64>,
    pub erg_bias_pct: Option<f64>,
    pub status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ActivityLapDetail {
    pub lap_index: usize,
    pub duration_s: u32,
    pub distance_m: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub gap_s_per_km: Option<f64>,
    pub avg_power: Option<f64>,
    pub avg_hr: Option<f64>,
    pub max_hr: Option<f64>,
    pub avg_cadence: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RidePeakDetail {
    pub duration_s: u32,
    pub watts: f64,
    pub w_per_kg: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideDetailResponse {
    pub ride: RideRecord,
    pub intervals: Vec<RideIntervalDetail>,
    pub peaks: Vec<RidePeakDetail>,
    pub laps: Vec<ActivityLapDetail>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideTimeseriesPoint {
    pub t_s: u32,
    pub watts: Option<f64>,
    pub hr_bpm: Option<f64>,
    pub cadence_rpm: Option<f64>,
    pub speed_kph: Option<f64>,
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    pub elevation_m: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideTimeseriesResponse {
    pub ride_uuid: String,
    pub name: String,
    pub bucket_seconds: u32,
    pub raw_samples: usize,
    pub points: Vec<RideTimeseriesPoint>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PatchRidePayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rpe: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feel: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default)]
    pub upload_strava: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UploadRideResponse {
    pub ride_uuid: String,
    pub idempotent: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CurrentPmcSummary {
    pub day: Option<String>,
    pub ctl: f64,
    pub atl: f64,
    pub tsb: f64,
    pub ramp_rate_7d: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DailyPmcRow {
    pub day: String,
    pub total_tss: f64,
    pub ctl: f64,
    pub atl: f64,
    pub tsb: f64,
    pub ramp_rate_7d: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WeeklyRollupRow {
    pub week_start: String,
    pub rides: usize,
    pub duration_s: i64,
    pub hours: f64,
    pub tss: f64,
    pub work_kj: f64,
    pub distance_m: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MmpRow {
    pub duration_s: u32,
    pub watts: f64,
    pub w_per_kg: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CpEstimateSummary {
    pub cp_watts: f64,
    pub w_prime_j: f64,
    pub r_squared: f64,
    pub eftp_watts: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FitnessOverviewResponse {
    pub current_pmc: CurrentPmcSummary,
    pub daily_pmc: Vec<DailyPmcRow>,
    pub weekly_rollups: Vec<WeeklyRollupRow>,
    pub mmp_42d: Vec<MmpRow>,
    pub mmp_90d: Vec<MmpRow>,
    pub cp_estimate_42d: Option<CpEstimateSummary>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RouteRecord {
    pub id: String,
    pub name: String,
    pub source: String,
    pub description: String,
    pub distance_m: f64,
    pub total_ascent_m: f64,
    pub max_grade_pct: f64,
    pub point_count: usize,
    pub loop_route: bool,
    pub is_preset: bool,
    pub is_default: bool,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateRoutePayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_route: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_start_idx: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_end_idx: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_as_copy: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set_default: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DuplicateRoutePayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_route: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set_default: Option<bool>,
}

impl RouteRecord {
    /// Build a `RoutePayload` suitable for sending to `trainer-bridge`.
    pub fn to_route_payload(
        &self,
        points: Vec<RoutePoint>,
        sim_mode: bool,
        trainer_difficulty_pct: u8,
    ) -> RoutePayload {
        RoutePayload {
            name: self.name.clone(),
            points,
            loop_route: self.loop_route,
            sim_mode,
            trainer_difficulty_pct,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RoutesResponse {
    pub routes: Vec<RouteRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RouteDetailResponse {
    pub route: RouteRecord,
    pub points: Vec<RoutePoint>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StravaStatusResponse {
    pub configured: bool,
    pub connected: bool,
    pub athlete_external_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StravaRetryResponse {
    pub ride_uuid: String,
    pub status: String,
    pub upload_id: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GarminStatusResponse {
    pub connected: bool,
    pub last_sync_at: Option<String>,
    pub last_error: Option<String>,
    pub token_expires_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GarminConnectResponse {
    pub ok: bool,
    pub status: GarminStatusResponse,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GarminSyncResponse {
    pub ok: bool,
    pub rate_limited: bool,
    pub retry_after_s: Option<u32>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub activities_imported: usize,
    pub activities_skipped: usize,
    pub biometrics_upserted: usize,
    pub has_more: Option<bool>,
    pub remaining_activities: Option<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BiometricsLatestRow {
    pub day: String,
    pub hrv_rmssd_ms: Option<f64>,
    pub hrv_status: Option<String>,
    pub resting_hr_bpm: Option<f64>,
    pub sleep_duration_s: Option<f64>,
    pub sleep_score: Option<f64>,
    pub body_battery_high: Option<f64>,
    pub weight_kg: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BiometricsSummary {
    pub latest: Option<BiometricsLatestRow>,
    pub hrv_7d_avg: Option<f64>,
    pub hrv_baseline_avg: Option<f64>,
    pub hrv_delta_pct: Option<f64>,
    pub resting_hr_7d_avg: Option<f64>,
    pub sleep_hours_7d_avg: Option<f64>,
    pub sleep_score_7d_avg: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BiometricsDayRow {
    pub day: String,
    pub hrv_rmssd_ms: Option<f64>,
    pub hrv_status: Option<String>,
    pub resting_hr_bpm: Option<f64>,
    pub sleep_duration_s: Option<f64>,
    pub sleep_score: Option<f64>,
    pub body_battery_high: Option<f64>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BiometricsResponse {
    pub days: u32,
    pub summary: BiometricsSummary,
    pub biometrics: Vec<BiometricsDayRow>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VersionResponse {
    pub build_sha: String,
    pub app_env: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OkResponse {
    pub ok: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RebuildPmcResponse {
    pub ok: bool,
    pub days_computed: Option<usize>,
}

#[cfg(target_arch = "wasm32")]
pub mod client {
    use super::*;
    use js_sys::{Array, Uint8Array};
    use serde::de::DeserializeOwned;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::JsValue;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        Blob, BlobPropertyBag, FormData, Headers, HtmlAnchorElement, Request, RequestCache,
        RequestCredentials, RequestInit, Response, Url,
    };

    const API_GET_CACHE_TTL_MS: f64 = 15_000.0;

    thread_local! {
        static API_GET_CACHE: RefCell<HashMap<String, (f64, String)>> =
            RefCell::new(HashMap::new());
        static API_CACHE_EPOCH: Cell<u64> = const { Cell::new(0) };
    }

    fn cacheable_api_get(url: &str) -> bool {
        url.starts_with("/api/fitness/")
            || url.starts_with("/api/rides")
            || url.starts_with("/api/workouts")
            || url.starts_with("/api/athlete/")
            || url.starts_with("/api/routes")
    }

    fn api_cache_epoch() -> u64 {
        API_CACHE_EPOCH.with(Cell::get)
    }

    fn get_cached_api_text(url: &str) -> Option<String> {
        API_GET_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let now = js_sys::Date::now();
            let (expires_at, text) = cache.get(url).cloned()?;
            if expires_at <= now {
                cache.remove(url);
                return None;
            }
            Some(text)
        })
    }

    fn set_cached_api_text(url: &str, text: &str) {
        API_GET_CACHE.with(|cache| {
            cache.borrow_mut().insert(
                url.to_owned(),
                (js_sys::Date::now() + API_GET_CACHE_TTL_MS, text.to_owned()),
            );
        });
    }

    pub fn clear_api_get_cache() {
        API_CACHE_EPOCH.with(|epoch| epoch.set(epoch.get().wrapping_add(1)));
        API_GET_CACHE.with(|cache| cache.borrow_mut().clear());
    }

    /// Return `window.location.origin` if available.
    pub fn browser_origin() -> String {
        web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default()
    }

    /// Navigate browser to the given URL path or external OAuth location.
    pub fn navigate_to(url: &str) {
        if let Some(win) = web_sys::window() {
            let _ = win.location().assign(url);
        }
    }

    /// Copy UTF-8 text to clipboard cleanly without panicking if unsupported.
    pub async fn copy_to_clipboard(text: &str) -> Result<(), String> {
        let win = web_sys::window().ok_or_else(|| "Missing window".to_owned())?;
        let clipboard = win.navigator().clipboard();
        JsFuture::from(clipboard.write_text(text))
            .await
            .map_err(|_| "Clipboard write failed".to_owned())?;
        Ok(())
    }

    /// Trigger a browser file download from raw bytes.
    pub fn download_bytes(filename: &str, mime: &str, bytes: &[u8]) {
        let Some(win) = web_sys::window() else { return };
        let Some(doc) = win.document() else { return };
        let array = Array::new();
        let view = Uint8Array::from(bytes);
        array.push(&view);
        let opts = BlobPropertyBag::new();
        opts.set_type(mime);
        let Ok(blob) = Blob::new_with_u8_array_sequence_and_options(&array, &opts) else {
            return;
        };
        let Ok(obj_url) = Url::create_object_url_with_blob(&blob) else {
            return;
        };
        if let Ok(el) = doc.create_element("a")
            && let Ok(anchor) = el.dyn_into::<HtmlAnchorElement>()
        {
            anchor.set_href(&obj_url);
            anchor.set_download(filename);
            anchor.click();
        }
        let _ = Url::revoke_object_url(&obj_url);
    }

    async fn fetch_raw(
        url: &str,
        method: &str,
        json_body: Option<&str>,
        form_body: Option<&FormData>,
    ) -> Result<(u16, String, String), String> {
        if method != "GET" {
            clear_api_get_cache();
        }

        let win = web_sys::window().ok_or_else(|| "Browser window unavailable".to_owned())?;
        let init = RequestInit::new();
        init.set_method(method);
        init.set_credentials(RequestCredentials::SameOrigin);
        init.set_cache(RequestCache::NoStore);

        if let Some(body) = json_body {
            let headers = Headers::new().map_err(|_| "Headers error".to_owned())?;
            headers
                .set("Content-Type", "application/json")
                .map_err(|_| "Header set error".to_owned())?;
            init.set_headers(&headers);
            init.set_body(&JsValue::from_str(body));
        } else if let Some(form) = form_body {
            init.set_body(form.as_ref());
        }

        let mut fetch_error = None;
        let mut resp_val = None;
        let attempts = if method == "GET" { 2 } else { 1 };
        for attempt in 0..attempts {
            let request = Request::new_with_str_and_init(url, &init)
                .map_err(|e| format!("Failed to construct request: {e:?}"))?;
            match JsFuture::from(win.fetch_with_request(&request)).await {
                Ok(value) => {
                    resp_val = Some(value);
                    break;
                }
                Err(err) => {
                    fetch_error = Some(format!("Network error: {err:?}"));
                    if attempt + 1 < attempts {
                        continue;
                    }
                }
            }
        }
        let resp_val =
            resp_val.ok_or_else(|| fetch_error.unwrap_or_else(|| "Network error".to_owned()))?;
        let resp: Response = resp_val
            .dyn_into()
            .map_err(|_| "Invalid fetch response".to_owned())?;
        let status = resp.status();
        let status_text = resp.status_text();
        if method != "GET" && (200..300).contains(&status) {
            clear_api_get_cache();
        }
        let text_promise = resp
            .text()
            .map_err(|_| "Failed to read response text".to_owned())?;
        let text_val = JsFuture::from(text_promise)
            .await
            .map_err(|_| "Failed to decode response text".to_owned())?;
        let text = text_val.as_string().unwrap_or_default();
        Ok((status, status_text, text))
    }

    async fn request_json<T: DeserializeOwned>(
        url: &str,
        method: &str,
        json_body: Option<String>,
    ) -> Result<T, String> {
        if method == "GET"
            && cacheable_api_get(url)
            && let Some(text) = get_cached_api_text(url)
            && let Ok(parsed) = serde_json::from_str::<T>(&text)
        {
            return Ok(parsed);
        }

        let start_epoch = api_cache_epoch();
        let (status, status_text, text) =
            fetch_raw(url, method, json_body.as_deref(), None).await?;
        if !(200..300).contains(&status) {
            return Err(extract_api_error(&text, &status_text, status));
        }
        if method == "GET" && cacheable_api_get(url) && api_cache_epoch() == start_epoch {
            set_cached_api_text(url, &text);
        }
        serde_json::from_str::<T>(&text).map_err(|e| format!("Invalid JSON from {url}: {e}"))
    }

    pub async fn get_version() -> Result<VersionResponse, String> {
        request_json("/api/version", "GET", None).await
    }

    pub async fn get_me() -> Result<AuthState, String> {
        request_json("/api/auth/me", "GET", None).await
    }

    pub async fn start_google_sign_in(callback_url: &str) -> Result<String, String> {
        #[derive(Serialize)]
        struct Body<'a> {
            provider: &'a str,
            #[serde(rename = "callbackURL")]
            callback_url: &'a str,
            #[serde(rename = "errorCallbackURL")]
            error_callback_url: &'a str,
        }
        #[derive(Deserialize)]
        struct Resp {
            url: String,
        }
        let payload = serde_json::to_string(&Body {
            provider: "google",
            callback_url,
            error_callback_url: callback_url,
        })
        .map_err(|e| e.to_string())?;
        let res: Resp = request_json("/api/auth/sign-in/social", "POST", Some(payload)).await?;
        Ok(res.url)
    }

    pub async fn start_local_preview_sign_in() -> Result<(), String> {
        let _: OkResponse = request_json("/api/auth/local-preview", "POST", None).await?;
        Ok(())
    }

    pub async fn logout() -> Result<(), String> {
        let _: OkResponse = request_json("/api/auth/logout", "POST", None).await?;
        Ok(())
    }

    pub async fn get_profile() -> Result<ProfileResponse, String> {
        request_json("/api/athlete/profile", "GET", None).await
    }

    pub async fn update_profile(payload: &UpdateProfilePayload) -> Result<AthleteProfile, String> {
        #[derive(Deserialize)]
        struct Resp {
            profile: AthleteProfile,
        }
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json("/api/athlete/profile", "PUT", Some(body)).await?;
        Ok(res.profile)
    }

    pub async fn get_thresholds() -> Result<Vec<AthleteThreshold>, String> {
        let res: ThresholdsResponse = request_json("/api/athlete/thresholds", "GET", None).await?;
        Ok(res.thresholds)
    }

    pub async fn create_threshold(
        payload: &CreateThresholdPayload,
    ) -> Result<AthleteThreshold, String> {
        #[derive(Deserialize)]
        struct Resp {
            threshold: AthleteThreshold,
        }
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json("/api/athlete/thresholds", "POST", Some(body)).await?;
        Ok(res.threshold)
    }

    pub async fn delete_threshold(id: &str) -> Result<(), String> {
        let url = format!("/api/athlete/thresholds/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn list_device_tokens() -> Result<Vec<DeviceTokenRecord>, String> {
        let res: DeviceTokensResponse = request_json("/api/auth/tokens", "GET", None).await?;
        Ok(res.tokens)
    }

    pub async fn create_device_token(
        label: &str,
        scope: &str,
    ) -> Result<CreatedDeviceToken, String> {
        let payload = serde_json::json!({ "label": label, "scope": scope }).to_string();
        request_json("/api/auth/tokens", "POST", Some(payload)).await
    }

    pub async fn delete_device_token(token_hash: &str) -> Result<(), String> {
        let url = format!("/api/auth/tokens/{}", url_encode_component(token_hash));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_blocks() -> Result<Vec<TrainingBlockRecord>, String> {
        let res: TrainingBlocksResponse = request_json("/api/athlete/blocks", "GET", None).await?;
        Ok(res.blocks)
    }

    pub async fn create_block(payload: &UpsertBlockPayload) -> Result<TrainingBlockRecord, String> {
        #[derive(Deserialize)]
        struct Resp {
            block: TrainingBlockRecord,
        }
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json("/api/athlete/blocks", "POST", Some(body)).await?;
        Ok(res.block)
    }

    pub async fn get_notes() -> Result<Vec<AthleteNoteRecord>, String> {
        let res: NotesResponse = request_json("/api/athlete/notes", "GET", None).await?;
        Ok(res.notes)
    }

    pub async fn archive_note(id: &str) -> Result<(), String> {
        let url = format!("/api/athlete/notes/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_workouts() -> Result<Vec<WorkoutRecord>, String> {
        let res: WorkoutsResponse = request_json("/api/workouts", "GET", None).await?;
        Ok(res.workouts)
    }

    pub async fn get_workout(id: &str) -> Result<WorkoutRecord, String> {
        let url = format!("/api/workouts/{}", url_encode_component(id));
        let res: WorkoutResponse = request_json(&url, "GET", None).await?;
        Ok(res.workout)
    }

    pub async fn create_workout(
        spec: &AnyWorkoutSpec,
        source: Option<&str>,
    ) -> Result<CreateWorkoutResponse, String> {
        let url = if source == Some("import") {
            "/api/workouts?source=import"
        } else {
            "/api/workouts"
        };
        let body = serde_json::to_string(spec).map_err(|e| e.to_string())?;
        request_json(url, "POST", Some(body)).await
    }

    pub async fn update_workout(
        id: &str,
        spec: &AnyWorkoutSpec,
    ) -> Result<CreateWorkoutResponse, String> {
        let url = format!("/api/workouts/{}", url_encode_component(id));
        let body = serde_json::to_string(spec).map_err(|e| e.to_string())?;
        request_json(&url, "PUT", Some(body)).await
    }

    pub async fn delete_workout(id: &str) -> Result<(), String> {
        let url = format!("/api/workouts/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_flattened_workout(id: &str) -> Result<FlattenedWorkoutResponse, String> {
        let url = format!("/api/workouts/{}/flattened", url_encode_component(id));
        request_json(&url, "GET", None).await
    }

    pub async fn get_calendar(start: &str, end: &str) -> Result<CalendarResponse, String> {
        request_json(&calendar_query_url(start, end), "GET", None).await
    }

    pub async fn schedule_session(
        payload: &ScheduleSessionPayload,
    ) -> Result<ScheduleSessionResponse, String> {
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        request_json("/api/calendar/sessions", "POST", Some(body)).await
    }

    pub async fn update_calendar_session(
        id: &str,
        payload: &UpdateCalendarSessionPayload,
    ) -> Result<PlannedSessionRecord, String> {
        #[derive(Deserialize)]
        struct Resp {
            session: PlannedSessionRecord,
        }
        let url = format!("/api/calendar/sessions/{}", url_encode_component(id));
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json(&url, "PATCH", Some(body)).await?;
        Ok(res.session)
    }

    pub async fn delete_calendar_session(id: &str) -> Result<(), String> {
        let url = format!("/api/calendar/sessions/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_rides(limit: usize) -> Result<Vec<RideRecord>, String> {
        let res: RidesResponse =
            request_json(&format!("/api/rides?limit={limit}"), "GET", None).await?;
        Ok(res.rides)
    }

    pub async fn get_rides_page(
        limit: usize,
        offset: usize,
        sport: Option<&str>,
        query: Option<&str>,
    ) -> Result<RidesResponse, String> {
        let mut url = format!("/api/rides?limit={limit}&offset={offset}");
        if let Some(sport) = sport.filter(|s| !s.is_empty() && *s != "all") {
            url.push_str("&sport=");
            url.push_str(&url_encode_component(sport));
        }
        if let Some(query) = query.map(str::trim).filter(|s| !s.is_empty()) {
            url.push_str("&q=");
            url.push_str(&url_encode_component(query));
        }
        request_json(&url, "GET", None).await
    }

    pub async fn delete_ride(uuid: &str) -> Result<(), String> {
        let url = format!("/api/rides/{}", url_encode_component(uuid));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_ride_detail(uuid: &str) -> Result<RideDetailResponse, String> {
        let url = format!("/api/rides/{}", url_encode_component(uuid));
        request_json(&url, "GET", None).await
    }

    pub async fn get_ride_timeseries(
        uuid: &str,
        bucket_seconds: u32,
    ) -> Result<RideTimeseriesResponse, String> {
        let url = format!(
            "/api/rides/{}/timeseries?bucket_seconds={bucket_seconds}",
            url_encode_component(uuid)
        );
        request_json(&url, "GET", None).await
    }

    pub async fn retry_strava_upload(uuid: &str) -> Result<StravaRetryResponse, String> {
        let url = format!("/api/strava/retry/{}", url_encode_component(uuid));
        request_json(&url, "POST", None).await
    }

    pub async fn patch_ride(uuid: &str, payload: &PatchRidePayload) -> Result<RideRecord, String> {
        #[derive(Deserialize)]
        struct Resp {
            ride: RideRecord,
        }
        let url = format!("/api/rides/{}", url_encode_component(uuid));
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json(&url, "PATCH", Some(body)).await?;
        Ok(res.ride)
    }

    pub async fn upload_ride_multipart(
        summary: &RideUploadSummary,
        fit_bytes: &[u8],
    ) -> Result<UploadRideResponse, String> {
        let form = FormData::new().map_err(|_| "FormData unavailable".to_owned())?;
        let summary_json = serde_json::to_string(summary).map_err(|e| e.to_string())?;
        form.append_with_str("summary", &summary_json)
            .map_err(|_| "Failed to append summary".to_owned())?;

        let arr = Array::new();
        let u8arr = Uint8Array::from(fit_bytes);
        arr.push(&u8arr);
        let opts = BlobPropertyBag::new();
        opts.set_type("application/vnd.ant.fit");
        let blob = Blob::new_with_u8_array_sequence_and_options(&arr, &opts)
            .map_err(|_| "Failed to create FIT blob".to_owned())?;
        form.append_with_blob_and_filename("fit", &blob, &format!("{}.fit", summary.ride_uuid))
            .map_err(|_| "Failed to append fit blob".to_owned())?;

        let (status, status_text, text) =
            fetch_raw("/api/rides", "POST", None, Some(&form)).await?;
        if !(200..300).contains(&status) {
            return Err(extract_api_error(&text, &status_text, status));
        }
        serde_json::from_str::<UploadRideResponse>(&text).map_err(|e| e.to_string())
    }

    pub async fn get_fitness_overview(days: u32) -> Result<FitnessOverviewResponse, String> {
        request_json(&format!("/api/fitness/overview?days={days}"), "GET", None).await
    }

    pub async fn get_biometrics(days: u32) -> Option<BiometricsResponse> {
        request_json(&format!("/api/fitness/biometrics?days={days}"), "GET", None)
            .await
            .ok()
    }

    pub async fn save_polar_hrv(
        day: Option<&str>,
        hrv_rmssd_ms: u32,
        average_hr_bpm: Option<u8>,
        rr_count: u32,
        duration_s: u32,
    ) -> Result<(), String> {
        let mut payload = serde_json::Map::new();
        if let Some(day) = day {
            payload.insert("day".into(), Value::String(day.to_owned()));
        }
        payload.insert("hrv_rmssd_ms".into(), Value::from(hrv_rmssd_ms as f64));
        payload.insert(
            "average_hr_bpm".into(),
            average_hr_bpm.map_or(Value::Null, Value::from),
        );
        payload.insert("rr_count".into(), Value::from(rr_count));
        payload.insert("duration_s".into(), Value::from(duration_s));
        let body = Value::Object(payload).to_string();
        let _: OkResponse =
            request_json("/api/fitness/biometrics/polar", "POST", Some(body)).await?;
        Ok(())
    }

    pub async fn get_routes() -> Result<Vec<RouteRecord>, String> {
        let res: RoutesResponse = request_json("/api/routes", "GET", None).await?;
        Ok(res.routes)
    }

    pub async fn get_default_route() -> Result<RouteDetailResponse, String> {
        request_json("/api/routes/default", "GET", None).await
    }

    pub async fn get_route(id: &str) -> Result<RouteDetailResponse, String> {
        let url = format!("/api/routes/{}", url_encode_component(id));
        request_json(&url, "GET", None).await
    }

    pub async fn update_route(
        id: &str,
        payload: &UpdateRoutePayload,
    ) -> Result<RouteDetailResponse, String> {
        let url = format!("/api/routes/{}", url_encode_component(id));
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        request_json(&url, "PATCH", Some(body)).await
    }

    pub async fn duplicate_route(
        id: &str,
        payload: &DuplicateRoutePayload,
    ) -> Result<RouteDetailResponse, String> {
        let url = format!("/api/routes/{}/duplicate", url_encode_component(id));
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        request_json(&url, "POST", Some(body)).await
    }

    pub async fn set_default_route(id: &str) -> Result<(), String> {
        let url = format!("/api/routes/{}/default", url_encode_component(id));
        let _: OkResponse = request_json(&url, "POST", None).await?;
        Ok(())
    }

    pub async fn upload_gpx_route(
        gpx_xml: &str,
        name: Option<&str>,
    ) -> Result<RouteDetailResponse, String> {
        let payload = serde_json::json!({ "gpx_xml": gpx_xml, "name": name }).to_string();
        request_json("/api/routes/gpx", "POST", Some(payload)).await
    }

    pub async fn extract_route_from_ride(ride_uuid: &str) -> Result<RouteDetailResponse, String> {
        let url = format!("/api/routes/from-ride/{}", url_encode_component(ride_uuid));
        request_json(&url, "POST", None).await
    }

    pub async fn delete_route(id: &str) -> Result<(), String> {
        let url = format!("/api/routes/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_strava_status() -> StravaStatusResponse {
        request_json("/api/strava/status", "GET", None)
            .await
            .unwrap_or_default()
    }

    pub async fn get_garmin_status() -> GarminStatusResponse {
        request_json("/api/garmin/status", "GET", None)
            .await
            .unwrap_or_default()
    }

    pub async fn connect_garmin(api_key: &str) -> Result<GarminConnectResponse, String> {
        let body = serde_json::json!({ "api_key": api_key }).to_string();
        request_json("/api/garmin/connect", "POST", Some(body)).await
    }

    pub async fn sync_garmin_now(days: u32) -> Result<GarminSyncResponse, String> {
        let body = serde_json::json!({ "days": days }).to_string();
        request_json("/api/garmin/sync", "POST", Some(body)).await
    }

    pub async fn sync_garmin_range(
        start_date: &str,
        end_date: &str,
        skip_pmc_recompute: bool,
        max_activities: Option<u32>,
    ) -> Result<GarminSyncResponse, String> {
        let mut payload = serde_json::Map::new();
        payload.insert("start_date".into(), Value::String(start_date.to_owned()));
        payload.insert("end_date".into(), Value::String(end_date.to_owned()));
        payload.insert("skip_pmc_recompute".into(), Value::Bool(skip_pmc_recompute));
        if let Some(max_act) = max_activities {
            payload.insert("max_activities".into(), Value::from(max_act));
        }
        let body = Value::Object(payload).to_string();
        let (status, status_text, text) =
            fetch_raw("/api/garmin/sync", "POST", Some(&body), None).await?;
        let parsed = serde_json::from_str::<GarminSyncResponse>(&text).ok();
        if status == 429
            && let Some(ref resp) = parsed
            && resp.rate_limited
        {
            return Ok(resp.clone());
        }
        if !(200..300).contains(&status) {
            return Err(parsed
                .and_then(|p| p.error)
                .unwrap_or_else(|| extract_api_error(&text, &status_text, status)));
        }
        parsed.ok_or_else(|| "Invalid JSON from /api/garmin/sync".to_owned())
    }

    pub async fn rebuild_pmc() -> Result<RebuildPmcResponse, String> {
        request_json("/api/import/rebuild-pmc", "POST", None).await
    }

    pub async fn disconnect_garmin() -> Result<(), String> {
        let _: OkResponse = request_json("/api/garmin/disconnect", "DELETE", None).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_url_and_error_helpers_handle_special_characters_and_json() {
        assert_eq!(
            calendar_query_url("2026-04-01", "2026-04-30"),
            "/api/calendar?start=2026-04-01&end=2026-04-30"
        );
        assert_eq!(
            workout_export_fit_url("wk 1/a"),
            "/api/workouts/wk%201%2Fa/export.fit"
        );
        assert_eq!(
            extract_api_error(r#"{"error":"Unauthorized session"}"#, "Unauthorized", 401),
            "Unauthorized session"
        );
        assert_eq!(
            extract_api_error("", "Service Unavailable", 503),
            "Service Unavailable (503)"
        );
    }

    #[test]
    fn calendar_response_deserializes_worker_aliases() {
        let raw = r#"{
          "planned_sessions": [{
            "id": "ps1",
            "scheduled_date": "2026-04-12",
            "workout_id": "w1",
            "status": "planned",
            "coach_rationale": "Threshold check",
            "workout_name": "2x15 Tempo",
            "workout_sport": "cycling",
            "workout_category": "tempo",
            "workout_duration_s": 3600,
            "workout_predicted_tss": 74.5
          }],
          "completed_rides": []
        }"#;
        let parsed: CalendarResponse = serde_json::from_str(raw).unwrap_or_else(|_| unreachable!());
        assert_eq!(parsed.planned_sessions.len(), 1);
        assert_eq!(parsed.planned_sessions[0].planned_duration_s, 3600);
        assert_eq!(parsed.planned_sessions[0].predicted_tss, Some(74.5));
    }
}
