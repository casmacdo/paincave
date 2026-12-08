use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Map, Value};

use paincave_core::{
    AnalyzedRoute, AnyWorkoutSpec, AthleteThresholds, BridgeCommand, BridgeEvent,
    BuiltInRoutePreset, CriticalPowerEstimate, DailyPmcPoint, DailyTssInput, FlattenedRunStep,
    GuardrailResult, HrZoneSeconds, MmpPoint, MultiSportGuardrailContext,
    MultiSportGuardrailResult, PowerZoneSeconds, PredictedMultiSportLoad, QualityFlags,
    RideMetricsResult, RideUploadSummary, RoutePayload, RunGuardrailContext, RunGuardrailResult,
    RunWorkoutSpec, RunningMetricsResult, RunningThresholds, StrengthGuardrailContext,
    StrengthGuardrailResult, StrengthWorkoutSpec, TelemetrySample, WorkoutLoadPrediction,
    WorkoutSpec,
    schemars::JsonSchema,
    ts_rs::{Config, TS},
};

pub fn run() -> Result<i32> {
    let root = super::repo_root()?;
    let generated = root.join("packages/contracts/generated");
    let types_dir = generated.join("types");
    let schemas_dir = generated.join("schemas");

    if generated.exists() {
        fs::remove_dir_all(&generated).context("failed to remove generated contracts directory")?;
    }
    fs::create_dir_all(&types_dir).context("failed to create generated types directory")?;
    fs::create_dir_all(&schemas_dir).context("failed to create generated schemas directory")?;

    let ts_config = Config::new()
        .with_out_dir(&types_dir)
        .with_large_int("number");
    export_type::<AnalyzedRoute>(&ts_config)?;
    export_type::<AnyWorkoutSpec>(&ts_config)?;
    export_type::<AthleteThresholds>(&ts_config)?;
    export_type::<BridgeCommand>(&ts_config)?;
    export_type::<BridgeEvent>(&ts_config)?;
    export_type::<BuiltInRoutePreset>(&ts_config)?;
    export_type::<CriticalPowerEstimate>(&ts_config)?;
    export_type::<DailyPmcPoint>(&ts_config)?;
    export_type::<DailyTssInput>(&ts_config)?;
    export_type::<FlattenedRunStep>(&ts_config)?;
    export_type::<GuardrailResult>(&ts_config)?;
    export_type::<HrZoneSeconds>(&ts_config)?;
    export_type::<MmpPoint>(&ts_config)?;
    export_type::<MultiSportGuardrailContext>(&ts_config)?;
    export_type::<MultiSportGuardrailResult>(&ts_config)?;
    export_type::<PowerZoneSeconds>(&ts_config)?;
    export_type::<PredictedMultiSportLoad>(&ts_config)?;
    export_type::<QualityFlags>(&ts_config)?;
    export_type::<RideMetricsResult>(&ts_config)?;
    export_type::<RideUploadSummary>(&ts_config)?;
    export_type::<RoutePayload>(&ts_config)?;
    export_type::<RunGuardrailContext>(&ts_config)?;
    export_type::<RunGuardrailResult>(&ts_config)?;
    export_type::<RunWorkoutSpec>(&ts_config)?;
    export_type::<RunningMetricsResult>(&ts_config)?;
    export_type::<RunningThresholds>(&ts_config)?;
    export_type::<StrengthGuardrailContext>(&ts_config)?;
    export_type::<StrengthGuardrailResult>(&ts_config)?;
    export_type::<StrengthWorkoutSpec>(&ts_config)?;
    export_type::<TelemetrySample>(&ts_config)?;
    export_type::<WorkoutLoadPrediction>(&ts_config)?;
    export_type::<WorkoutSpec>(&ts_config)?;

    write_types_index(&types_dir, &generated.join("index.ts"))?;

    write_schema::<WorkoutSpec>(&schemas_dir, "cycling-workout.schema.json")?;
    write_schema::<RunWorkoutSpec>(&schemas_dir, "running-workout.schema.json")?;
    write_schema::<StrengthWorkoutSpec>(&schemas_dir, "strength-workout.schema.json")?;
    write_schema::<RunGuardrailContext>(&schemas_dir, "run-guardrail-context.schema.json")?;
    write_schema::<StrengthGuardrailContext>(
        &schemas_dir,
        "strength-guardrail-context.schema.json",
    )?;
    write_schema::<MultiSportGuardrailContext>(
        &schemas_dir,
        "multi-sport-guardrail-context.schema.json",
    )?;

    Ok(0)
}

fn export_type<T: TS + 'static>(config: &Config) -> Result<()> {
    T::export_all(config).context("failed to export TypeScript contract")
}

fn write_types_index(types_dir: &Path, root_index: &Path) -> Result<()> {
    let mut names = Vec::<String>::new();
    for entry in fs::read_dir(types_dir).context("failed to list generated TypeScript types")? {
        let entry = entry.context("failed to read generated TypeScript entry")?;
        let path = entry.path();
        if path.is_file()
            && path.extension().and_then(|ext| ext.to_str()) == Some("ts")
            && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
            && stem != "index"
        {
            names.push(stem.to_string());
        }
    }
    names.sort();
    names.dedup();

    let mut types_index = String::new();
    for name in names {
        types_index.push_str(&format!("export * from \"./{name}\";\n"));
    }
    fs::write(types_dir.join("index.ts"), types_index)
        .context("failed to write generated types index")?;
    fs::write(root_index, "export * from \"./types/index\";\n")
        .context("failed to write generated contracts index")?;
    Ok(())
}

fn write_schema<T: JsonSchema>(schemas_dir: &Path, filename: &str) -> Result<()> {
    let root_schema = paincave_core::schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<T>();
    let mut value =
        serde_json::to_value(root_schema).context("failed to serialize generated JSON Schema")?;
    sort_json_keys(&mut value);

    let mut json =
        serde_json::to_string_pretty(&value).context("failed to format generated JSON Schema")?;
    json.push('\n');
    fs::write(schemas_dir.join(filename), json).context("failed to write generated JSON Schema")?;
    Ok(())
}

fn sort_json_keys(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let mut entries = map
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect::<Vec<(String, Value)>>();
            entries.sort_by(|left, right| left.0.cmp(&right.0));

            let mut sorted = Map::new();
            for (key, mut child) in entries {
                sort_json_keys(&mut child);
                sorted.insert(key, child);
            }
            *map = sorted;
        }
        Value::Array(items) => {
            for item in items {
                sort_json_keys(item);
            }
        }
        _ => {}
    }
}
