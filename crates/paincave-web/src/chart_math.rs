//! Pure-Rust geometry, color mapping, and SVG path builders for all PainCave charts.

use paincave_core::protocol::{
    FlattenedStep, HrZoneSeconds, PowerZoneSeconds, RoutePoint, WorkoutStepMode,
};
use paincave_core::routes::haversine_meters;
use serde::Deserialize;

use crate::i18n::{Locale, tr};

/// Power zone color and label derived from watts / FTP ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneStyle {
    pub zone_label: &'static str,
    pub fill_hex: &'static str,
}

/// Classify an intensity ratio into Z1..Z7 colors matching PainCave's palette.
pub fn classify_power_zone(ftp_ratio: f64, mode: WorkoutStepMode) -> ZoneStyle {
    if mode != WorkoutStepMode::Erg {
        return ZoneStyle {
            zone_label: if mode == WorkoutStepMode::Slope {
                "Slope"
            } else {
                "Free"
            },
            fill_hex: "#664978",
        };
    }
    if ftp_ratio < 0.55 {
        ZoneStyle {
            zone_label: "Z1",
            fill_hex: "#7c7366",
        }
    } else if ftp_ratio <= 0.75 {
        ZoneStyle {
            zone_label: "Z2",
            fill_hex: "#3b7a8c",
        }
    } else if ftp_ratio <= 0.90 {
        ZoneStyle {
            zone_label: "Z3",
            fill_hex: "#387556",
        }
    } else if ftp_ratio <= 1.05 {
        ZoneStyle {
            zone_label: "Z4",
            fill_hex: "#8f5f14",
        }
    } else if ftp_ratio <= 1.20 {
        ZoneStyle {
            zone_label: "Z5",
            fill_hex: "#b3542d",
        }
    } else if ftp_ratio <= 1.50 {
        ZoneStyle {
            zone_label: "Z6",
            fill_hex: "#a63d3d",
        }
    } else {
        ZoneStyle {
            zone_label: "Z7",
            fill_hex: "#664978",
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
    pub points_attr: String,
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

/// Build SVG polygons (`800 × height`) for structured workout visualization & hover inspection.
pub fn build_workout_profile_polygons(
    steps: &[FlattenedStep],
    ftp_watts: u16,
    height: f64,
) -> (f64, Vec<WorkoutStepPolygon>) {
    let width = 800.0_f64;
    let total_s: u32 = steps.iter().map(|s| s.duration_s).sum::<u32>().max(1);
    let ftp_f = f64::from(ftp_watts.max(50));

    let max_watts = steps
        .iter()
        .filter_map(|s| s.watts_start.max(s.watts_end))
        .map(f64::from)
        .fold(ftp_f * 1.15, f64::max)
        .max(100.0);

    let mut out = Vec::with_capacity(steps.len());
    for step in steps {
        let x0 = (f64::from(step.start_offset_s) / f64::from(total_s)) * width;
        let x1 = (f64::from(step.start_offset_s.saturating_add(step.duration_s))
            / f64::from(total_s))
            * width;
        let w0 = step.watts_start.map(f64::from).unwrap_or(ftp_f * 0.65);
        let w1 = step.watts_end.map(f64::from).unwrap_or(w0);
        let avg_ratio = ((w0 + w1) * 0.5) / ftp_f;
        let y0 = height - (w0 / max_watts) * (height - 12.0) - 4.0;
        let y1 = height - (w1 / max_watts) * (height - 12.0) - 4.0;
        let style = classify_power_zone(avg_ratio, step.mode);
        let points_attr =
            format!("{x0:.1},{height:.1} {x0:.1},{y0:.1} {x1:.1},{y1:.1} {x1:.1},{height:.1}");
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
            points_attr,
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

    let (rider_profile_pos, rider_map_pos) = if let Some(rd) = rider_distance_m {
        let target = rd.rem_euclid(total_dist);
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
        (tr(locale, "chart.zone_p1"), zones.z1, "#7c7366"),
        (tr(locale, "chart.zone_p2"), zones.z2, "#3b7a8c"),
        (tr(locale, "chart.zone_p3"), zones.z3, "#387556"),
        (tr(locale, "chart.zone_p4"), zones.z4, "#8f5f14"),
        (tr(locale, "chart.zone_p5"), zones.z5, "#b3542d"),
        (tr(locale, "chart.zone_p6"), zones.z6, "#a63d3d"),
        (tr(locale, "chart.zone_p7"), zones.z7, "#664978"),
    ])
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
            "#3b7a8c"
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
}
