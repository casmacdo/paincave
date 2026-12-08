//! Pure-Rust geometry, color mapping, and SVG path builders for all PainCave charts.

use paincave_core::protocol::{
    FlattenedStep, HrZoneSeconds, OPEN_ENDED_STEP_DURATION_S, PowerZoneSeconds, RoutePoint,
    WorkoutStepMode,
};
use paincave_core::routes::haversine_meters;
use serde::Deserialize;

use crate::api::RideTimeseriesPoint;
use crate::i18n::{Locale, tr};

/// Power zone color and label derived from watts / FTP ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneStyle {
    pub zone_label: &'static str,
    pub fill_hex: &'static str,
}

/// Classify an intensity ratio into Z1..Z7 colors matching PainCave's refined palette.
pub fn classify_power_zone(ftp_ratio: f64, mode: WorkoutStepMode) -> ZoneStyle {
    if mode != WorkoutStepMode::Erg {
        return ZoneStyle {
            zone_label: if mode == WorkoutStepMode::Slope {
                "Slope"
            } else {
                "Free"
            },
            fill_hex: "#6e4499",
        };
    }
    if ftp_ratio < 0.55 {
        ZoneStyle {
            zone_label: "Z1",
            fill_hex: "#8b857a",
        }
    } else if ftp_ratio <= 0.75 {
        ZoneStyle {
            zone_label: "Z2",
            fill_hex: "#2e7d9b",
        }
    } else if ftp_ratio <= 0.90 {
        ZoneStyle {
            zone_label: "Z3",
            fill_hex: "#2d8a5e",
        }
    } else if ftp_ratio <= 1.05 {
        ZoneStyle {
            zone_label: "Z4",
            fill_hex: "#c9820a",
        }
    } else if ftp_ratio <= 1.20 {
        ZoneStyle {
            zone_label: "Z5",
            fill_hex: "#d4502a",
        }
    } else if ftp_ratio <= 1.50 {
        ZoneStyle {
            zone_label: "Z6",
            fill_hex: "#b83232",
        }
    } else {
        ZoneStyle {
            zone_label: "Z7",
            fill_hex: "#6e4499",
        }
    }
}

/// Positioned `<polygon>` geometry for one flattened workout step inside an SVG viewBox.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkoutStepPolygon {
    pub step_index: usize,
    pub label: String,
    pub start_s: u32,
    pub end_s: u32,
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub points_attr: String,
    pub top_line_attr: String,
    pub fill_hex: &'static str,
    pub zone_label: &'static str,
    pub watts_start: Option<u16>,
    pub watts_end: Option<u16>,
    pub ftp_pct: Option<u32>,
    pub grade_pct: Option<f64>,
    pub cadence_rpm: Option<u16>,
    pub text_cue: Option<String>,
    pub mode_label: &'static str,
}

/// Shared max-wattage scale used by `LiveWorkoutChart` and `build_workout_profile_polygons`.
pub fn workout_profile_max_watts(steps: &[FlattenedStep], ftp_watts: u16) -> f64 {
    let ftp_f = f64::from(ftp_watts.max(50));
    steps
        .iter()
        .filter_map(|s| s.watts_start.max(s.watts_end))
        .map(f64::from)
        .fold(ftp_f * 1.15, f64::max)
        .max(100.0)
}

/// Y coordinate of the 100% FTP horizontal reference line inside `LiveWorkoutChart`.
pub fn workout_profile_ftp_y(steps: &[FlattenedStep], ftp_watts: u16, height: f64) -> f64 {
    let max_watts = workout_profile_max_watts(steps, ftp_watts);
    workout_profile_ftp_y_with_max(ftp_watts, height, max_watts)
}

/// Y coordinate of the 100% FTP horizontal reference line for a unified `max_watts` ceiling.
pub fn workout_profile_ftp_y_with_max(ftp_watts: u16, height: f64, max_watts: f64) -> f64 {
    let ftp_f = f64::from(ftp_watts.max(50));
    let denom = max_watts.max(100.0);
    height - (ftp_f / denom) * (height - 16.0) - 6.0
}

/// Build SVG polygons (`800 × height`) for structured workout visualization & hover inspection.
pub fn build_workout_profile_polygons(
    steps: &[FlattenedStep],
    ftp_watts: u16,
    height: f64,
) -> (f64, Vec<WorkoutStepPolygon>) {
    let max_watts = workout_profile_max_watts(steps, ftp_watts);
    build_workout_profile_polygons_with_max(steps, ftp_watts, height, max_watts)
}

/// Build SVG polygons (`800 × height`) using an explicit Y-axis ceiling `max_watts`.
pub fn build_workout_profile_polygons_with_max(
    steps: &[FlattenedStep],
    ftp_watts: u16,
    height: f64,
    max_watts: f64,
) -> (f64, Vec<WorkoutStepPolygon>) {
    let finite_steps: Vec<&FlattenedStep> = steps
        .iter()
        .filter(|s| s.duration_s != OPEN_ENDED_STEP_DURATION_S && s.duration_s > 0)
        .collect();
    if finite_steps.is_empty() {
        return (0.0, Vec::new());
    }
    let width = 800.0_f64;
    let total_s: u32 = finite_steps
        .iter()
        .fold(0_u32, |acc, s| acc.saturating_add(s.duration_s))
        .max(1);
    let ftp_f = f64::from(ftp_watts.max(50));
    let max_watts = max_watts.max(100.0);
    let base_y = height - 6.0;

    let mut out = Vec::with_capacity(finite_steps.len());
    for step in finite_steps {
        let x0 = (f64::from(step.start_offset_s) / f64::from(total_s)) * width;
        let x1 = (f64::from(step.start_offset_s.saturating_add(step.duration_s))
            / f64::from(total_s))
            * width;
        let w0 = step.watts_start.map(f64::from).unwrap_or(ftp_f * 0.65);
        let w1 = step.watts_end.map(f64::from).unwrap_or(w0);
        let avg_ratio = ((w0 + w1) * 0.5) / ftp_f;
        let y0 = height - (w0 / max_watts) * (height - 16.0) - 6.0;
        let y1 = height - (w1 / max_watts) * (height - 16.0) - 6.0;
        let style = classify_power_zone(avg_ratio, step.mode);
        let points_attr =
            format!("{x0:.1},{base_y:.1} {x0:.1},{y0:.1} {x1:.1},{y1:.1} {x1:.1},{base_y:.1}");
        let top_line_attr = format!("M{x0:.1},{y0:.1} L{x1:.1},{y1:.1}");
        let mode_label = match step.mode {
            WorkoutStepMode::Erg => "ERG",
            WorkoutStepMode::Slope => "Slope",
            WorkoutStepMode::Resistance => "Resistance",
        };
        let ftp_pct = if step.mode == WorkoutStepMode::Erg {
            Some((avg_ratio * 100.0).round() as u32)
        } else {
            None
        };

        out.push(WorkoutStepPolygon {
            step_index: step.step_index,
            label: step.label.clone(),
            start_s: step.start_offset_s,
            end_s: step.start_offset_s.saturating_add(step.duration_s),
            x0,
            x1,
            y0,
            y1,
            points_attr,
            top_line_attr,
            fill_hex: style.fill_hex,
            zone_label: style.zone_label,
            watts_start: step.watts_start,
            watts_end: step.watts_end,
            ftp_pct,
            grade_pct: step.grade_pct,
            cadence_rpm: step.cadence_rpm,
            text_cue: step.text_cue.clone(),
            mode_label,
        });
    }

    (f64::from(total_s), out)
}

/// Input PMC data point deserialized from `/api/fitness/overview`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PmcInputPoint {
    pub day: String,
    pub total_tss: f64,
    pub ctl: f64,
    pub atl: f64,
    pub tsb: f64,
}

/// SVG polyline paths for PMC (`CTL`, `ATL`, `TSB`) + zero baseline Y.
#[derive(Debug, Clone, PartialEq)]
pub struct PmcSvgGeometry {
    pub ctl_path: String,
    pub atl_path: String,
    pub tsb_path: String,
    pub zero_y: f64,
    pub max_val: f64,
    pub span: f64,
    pub coords: Vec<(f64, String, f64, f64, f64)>,
}

/// Build SVG paths inside `760 × 210` bounds.
pub fn build_pmc_svg(points: &[PmcInputPoint]) -> PmcSvgGeometry {
    let w = 760.0_f64;
    let h = 210.0_f64;
    let pad_l = 36.0;
    let pad_r = 12.0;
    let pad_t = 14.0;
    let pad_b = 20.0;
    let plot_w = w - pad_l - pad_r;
    let plot_h = h - pad_t - pad_b;

    let mut min_v = 0.0_f64;
    let mut max_v = 20.0_f64;
    for p in points {
        min_v = min_v.min(p.tsb).min(p.ctl).min(p.atl);
        max_v = max_v.max(p.ctl).max(p.atl).max(p.tsb);
    }
    let span = (max_v - min_v).max(10.0);
    let y_of = |v: f64| -> f64 { pad_t + ((max_v - v) / span) * plot_h };
    let zero_y = y_of(0.0);

    let mut ctl_path = String::new();
    let mut atl_path = String::new();
    let mut tsb_path = String::new();
    let mut coords = Vec::with_capacity(points.len());
    let n = points.len().max(1);

    for (i, p) in points.iter().enumerate() {
        let x = if n == 1 {
            pad_l + plot_w * 0.5
        } else {
            pad_l + (i as f64 / (n - 1) as f64) * plot_w
        };
        let prefix = if i == 0 { "M" } else { "L" };
        ctl_path.push_str(&format!("{prefix}{x:.1},{:.1} ", y_of(p.ctl)));
        atl_path.push_str(&format!("{prefix}{x:.1},{:.1} ", y_of(p.atl)));
        tsb_path.push_str(&format!("{prefix}{x:.1},{:.1} ", y_of(p.tsb)));
        coords.push((x, p.day.clone(), p.ctl, p.atl, p.tsb));
    }

    PmcSvgGeometry {
        ctl_path,
        atl_path,
        tsb_path,
        zero_y,
        max_val: max_v,
        span,
        coords,
    }
}

/// MMP curve input point (`duration_s`, `watts`, `w_per_kg`).
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct MmpInputPoint {
    pub duration_s: u32,
    pub watts: u16,
    pub w_per_kg: Option<f64>,
}

/// Log-X SVG polyline path for MMP curve inside `560 × 200`.
pub fn build_mmp_svg_path(
    points: &[MmpInputPoint],
    max_watts: f64,
) -> Vec<(f64, f64, MmpInputPoint)> {
    let w = 560.0_f64;
    let h = 200.0_f64;
    let pad_l = 38.0;
    let pad_r = 16.0;
    let pad_t = 14.0;
    let pad_b = 22.0;
    let min_log = 5.0_f64.ln();
    let max_log = 3600.0_f64.ln();
    let y_max = max_watts.max(100.0);

    points
        .iter()
        .map(|p| {
            let lx = (f64::from(p.duration_s.max(5)).ln() - min_log) / (max_log - min_log);
            let x = pad_l + lx.clamp(0.0, 1.0) * (w - pad_l - pad_r);
            let y =
                pad_t + (1.0 - (f64::from(p.watts) / y_max).clamp(0.0, 1.0)) * (h - pad_t - pad_b);
            (x, y, p.clone())
        })
        .collect()
}

/// Color tier for road grade % in Route Elevation SVG.
pub fn grade_color_hex(grade_pct: f64) -> &'static str {
    if grade_pct < -2.0 {
        "#2c6478"
    } else if grade_pct < 2.0 {
        "#387556"
    } else if grade_pct < 5.0 {
        "#8f5f14"
    } else if grade_pct < 8.0 {
        "#b3542d"
    } else {
        "#a63d3d"
    }
}

/// Sample along a route connecting cumulative distance, elevation, grade, profile SVG, and 2D GPS coords.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteProfileSample {
    pub dist_m: f64,
    pub elev_m: f64,
    pub grade_pct: f64,
    pub prof_x: f64,
    pub prof_y: f64,
    pub map_x: f64,
    pub map_y: f64,
}

/// Precomputed route elevation & GPS map SVG primitives (`640×150` profile + `210×150` GPS).
#[derive(Debug, Clone, PartialEq)]
pub struct RouteSvgData {
    pub profile_strips: Vec<(String, &'static str)>,
    pub gps_polyline: String,
    pub total_distance_m: f64,
    pub min_elev_m: f64,
    pub max_elev_m: f64,
    pub rider_profile_pos: Option<(f64, f64)>,
    pub rider_map_pos: Option<(f64, f64)>,
    pub samples: Vec<RouteProfileSample>,
}

/// Project `RoutePoint` slices into elevation polygon strips and equirectangular GPS trace.
pub fn build_route_svg_data(
    points: &[RoutePoint],
    rider_distance_m: Option<f64>,
    prof_w: f64,
    prof_h: f64,
    map_w: f64,
    map_h: f64,
) -> RouteSvgData {
    if points.len() < 2 {
        return RouteSvgData {
            profile_strips: Vec::new(),
            gps_polyline: String::new(),
            total_distance_m: 0.0,
            min_elev_m: 0.0,
            max_elev_m: 0.0,
            rider_profile_pos: None,
            rider_map_pos: None,
            samples: Vec::new(),
        };
    }

    let mut cum_dist = vec![0.0_f64; points.len()];
    for i in 1..points.len() {
        cum_dist[i] = cum_dist[i - 1] + haversine_meters(&points[i - 1], &points[i]);
    }
    let total_dist = cum_dist[points.len() - 1].max(1.0);
    let min_e = points
        .iter()
        .map(|p| p.elevation_m)
        .fold(f64::INFINITY, f64::min);
    let max_e = points
        .iter()
        .map(|p| p.elevation_m)
        .fold(f64::NEG_INFINITY, f64::max);
    let e_span = (max_e - min_e).max(20.0);

    let px_x = |d: f64| -> f64 { (d / total_dist) * (prof_w - 20.0) + 10.0 };
    let px_y = |e: f64| -> f64 { prof_h - 14.0 - ((e - min_e) / e_span) * (prof_h - 28.0) };

    // Equirectangular GPS trace projection
    let mean_lat = points.iter().map(|p| p.lat_deg).sum::<f64>() / (points.len() as f64);
    let cos_lat = mean_lat.to_radians().cos().abs().max(0.1);
    let min_lon = points
        .iter()
        .map(|p| p.lon_deg)
        .fold(f64::INFINITY, f64::min);
    let max_lon = points
        .iter()
        .map(|p| p.lon_deg)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_lat = points
        .iter()
        .map(|p| p.lat_deg)
        .fold(f64::INFINITY, f64::min);
    let max_lat = points
        .iter()
        .map(|p| p.lat_deg)
        .fold(f64::NEG_INFINITY, f64::max);
    let span_x = ((max_lon - min_lon) * cos_lat).max(1e-5);
    let span_y = (max_lat - min_lat).max(1e-5);
    let scale = ((map_w - 20.0) / span_x).min((map_h - 20.0) / span_y);
    let off_x = (map_w - span_x * scale) * 0.5;
    let off_y = (map_h - span_y * scale) * 0.5;

    let map_xy = |lat: f64, lon: f64| -> (f64, f64) {
        let x = off_x + (lon - min_lon) * cos_lat * scale;
        let y = map_h - (off_y + (lat - min_lat) * scale);
        (x, y)
    };

    let mut strips = Vec::with_capacity(points.len() - 1);
    let mut samples = Vec::with_capacity(points.len());
    for i in 0..points.len() {
        let grade = if i == 0 {
            let seg_d = (cum_dist[1] - cum_dist[0]).max(1.0);
            ((points[1].elevation_m - points[0].elevation_m) / seg_d) * 100.0
        } else {
            let seg_d = (cum_dist[i] - cum_dist[i - 1]).max(1.0);
            ((points[i].elevation_m - points[i - 1].elevation_m) / seg_d) * 100.0
        };
        let (mx, my) = map_xy(points[i].lat_deg, points[i].lon_deg);
        samples.push(RouteProfileSample {
            dist_m: cum_dist[i],
            elev_m: points[i].elevation_m,
            grade_pct: grade,
            prof_x: px_x(cum_dist[i]),
            prof_y: px_y(points[i].elevation_m),
            map_x: mx,
            map_y: my,
        });
        if i > 0 {
            let x0 = px_x(cum_dist[i - 1]);
            let x1 = px_x(cum_dist[i]);
            let y0 = px_y(points[i - 1].elevation_m);
            let y1 = px_y(points[i].elevation_m);
            let base = prof_h - 10.0;
            let poly =
                format!("{x0:.1},{base:.1} {x0:.1},{y0:.1} {x1:.1},{y1:.1} {x1:.1},{base:.1}");
            strips.push((poly, grade_color_hex(grade)));
        }
    }

    let gps_polyline = points
        .iter()
        .map(|p| {
            let (x, y) = map_xy(p.lat_deg, p.lon_deg);
            format!("{x:.1},{y:.1}")
        })
        .collect::<Vec<String>>()
        .join(" ");

    let is_loop =
        points.len() >= 3 && haversine_meters(&points[0], &points[points.len() - 1]) <= 150.0;
    let (rider_profile_pos, rider_map_pos) =
        if let Some(rd) = rider_distance_m.filter(|d| d.is_finite()) {
            let target = if is_loop {
                rd.rem_euclid(total_dist)
            } else {
                rd.clamp(0.0, total_dist)
            };
            let idx = cum_dist
                .partition_point(|&d| d < target)
                .min(points.len() - 1)
                .max(1);
            let seg_start = cum_dist[idx - 1];
            let seg_len = (cum_dist[idx] - seg_start).max(1e-6);
            let t = ((target - seg_start) / seg_len).clamp(0.0, 1.0);
            let elev = points[idx - 1].elevation_m
                + (points[idx].elevation_m - points[idx - 1].elevation_m) * t;
            let lat = points[idx - 1].lat_deg + (points[idx].lat_deg - points[idx - 1].lat_deg) * t;
            let lon = points[idx - 1].lon_deg + (points[idx].lon_deg - points[idx - 1].lon_deg) * t;
            (Some((px_x(target), px_y(elev))), Some(map_xy(lat, lon)))
        } else {
            (None, None)
        };

    RouteSvgData {
        profile_strips: strips,
        gps_polyline,
        total_distance_m: total_dist,
        min_elev_m: min_e,
        max_elev_m: max_e,
        rider_profile_pos,
        rider_map_pos,
        samples,
    }
}

/// Format an MMP duration bucket like `5s`, `1m`, `20m`, or `60m`.
pub fn format_mmp_duration(secs: u32) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else {
        let mins = secs / 60;
        let rem = secs % 60;
        if rem == 0 {
            format!("{mins}m")
        } else {
            format!("{mins}m{rem}s")
        }
    }
}

/// Find the index in an arbitrary slice of SVG X coordinates closest to `target_x`.
pub fn find_nearest_x_index(xs: &[f64], target_x: f64) -> Option<usize> {
    if xs.is_empty() || !target_x.is_finite() {
        return None;
    }
    let mut best_idx = 0_usize;
    let mut best_dist = f64::INFINITY;
    for (idx, &x) in xs.iter().enumerate() {
        let dist = (x - target_x).abs();
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx;
        }
    }
    Some(best_idx)
}

/// Horizontal training zone breakdown item for visual zone bars.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneBarItem {
    pub label: &'static str,
    pub seconds: u32,
    pub pct: f64,
    pub color_hex: &'static str,
}

fn build_zone_bars_from_counts(items: &[(&'static str, u32, &'static str)]) -> Vec<ZoneBarItem> {
    let total: u32 = items.iter().map(|(_, s, _)| *s).sum();
    items
        .iter()
        .map(|&(label, seconds, color_hex)| ZoneBarItem {
            label,
            seconds,
            pct: if total > 0 {
                (f64::from(seconds) / f64::from(total)) * 100.0
            } else {
                0.0
            },
            color_hex,
        })
        .collect()
}

/// Build Z1–Z7 power distribution bars for UI inspection.
pub fn build_power_zone_bars(zones: &PowerZoneSeconds, locale: Locale) -> Vec<ZoneBarItem> {
    build_zone_bars_from_counts(&[
        (tr(locale, "chart.zone_p1"), zones.z1, "#8b857a"),
        (tr(locale, "chart.zone_p2"), zones.z2, "#2e7d9b"),
        (tr(locale, "chart.zone_p3"), zones.z3, "#2d8a5e"),
        (tr(locale, "chart.zone_p4"), zones.z4, "#c9820a"),
        (tr(locale, "chart.zone_p5"), zones.z5, "#d4502a"),
        (tr(locale, "chart.zone_p6"), zones.z6, "#b83232"),
        (tr(locale, "chart.zone_p7"), zones.z7, "#6e4499"),
    ])
}

/// Summary statistics over a selected range `[start_idx..=end_idx]` of an activity timeseries.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeseriesRangeStats {
    pub start_s: u32,
    pub end_s: u32,
    pub duration_s: u32,
    pub avg_watts: Option<f64>,
    pub np_watts: Option<f64>,
    pub max_watts: Option<f64>,
    pub work_kj: Option<f64>,
    pub avg_hr: Option<f64>,
    pub max_hr: Option<f64>,
    pub avg_cadence: Option<f64>,
    pub avg_speed_kph: Option<f64>,
    pub distance_m: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub ef: Option<f64>,
}

/// Compute aggregate telemetry stats across `[start_idx..=end_idx]` on an activity timeseries.
pub fn compute_timeseries_range_stats(
    points: &[RideTimeseriesPoint],
    start_idx: usize,
    end_idx: usize,
) -> Option<TimeseriesRangeStats> {
    if points.len() < 2 {
        return None;
    }
    let lo = start_idx.min(end_idx).min(points.len() - 1);
    let hi = start_idx.max(end_idx).min(points.len() - 1);
    if hi <= lo {
        return None;
    }
    let slice = &points[lo..=hi];
    let start_s = slice.first()?.t_s;
    let end_s = slice.last()?.t_s;

    let mut w_time_sum = 0.0_f64;
    let mut w_dur = 0.0_f64;
    let mut w_fourth_sum = 0.0_f64;
    let mut work_kj = 0.0_f64;
    let mut max_watts: Option<f64> = None;

    let mut hr_time_sum = 0.0_f64;
    let mut hr_dur = 0.0_f64;
    let mut max_hr: Option<f64> = None;

    let mut cad_time_sum = 0.0_f64;
    let mut cad_dur = 0.0_f64;

    let mut spd_time_sum = 0.0_f64;
    let mut spd_dur = 0.0_f64;
    let mut dist_m = 0.0_f64;

    let mut elev_gain_m = 0.0_f64;
    let mut has_elev = false;
    let mut prev_elev: Option<f64> = None;

    let median_dt = if slice.len() >= 2 {
        let total = end_s.saturating_sub(start_s).max(1);
        f64::from(total) / ((slice.len() - 1) as f64)
    } else {
        1.0
    };

    // Expand to an approximate 30s rolling average over uniform intervals when buckets are small
    let mut win_vals: Vec<(f64, f64)> = Vec::with_capacity(slice.len());

    for (idx, pt) in slice.iter().enumerate() {
        let dt = if idx + 1 < slice.len() {
            f64::from(slice[idx + 1].t_s.saturating_sub(pt.t_s)).max(1.0)
        } else {
            median_dt.max(1.0)
        };
        if let Some(w) = pt.watts.filter(|v| v.is_finite() && *v >= 0.0) {
            w_time_sum += w * dt;
            w_dur += dt;
            work_kj += (w * dt) / 1000.0;
            max_watts = Some(max_watts.map_or(w, |cur| cur.max(w)));
            win_vals.push((f64::from(pt.t_s), w));
        }
        if let Some(hr) = pt.hr_bpm.filter(|v| v.is_finite() && *v > 0.0) {
            hr_time_sum += hr * dt;
            hr_dur += dt;
            max_hr = Some(max_hr.map_or(hr, |cur| cur.max(hr)));
        }
        if let Some(cad) = pt.cadence_rpm.filter(|v| v.is_finite() && *v > 0.0) {
            cad_time_sum += cad * dt;
            cad_dur += dt;
        }
        if let Some(spd) = pt.speed_kph.filter(|v| v.is_finite() && *v >= 0.0) {
            spd_time_sum += spd * dt;
            spd_dur += dt;
            dist_m += (spd / 3.6) * dt;
        }
        if let Some(elev) = pt.elevation_m.filter(|v| v.is_finite()) {
            has_elev = true;
            if let Some(pe) = prev_elev {
                let d = elev - pe;
                if d > 0.0 {
                    elev_gain_m += d;
                }
            }
            prev_elev = Some(elev);
        }
    }

    let avg_watts = (w_dur > 0.0).then(|| w_time_sum / w_dur);
    let np_watts = if !win_vals.is_empty() {
        let mut rolling_cnt = 0_usize;
        let mut head = 0_usize;
        let mut rolling_sum = 0.0_f64;
        for (i, &(t_cur, w_cur)) in win_vals.iter().enumerate() {
            rolling_sum += w_cur;
            while head < i && (t_cur - win_vals[head].0) > 29.0 {
                rolling_sum -= win_vals[head].1;
                head += 1;
            }
            let n_in_win = (i - head + 1) as f64;
            let mean_w = rolling_sum / n_in_win;
            w_fourth_sum += mean_w.powi(4);
            rolling_cnt += 1;
        }
        if rolling_cnt > 0 {
            Some((w_fourth_sum / (rolling_cnt as f64)).powf(0.25))
        } else {
            avg_watts
        }
    } else {
        None
    };

    let avg_hr = (hr_dur > 0.0).then(|| hr_time_sum / hr_dur);
    let avg_cadence = (cad_dur > 0.0).then(|| cad_time_sum / cad_dur);
    let avg_speed_kph = (spd_dur > 0.0).then(|| spd_time_sum / spd_dur);
    let ef = match (np_watts.or(avg_watts), avg_hr) {
        (Some(p), Some(h)) if h > 1.0 => Some(p / h),
        _ => None,
    };

    Some(TimeseriesRangeStats {
        start_s,
        end_s,
        duration_s: end_s.saturating_sub(start_s).max(1),
        avg_watts,
        np_watts,
        max_watts,
        work_kj: (w_dur > 0.0).then_some(work_kj),
        avg_hr,
        max_hr,
        avg_cadence,
        avg_speed_kph,
        distance_m: (spd_dur > 0.0).then_some(dist_m),
        elevation_gain_m: has_elev.then_some(elev_gain_m),
        ef,
    })
}

/// Summary statistics over a selected date range `[start_idx..=end_idx]` of a PMC chart.
#[derive(Debug, Clone, PartialEq)]
pub struct PmcRangeStats {
    pub start_day: String,
    pub end_day: String,
    pub days: usize,
    pub total_tss: f64,
    pub avg_tss: f64,
    pub start_ctl: f64,
    pub end_ctl: f64,
    pub delta_ctl: f64,
    pub ramp_per_wk: f64,
    pub avg_atl: f64,
    pub max_atl: f64,
    pub min_tsb: f64,
    pub avg_tsb: f64,
    pub max_tsb: f64,
}

/// Compute CTL/ATL/TSB & TSS deltas over a selected PMC date slice `[start_idx..=end_idx]`.
pub fn compute_pmc_range_stats(
    points: &[PmcInputPoint],
    start_idx: usize,
    end_idx: usize,
) -> Option<PmcRangeStats> {
    if points.len() < 2 {
        return None;
    }
    let lo = start_idx.min(end_idx).min(points.len() - 1);
    let hi = start_idx.max(end_idx).min(points.len() - 1);
    if hi <= lo {
        return None;
    }
    let slice = &points[lo..=hi];
    let first = slice.first()?;
    let last = slice.last()?;
    let days = slice.len();
    let total_tss: f64 = slice.iter().map(|p| p.total_tss).sum();
    let avg_tss = total_tss / (days as f64);
    let delta_ctl = last.ctl - first.ctl;
    let span_days = (days.saturating_sub(1)).max(1) as f64;
    let ramp_per_wk = (delta_ctl / span_days) * 7.0;
    let avg_atl = slice.iter().map(|p| p.atl).sum::<f64>() / (days as f64);
    let max_atl = slice
        .iter()
        .map(|p| p.atl)
        .fold(f64::NEG_INFINITY, f64::max);
    let avg_tsb = slice.iter().map(|p| p.tsb).sum::<f64>() / (days as f64);
    let min_tsb = slice.iter().map(|p| p.tsb).fold(f64::INFINITY, f64::min);
    let max_tsb = slice
        .iter()
        .map(|p| p.tsb)
        .fold(f64::NEG_INFINITY, f64::max);

    Some(PmcRangeStats {
        start_day: first.day.clone(),
        end_day: last.day.clone(),
        days,
        total_tss,
        avg_tss,
        start_ctl: first.ctl,
        end_ctl: last.ctl,
        delta_ctl,
        ramp_per_wk,
        avg_atl,
        max_atl,
        min_tsb,
        avg_tsb,
        max_tsb,
    })
}

/// Summary statistics over a selected duration band `[start_dur_s..=end_dur_s]` on the MMP chart.
#[derive(Debug, Clone, PartialEq)]
pub struct MmpRangeStats {
    pub start_dur_s: u32,
    pub end_dur_s: u32,
    pub peak_42_w: Option<u16>,
    pub min_42_w: Option<u16>,
    pub peak_90_w: Option<u16>,
    pub best_delta_w: Option<i32>,
}

/// Compute 42d/90d power curve stats inside `[dur_a..=dur_b]`.
pub fn compute_mmp_range_stats(
    p42: &[MmpInputPoint],
    p90: &[MmpInputPoint],
    dur_a: u32,
    dur_b: u32,
) -> Option<MmpRangeStats> {
    let lo = dur_a.min(dur_b);
    let hi = dur_a.max(dur_b);
    if lo == hi {
        return None;
    }
    let in_42: Vec<&MmpInputPoint> = p42
        .iter()
        .filter(|p| p.watts > 0 && p.duration_s >= lo && p.duration_s <= hi)
        .collect();
    let in_90: Vec<&MmpInputPoint> = p90
        .iter()
        .filter(|p| p.watts > 0 && p.duration_s >= lo && p.duration_s <= hi)
        .collect();
    if in_42.is_empty() && in_90.is_empty() {
        return None;
    }
    let peak_42_w = in_42.iter().map(|p| p.watts).max();
    let min_42_w = in_42.iter().map(|p| p.watts).min();
    let peak_90_w = in_90.iter().map(|p| p.watts).max();
    let best_delta_w = match (peak_42_w, peak_90_w) {
        (Some(a), Some(b)) => Some(i32::from(a) - i32::from(b)),
        _ => None,
    };
    Some(MmpRangeStats {
        start_dur_s: lo,
        end_dur_s: hi,
        peak_42_w,
        min_42_w,
        peak_90_w,
        best_delta_w,
    })
}

/// Summary statistics over a selected distance segment `[start_idx..=end_idx]` of a route profile.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteRangeStats {
    pub start_dist_m: f64,
    pub end_dist_m: f64,
    pub dist_m: f64,
    pub ascent_m: f64,
    pub descent_m: f64,
    pub net_elev_m: f64,
    pub avg_grade_pct: f64,
    pub max_grade_pct: f64,
    pub min_elev_m: f64,
    pub max_elev_m: f64,
}

/// Compute segment distance, climb/descent, and grade stats across `[start_idx..=end_idx]`.
pub fn compute_route_range_stats(
    samples: &[RouteProfileSample],
    start_idx: usize,
    end_idx: usize,
) -> Option<RouteRangeStats> {
    if samples.len() < 2 {
        return None;
    }
    let lo = start_idx.min(end_idx).min(samples.len() - 1);
    let hi = start_idx.max(end_idx).min(samples.len() - 1);
    if hi <= lo {
        return None;
    }
    let slice = &samples[lo..=hi];
    let first = slice.first()?;
    let last = slice.last()?;
    let dist_m = (last.dist_m - first.dist_m).max(0.0);
    let mut ascent_m = 0.0_f64;
    let mut descent_m = 0.0_f64;
    let mut max_grade_pct = f64::NEG_INFINITY;
    let mut min_elev_m = first.elev_m;
    let mut max_elev_m = first.elev_m;

    for pair in slice.windows(2) {
        let d_elev = pair[1].elev_m - pair[0].elev_m;
        if d_elev > 0.0 {
            ascent_m += d_elev;
        } else if d_elev < 0.0 {
            descent_m += -d_elev;
        }
        min_elev_m = min_elev_m.min(pair[1].elev_m);
        max_elev_m = max_elev_m.max(pair[1].elev_m);
        max_grade_pct = max_grade_pct.max(pair[1].grade_pct);
    }
    let net_elev_m = last.elev_m - first.elev_m;
    let avg_grade_pct = if dist_m > 1.0 {
        (net_elev_m / dist_m) * 100.0
    } else {
        0.0
    };
    if !max_grade_pct.is_finite() {
        max_grade_pct = avg_grade_pct;
    }

    Some(RouteRangeStats {
        start_dist_m: first.dist_m,
        end_dist_m: last.dist_m,
        dist_m,
        ascent_m,
        descent_m,
        net_elev_m,
        avg_grade_pct,
        max_grade_pct,
        min_elev_m,
        max_elev_m,
    })
}

/// Build Z1–Z5 heart-rate distribution bars for UI inspection.
pub fn build_hr_zone_bars(zones: &HrZoneSeconds, locale: Locale) -> Vec<ZoneBarItem> {
    build_zone_bars_from_counts(&[
        (tr(locale, "chart.zone_h1"), zones.z1, "#7c7366"),
        (tr(locale, "chart.zone_h2"), zones.z2, "#3b7a8c"),
        (tr(locale, "chart.zone_h3"), zones.z3, "#387556"),
        (tr(locale, "chart.zone_h4"), zones.z4, "#8f5f14"),
        (tr(locale, "chart.zone_h5"), zones.z5, "#a63d3d"),
    ])
}

/// Classify Training Stress Balance (`TSB`) into form label and pill CSS class.
pub fn tsb_form_label(tsb: f64, locale: Locale) -> (&'static str, &'static str) {
    if tsb >= 10.0 {
        (tr(locale, "chart.form_fresh"), "pc-pill pc-pill-green")
    } else if tsb >= -10.0 {
        (tr(locale, "chart.form_optimal"), "pc-pill pc-pill-blue")
    } else if tsb >= -25.0 {
        (tr(locale, "chart.form_productive"), "pc-pill pc-pill-amber")
    } else {
        (tr(locale, "chart.form_overreaching"), "pc-pill pc-pill-red")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_colors_and_workout_polygons_match_ftp_boundaries() {
        assert_eq!(
            classify_power_zone(0.55, WorkoutStepMode::Erg).fill_hex,
            "#2e7d9b"
        );
        let steps = vec![FlattenedStep {
            step_index: 0,
            label: "Threshold".to_owned(),
            start_offset_s: 0,
            duration_s: 480,
            mode: WorkoutStepMode::Erg,
            watts_start: Some(260),
            watts_end: Some(260),
            grade_pct: None,
            resistance_pct: None,
            cadence_rpm: Some(90),
            text_cue: Some("Stay smooth".to_owned()),
            is_work_interval: true,
        }];
        let (tot, polys) = build_workout_profile_polygons(&steps, 260, 120.0);
        assert_eq!(tot, 480.0);
        assert_eq!(polys.len(), 1);
        assert_eq!(polys[0].zone_label, "Z4");
        assert_eq!(polys[0].ftp_pct, Some(100));
    }

    #[test]
    fn route_profile_computes_strips_and_rider_marker() {
        let pts = vec![
            RoutePoint {
                lat_deg: 45.0,
                lon_deg: 6.0,
                elevation_m: 500.0,
            },
            RoutePoint {
                lat_deg: 45.005,
                lon_deg: 6.0,
                elevation_m: 540.0,
            },
            RoutePoint {
                lat_deg: 45.01,
                lon_deg: 6.0,
                elevation_m: 585.0,
            },
        ];
        let g = build_route_svg_data(&pts, Some(500.0), 640.0, 150.0, 210.0, 150.0);
        assert_eq!(g.profile_strips.len(), 2);
        assert_eq!(g.samples.len(), 3);
        assert!(g.rider_profile_pos.is_some());
        assert!(g.rider_map_pos.is_some());
    }

    #[test]
    fn hover_snapping_zones_and_mmp_format_work() {
        assert_eq!(find_nearest_x_index(&[], 10.0), None);
        assert_eq!(find_nearest_x_index(&[10.0, 50.0, 120.0], 62.0), Some(1));
        assert_eq!(find_nearest_x_index(&[10.0, 50.0, 120.0], f64::NAN), None);
        assert_eq!(format_mmp_duration(5), "5s");
        assert_eq!(format_mmp_duration(300), "5m");
        assert_eq!(format_mmp_duration(90), "1m30s");

        let pz = PowerZoneSeconds {
            z1: 600,
            z2: 1200,
            z3: 600,
            z4: 600,
            z5: 0,
            z6: 0,
            z7: 0,
        };
        let bars = build_power_zone_bars(&pz, Locale::FrCa);
        assert_eq!(bars.len(), 7);
        assert_eq!(bars[0].label, "Z1 Récupération");
        let pct_sum: f64 = bars.iter().map(|b| b.pct).sum();
        assert!((pct_sum - 100.0).abs() < 0.01);

        assert_eq!(tsb_form_label(14.0, Locale::En).0, "Fresh");
        assert_eq!(tsb_form_label(14.0, Locale::FrCa).0, "Frais");
        assert_eq!(tsb_form_label(-18.0, Locale::En).0, "Productive");
        assert_eq!(tsb_form_label(-18.0, Locale::FrCa).0, "Productif");
    }

    #[test]
    fn range_statistics_compute_accurately_for_all_chart_types() {
        let ts = vec![
            RideTimeseriesPoint {
                t_s: 0,
                watts: Some(200.0),
                hr_bpm: Some(140.0),
                cadence_rpm: Some(88.0),
                speed_kph: Some(32.0),
                lat_deg: None,
                lon_deg: None,
                elevation_m: Some(100.0),
            },
            RideTimeseriesPoint {
                t_s: 15,
                watts: Some(300.0),
                hr_bpm: Some(160.0),
                cadence_rpm: Some(96.0),
                speed_kph: Some(38.0),
                lat_deg: None,
                lon_deg: None,
                elevation_m: Some(115.0),
            },
            RideTimeseriesPoint {
                t_s: 30,
                watts: Some(250.0),
                hr_bpm: Some(150.0),
                cadence_rpm: Some(92.0),
                speed_kph: Some(35.0),
                lat_deg: None,
                lon_deg: None,
                elevation_m: Some(110.0),
            },
        ];
        let Some(ts_stats) = compute_timeseries_range_stats(&ts, 0, 2) else {
            panic!("ts range");
        };
        assert_eq!(ts_stats.duration_s, 30);
        assert!((ts_stats.avg_watts.unwrap_or(0.0) - 250.0).abs() < 1.0);
        assert_eq!(ts_stats.max_watts, Some(300.0));
        assert!((ts_stats.elevation_gain_m.unwrap_or(0.0) - 15.0).abs() < 0.01);

        let pmc = vec![
            PmcInputPoint {
                day: "2026-11-01".to_owned(),
                total_tss: 60.0,
                ctl: 40.0,
                atl: 45.0,
                tsb: -5.0,
            },
            PmcInputPoint {
                day: "2026-11-08".to_owned(),
                total_tss: 100.0,
                ctl: 47.0,
                atl: 58.0,
                tsb: -11.0,
            },
        ];
        let Some(pmc_stats) = compute_pmc_range_stats(&pmc, 0, 1) else {
            panic!("pmc range");
        };
        assert!((pmc_stats.total_tss - 160.0).abs() < 0.01);
        assert!((pmc_stats.delta_ctl - 7.0).abs() < 0.01);

        let m42 = vec![
            MmpInputPoint {
                duration_s: 5,
                watts: 800,
                w_per_kg: None,
            },
            MmpInputPoint {
                duration_s: 60,
                watts: 420,
                w_per_kg: None,
            },
            MmpInputPoint {
                duration_s: 300,
                watts: 340,
                w_per_kg: None,
            },
        ];
        let m90 = vec![MmpInputPoint {
            duration_s: 60,
            watts: 400,
            w_per_kg: None,
        }];
        let Some(mmp_stats) = compute_mmp_range_stats(&m42, &m90, 30, 320) else {
            panic!("mmp range");
        };
        assert_eq!(mmp_stats.peak_42_w, Some(420));
        assert_eq!(mmp_stats.min_42_w, Some(340));
        assert_eq!(mmp_stats.best_delta_w, Some(20));

        let pts = vec![
            RoutePoint {
                lat_deg: 45.0,
                lon_deg: 6.0,
                elevation_m: 100.0,
            },
            RoutePoint {
                lat_deg: 45.005,
                lon_deg: 6.0,
                elevation_m: 150.0,
            },
        ];
        let rg = build_route_svg_data(&pts, None, 640.0, 150.0, 210.0, 150.0);
        let Some(rs) = compute_route_range_stats(&rg.samples, 0, 1) else {
            panic!("route range");
        };
        assert!((rs.ascent_m - 50.0).abs() < 0.01);
        assert!(rs.avg_grade_pct > 5.0);

        let open_steps = vec![FlattenedStep {
            step_index: 0,
            label: "SIM: Mont-Royal".to_owned(),
            start_offset_s: 0,
            duration_s: OPEN_ENDED_STEP_DURATION_S,
            mode: WorkoutStepMode::Slope,
            watts_start: None,
            watts_end: None,
            grade_pct: Some(0.0),
            resistance_pct: None,
            cadence_rpm: None,
            text_cue: None,
            is_work_interval: false,
        }];
        let (tot, polys) = build_workout_profile_polygons(&open_steps, 250, 210.0);
        assert_eq!(tot, 0.0);
        assert!(polys.is_empty());
    }
}
