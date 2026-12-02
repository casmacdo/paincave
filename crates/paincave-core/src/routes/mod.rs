pub mod gpx;

pub use gpx::{
    AnalyzedRoute, BuiltInRoutePreset, analyze_route_points, built_in_route_presets,
    extract_route_from_samples, get_built_in_route_preset, haversine_meters,
    mont_royal_circuit_preset, parse_gpx_route, trim_route_points,
};
