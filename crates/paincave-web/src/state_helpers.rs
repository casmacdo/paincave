//! Pure-Rust frontend routing, formatting, Garmin backfill chunking, and cadence helpers.

use chrono::{Duration, NaiveDate};

/// Top-level application route state mapped to `window.location.hash`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppRoute {
    #[default]
    Overview,
    Workouts,
    Calendar,
    Trends,
    Measurements,
    Settings,
    TrainerRide,
    TrainerRoutes,
    TrainerBridge,
}

impl AppRoute {
    /// Parse a hash fragment like `#workouts` or `#trainer/routes`.
    pub fn from_hash(raw: &str) -> Self {
        let clean = raw.trim().trim_start_matches('#').trim_start_matches('/');
        match clean {
            "" | "overview" => Self::Overview,
            "workouts" => Self::Workouts,
            "calendar" => Self::Calendar,
            "trends" => Self::Trends,
            "measurements" => Self::Measurements,
            "settings" => Self::Settings,
            "trainer" | "trainer/ride" => Self::TrainerRide,
            "trainer/routes" => Self::TrainerRoutes,
            "trainer/bridge" => Self::TrainerBridge,
            _ => Self::Overview,
        }
    }

    /// Serialize route into URL hash string.
    pub fn to_hash(&self) -> &'static str {
        match self {
            Self::Overview => "#overview",
            Self::Calendar => "#calendar",
            Self::Workouts => "#workouts",
            Self::Trends => "#trends",
            Self::Measurements => "#measurements",
            Self::Settings => "#settings",
            Self::TrainerRide => "#trainer/ride",
            Self::TrainerRoutes => "#trainer/routes",
            Self::TrainerBridge => "#trainer/bridge",
        }
    }

    /// True if currently inside the dedicated `#trainer/*` workspace.
    pub fn is_trainer(&self) -> bool {
        matches!(
            self,
            Self::TrainerRide | Self::TrainerRoutes | Self::TrainerBridge
        )
    }
}

/// Sanitize `returnTo` query parameter so open-redirects (`//evil`, `/\evil`, control chars) are blocked.
pub fn sanitize_return_to(raw: Option<&str>) -> String {
    match raw {
        Some(s)
            if s.starts_with('/')
                && !s.starts_with("//")
                && !s.starts_with("/\\")
                && !s.chars().any(char::is_control) =>
        {
            s.to_owned()
        }
        _ => "/".to_owned(),
    }
}

/// Current local calendar date (uses browser local `Date` on wasm32, `chrono::Local` natively).
pub fn local_today_naive() -> NaiveDate {
    #[cfg(target_arch = "wasm32")]
    {
        let now = js_sys::Date::new_0();
        let year = now.get_full_year() as i32;
        let month = now.get_month() + 1;
        let day = now.get_date();
        NaiveDate::from_ymd_opt(year, month, day).unwrap_or_else(|| chrono::Utc::now().date_naive())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        chrono::Local::now().date_naive()
    }
}

/// Async sleep helper for wasm32 UI tasks (deduplicated across settings & modals).
#[cfg(target_arch = "wasm32")]
pub async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        if let Some(win) = web_sys::window() {
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        } else {
            let _ = resolve.call0(&wasm_bindgen::JsValue::UNDEFINED);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// Suppress redundant SIM mode text banners (`"SIM Mode (N% difficulty)"`).
pub fn is_synthetic_sim_cue(cue: &str) -> bool {
    let trimmed = cue.trim();
    trimmed.starts_with("SIM Mode (") && trimmed.ends_with(" difficulty)")
}

/// Live cadence guidance badge text + state relative to step target RPM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CadenceFeedback {
    OnTarget,
    SpinUp(u16),
    Ease(u16),
}

/// Evaluate live cadence against `[target - 5 .. target + 5]`.
pub fn evaluate_cadence_feedback(actual_rpm: u16, target_rpm: u16) -> CadenceFeedback {
    let diff = i32::from(actual_rpm) - i32::from(target_rpm);
    if diff.abs() <= 5 {
        CadenceFeedback::OnTarget
    } else if diff < 0 {
        CadenceFeedback::SpinUp((-diff) as u16)
    } else {
        CadenceFeedback::Ease(diff as u16)
    }
}

/// Format seconds as `MM:SS` or `H:MM:SS`.
pub fn format_duration_clock(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub const KG_TO_LB: f64 = 2.2046226218;
pub const KM_TO_MI: f64 = 0.6213711922;

pub fn is_imperial(units: &str) -> bool {
    units.trim().eq_ignore_ascii_case("imperial")
}

pub fn kg_to_display_weight(weight_kg: f64, units: &str) -> f64 {
    if is_imperial(units) {
        weight_kg * KG_TO_LB
    } else {
        weight_kg
    }
}

pub fn display_weight_to_kg(weight: f64, units: &str) -> f64 {
    if is_imperial(units) {
        weight / KG_TO_LB
    } else {
        weight
    }
}

pub fn pace_s_per_km_to_display(pace_s_per_km: f64, units: &str) -> f64 {
    if is_imperial(units) {
        pace_s_per_km / KM_TO_MI
    } else {
        pace_s_per_km
    }
}

pub fn pace_s_per_display_to_km(pace: f64, units: &str) -> f64 {
    if is_imperial(units) {
        pace * KM_TO_MI
    } else {
        pace
    }
}

pub fn format_pace_for_units(sec_per_km: f64, units: &str) -> String {
    let sec = if is_imperial(units) {
        sec_per_km / KM_TO_MI
    } else {
        sec_per_km
    };
    if !sec.is_finite() || sec <= 0.0 {
        return "--".to_owned();
    }
    let rounded = sec.round() as u32;
    if is_imperial(units) {
        format!("{}:{:02}/mi", rounded / 60, rounded % 60)
    } else {
        format!("{}:{:02}/km", rounded / 60, rounded % 60)
    }
}

/// Format pace in seconds/km as `M:SS/km`.
pub fn format_pace_per_km(sec_per_km: f64) -> String {
    if !sec_per_km.is_finite() || sec_per_km <= 0.0 {
        return "--".to_owned();
    }
    let rounded = sec_per_km.round() as u32;
    format!("{}:{:02}/km", rounded / 60, rounded % 60)
}

/// Split `[start .. end]` into 7-day chunks for rate-limit-safe Garmin history imports.
pub fn build_date_chunks(start_day: &str, end_day: &str, chunk_days: i64) -> Vec<(String, String)> {
    let Ok(start) = NaiveDate::parse_from_str(start_day, "%Y-%m-%d") else {
        return Vec::new();
    };
    let Ok(end) = NaiveDate::parse_from_str(end_day, "%Y-%m-%d") else {
        return Vec::new();
    };
    if start > end {
        return Vec::new();
    }
    let span = chunk_days.max(1);
    let mut chunks = Vec::new();
    let mut cur = start;
    while cur <= end {
        let next_end = (cur + Duration::days(span - 1)).min(end);
        chunks.push((
            cur.format("%Y-%m-%d").to_string(),
            next_end.format("%Y-%m-%d").to_string(),
        ));
        cur = next_end + Duration::days(1);
    }
    chunks
}

/// Compute exponential backoff delay matching legacy `BridgeClient`.
pub fn bridge_reconnect_delay_ms(attempt: u32) -> u32 {
    let shift = attempt.min(4);
    (500u32.saturating_mul(1u32 << shift)).min(10_000)
}

/// Version update tracker: only triggers reload once the workout clock is `"idle"`.
#[derive(Debug, Clone, Default)]
pub struct UpdateTracker {
    pub initial_sha: Option<String>,
    pub pending_reload_sha: Option<String>,
}

impl UpdateTracker {
    /// Observe a `/api/version` SHA and return `true` when safe to reload immediately.
    pub fn observe_sha(&mut self, build_sha: &str, is_idle: bool) -> bool {
        if build_sha.is_empty() {
            return false;
        }
        match &self.initial_sha {
            None => {
                self.initial_sha = Some(build_sha.to_owned());
                false
            }
            Some(init) if init != build_sha => {
                self.pending_reload_sha = Some(build_sha.to_owned());
                is_idle
            }
            Some(_) => false,
        }
    }

    /// Check whether a pending reload can execute now that workout became idle.
    pub fn poll_idle_reload(&self, is_idle: bool) -> bool {
        is_idle && self.pending_reload_sha.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imperial_weight_and_pace_convert_both_ways() {
        let weight_lb = kg_to_display_weight(72.0, "imperial");
        assert!((weight_lb - 158.7).abs() < 0.1);
        assert!((display_weight_to_kg(weight_lb, "imperial") - 72.0).abs() < 0.01);

        let pace_per_mile = pace_s_per_km_to_display(300.0, "imperial");
        assert!((pace_per_mile - 482.803).abs() < 0.01);
        assert!((pace_s_per_display_to_km(pace_per_mile, "imperial") - 300.0).abs() < 0.01);
        assert_eq!(format_pace_for_units(300.0, "imperial"), "8:03/mi");
        assert_eq!(format_pace_for_units(300.0, "metric"), "5:00/km");
    }

    #[test]
    fn routes_and_chunks_and_update_tracker_work() {
        assert_eq!(AppRoute::from_hash(""), AppRoute::Overview);
        assert_eq!(AppRoute::from_hash("#overview"), AppRoute::Overview);
        assert_eq!(AppRoute::from_hash("#measurements"), AppRoute::Measurements);
        assert_eq!(
            AppRoute::from_hash("#trainer/routes"),
            AppRoute::TrainerRoutes
        );
        assert!(AppRoute::TrainerRide.is_trainer());
        assert!(!AppRoute::Trends.is_trainer());

        assert_eq!(
            sanitize_return_to(Some("/oauth/authorize?a=1")),
            "/oauth/authorize?a=1"
        );
        assert_eq!(sanitize_return_to(Some("//evil.test")), "/");
        assert_eq!(sanitize_return_to(Some("/\\evil.test")), "/");
        assert_eq!(sanitize_return_to(Some("/ok\nheader")), "/");

        assert!(is_synthetic_sim_cue("SIM Mode (75% difficulty)"));
        assert!(!is_synthetic_sim_cue("Hold 95 rpm"));

        assert_eq!(evaluate_cadence_feedback(90, 90), CadenceFeedback::OnTarget);
        assert_eq!(
            evaluate_cadence_feedback(78, 90),
            CadenceFeedback::SpinUp(12)
        );
        assert_eq!(
            evaluate_cadence_feedback(102, 90),
            CadenceFeedback::Ease(12)
        );

        let chunks = build_date_chunks("2026-01-01", "2026-01-15", 7);
        assert_eq!(chunks.len(), 3);
        assert_eq!(
            chunks[0],
            ("2026-01-01".to_owned(), "2026-01-07".to_owned())
        );
        assert_eq!(
            chunks[2],
            ("2026-01-15".to_owned(), "2026-01-15".to_owned())
        );

        let mut tr = UpdateTracker::default();
        assert!(!tr.observe_sha("sha1", true));
        assert!(!tr.observe_sha("sha2", false));
        assert!(tr.poll_idle_reload(true));
    }
}
