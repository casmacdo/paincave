use crate::physiology::js_round;
use crate::protocol::WorkoutStepMode;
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

pub fn to_erg_text(spec: &WorkoutSpec, ftp_watts: u16) -> Result<String, String> {
    let flattened = flatten_workout(spec, ftp_watts)?;
    let mut safe = String::new();
    let mut in_bad = false;
    for ch in spec.name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            safe.push(ch);
            in_bad = false;
        } else if !in_bad {
            safe.push('_');
            in_bad = true;
        }
    }
    let safe_truncated: String = safe.chars().take(60).collect();
    let safe_file_name = if safe_truncated.is_empty() {
        "workout"
    } else {
        &safe_truncated
    };
    let raw_desc = if spec.description.is_empty() {
        spec.name.as_str()
    } else {
        spec.description.as_str()
    };
    let desc: String = raw_desc
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect();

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

    let default_est = js_round(f64::from(ftp_watts) * 0.75) as u16;
    for step in &flattened {
        let start_min = format!("{:.3}", f64::from(step.start_offset_s) / 60.0);
        let end_min = format!(
            "{:.3}",
            f64::from(step.start_offset_s.saturating_add(step.duration_s)) / 60.0
        );
        let w_start = step.watts_start.unwrap_or(default_est);
        let w_end = step.watts_end.unwrap_or(w_start);
        lines.push(format!("{start_min}\t{w_start}"));
        lines.push(format!("{end_min}\t{w_end}"));
    }

    lines.push("[END COURSE DATA]".to_string());
    lines.push(String::new());
    Ok(lines.join("\n"))
}
