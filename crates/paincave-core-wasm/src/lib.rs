use js_sys::Uint8Array;
use paincave_core::fit::{parse_fit_records, unwrap_fit_zip_bytes_checked};
use paincave_core::physiology::{
    RunningMetricsOptions, RunningThresholds, compute_ride_metrics, compute_running_metrics,
};
use paincave_core::routes::parse_gpx_route;
use paincave_core::workout::{AnyWorkoutSpec, flatten_run_workout_with_lthr, flatten_workout};
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FitThresholdsJson {
    ftp_watts: Option<u16>,
    lthr_bpm: Option<u16>,
    hrmax_bpm: Option<u16>,
    hrrest_bpm: Option<u16>,
    weight_kg: Option<f64>,
    threshold_pace_s_per_km: Option<f64>,
}

fn positive_f64(value: Option<f64>, fallback: f64) -> f64 {
    value
        .filter(|&v| v.is_finite() && v > 0.0)
        .unwrap_or(fallback)
}

fn parse_fit_and_compute_summary_impl(
    bytes: &[u8],
    thresholds_json: &str,
) -> Result<String, String> {
    let thresholds: FitThresholdsJson = serde_json::from_str(thresholds_json)
        .map_err(|e| format!("Invalid thresholds JSON: {e}"))?;
    let fit_bytes =
        unwrap_fit_zip_bytes_checked(bytes).map_err(|e| format!("Invalid FIT archive: {e}"))?;
    let parsed =
        parse_fit_records(&fit_bytes).map_err(|e| format!("Failed to parse FIT records: {e}"))?;

    match parsed.sport {
        paincave_core::fit::NormalizedFitSport::Running => {
            let running_thresholds = RunningThresholds {
                threshold_pace_s_per_km: Some(positive_f64(
                    thresholds.threshold_pace_s_per_km,
                    270.0,
                )),
                lthr_bpm: thresholds.lthr_bpm,
                hrmax_bpm: thresholds.hrmax_bpm,
                hrrest_bpm: thresholds.hrrest_bpm,
            };
            let metrics = compute_running_metrics(
                &parsed.samples,
                &running_thresholds,
                &RunningMetricsOptions::default(),
            );
            serde_json::to_string(&metrics)
                .map_err(|e| format!("Failed to serialize running summary: {e}"))
        }
        _ => {
            let ftp_watts = thresholds.ftp_watts.filter(|&ftp| ftp > 0).unwrap_or(250);
            let metrics = compute_ride_metrics(
                &parsed.samples,
                ftp_watts,
                thresholds.lthr_bpm,
                thresholds.hrmax_bpm,
                thresholds.weight_kg,
                None,
            );
            serde_json::to_string(&metrics)
                .map_err(|e| format!("Failed to serialize cycling summary: {e}"))
        }
    }
}

#[wasm_bindgen(js_name = parseFitAndComputeSummary)]
pub fn parse_fit_and_compute_summary(
    bytes: Uint8Array,
    thresholds_json: &str,
) -> Result<String, JsValue> {
    let bytes = bytes.to_vec();
    parse_fit_and_compute_summary_impl(&bytes, thresholds_json)
        .map_err(|error| JsValue::from_str(&error))
}

#[wasm_bindgen(js_name = parseGpxRoute)]
pub fn parse_gpx_route_export(xml: &str, fallback_name: &str) -> Result<String, JsValue> {
    let route = parse_gpx_route(xml, fallback_name).map_err(|error| JsValue::from_str(&error))?;
    serde_json::to_string(&route)
        .map_err(|error| JsValue::from_str(&format!("Failed to serialize GPX route: {error}")))
}

fn validate_and_flatten_workout_impl(spec_json: &str, ftp_watts: f64) -> Result<String, String> {
    if !ftp_watts.is_finite() || ftp_watts < 1.0 || ftp_watts > 2500.0 || ftp_watts.fract() != 0.0 {
        return Err("ftpWatts must be an integer between 1 and 2500".to_string());
    }
    let ftp_watts = ftp_watts as u16;
    let mut workout: AnyWorkoutSpec =
        serde_json::from_str(spec_json).map_err(|e| format!("Invalid workout JSON: {e}"))?;
    workout
        .validate()
        .map_err(|e| format!("Invalid workout: {e}"))?;

    match workout {
        AnyWorkoutSpec::Cycling(spec) => flatten_workout(&spec, ftp_watts).and_then(|steps| {
            serde_json::to_string(&steps)
                .map_err(|e| format!("Failed to serialize flattened workout: {e}"))
        }),
        AnyWorkoutSpec::Running(spec) => flatten_run_workout_with_lthr(&spec, 270.0, None)
            .and_then(|steps| {
                serde_json::to_string(&steps)
                    .map_err(|e| format!("Failed to serialize flattened running workout: {e}"))
            }),
        AnyWorkoutSpec::Strength(_) => serde_json::to_string(&Vec::<String>::new())
            .map_err(|e| format!("Failed to serialize flattened strength workout: {e}")),
    }
}

#[wasm_bindgen(js_name = validateAndFlattenWorkout)]
pub fn validate_and_flatten_workout(spec_json: &str, ftp_watts: f64) -> Result<String, JsValue> {
    validate_and_flatten_workout_impl(spec_json, ftp_watts)
        .map_err(|error| JsValue::from_str(&error))
}

#[cfg(test)]
mod tests {
    use super::validate_and_flatten_workout_impl;
    #[test]
    fn cycling_workout_flattens_to_golden_steps() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../crates/paincave-core/fixtures/golden-ride.json"
        ))
        .unwrap_or_else(|error| panic!("invalid golden ride fixture: {error}"));
        let spec = fixture["workout_spec"].to_string();
        let json = validate_and_flatten_workout_impl(&spec, 260.0)
            .unwrap_or_else(|error| panic!("flatten failed: {error}"));
        let actual: serde_json::Value =
            serde_json::from_str(&json).unwrap_or_else(|error| panic!("invalid JSON: {error}"));
        assert_eq!(actual, fixture["planned_steps"]);
    }

    #[test]
    fn invalid_workout_errors_instead_of_panicking() {
        assert!(validate_and_flatten_workout_impl("{}", 260.0).is_err());
        assert!(validate_and_flatten_workout_impl("{\"sport\":\"cycling\"}", 0.0).is_err());
    }
}
