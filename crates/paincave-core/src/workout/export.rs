use crate::physiology::js_round;
use crate::protocol::{FlattenedStep, WorkoutStepMode};
use crate::workout::flatten::flatten_workout;
use crate::workout::schema::WorkoutSpec;

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if (ch as u32) < 0x20 && !matches!(ch, '\t' | '\n' | '\r') {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn fmt_ftp(watts: u16, ftp_watts: u16) -> String {
    format!("{:.3}", f64::from(watts) / f64::from(ftp_watts))
}

pub fn to_zwo_xml(spec: &WorkoutSpec, ftp_watts: u16) -> Result<String, String> {
    let flattened = flatten_workout(spec, ftp_watts)?;
    let mut lines = vec![
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_string(),
        "<workout_file>".to_string(),
        "  <author>PainCave</author>".to_string(),
        format!("  <name>{}</name>", escape_xml(&spec.name)),
        format!(
            "  <description>{}</description>",
            escape_xml(&spec.description)
        ),
        "  <sportType>bike</sportType>".to_string(),
        format!(
            "  <tags><tag name=\"{}\"/></tags>",
            escape_xml(spec.category.as_str())
        ),
        "  <workout>".to_string(),
    ];

    for step in &flattened {
        let cadence_attr = step
            .cadence_rpm
            .map_or_else(String::new, |c| format!(" Cadence=\"{c}\""));
        let text_child = step.text_cue.as_deref().map_or_else(String::new, |cue| {
            format!(
                "\n      <textevent timeoffset=\"0\" message=\"{}\"/>\n    ",
                escape_xml(cue)
            )
        });

        if step.mode == WorkoutStepMode::Erg
            && let (Some(ws), Some(we)) = (step.watts_start, step.watts_end)
        {
            if ws == we {
                let power = fmt_ftp(ws, ftp_watts);
                if text_child.is_empty() {
                    lines.push(format!(
                        "    <SteadyState Duration=\"{}\" Power=\"{power}\"{cadence_attr}/>",
                        step.duration_s
                    ));
                } else {
                    lines.push(format!(
                        "    <SteadyState Duration=\"{}\" Power=\"{power}\"{cadence_attr}>{text_child}</SteadyState>",
                        step.duration_s
                    ));
                }
            } else {
                let tag = if we > ws { "Warmup" } else { "Cooldown" };
                let p_low = fmt_ftp(ws, ftp_watts);
                let p_high = fmt_ftp(we, ftp_watts);
                if text_child.is_empty() {
                    lines.push(format!(
                        "    <{tag} Duration=\"{}\" PowerLow=\"{p_low}\" PowerHigh=\"{p_high}\"{cadence_attr}/>",
                        step.duration_s
                    ));
                } else {
                    lines.push(format!(
                        "    <{tag} Duration=\"{}\" PowerLow=\"{p_low}\" PowerHigh=\"{p_high}\"{cadence_attr}>{text_child}</{tag}>",
                        step.duration_s
                    ));
                }
            }
        } else {
            let flat_road = if step.mode == WorkoutStepMode::Slope {
                "0"
            } else {
                "1"
            };
            if text_child.is_empty() {
                lines.push(format!(
                    "    <FreeRide Duration=\"{}\" FlatRoad=\"{flat_road}\"{cadence_attr}/>",
                    step.duration_s
                ));
            } else {
                lines.push(format!(
                    "    <FreeRide Duration=\"{}\" FlatRoad=\"{flat_road}\"{cadence_attr}>{text_child}</FreeRide>",
                    step.duration_s
                ));
            }
        }
    }

    lines.push("  </workout>".to_string());
    lines.push("</workout_file>".to_string());
    lines.push(String::new());
    Ok(lines.join("\n"))
}

fn safe_file_stem(name: &str) -> String {
    let mut safe = String::new();
    let mut in_bad = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            safe.push(ch);
            in_bad = false;
        } else if !in_bad {
            safe.push('_');
            in_bad = true;
        }
    }
    let truncated: String = safe.chars().take(60).collect();
    if truncated.is_empty() {
        "workout".to_owned()
    } else {
        truncated
    }
}

fn single_line_description(spec: &WorkoutSpec) -> String {
    let raw_desc = if spec.description.is_empty() {
        spec.name.as_str()
    } else {
        spec.description.as_str()
    };
    raw_desc
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect()
}

/// Emit start/end `(minutes, value)` rows for each step, formatting the value column via `fmt_value`.
fn course_data_lines(
    flattened: &[FlattenedStep],
    ftp_watts: u16,
    fmt_value: impl Fn(u16) -> String,
) -> Vec<String> {
    let default_est = js_round(f64::from(ftp_watts) * 0.75) as u16;
    let mut lines = Vec::with_capacity(flattened.len() * 2);
    for step in flattened {
        let start_min = format!("{:.3}", f64::from(step.start_offset_s) / 60.0);
        let end_min = format!(
            "{:.3}",
            f64::from(step.start_offset_s.saturating_add(step.duration_s)) / 60.0
        );
        let w_start = step.watts_start.unwrap_or(default_est);
        let w_end = step.watts_end.unwrap_or(w_start);
        lines.push(format!("{start_min}\t{}", fmt_value(w_start)));
        lines.push(format!("{end_min}\t{}", fmt_value(w_end)));
    }
    lines
}

pub fn to_erg_text(spec: &WorkoutSpec, ftp_watts: u16) -> Result<String, String> {
    let flattened = flatten_workout(spec, ftp_watts)?;
    let safe_file_name = safe_file_stem(&spec.name);
    let desc = single_line_description(spec);

    let mut lines = vec![
        "[COURSE HEADER]".to_string(),
        "VERSION = 2".to_string(),
        "UNITS = ENGLISH".to_string(),
        format!("DESCRIPTION = {desc}"),
        format!("FILE NAME = {safe_file_name}.erg"),
        format!("FTP = {ftp_watts}"),
        "MINUTES WATTS".to_string(),
        "[END COURSE HEADER]".to_string(),
        "[COURSE DATA]".to_string(),
    ];
    lines.extend(course_data_lines(&flattened, ftp_watts, |w| w.to_string()));
    lines.push("[END COURSE DATA]".to_string());
    lines.push(String::new());
    Ok(lines.join("\n"))
}

/// MRC (`MINUTES PERCENT`) export: targets are percent of FTP rather than absolute watts.
pub fn to_mrc_text(spec: &WorkoutSpec, ftp_watts: u16) -> Result<String, String> {
    let flattened = flatten_workout(spec, ftp_watts)?;
    let safe_file_name = safe_file_stem(&spec.name);
    let desc = single_line_description(spec);

    let mut lines = vec![
        "[COURSE HEADER]".to_string(),
        "VERSION = 2".to_string(),
        "UNITS = ENGLISH".to_string(),
        format!("DESCRIPTION = {desc}"),
        format!("FILE NAME = {safe_file_name}.mrc"),
        "MINUTES PERCENT".to_string(),
        "[END COURSE HEADER]".to_string(),
        "[COURSE DATA]".to_string(),
    ];
    lines.extend(course_data_lines(&flattened, ftp_watts, |w| {
        format!("{:.1}", f64::from(w) * 100.0 / f64::from(ftp_watts))
    }));
    lines.push("[END COURSE DATA]".to_string());
    lines.push(String::new());
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Result<WorkoutSpec, serde_json::Error> {
        serde_json::from_value(serde_json::json!({
            "schema_version": 1,
            "name": "Over/Under: 2x",
            "description": "line1\nline2",
            "category": "threshold",
            "steps": [
                { "type": "steady", "duration_s": 600, "target_ftp": 0.5 },
                { "type": "repeat", "count": 2, "steps": [
                    { "type": "steady", "duration_s": 300, "target_watts": 250 }
                ]}
            ]
        }))
    }

    #[test]
    fn mrc_uses_percent_of_ftp_and_mrc_header() -> Result<(), String> {
        let text = to_mrc_text(&spec().map_err(|e| e.to_string())?, 250)?;
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.contains(&"MINUTES PERCENT"));
        assert!(!text.contains("MINUTES WATTS"));
        assert!(!text.contains("FTP ="));
        assert!(text.contains("FILE NAME = Over_Under_2x.mrc"));
        assert!(text.contains("DESCRIPTION = line1 line2"));
        let data_start = lines
            .iter()
            .position(|l| *l == "[COURSE DATA]")
            .unwrap_or(0);
        assert_eq!(lines[data_start + 1], "0.000\t50.0");
        assert_eq!(lines[data_start + 2], "10.000\t50.0");
        assert_eq!(lines[data_start + 3], "10.000\t100.0");
        assert!(text.ends_with("[END COURSE DATA]\n"));
        Ok(())
    }

    #[test]
    fn erg_output_still_uses_absolute_watts() -> Result<(), String> {
        let text = to_erg_text(&spec().map_err(|e| e.to_string())?, 250)?;
        assert!(text.contains("FTP = 250"));
        assert!(text.contains("MINUTES WATTS"));
        assert!(text.contains("0.000\t125\n10.000\t125\n10.000\t250"));
        Ok(())
    }
}
