use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::physiology::{js_round, to_fixed_dp};
use crate::workout::schema::{
    AtomicStep, FreeRideStep, RampStep, SteadyStep, WORKOUT_CATEGORIES, WorkoutCategory,
    WorkoutSpec, WorkoutStep,
};

const MAX_IMPORT_BYTES: usize = 512 * 1024;
const MAX_IMPORT_STEPS: usize = 100;

fn ensure_step_limit(steps: &[WorkoutStep], kind: &str) -> Result<(), String> {
    if steps.len() > MAX_IMPORT_STEPS {
        return Err(format!(
            "{kind} file contains {} steps, exceeding the {MAX_IMPORT_STEPS}-step limit; simplify or merge steps and re-import",
            steps.len()
        ));
    }
    Ok(())
}

static RE_ZWO_ATTR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"([A-Za-z_][A-Za-z0-9_:-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')"#)
        .unwrap_or_else(|_| unreachable!())
});
static RE_ZWO_WORKOUT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<workout\b[^>]*>([\s\S]*?)</workout>").unwrap_or_else(|_| unreachable!())
});
static RE_ZWO_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<name\b[^>]*>([\s\S]*?)</name>").unwrap_or_else(|_| unreachable!())
});
static RE_ZWO_DESC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<description\b[^>]*>([\s\S]*?)</description>")
        .unwrap_or_else(|_| unreachable!())
});
static RE_ZWO_OPEN_STEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<(SteadyState|Warmup|Cooldown|Ramp|IntervalsT|FreeRide)\b([^>]*)>")
        .unwrap_or_else(|_| unreachable!())
});
static RE_ZWO_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<tag\b([^>]*)/?>").unwrap_or_else(|_| unreachable!()));
static RE_ZWO_TEXTEVENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<textevent\b([^>]*)/?>").unwrap_or_else(|_| unreachable!()));

#[derive(Debug, Clone, Default)]
pub struct ErgMrcImportOptions {
    pub fallback_name: Option<String>,
    pub fallback_ftp_watts: Option<u16>,
    pub format_hint: Option<ErgMrcFormat>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErgMrcFormat {
    Erg,
    Mrc,
}

fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn parse_attributes(attr_text: &str) -> HashMap<String, String> {
    let mut attrs = HashMap::new();
    for caps in RE_ZWO_ATTR.captures_iter(attr_text) {
        let Some(key) = caps.get(1).map(|m| m.as_str().to_ascii_lowercase()) else {
            continue;
        };
        let val = caps
            .get(2)
            .or_else(|| caps.get(3))
            .map(|m| m.as_str())
            .unwrap_or("");
        attrs.insert(key, unescape_xml(val.trim()));
    }
    attrs
}

fn extract_tag_raw<'a>(xml: &'a str, re: &Regex) -> Option<&'a str> {
    let caps = re.captures(xml)?;
    Some(caps.get(1)?.as_str().trim())
}

fn extract_tag_content(xml: &str, re: &Regex) -> Option<String> {
    extract_tag_raw(xml, re).map(unescape_xml)
}

fn clamp_ftp(val: f64) -> f64 {
    to_fixed_dp(val.clamp(0.25, 2.5), 3)
}

fn parse_positive_int(raw: Option<&String>) -> Option<u32> {
    let r = raw?;
    let n: f64 = r.parse().ok()?;
    let rounded = js_round(n);
    if n.is_finite() && rounded >= 1.0 && rounded <= f64::from(u32::MAX) {
        Some(rounded as u32)
    } else {
        None
    }
}

fn parse_cadence(raw: Option<&String>) -> Option<u16> {
    let n = parse_positive_int(raw)?;
    if (40..=140).contains(&n) {
        Some(n as u16)
    } else {
        None
    }
}

fn match_category(raw: Option<&String>) -> Option<WorkoutCategory> {
    let r = raw?;
    let mut normalized = String::new();
    let mut prev_sep = false;
    for ch in r.trim().chars() {
        if ch.is_whitespace() || ch == '-' {
            if !prev_sep {
                normalized.push('_');
                prev_sep = true;
            }
        } else {
            normalized.push(ch.to_ascii_lowercase());
            prev_sep = false;
        }
    }
    if WORKOUT_CATEGORIES.contains(&normalized.as_str()) {
        return WorkoutCategory::from_slug(&normalized);
    }
    if normalized == "sweetspot" {
        return Some(WorkoutCategory::SweetSpot);
    }
    if normalized == "vo2" || normalized == "vo2_max" {
        return Some(WorkoutCategory::Vo2max);
    }
    None
}

fn infer_category_from_steps(steps: &[WorkoutStep]) -> WorkoutCategory {
    let mut max_sustained_ftp = 0.0_f64;
    let mut max_short_ftp = 0.0_f64;

    let mut inspect = |s: &AtomicStep| match s {
        AtomicStep::Steady(st) => {
            if let Some(ftp) = st.target_ftp {
                if st.duration_s >= 180 {
                    max_sustained_ftp = max_sustained_ftp.max(ftp);
                } else {
                    max_short_ftp = max_short_ftp.max(ftp);
                }
            }
        }
        AtomicStep::Ramp(rp) => {
            if let (Some(sf), Some(ef)) = (rp.start_ftp, rp.end_ftp) {
                let avg = (sf + ef) / 2.0;
                if rp.duration_s >= 180 {
                    max_sustained_ftp = max_sustained_ftp.max(avg);
                } else {
                    max_short_ftp = max_short_ftp.max(avg);
                }
            }
        }
        AtomicStep::Slope(_) | AtomicStep::FreeRide(_) => {}
    };

    for step in steps {
        match step {
            WorkoutStep::Repeat(rep) => {
                for inner in &rep.steps {
                    inspect(inner);
                }
            }
            WorkoutStep::Atomic(atomic) => inspect(atomic),
        }
    }

    if max_short_ftp >= 1.45 {
        WorkoutCategory::Sprint
    } else if max_short_ftp >= 1.2 {
        WorkoutCategory::Anaerobic
    } else if max_sustained_ftp >= 1.06 {
        WorkoutCategory::Vo2max
    } else if max_sustained_ftp >= 0.95 {
        WorkoutCategory::Threshold
    } else if max_sustained_ftp >= 0.87 {
        WorkoutCategory::SweetSpot
    } else if max_sustained_ftp >= 0.76 {
        WorkoutCategory::Tempo
    } else if max_sustained_ftp >= 0.56 {
        WorkoutCategory::Endurance
    } else if max_sustained_ftp > 0.0 {
        WorkoutCategory::Recovery
    } else {
        WorkoutCategory::Custom
    }
}

fn strip_extension(filename: &str) -> String {
    let trimmed = filename.trim();
    let lower = trimmed.to_ascii_lowercase();
    let without_ext =
        if lower.ends_with(".zwo") || lower.ends_with(".erg") || lower.ends_with(".mrc") {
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

struct ZwoElement<'a> {
    tag_lower: String,
    attrs_str: &'a str,
    inner: &'a str,
}

fn find_closing_tag_ci(haystack: &str, from: usize, tag_lower: &str) -> Option<(usize, usize)> {
    let bytes = haystack.as_bytes();
    let tag_bytes = tag_lower.as_bytes();
    let mut i = from;
    while i + 2 + tag_bytes.len() < bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1] == b'/'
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
        i += 1;
    }
    None
}

/// Scans top-level ZWO workout step elements without needing regex backreferences.
/// A malformed element (no closing tag, or one that would swallow a later element of the
/// same type) is skipped on its own; it never discards well-formed siblings.
fn scan_zwo_elements(body: &str) -> Vec<ZwoElement<'_>> {
    let mut elements = Vec::new();
    let mut search_from = 0usize;
    // Once no closing tag exists past a position for a tag type, later searches can't succeed either.
    let mut no_close_from: [Option<usize>; 6] = [None; 6];

    while let Some(caps) = RE_ZWO_OPEN_STEP.captures_at(body, search_from) {
        let Some(full_match) = caps.get(0) else {
            break;
        };
        let Some(tag_match) = caps.get(1) else {
            break;
        };
        let tag_lower = tag_match.as_str().to_ascii_lowercase();
        let raw_attrs = caps.get(2).map_or("", |m| m.as_str());

        if let Some(stripped) = raw_attrs.trim_end().strip_suffix('/') {
            elements.push(ZwoElement {
                tag_lower,
                attrs_str: stripped,
                inner: "",
            });
            search_from = full_match.end();
            continue;
        }

        let slot = match tag_lower.as_str() {
            "steadystate" => 0,
            "warmup" => 1,
            "cooldown" => 2,
            "ramp" => 3,
            "intervalst" => 4,
            _ => 5,
        };
        let closable = no_close_from[slot].is_none_or(|p| full_match.end() < p);
        let close = if closable {
            find_closing_tag_ci(body, full_match.end(), &tag_lower)
        } else {
            None
        };
        match close {
            Some((c_start, c_end))
                if !contains_open_tag(&body[full_match.end()..c_start], &tag_lower) =>
            {
                elements.push(ZwoElement {
                    tag_lower,
                    attrs_str: raw_attrs,
                    inner: &body[full_match.end()..c_start],
                });
                search_from = c_end;
            }
            Some(_) => search_from = full_match.end(),
            None => {
                if closable {
                    no_close_from[slot] = Some(full_match.end());
                }
                search_from = full_match.end();
            }
        }
    }
    elements
}

/// Whether `inner` holds a non-self-closing opening tag of the same type, meaning the
/// enclosing element was never closed itself and its closing tag belongs to a later sibling.
fn contains_open_tag(inner: &str, tag_lower: &str) -> bool {
    RE_ZWO_OPEN_STEP.captures_iter(inner).any(|c| {
        c.get(1)
            .is_some_and(|m| m.as_str().eq_ignore_ascii_case(tag_lower))
            && !c
                .get(2)
                .is_some_and(|a| a.as_str().trim_end().ends_with('/'))
    })
}

pub fn import_zwo_xml(xml_text: &str, fallback_name: &str) -> Result<WorkoutSpec, String> {
    if xml_text.len() > MAX_IMPORT_BYTES {
        return Err("Workout .zwo file exceeds 512 KiB limit".to_string());
    }
    let workout_body = extract_tag_raw(xml_text, &RE_ZWO_WORKOUT)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Invalid .zwo file: missing <workout> element".to_string())?;

    let parsed_name = extract_tag_content(xml_text, &RE_ZWO_NAME).unwrap_or_default();
    let name_base = if !parsed_name.is_empty() {
        parsed_name
    } else {
        let stripped = strip_extension(fallback_name);
        if stripped.is_empty() {
            "Imported Workout".to_string()
        } else {
            stripped
        }
    };
    let name: String = name_base.chars().take(120).collect();
    let description: String = extract_tag_content(xml_text, &RE_ZWO_DESC)
        .unwrap_or_default()
        .chars()
        .take(1000)
        .collect();

    let mut category: Option<WorkoutCategory> = None;
    for caps in RE_ZWO_TAG.captures_iter(xml_text) {
        let attrs = parse_attributes(caps.get(1).map_or("", |m| m.as_str()));
        if let Some(matched) = match_category(attrs.get("name")) {
            category = Some(matched);
            break;
        }
    }

    let mut steps: Vec<WorkoutStep> = Vec::new();

    for el in scan_zwo_elements(workout_body) {
        let attrs = parse_attributes(el.attrs_str);
        let text_cue = RE_ZWO_TEXTEVENT.captures(el.inner).and_then(|caps| {
            let ea = parse_attributes(caps.get(1).map_or("", |m| m.as_str()));
            ea.get("message")
                .filter(|m| !m.is_empty())
                .map(|m| m.chars().take(200).collect::<String>())
        });

        match el.tag_lower.as_str() {
            "steadystate" => {
                let Some(dur) = parse_positive_int(attrs.get("duration")) else {
                    continue;
                };
                let Some(power) = attrs.get("power").and_then(|s| s.parse::<f64>().ok()) else {
                    continue;
                };
                if !power.is_finite() || power <= 0.0 {
                    continue;
                }
                steps.push(WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
                    duration_s: dur.clamp(5, 14400),
                    target_ftp: Some(clamp_ftp(power)),
                    target_watts: None,
                    label: None,
                    cadence_rpm: parse_cadence(attrs.get("cadence")),
                    text_cue,
                })));
            }
            "warmup" | "cooldown" | "ramp" => {
                let Some(dur) = parse_positive_int(attrs.get("duration")) else {
                    continue;
                };
                let Some(p_low) = attrs.get("powerlow").and_then(|s| s.parse::<f64>().ok()) else {
                    continue;
                };
                let Some(p_high) = attrs.get("powerhigh").and_then(|s| s.parse::<f64>().ok())
                else {
                    continue;
                };
                if !p_low.is_finite() || !p_high.is_finite() || p_low <= 0.0 || p_high <= 0.0 {
                    continue;
                }
                let start_ftp = clamp_ftp(p_low);
                let end_ftp = clamp_ftp(p_high);
                let clamped_dur = dur.clamp(10, 7200);
                let label = match el.tag_lower.as_str() {
                    "warmup" => Some("Warmup".to_string()),
                    "cooldown" => Some("Cooldown".to_string()),
                    _ => None,
                };
                if (start_ftp - end_ftp).abs() < 0.001 {
                    steps.push(WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
                        duration_s: clamped_dur,
                        target_ftp: Some(start_ftp),
                        target_watts: None,
                        label,
                        cadence_rpm: parse_cadence(attrs.get("cadence")),
                        text_cue,
                    })));
                } else {
                    steps.push(WorkoutStep::Atomic(AtomicStep::Ramp(RampStep {
                        duration_s: clamped_dur,
                        start_ftp: Some(start_ftp),
                        end_ftp: Some(end_ftp),
                        start_watts: None,
                        end_watts: None,
                        label: label.or_else(|| Some("Ramp".to_string())),
                        cadence_rpm: parse_cadence(attrs.get("cadence")),
                        text_cue,
                    })));
                }
            }
            "intervalst" => {
                let Some(repeat) = parse_positive_int(attrs.get("repeat")) else {
                    continue;
                };
                let Some(on_dur) = parse_positive_int(attrs.get("onduration")) else {
                    continue;
                };
                let Some(on_power) = attrs.get("onpower").and_then(|s| s.parse::<f64>().ok())
                else {
                    continue;
                };
                if !on_power.is_finite() || on_power <= 0.0 {
                    continue;
                }
                let off_dur = parse_positive_int(attrs.get("offduration"));
                let off_power = attrs.get("offpower").and_then(|s| s.parse::<f64>().ok());

                let mut block_steps = vec![AtomicStep::Steady(SteadyStep {
                    duration_s: on_dur.clamp(5, 14400),
                    target_ftp: Some(clamp_ftp(on_power)),
                    target_watts: None,
                    label: Some("Work".to_string()),
                    cadence_rpm: parse_cadence(attrs.get("cadence")),
                    text_cue,
                })];
                if let (Some(od), Some(op)) = (off_dur, off_power)
                    && op.is_finite()
                    && op > 0.0
                {
                    block_steps.push(AtomicStep::Steady(SteadyStep {
                        duration_s: od.clamp(5, 14400),
                        target_ftp: Some(clamp_ftp(op)),
                        target_watts: None,
                        label: Some("Recovery".to_string()),
                        cadence_rpm: parse_cadence(attrs.get("cadenceresting")),
                        text_cue: None,
                    }));
                }
                if repeat >= 2 {
                    steps.push(WorkoutStep::repeat(
                        None,
                        repeat.min(50) as u16,
                        block_steps,
                    ));
                } else {
                    for bs in block_steps {
                        steps.push(WorkoutStep::Atomic(bs));
                    }
                }
            }
            "freeride" => {
                let Some(dur) = parse_positive_int(attrs.get("duration")) else {
                    continue;
                };
                steps.push(WorkoutStep::Atomic(AtomicStep::FreeRide(FreeRideStep {
                    duration_s: dur.clamp(5, 14400),
                    resistance_pct: None,
                    label: Some("Free Ride".to_string()),
                    cadence_rpm: parse_cadence(attrs.get("cadence")),
                    text_cue,
                })));
            }
            _ => {}
        }
    }

    if steps.is_empty() {
        return Err("No valid workout intervals found in .zwo file".to_string());
    }

    ensure_step_limit(&steps, ".zwo")?;
    let resolved_cat = category.unwrap_or_else(|| infer_category_from_steps(&steps));
    let mut spec = WorkoutSpec {
        schema_version: 1,
        sport: None,
        name,
        description,
        category: resolved_cat,
        steps,
    };
    spec.validate()?;
    Ok(spec)
}

pub fn import_erg_or_mrc_text(
    text: &str,
    options: &ErgMrcImportOptions,
) -> Result<WorkoutSpec, String> {
    if text.len() > MAX_IMPORT_BYTES {
        return Err("Workout .erg/.mrc file exceeds 512 KiB limit".to_string());
    }
    let mut in_header = false;
    let mut in_data = false;
    let mut is_percent = options.format_hint == Some(ErgMrcFormat::Mrc);
    let mut header_ftp = f64::from(options.fallback_ftp_watts.unwrap_or(250));
    let mut header_description = String::new();
    let mut header_file_name = String::new();
    let mut points: Vec<(f64, f64)> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if upper == "[COURSE HEADER]" {
            in_header = true;
            in_data = false;
            continue;
        }
        if upper == "[END COURSE HEADER]" {
            in_header = false;
            continue;
        }
        if upper == "[COURSE DATA]" {
            in_data = true;
            in_header = false;
            continue;
        }
        if upper == "[END COURSE DATA]" {
            in_data = false;
            continue;
        }

        if in_header {
            if upper.starts_with("FTP") {
                if let Some((_, rhs)) = line.split_once('=')
                    && let Ok(val) = rhs.trim().parse::<f64>()
                    && val.is_finite()
                    && (50.0..=600.0).contains(&val)
                {
                    header_ftp = val;
                }
            } else if upper.starts_with("DESCRIPTION") {
                if let Some((_, rhs)) = line.split_once('=') {
                    header_description = rhs.trim().to_string();
                }
            } else if upper.starts_with("FILE NAME") {
                if let Some((_, rhs)) = line.split_once('=') {
                    header_file_name = rhs.trim().to_string();
                }
            } else if !upper.contains('=') && upper.contains("MINUTES") && upper.contains("PERCENT")
            {
                is_percent = true;
            } else if !upper.contains('=') && upper.contains("MINUTES") && upper.contains("WATTS") {
                is_percent = false;
            }
            continue;
        }

        if in_data {
            let mut parts = line.split_whitespace();
            let (Some(p0), Some(p1)) = (parts.next(), parts.next()) else {
                continue;
            };
            if let (Ok(min), Ok(val)) = (p0.parse::<f64>(), p1.parse::<f64>())
                && min.is_finite()
                && val.is_finite()
                && min >= 0.0
                && val >= 0.0
            {
                points.push((min, val));
            }
        }
    }

    if points.len() < 2 {
        return Err("No valid [COURSE DATA] points found in .erg/.mrc file".to_string());
    }

    let to_ftp_ratio = |raw: f64| {
        if is_percent {
            clamp_ftp(raw / 100.0)
        } else {
            clamp_ftp(raw / header_ftp.max(50.0))
        }
    };

    let mut steps: Vec<WorkoutStep> = Vec::new();
    for pair in points.windows(2) {
        let (a_min, a_val) = pair[0];
        let (b_min, b_val) = pair[1];
        let dur_s = js_round((b_min - a_min) * 60.0);
        if dur_s < 5.0 {
            continue;
        }
        let dur_u32 = dur_s as u32;
        let start_ftp = to_ftp_ratio(a_val);
        let end_ftp = to_ftp_ratio(b_val);

        if (start_ftp - end_ftp).abs() < 0.005 {
            let merged = if let Some(WorkoutStep::Atomic(AtomicStep::Steady(prev))) =
                steps.last_mut()
                && let Some(prev_ftp) = prev.target_ftp
                && (prev_ftp - start_ftp).abs() < 0.005
                && prev.duration_s.saturating_add(dur_u32) <= 14400
            {
                prev.duration_s = prev.duration_s.saturating_add(dur_u32);
                true
            } else {
                false
            };
            if !merged {
                steps.push(WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
                    duration_s: dur_u32.min(14400),
                    target_ftp: Some(start_ftp),
                    target_watts: None,
                    label: None,
                    cadence_rpm: None,
                    text_cue: None,
                })));
            }
        } else {
            steps.push(WorkoutStep::Atomic(AtomicStep::Ramp(RampStep {
                duration_s: dur_u32.clamp(10, 7200),
                start_ftp: Some(start_ftp),
                end_ftp: Some(end_ftp),
                start_watts: None,
                end_watts: None,
                label: None,
                cadence_rpm: None,
                text_cue: None,
            })));
        }
    }

    if steps.is_empty() {
        return Err("Could not extract any valid intervals from .erg/.mrc data".to_string());
    }

    ensure_step_limit(&steps, ".erg/.mrc")?;
    let fb = strip_extension(options.fallback_name.as_deref().unwrap_or(""));
    let hf = strip_extension(&header_file_name);
    let resolved_name_base = if !fb.is_empty() {
        fb
    } else if !hf.is_empty() {
        hf
    } else if !header_description.is_empty() {
        header_description.clone()
    } else {
        "Imported Workout".to_string()
    };
    let name: String = resolved_name_base.chars().take(120).collect();
    let description: String = header_description.chars().take(1000).collect();
    let category = infer_category_from_steps(&steps);

    let mut spec = WorkoutSpec {
        schema_version: 1,
        sport: None,
        name,
        description,
        category,
        steps,
    };
    spec.validate()?;
    Ok(spec)
}

pub fn import_workout_file(
    filename: &str,
    text: &str,
    fallback_ftp_watts: Option<u16>,
) -> Result<WorkoutSpec, String> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".zwo") || text.trim_start().starts_with('<') {
        return import_zwo_xml(text, filename);
    }
    let format_hint = if lower.ends_with(".mrc") {
        Some(ErgMrcFormat::Mrc)
    } else {
        Some(ErgMrcFormat::Erg)
    };
    import_erg_or_mrc_text(
        text,
        &ErgMrcImportOptions {
            fallback_name: Some(filename.to_string()),
            fallback_ftp_watts,
            format_hint,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok<T>(r: Result<T, String>) -> T {
        match r {
            Ok(v) => v,
            Err(e) => panic!("unexpected error: {e}"),
        }
    }

    fn expect_err<T>(r: Result<T, String>) -> String {
        match r {
            Ok(_) => panic!("expected an error"),
            Err(e) => e,
        }
    }

    fn zwo(body: &str) -> String {
        format!("<workout_file><name>T</name><workout>{body}</workout></workout_file>")
    }

    #[test]
    fn erg_over_step_limit_is_an_error_not_truncated() {
        let mut text =
            String::from("[COURSE HEADER]\nMINUTES PERCENT\n[END COURSE HEADER]\n[COURSE DATA]\n");
        for i in 0..=100 {
            let pct = if i % 2 == 0 { 50 } else { 90 };
            text.push_str(&format!("{} {pct}\n{} {pct}\n", i * 2, i * 2 + 1));
        }
        text.push_str("[END COURSE DATA]\n");
        let err = expect_err(import_erg_or_mrc_text(
            &text,
            &ErgMrcImportOptions::default(),
        ));
        assert!(err.contains("100-step limit"), "{err}");
    }

    #[test]
    fn unclosed_zwo_tag_only_skips_itself() {
        let xml = zwo(concat!(
            r#"<SteadyState Duration="300" Power="0.5">"#,
            r#"<SteadyState Duration="300" Power="0.6"></SteadyState>"#,
            r#"<SteadyState Duration="300" Power="0.7"></SteadyState>"#,
        ));
        let spec = ok(import_zwo_xml(&xml, "t.zwo"));
        assert_eq!(spec.steps.len(), 2);
    }

    #[test]
    fn spaced_self_closing_zwo_tag_does_not_swallow_siblings() {
        let xml = zwo(concat!(
            r#"<Warmup Duration="300" PowerLow="0.4" PowerHigh="0.6" / >"#,
            r#"<Warmup Duration="300" PowerLow="0.4" PowerHigh="0.7"></Warmup>"#,
        ));
        let spec = ok(import_zwo_xml(&xml, "t.zwo"));
        assert_eq!(spec.steps.len(), 2);
    }
}
