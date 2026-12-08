use serde::{Deserialize, Serialize};

use crate::physiology::to_fixed_dp;
use crate::protocol::RoutePoint;

const MAX_GPX_BYTES: usize = 5 * 1024 * 1024;
const MAX_GPX_RAW_POINTS: usize = 100_000;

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

fn find_tag_text(xml: &str, tag: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let needle = format!("<{tag}");
    let start = lower.find(&needle)?;
    let open_end = lower[start..].find('>')? + start + 1;
    let close = format!("</{tag}>");
    let end = lower[open_end..].find(&close)? + open_end;
    Some(unescape_xml(xml[open_end..end].trim()))
}

fn find_route_name(xml: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    for container in ["trk", "rte"] {
        let open = format!("<{container}");
        let close = format!("</{container}>");
        if let Some(start) = lower.find(&open)
            && let Some(open_end_rel) = lower[start..].find('>')
        {
            let body_start = start + open_end_rel + 1;
            let body_end = lower[body_start..]
                .find(&close)
                .map_or(xml.len(), |rel| body_start + rel);
            if let Some(name) = find_tag_text(&xml[body_start..body_end], "name")
                && !name.is_empty()
            {
                return Some(name);
            }
        }
    }
    find_tag_text(xml, "name")
}

fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn find_attribute(open_tag: &str, name: &str) -> Option<f64> {
    let lower = open_tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let pos = lower.find(&needle)? + needle.len();
    let rest = open_tag[pos..].trim_start();
    let quote = rest.as_bytes().first().copied()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let value_end = rest[1..].find(char::from(quote))? + 1;
    rest[1..value_end].trim().parse::<f64>().ok()
}

fn find_next_point(xml: &str, offset: usize) -> Option<(usize, usize, String)> {
    let lower = xml[offset..].to_ascii_lowercase();
    let trk = lower.find("<trkpt");
    let rte = lower.find("<rtept");
    let relative = match (trk, rte) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }?;
    let start = offset + relative;
    let open_end = xml[start..].find('>')? + start + 1;
    let open_tag = &xml[start..open_end];
    if open_tag.trim_end().ends_with("/>") {
        return Some((open_end, open_end, open_tag.to_string()));
    }
    let close = if open_tag.to_ascii_lowercase().starts_with("<trkpt") {
        "</trkpt>"
    } else {
        "</rtept>"
    };
    let lower_tail = xml[open_end..].to_ascii_lowercase();
    let next_open = match (lower_tail.find("<trkpt"), lower_tail.find("<rtept")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    let close_rel = lower_tail.find(close);
    let block_end = match (close_rel, next_open) {
        (Some(c), Some(n)) if n < c => open_end,
        (Some(c), _) => open_end + c + close.len(),
        (None, _) => open_end,
    };
    Some((open_end, block_end, open_tag.to_string()))
}

fn strip_fallback_name(fallback: &str) -> String {
    let trimmed = fallback.trim();
    if trimmed.to_ascii_lowercase().ends_with(".gpx") {
        trimmed[..trimmed.len() - 4].trim().to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn parse_gpx_route(gpx_xml: &str, fallback_name: &str) -> Result<AnalyzedRoute, String> {
    if gpx_xml.len() > MAX_GPX_BYTES {
        return Err("GPX file exceeds 5 MiB size limit".to_string());
    }
    let mut raw_points: Vec<RoutePoint> = Vec::new();
    let mut offset = 0usize;
    while raw_points.len() < MAX_GPX_RAW_POINTS {
        let Some((open_end, block_end, open_tag)) = find_next_point(gpx_xml, offset) else {
            break;
        };
        let lat_deg = find_attribute(&open_tag, "lat");
        let lon_deg = find_attribute(&open_tag, "lon");
        let elevation_m = find_tag_text(&gpx_xml[open_end..block_end], "ele")
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        if let (Some(lat_deg), Some(lon_deg)) = (lat_deg, lon_deg) {
            raw_points.push(RoutePoint {
                lat_deg,
                lon_deg,
                elevation_m,
            });
        }
        offset = block_end;
    }

    let mut filtered: Vec<RoutePoint> = Vec::new();
    for point in raw_points {
        if !point.lat_deg.is_finite()
            || !point.lon_deg.is_finite()
            || !point.elevation_m.is_finite()
            || !(-90.0..=90.0).contains(&point.lat_deg)
            || !(-180.0..=180.0).contains(&point.lon_deg)
            || (point.lat_deg == 0.0 && point.lon_deg == 0.0)
            || !(-500.0..=9000.0).contains(&point.elevation_m)
        {
            continue;
        }
        if let Some(previous) = filtered.last()
            && haversine_meters(previous, &point) < 1.0
        {
            continue;
        }
        filtered.push(point);
    }
    if filtered.len() < 2 {
        return Err("Route must contain at least 2 distinct GPS points".to_string());
    }

    let mut points = if filtered.len() <= 5000 {
        filtered
    } else {
        let step = ((filtered.len() - 1) as f64) / 4999.0;
        (0..5000)
            .map(|index| {
                let idx = ((index as f64) * step).round() as usize;
                filtered[idx.min(filtered.len() - 1)]
            })
            .collect()
    };
    if points.len() >= 3 {
        let smoothed = points.clone();
        for index in 1..points.len() - 1 {
            points[index].elevation_m = to_fixed_dp(
                0.25 * smoothed[index - 1].elevation_m
                    + 0.5 * smoothed[index].elevation_m
                    + 0.25 * smoothed[index + 1].elevation_m,
                2,
            );
        }
    }
    for point in &mut points {
        point.lat_deg = to_fixed_dp(point.lat_deg, 6);
        point.lon_deg = to_fixed_dp(point.lon_deg, 6);
        point.elevation_m = to_fixed_dp(point.elevation_m, 2);
    }

    let mut distance_m = 0.0_f64;
    let mut ascent_m = 0.0_f64;
    let mut descent_m = 0.0_f64;
    let mut max_grade_pct = 0.0_f64;
    let mut min_elevation = points[0].elevation_m;
    let mut max_elevation = points[0].elevation_m;
    for index in 0..points.len() {
        let point = &points[index];
        min_elevation = min_elevation.min(point.elevation_m);
        max_elevation = max_elevation.max(point.elevation_m);
        if index == 0 {
            continue;
        }
        let previous = &points[index - 1];
        let segment_m = haversine_meters(previous, point);
        if segment_m < 0.5 {
            continue;
        }
        distance_m += segment_m;
        let delta = point.elevation_m - previous.elevation_m;
        if delta > 0.0 {
            ascent_m += delta;
        } else if delta < 0.0 {
            descent_m += -delta;
        }
        let grade = ((delta / segment_m) * 100.0).clamp(-15.0, 22.0);
        if grade > max_grade_pct {
            max_grade_pct = grade;
        }
    }
    if distance_m <= 0.0 {
        return Err("Route has zero horizontal distance".to_string());
    }
    let name = find_route_name(gpx_xml)
        .map(|value| value.trim().chars().take(140).collect::<String>())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            let fallback = strip_fallback_name(fallback_name);
            if fallback.is_empty() {
                "Imported Route".to_string()
            } else {
                fallback
            }
        });

    Ok(AnalyzedRoute {
        name,
        points,
        distance_m: to_fixed_dp(distance_m, 1),
        total_ascent_m: to_fixed_dp(ascent_m, 1),
        total_descent_m: to_fixed_dp(descent_m, 1),
        max_grade_pct: to_fixed_dp(max_grade_pct, 1),
        min_elevation_m: to_fixed_dp(min_elevation, 1),
        max_elevation_m: to_fixed_dp(max_elevation, 1),
    })
}
