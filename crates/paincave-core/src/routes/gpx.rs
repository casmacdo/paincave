use std::f64::consts::PI;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::physiology::to_fixed_dp;
use crate::protocol::{RoutePoint, TelemetrySample};

const MAX_GPX_BYTES: usize = 5 * 1024 * 1024;
const MAX_GPX_RAW_POINTS: usize = 100_000;

static RE_GPX_TRK_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<trk\b[^>]*>[\s\S]*?<name\b[^>]*>([\s\S]*?)</name>")
        .unwrap_or_else(|_| unreachable!())
});
static RE_GPX_META_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<metadata\b[^>]*>[\s\S]*?<name\b[^>]*>([\s\S]*?)</name>")
        .unwrap_or_else(|_| unreachable!())
});
static RE_GPX_ANY_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<name\b[^>]*>([\s\S]*?)</name>").unwrap_or_else(|_| unreachable!())
});
static RE_GPX_OPEN_PT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<(trkpt|rtept)\b([^>]*)>").unwrap_or_else(|_| unreachable!())
});
static RE_GPX_LAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\blat\s*=\s*(?:"([^"]+)"|'([^']+)')"#).unwrap_or_else(|_| unreachable!())
});
static RE_GPX_LON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\blon\s*=\s*(?:"([^"]+)"|'([^']+)')"#).unwrap_or_else(|_| unreachable!())
});
static RE_GPX_ELE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<ele\b[^>]*>([\s\S]*?)</ele>").unwrap_or_else(|_| unreachable!())
});

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzedRoute {
    pub name: String,
    pub points: Vec<RoutePoint>,
    pub distance_m: f64,
    pub total_ascent_m: f64,
    pub total_descent_m: f64,
    pub max_grade_pct: f64,
    pub min_elevation_m: f64,
    pub max_elevation_m: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuiltInRoutePreset {
    pub id: String,
    pub description: String,
    pub loop_route: bool,
    pub name: String,
    pub points: Vec<RoutePoint>,
    pub distance_m: f64,
    pub total_ascent_m: f64,
    pub total_descent_m: f64,
    pub max_grade_pct: f64,
    pub min_elevation_m: f64,
    pub max_elevation_m: f64,
}

pub fn haversine_meters(a: &RoutePoint, b: &RoutePoint) -> f64 {
    if !a.lat_deg.is_finite()
        || !a.lon_deg.is_finite()
        || !b.lat_deg.is_finite()
        || !b.lon_deg.is_finite()
    {
        return 0.0;
    }
    const EARTH_RADIUS_M: f64 = 6_371_000.0;
    let lat1 = a.lat_deg.to_radians();
    let lat2 = b.lat_deg.to_radians();
    let d_lat = (b.lat_deg - a.lat_deg).to_radians();
    let d_lon = (b.lon_deg - a.lon_deg).to_radians();
    let h = (d_lat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (d_lon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().min(1.0).asin()
}

fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn smooth_elevations(points: &[RoutePoint]) -> Vec<RoutePoint> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut out = points.to_vec();
    for i in 1..(points.len() - 1) {
        let smoothed = 0.25 * points[i - 1].elevation_m
            + 0.5 * points[i].elevation_m
            + 0.25 * points[i + 1].elevation_m;
        out[i].elevation_m = to_fixed_dp(smoothed, 2);
    }
    out
}

fn downsample_points(points: &[RoutePoint], max_points: usize) -> Vec<RoutePoint> {
    if points.len() <= max_points {
        return points.to_vec();
    }
    if max_points <= 1 {
        return points.first().cloned().into_iter().collect();
    }
    let mut out = Vec::with_capacity(max_points);
    let step = ((points.len() - 1) as f64) / ((max_points - 1) as f64);
    for i in 0..max_points {
        let idx = (((i as f64) * step).round() as usize).min(points.len() - 1);
        out.push(points[idx]);
    }
    out
}

pub fn analyze_route_points(
    raw_points: &[RoutePoint],
    name: &str,
    max_points: usize,
) -> Result<AnalyzedRoute, String> {
    let mut filtered: Vec<RoutePoint> = Vec::new();
    for pt in raw_points {
        if !pt.lat_deg.is_finite()
            || !pt.lon_deg.is_finite()
            || !pt.elevation_m.is_finite()
            || !(-90.0..=90.0).contains(&pt.lat_deg)
            || !(-180.0..=180.0).contains(&pt.lon_deg)
            || (pt.lat_deg == 0.0 && pt.lon_deg == 0.0)
            || !(-500.0..=9000.0).contains(&pt.elevation_m)
        {
            continue;
        }
        if let Some(prev) = filtered.last()
            && haversine_meters(prev, pt) < 1.0
        {
            continue;
        }
        filtered.push(*pt);
    }

    if filtered.len() < 2 {
        return Err("Route must contain at least 2 distinct GPS points".to_string());
    }

    let mut downsampled = downsample_points(&filtered, max_points);
    for pt in &mut downsampled {
        pt.lat_deg = to_fixed_dp(pt.lat_deg, 6);
        pt.lon_deg = to_fixed_dp(pt.lon_deg, 6);
        pt.elevation_m = to_fixed_dp(pt.elevation_m, 2);
    }
    let smoothed = smooth_elevations(&downsampled);

    let mut distance_m = 0.0_f64;
    let mut total_ascent_m = 0.0_f64;
    let mut total_descent_m = 0.0_f64;
    let mut max_grade_pct = 0.0_f64;
    let mut min_elev = smoothed[0].elevation_m;
    let mut max_elev = smoothed[0].elevation_m;

    for i in 0..smoothed.len() {
        let cur = &smoothed[i];
        min_elev = min_elev.min(cur.elevation_m);
        max_elev = max_elev.max(cur.elevation_m);
        if i == 0 {
            continue;
        }
        let prev = &smoothed[i - 1];
        let seg_m = haversine_meters(prev, cur);
        if seg_m < 0.5 {
            continue;
        }
        distance_m += seg_m;
        let d_elev = cur.elevation_m - prev.elevation_m;
        if d_elev > 0.0 {
            total_ascent_m += d_elev;
        } else if d_elev < 0.0 {
            total_descent_m += -d_elev;
        }
        let grade = ((d_elev / seg_m) * 100.0).clamp(-15.0, 22.0);
        if grade > max_grade_pct {
            max_grade_pct = grade;
        }
    }

    if distance_m <= 0.0 {
        return Err("Route has zero horizontal distance".to_string());
    }

    let cleaned_name: String = name.trim().chars().take(140).collect();
    let final_name = if cleaned_name.is_empty() {
        "Imported Route".to_string()
    } else {
        cleaned_name
    };

    Ok(AnalyzedRoute {
        name: final_name,
        points: smoothed,
        distance_m: to_fixed_dp(distance_m, 1),
        total_ascent_m: to_fixed_dp(total_ascent_m, 1),
        total_descent_m: to_fixed_dp(total_descent_m, 1),
        max_grade_pct: to_fixed_dp(max_grade_pct, 1),
        min_elevation_m: to_fixed_dp(min_elev, 1),
        max_elevation_m: to_fixed_dp(max_elev, 1),
    })
}

fn strip_gpx_fallback_name(fallback: &str) -> String {
    let trimmed = fallback.trim();
    let without_ext = if trimmed.to_ascii_lowercase().ends_with(".gpx") {
        &trimmed[..trimmed.len() - 4]
    } else {
        trimmed
    };
    let mut out = String::new();
    let mut prev_space = false;
    for ch in without_ext.chars() {
        if ch == '_' || ch == '-' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn tag_start_at_ci(bytes: &[u8], i: usize, tag: &[u8]) -> bool {
    let start = i.saturating_add(1);
    let end = start.saturating_add(tag.len());
    if i >= bytes.len() || bytes[i] != b'<' || end > bytes.len() {
        return false;
    }
    if bytes[start..end].eq_ignore_ascii_case(tag) {
        end < bytes.len() && matches!(bytes[end], b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')
    } else {
        false
    }
}

fn is_gpx_point_open_at_ci(bytes: &[u8], i: usize) -> bool {
    tag_start_at_ci(bytes, i, b"trkpt") || tag_start_at_ci(bytes, i, b"rtept")
}

fn find_closing_tag_ci(haystack: &str, from: usize, tag_lower: &str) -> Option<(usize, usize)> {
    let bytes = haystack.as_bytes();
    let tag_bytes = tag_lower.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && i + 1 < bytes.len()
            && bytes[i + 1] == b'/'
            && i + 2 + tag_bytes.len() <= bytes.len()
            && bytes[i + 2..i + 2 + tag_bytes.len()].eq_ignore_ascii_case(tag_bytes)
        {
            let mut j = i + 2 + tag_bytes.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'>' {
                return Some((i, j + 1));
            }
        }
        if is_gpx_point_open_at_ci(bytes, i) {
            return None;
        }
        i += 1;
    }
    None
}

pub fn parse_gpx_route(gpx_xml: &str, fallback_name: &str) -> Result<AnalyzedRoute, String> {
    if gpx_xml.len() > MAX_GPX_BYTES {
        return Err("GPX file exceeds 5 MiB size limit".to_string());
    }
    let parsed_name = [&RE_GPX_TRK_NAME, &RE_GPX_META_NAME, &RE_GPX_ANY_NAME]
        .iter()
        .find_map(|re| {
            re.captures(gpx_xml)
                .and_then(|c| c.get(1))
                .map(|m| unescape_xml(m.as_str().trim()))
        })
        .unwrap_or_default();

    let resolved_name = if !parsed_name.is_empty() {
        parsed_name
    } else {
        let fb = strip_gpx_fallback_name(fallback_name);
        if fb.is_empty() {
            "Imported GPX Route".to_string()
        } else {
            fb
        }
    };

    let mut raw_points: Vec<RoutePoint> = Vec::new();
    let mut search_from = 0usize;

    while let Some(caps) = RE_GPX_OPEN_PT.captures_at(gpx_xml, search_from) {
        let Some(full_match) = caps.get(0) else {
            break;
        };
        let Some(tag_match) = caps.get(1) else {
            break;
        };
        let raw_tag = tag_match.as_str();
        let is_trkpt = raw_tag.eq_ignore_ascii_case("trkpt");
        let raw_attrs = caps.get(2).map_or("", |m| m.as_str());

        let trimmed_attrs = raw_attrs.trim_end();
        let (attr_str, inner, next_pos) = if let Some(stripped) = trimmed_attrs.strip_suffix('/') {
            (stripped, "", full_match.end())
        } else {
            let tag_lower = if is_trkpt { "trkpt" } else { "rtept" };
            if let Some((c_start, c_end)) =
                find_closing_tag_ci(gpx_xml, full_match.end(), tag_lower)
            {
                (raw_attrs, &gpx_xml[full_match.end()..c_start], c_end)
            } else {
                search_from = full_match.end();
                continue;
            }
        };
        search_from = next_pos;

        let lat = RE_GPX_LAT
            .captures(attr_str)
            .and_then(|c| c.get(1).or_else(|| c.get(2)))
            .and_then(|m| m.as_str().trim().parse::<f64>().ok());
        let lon = RE_GPX_LON
            .captures(attr_str)
            .and_then(|c| c.get(1).or_else(|| c.get(2)))
            .and_then(|m| m.as_str().trim().parse::<f64>().ok());

        let (Some(lat), Some(lon)) = (lat, lon) else {
            continue;
        };
        if !lat.is_finite() || !lon.is_finite() {
            continue;
        }

        let ele = RE_GPX_ELE
            .captures(inner)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);

        if raw_points.len() >= MAX_GPX_RAW_POINTS {
            return Err(format!(
                "GPX track points exceed maximum allowed ({MAX_GPX_RAW_POINTS})"
            ));
        }
        raw_points.push(RoutePoint {
            lat_deg: lat,
            lon_deg: lon,
            elevation_m: ele,
        });
    }

    if raw_points.len() < 2 {
        return Err("GPX file contains fewer than 2 valid track points".to_string());
    }

    let analyzed = analyze_route_points(&raw_points, &resolved_name, 900)?;
    Ok(analyzed)
}

/// Extract and re-analyze a contiguous slice `[start_idx..=end_idx]` of route points.
pub fn trim_route_points(
    points: &[RoutePoint],
    start_idx: usize,
    end_idx: usize,
    name: &str,
) -> Result<AnalyzedRoute, String> {
    if points.len() < 2 {
        return Err("Route must contain at least 2 points".to_string());
    }
    if start_idx >= end_idx || end_idx >= points.len() {
        return Err("Invalid trim bounds for route".to_string());
    }
    let sliced = &points[start_idx..=end_idx];
    if sliced.len() < 2 {
        return Err("Trimmed route must contain at least 2 points".to_string());
    }
    analyze_route_points(sliced, name, 900)
}

pub fn extract_route_from_samples(
    samples: &[TelemetrySample],
    name: &str,
) -> Result<AnalyzedRoute, String> {
    let mut raw_points: Vec<RoutePoint> = Vec::new();
    for s in samples {
        if let (Some(lat), Some(lon)) = (s.lat_deg, s.lon_deg)
            && lat.is_finite()
            && lon.is_finite()
            && (-90.0..=90.0).contains(&lat)
            && (-180.0..=180.0).contains(&lon)
            && !(lat == 0.0 && lon == 0.0)
        {
            raw_points.push(RoutePoint {
                lat_deg: lat,
                lon_deg: lon,
                elevation_m: s.elevation_m.filter(|e| e.is_finite()).unwrap_or(0.0),
            });
        }
    }
    if raw_points.len() < 2 {
        return Err("Ride FIT file does not contain a GPS track".to_string());
    }
    let analyzed = analyze_route_points(&raw_points, name, 900)?;
    Ok(analyzed)
}

pub fn mont_royal_circuit_preset() -> BuiltInRoutePreset {
    // Public Parc du Mont-Royal / Grand Prix Cycliste de Montréal landmark loop:
    // Avenue du Parc -> Voie Camillien-Houde -> Chemin Remembrance -> Côte-des-Neiges
    // -> Boul. Édouard-Montpetit -> Côte-Sainte-Catherine -> Avenue du Parc.
    let anchors: [(f64, f64, f64); 15] = [
        (45.5142, -73.5882, 72.0),  // Avenue du Parc / Parc Jeanne-Mance base
        (45.5125, -73.5892, 85.0),  // Approach to Camillien-Houde
        (45.5091, -73.5911, 118.0), // Voie Camillien-Houde lower switchback
        (45.5065, -73.5924, 168.0), // Voie Camillien-Houde mid climb
        (45.5042, -73.5934, 212.0), // Belvédère Camillien-Houde crest
        (45.5018, -73.5964, 198.0), // Ridge transition onto Remembrance
        (45.5005, -73.5996, 174.0), // Chemin Remembrance
        (45.4995, -73.6062, 132.0), // Descent toward Côte-des-Neiges
        (45.4995, -73.6115, 96.0),  // Chemin de la Côte-des-Neiges
        (45.5040, -73.6152, 84.0),  // Turn north onto Édouard-Montpetit
        (45.5102, -73.6130, 88.0),  // Édouard-Montpetit / Vincent-d'Indy rise
        (45.5150, -73.6085, 86.0),  // Chemin de la Côte-Sainte-Catherine
        (45.5174, -73.6012, 78.0),  // Outremont false flat
        (45.5162, -73.5935, 74.0),  // Return via Laurier / Parc approach
        (45.5142, -73.5882, 72.0),  // Close loop on Avenue du Parc
    ];
    let mut points = Vec::with_capacity(anchors.len() * 6);
    for pair in anchors.windows(2) {
        let steps = 6_usize;
        for s in 0..steps {
            let t = (s as f64) / (steps as f64);
            points.push(RoutePoint {
                lat_deg: pair[0].0 + (pair[1].0 - pair[0].0) * t,
                lon_deg: pair[0].1 + (pair[1].1 - pair[0].1) * t,
                elevation_m: pair[0].2 + (pair[1].2 - pair[0].2) * t,
            });
        }
    }
    if let Some(last) = anchors.last() {
        points.push(RoutePoint {
            lat_deg: last.0,
            lon_deg: last.1,
            elevation_m: last.2,
        });
    }
    let analyzed = analyze_route_points(&points, "Mont-Royal Circuit (Montréal)", 900)
        .unwrap_or_else(|_| AnalyzedRoute {
            name: "Mont-Royal Circuit (Montréal)".to_string(),
            points,
            distance_m: 8_200.0,
            total_ascent_m: 150.0,
            total_descent_m: 150.0,
            max_grade_pct: 8.5,
            min_elevation_m: 72.0,
            max_elevation_m: 212.0,
        });
    BuiltInRoutePreset {
        id: "preset-mont-royal-loop".to_string(),
        description:
            "Public Parc du Mont-Royal looping circuit via Voie Camillien-Houde & Chemin Remembrance."
                .to_string(),
        loop_route: true,
        name: analyzed.name,
        points: analyzed.points,
        distance_m: analyzed.distance_m,
        total_ascent_m: analyzed.total_ascent_m,
        total_descent_m: analyzed.total_descent_m,
        max_grade_pct: analyzed.max_grade_pct,
        min_elevation_m: analyzed.min_elevation_m,
        max_elevation_m: analyzed.max_elevation_m,
    }
}

fn build_oval_preset(
    id: &str,
    name: &str,
    description: &str,
    radius_lat_deg: f64,
    radius_lon_deg: f64,
    steps: usize,
    elevation_fn: impl Fn(f64) -> f64,
) -> BuiltInRoutePreset {
    let mut points = Vec::with_capacity(steps + 1);
    let center_lat = 0.05;
    let center_lon = 0.05;
    for i in 0..=steps {
        let frac = (i as f64) / (steps as f64);
        let angle = frac * PI * 2.0;
        points.push(RoutePoint {
            lat_deg: center_lat + angle.sin() * radius_lat_deg,
            lon_deg: center_lon + angle.cos() * radius_lon_deg,
            elevation_m: elevation_fn(frac),
        });
    }
    let analyzed = analyze_route_points(&points, name, 900).unwrap_or_else(|_| AnalyzedRoute {
        name: name.to_string(),
        points,
        distance_m: 1000.0,
        total_ascent_m: 0.0,
        total_descent_m: 0.0,
        max_grade_pct: 0.0,
        min_elevation_m: 0.0,
        max_elevation_m: 0.0,
    });
    BuiltInRoutePreset {
        id: id.to_string(),
        description: description.to_string(),
        loop_route: true,
        name: analyzed.name,
        points: analyzed.points,
        distance_m: analyzed.distance_m,
        total_ascent_m: analyzed.total_ascent_m,
        total_descent_m: analyzed.total_descent_m,
        max_grade_pct: analyzed.max_grade_pct,
        min_elevation_m: analyzed.min_elevation_m,
        max_elevation_m: analyzed.max_elevation_m,
    }
}

fn build_switchback_climb_preset() -> BuiltInRoutePreset {
    let mut points: Vec<RoutePoint> = Vec::with_capacity(121);
    let steps = 120usize;
    let mut elev = 420.0_f64;
    for i in 0..=steps {
        let frac = (i as f64) / (steps as f64);
        let switchback = (frac * PI * 10.0).sin() * 0.0022;
        let lat = 0.08 + frac * 0.085;
        let lon = 0.08 + switchback;
        let grade_pct = 7.2 + 2.4 * (frac * PI * 6.0).sin() + if frac > 0.78 { 1.8 } else { 0.0 };
        if let Some(prev) = points.last() {
            let seg_m = haversine_meters(
                prev,
                &RoutePoint {
                    lat_deg: lat,
                    lon_deg: lon,
                    elevation_m: elev,
                },
            );
            elev += (seg_m * grade_pct) / 100.0;
        }
        points.push(RoutePoint {
            lat_deg: lat,
            lon_deg: lon,
            elevation_m: elev,
        });
    }
    let analyzed =
        analyze_route_points(&points, "HC Alpine Switchbacks", 900).unwrap_or_else(|_| {
            AnalyzedRoute {
                name: "HC Alpine Switchbacks".to_string(),
                points,
                distance_m: 10000.0,
                total_ascent_m: 800.0,
                total_descent_m: 0.0,
                max_grade_pct: 11.0,
                min_elevation_m: 420.0,
                max_elevation_m: 1220.0,
            }
        });
    BuiltInRoutePreset {
        id: "preset-alpine-climb".to_string(),
        description:
            "Sustained Hors Catégorie mountain climb with 7–11% switchbacks (~800 m gain)."
                .to_string(),
        loop_route: false,
        name: analyzed.name,
        points: analyzed.points,
        distance_m: analyzed.distance_m,
        total_ascent_m: analyzed.total_ascent_m,
        total_descent_m: analyzed.total_descent_m,
        max_grade_pct: analyzed.max_grade_pct,
        min_elevation_m: analyzed.min_elevation_m,
        max_elevation_m: analyzed.max_elevation_m,
    }
}

pub fn built_in_route_presets() -> Vec<BuiltInRoutePreset> {
    let neutral_points = [
        RoutePoint {
            lat_deg: 0.01,
            lon_deg: 0.01,
            elevation_m: 100.0,
        },
        RoutePoint {
            lat_deg: 0.0145,
            lon_deg: 0.01,
            elevation_m: 118.0,
        },
        RoutePoint {
            lat_deg: 0.0145,
            lon_deg: 0.0145,
            elevation_m: 128.0,
        },
        RoutePoint {
            lat_deg: 0.01,
            lon_deg: 0.0145,
            elevation_m: 112.0,
        },
        RoutePoint {
            lat_deg: 0.01,
            lon_deg: 0.01,
            elevation_m: 100.0,
        },
    ];
    let neutral =
        analyze_route_points(&neutral_points, "Neutral Test Loop", 900).unwrap_or(AnalyzedRoute {
            name: "Neutral Test Loop".to_string(),
            points: neutral_points.to_vec(),
            distance_m: 2000.0,
            total_ascent_m: 28.0,
            total_descent_m: 28.0,
            max_grade_pct: 3.6,
            min_elevation_m: 100.0,
            max_elevation_m: 128.0,
        });

    vec![
        build_oval_preset(
            "preset-flat-tt",
            "Flat Tempo Loop",
            "Fast 10 km circuit with gentle <1.5% false flats for tempo, sweet spot, and TT pacing.",
            0.0145,
            0.0145,
            96,
            |f| 50.0 + 8.0 * (f * PI * 2.0).sin() + 3.0 * (f * PI * 6.0).sin(),
        ),
        build_oval_preset(
            "preset-rolling-hills",
            "Rolling Punchers Circuit",
            "12 km undulating circuit with punchy 4–6% rises and fast descents.",
            0.0175,
            0.0175,
            120,
            |f| {
                120.0
                    + 42.0 * (f * PI * 2.0).sin()
                    + 26.0 * (f * PI * 6.0).sin()
                    + 14.0 * (f * PI * 10.0).cos()
            },
        ),
        build_switchback_climb_preset(),
        BuiltInRoutePreset {
            id: "preset-neutral-loop".to_string(),
            description: "Compact 2 km neutral synthetic loop matching the default bridge route."
                .to_string(),
            loop_route: true,
            name: neutral.name,
            points: neutral.points,
            distance_m: neutral.distance_m,
            total_ascent_m: neutral.total_ascent_m,
            total_descent_m: neutral.total_descent_m,
            max_grade_pct: neutral.max_grade_pct,
            min_elevation_m: neutral.min_elevation_m,
            max_elevation_m: neutral.max_elevation_m,
        },
    ]
}

pub fn get_built_in_route_preset(id: &str) -> Option<BuiltInRoutePreset> {
    if id == "preset-mont-royal-loop" {
        return Some(mont_royal_circuit_preset());
    }
    built_in_route_presets()
        .into_iter()
        .find(|preset| preset.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mont_royal_preset_and_trim_route_points_work() -> Result<(), String> {
        let mr = mont_royal_circuit_preset();
        assert_eq!(mr.id, "preset-mont-royal-loop");
        assert!(mr.loop_route);
        assert!(mr.distance_m > 5000.0);
        assert!(mr.total_ascent_m > 100.0);
        assert!(mr.points.len() > 20);

        let trimmed = trim_route_points(&mr.points, 5, 25, "Mont-Royal Trim")?;
        assert_eq!(trimmed.name, "Mont-Royal Trim");
        assert!(trimmed.distance_m > 500.0 && trimmed.distance_m < mr.distance_m);
        assert!(trim_route_points(&mr.points, 10, 10, "Invalid").is_err());

        // Oversized GPX rejected cleanly
        let huge = "x".repeat(MAX_GPX_BYTES + 1);
        assert!(parse_gpx_route(&huge, "huge.gpx").is_err());

        // Unclosed <trkpt> tags stay linear without O(N^2) backtracking
        let mut malformed = String::from("<gpx><trk><trkseg>");
        for i in 0..5000 {
            malformed.push_str(&format!(
                "<trkpt lat=\"45.{i:04}\" lon=\"-73.{i:04}\"><ele>50</ele>"
            ));
        }
        malformed.push_str("</trkseg></trk></gpx>");
        assert!(parse_gpx_route(&malformed, "unclosed.gpx").is_err());
        Ok(())
    }

    #[test]
    fn unclosed_track_or_route_point_does_not_poison_later_points() {
        let track_gpx = r#"<gpx><trk><trkseg>
            <trkpt lat="45.00" lon="-73.00"><ele>100</ele>
            <trkpt lat="45.01" lon="-73.01"><ele>110</ele></trkpt>
            <trkpt lat="45.02" lon="-73.02"><ele>120</ele></trkpt>
        </trkseg></trk></gpx>"#;
        let track = match parse_gpx_route(track_gpx, "track.gpx") {
            Ok(route) => route,
            Err(error) => panic!("later track points should parse: {error}"),
        };
        assert_eq!(track.points.len(), 2);

        let route_gpx = r#"<gpx><rte>
            <rtept lat="45.10" lon="-73.10"><ele>200</ele>
            <rtept lat="45.11" lon="-73.11"><ele>210</ele></rtept>
            <rtept lat="45.12" lon="-73.12"><ele>220</ele></rtept>
        </rte></gpx>"#;
        let route = match parse_gpx_route(route_gpx, "route.gpx") {
            Ok(route) => route,
            Err(error) => panic!("later route points should parse: {error}"),
        };
        assert_eq!(route.points.len(), 2);
    }

    #[test]
    fn extract_route_filters_null_island_and_partial_gps_samples() {
        let mk = |lat_deg: Option<f64>, lon_deg: Option<f64>| TelemetrySample {
            t_s: 0,
            watts: None,
            hr_bpm: None,
            cadence_rpm: None,
            speed_kph: None,
            target_watts: None,
            step_index: None,
            erg_bias_pct: None,
            synthetic_route: false,
            lat_deg,
            lon_deg,
            elevation_m: Some(100.0),
            distance_m: None,
            grade_pct: None,
        };
        let samples = vec![
            mk(Some(0.0), Some(0.0)),
            mk(Some(45.5), None),
            mk(Some(45.5), Some(-73.5)),
            mk(Some(45.51), Some(-73.51)),
        ];

        let route = match extract_route_from_samples(&samples, "Filtered Route") {
            Ok(route) => route,
            Err(error) => panic!("valid GPS should remain: {error}"),
        };
        assert_eq!(route.points.len(), 2);
        assert!(
            route
                .points
                .iter()
                .all(|point| !(point.lat_deg == 0.0 && point.lon_deg == 0.0))
        );
    }
}
