//! Pure-Rust workout interval tree & draft mutation logic (tested natively without WASM).

use paincave_core::protocol::FlattenedStep;
use paincave_core::workout::{
    AnyWorkoutSpec, AtomicStep, SteadyStep, WorkoutCategory, WorkoutSpec, WorkoutStep,
    flatten_workout,
};

use crate::api::WorkoutRecord;
use crate::i18n::{Locale, tr};

pub fn build_quick_spec(
    name: String,
    mins: u32,
    target_pct: u32,
    warmup_s: u32,
    intervals: u32,
    locale: Locale,
) -> WorkoutSpec {
    let pct = f64::from(target_pct.clamp(40, 150)) / 100.0;
    let total_main = mins.saturating_sub(15).max(5) * 60;
    let warmup_label = tr(locale, "workouts.step_warmup").to_owned();
    let work_label = tr(locale, "workouts.step_work").to_owned();
    let recovery_label = tr(locale, "workouts.step_recovery").to_owned();
    let cooldown_label = tr(locale, "workouts.step_cooldown").to_owned();
    let main_set_label = tr(locale, "workouts.step_main_set").to_owned();
    let steps = if intervals > 1 {
        let rep_work = (total_main / intervals).clamp(120, 1200);
        let rep_rest = (rep_work / 2).clamp(90, 300);
        vec![
            WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
                duration_s: warmup_s.max(300),
                target_ftp: Some(0.55),
                target_watts: None,
                cadence_rpm: Some(88),
                label: Some(warmup_label),
                text_cue: None,
            })),
            WorkoutStep::repeat(
                None,
                (intervals as u16).clamp(2, 50),
                vec![
                    AtomicStep::Steady(SteadyStep {
                        duration_s: rep_work,
                        target_ftp: Some(pct),
                        target_watts: None,
                        cadence_rpm: Some(92),
                        label: Some(work_label),
                        text_cue: None,
                    }),
                    AtomicStep::Steady(SteadyStep {
                        duration_s: rep_rest,
                        target_ftp: Some(0.55),
                        target_watts: None,
                        cadence_rpm: Some(85),
                        label: Some(recovery_label),
                        text_cue: None,
                    }),
                ],
            ),
            WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
                duration_s: 300,
                target_ftp: Some(0.50),
                target_watts: None,
                cadence_rpm: Some(84),
                label: Some(cooldown_label),
                text_cue: None,
            })),
        ]
    } else {
        vec![
            WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
                duration_s: warmup_s.max(300),
                target_ftp: Some(0.55),
                target_watts: None,
                cadence_rpm: Some(88),
                label: Some(warmup_label),
                text_cue: None,
            })),
            WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
                duration_s: total_main,
                target_ftp: Some(pct),
                target_watts: None,
                cadence_rpm: Some(92),
                label: Some(main_set_label),
                text_cue: None,
            })),
            WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
                duration_s: 300,
                target_ftp: Some(0.50),
                target_watts: None,
                cadence_rpm: Some(85),
                label: Some(cooldown_label),
                text_cue: None,
            })),
        ]
    };
    WorkoutSpec {
        schema_version: 1,
        sport: Some("cycling".to_owned()),
        name,
        description: tr(locale, "workouts.builder_description").to_owned(),
        category: WorkoutCategory::Custom,
        steps,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntervalEditorPath {
    pub top_index: usize,
    pub repeat_inner_index: Option<usize>,
    pub repeat_rep_index: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntervalEditorItem {
    pub path: IntervalEditorPath,
    pub flat_index: usize,
    pub step: FlattenedStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntervalTargetMode {
    SteadyFtp,
    SteadyWatts,
    RampFtp,
    RampWatts,
    Slope,
    FreeRide,
}

impl IntervalTargetMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SteadyFtp => "steady_ftp",
            Self::SteadyWatts => "steady_watts",
            Self::RampFtp => "ramp_ftp",
            Self::RampWatts => "ramp_watts",
            Self::Slope => "slope",
            Self::FreeRide => "free_ride",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntervalEditDraft {
    pub duration_s: u32,
    pub target_mode: IntervalTargetMode,
    pub start_pct: u32,
    pub end_pct: u32,
    pub start_watts: u16,
    pub end_watts: u16,
    pub grade_pct: f64,
    pub resistance_pct: f64,
    pub cadence_rpm: Option<u16>,
    pub label: String,
}

pub fn cycling_spec_from_record(record: &WorkoutRecord) -> Option<WorkoutSpec> {
    match record.parsed_spec() {
        Some(AnyWorkoutSpec::Cycling(spec)) => Some(spec),
        _ => None,
    }
}

pub fn interval_editor_items(spec: &WorkoutSpec, ftp_watts: u16) -> Vec<IntervalEditorItem> {
    let mut paths = Vec::new();
    for (top_index, step) in spec.steps.iter().enumerate() {
        match step {
            WorkoutStep::Repeat(repeat) => {
                for (rep_index, _) in (0..repeat.count).enumerate() {
                    for (inner_index, _) in repeat.steps.iter().enumerate() {
                        paths.push(IntervalEditorPath {
                            top_index,
                            repeat_inner_index: Some(inner_index),
                            repeat_rep_index: Some(rep_index),
                        });
                    }
                }
            }
            WorkoutStep::Atomic(_) => paths.push(IntervalEditorPath {
                top_index,
                repeat_inner_index: None,
                repeat_rep_index: None,
            }),
        }
    }

    flatten_workout(spec, ftp_watts.max(50))
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .filter_map(|(flat_index, step)| {
            paths
                .get(flat_index)
                .cloned()
                .map(|path| IntervalEditorItem {
                    path,
                    flat_index,
                    step,
                })
        })
        .collect()
}

pub fn get_interval_atomic_step(
    spec: &WorkoutSpec,
    path: &IntervalEditorPath,
) -> Option<AtomicStep> {
    match spec.steps.get(path.top_index)? {
        WorkoutStep::Atomic(atomic) if path.repeat_inner_index.is_none() => Some(atomic.clone()),
        WorkoutStep::Repeat(repeat) => {
            let inner_index = path.repeat_inner_index?;
            repeat.steps.get(inner_index).cloned()
        }
        _ => None,
    }
}

pub fn interval_draft_from_atomic(atomic: &AtomicStep, ftp_watts: u16) -> IntervalEditDraft {
    match atomic {
        AtomicStep::Steady(step) => {
            if let Some(watts) = step.target_watts {
                IntervalEditDraft {
                    duration_s: step.duration_s,
                    target_mode: IntervalTargetMode::SteadyWatts,
                    start_pct: ((f64::from(watts) / f64::from(ftp_watts.max(50)) * 100.0).round()
                        as u32)
                        .clamp(1, 300),
                    end_pct: 0,
                    start_watts: watts,
                    end_watts: watts,
                    grade_pct: 0.0,
                    resistance_pct: 20.0,
                    cadence_rpm: step.cadence_rpm,
                    label: step.label.clone().unwrap_or_default(),
                }
            } else {
                IntervalEditDraft {
                    duration_s: step.duration_s,
                    target_mode: IntervalTargetMode::SteadyFtp,
                    start_pct: ((step.target_ftp.unwrap_or(1.0) * 100.0).round() as u32)
                        .clamp(1, 300),
                    end_pct: 0,
                    start_watts: ((step.target_ftp.unwrap_or(1.0) * f64::from(ftp_watts)).round()
                        as u16)
                        .clamp(1, 2500),
                    end_watts: 0,
                    grade_pct: 0.0,
                    resistance_pct: 20.0,
                    cadence_rpm: step.cadence_rpm,
                    label: step.label.clone().unwrap_or_default(),
                }
            }
        }
        AtomicStep::Ramp(step) => {
            if let (Some(start_watts), Some(end_watts)) = (step.start_watts, step.end_watts) {
                IntervalEditDraft {
                    duration_s: step.duration_s,
                    target_mode: IntervalTargetMode::RampWatts,
                    start_pct: ((f64::from(start_watts) / f64::from(ftp_watts.max(50)) * 100.0)
                        .round() as u32)
                        .clamp(1, 300),
                    end_pct: ((f64::from(end_watts) / f64::from(ftp_watts.max(50)) * 100.0).round()
                        as u32)
                        .clamp(1, 300),
                    start_watts,
                    end_watts,
                    grade_pct: 0.0,
                    resistance_pct: 20.0,
                    cadence_rpm: step.cadence_rpm,
                    label: step.label.clone().unwrap_or_default(),
                }
            } else {
                IntervalEditDraft {
                    duration_s: step.duration_s,
                    target_mode: IntervalTargetMode::RampFtp,
                    start_pct: ((step.start_ftp.unwrap_or(1.0) * 100.0).round() as u32)
                        .clamp(1, 300),
                    end_pct: ((step.end_ftp.unwrap_or(1.0) * 100.0).round() as u32).clamp(1, 300),
                    start_watts: ((step.start_ftp.unwrap_or(1.0) * f64::from(ftp_watts)).round()
                        as u16)
                        .clamp(1, 2500),
                    end_watts: ((step.end_ftp.unwrap_or(1.0) * f64::from(ftp_watts)).round()
                        as u16)
                        .clamp(1, 2500),
                    grade_pct: 0.0,
                    resistance_pct: 20.0,
                    cadence_rpm: step.cadence_rpm,
                    label: step.label.clone().unwrap_or_default(),
                }
            }
        }
        AtomicStep::Slope(step) => IntervalEditDraft {
            duration_s: step.duration_s,
            target_mode: IntervalTargetMode::Slope,
            start_pct: 0,
            end_pct: 0,
            start_watts: 0,
            end_watts: 0,
            grade_pct: step.grade_pct,
            resistance_pct: 20.0,
            cadence_rpm: step.cadence_rpm,
            label: step.label.clone().unwrap_or_default(),
        },
        AtomicStep::FreeRide(step) => IntervalEditDraft {
            duration_s: step.duration_s,
            target_mode: IntervalTargetMode::FreeRide,
            start_pct: 0,
            end_pct: 0,
            start_watts: 0,
            end_watts: 0,
            grade_pct: 0.0,
            resistance_pct: step.resistance_pct.unwrap_or(20.0),
            cadence_rpm: step.cadence_rpm,
            label: step.label.clone().unwrap_or_default(),
        },
    }
}

pub fn apply_interval_edit_draft(
    spec: &mut WorkoutSpec,
    path: &IntervalEditorPath,
    draft: &IntervalEditDraft,
    locale: Locale,
) -> Result<IntervalEditorPath, String> {
    let atomic = get_interval_atomic_step(spec, path)
        .ok_or_else(|| tr(locale, "workouts.editor_err_missing").to_owned())?;
    let mut updated = atomic.clone();

    let label = if draft.label.trim().is_empty() {
        None
    } else {
        Some(draft.label.trim().to_owned())
    };

    match &mut updated {
        AtomicStep::Steady(step) => {
            if !matches!(
                draft.target_mode,
                IntervalTargetMode::SteadyFtp | IntervalTargetMode::SteadyWatts
            ) {
                return Err(tr(locale, "workouts.editor_err_steady_mode").to_owned());
            }
            step.duration_s = draft.duration_s;
            match draft.target_mode {
                IntervalTargetMode::SteadyFtp => {
                    if !(1..=300).contains(&draft.start_pct) {
                        return Err(tr(locale, "workouts.editor_err_ftp_range").to_owned());
                    }
                    step.target_ftp = Some(f64::from(draft.start_pct) / 100.0);
                    step.target_watts = None;
                }
                IntervalTargetMode::SteadyWatts => {
                    if !(1..=2500).contains(&draft.start_watts) {
                        return Err(tr(locale, "workouts.editor_err_watts_range").to_owned());
                    }
                    step.target_ftp = None;
                    step.target_watts = Some(draft.start_watts);
                }
                _ => unreachable!(),
            }
            step.cadence_rpm = draft.cadence_rpm;
            step.label = label;
        }
        AtomicStep::Ramp(step) => {
            if !matches!(
                draft.target_mode,
                IntervalTargetMode::RampFtp | IntervalTargetMode::RampWatts
            ) {
                return Err(tr(locale, "workouts.editor_err_ramp_mode").to_owned());
            }
            step.duration_s = draft.duration_s;
            match draft.target_mode {
                IntervalTargetMode::RampFtp => {
                    if !(1..=300).contains(&draft.start_pct) || !(1..=300).contains(&draft.end_pct)
                    {
                        return Err(tr(locale, "workouts.editor_err_ramp_ftp_range").to_owned());
                    }
                    step.start_ftp = Some(f64::from(draft.start_pct) / 100.0);
                    step.end_ftp = Some(f64::from(draft.end_pct) / 100.0);
                    step.start_watts = None;
                    step.end_watts = None;
                }
                IntervalTargetMode::RampWatts => {
                    if !(1..=2500).contains(&draft.start_watts)
                        || !(1..=2500).contains(&draft.end_watts)
                    {
                        return Err(tr(locale, "workouts.editor_err_ramp_watts_range").to_owned());
                    }
                    step.start_ftp = None;
                    step.end_ftp = None;
                    step.start_watts = Some(draft.start_watts);
                    step.end_watts = Some(draft.end_watts);
                }
                _ => unreachable!(),
            }
            step.cadence_rpm = draft.cadence_rpm;
            step.label = label;
        }
        AtomicStep::Slope(step) => {
            if draft.target_mode != IntervalTargetMode::Slope {
                return Err(tr(locale, "workouts.editor_err_slope_mode").to_owned());
            }
            step.duration_s = draft.duration_s;
            if !(-10.0..=20.0).contains(&draft.grade_pct) {
                return Err(tr(locale, "workouts.editor_err_grade_range").to_owned());
            }
            step.grade_pct = draft.grade_pct;
            step.cadence_rpm = draft.cadence_rpm;
            step.label = label;
        }
        AtomicStep::FreeRide(step) => {
            if draft.target_mode != IntervalTargetMode::FreeRide {
                return Err(tr(locale, "workouts.editor_err_free_mode").to_owned());
            }
            step.duration_s = draft.duration_s;
            if !(0.0..=100.0).contains(&draft.resistance_pct) {
                return Err(tr(locale, "workouts.editor_err_resistance_range").to_owned());
            }
            step.resistance_pct = Some(draft.resistance_pct);
            step.cadence_rpm = draft.cadence_rpm;
            step.label = label;
        }
    }

    updated.validate()?;

    if let (Some(rep_index), Some(inner_index)) = (path.repeat_rep_index, path.repeat_inner_index) {
        let repeat = match spec.steps.get(path.top_index) {
            Some(WorkoutStep::Repeat(repeat)) => repeat.clone(),
            _ => return Err(tr(locale, "workouts.editor_err_repeat_missing").to_owned()),
        };
        let mut expanded =
            Vec::with_capacity(usize::from(repeat.count).saturating_mul(repeat.steps.len()));
        for current_rep in 0..usize::from(repeat.count) {
            for (current_inner, atomic) in repeat.steps.iter().enumerate() {
                let selected = current_rep == rep_index && current_inner == inner_index;
                expanded.push(WorkoutStep::Atomic(if selected {
                    updated.clone()
                } else {
                    atomic.clone()
                }));
            }
        }
        spec.steps.splice(path.top_index..=path.top_index, expanded);

        spec.validate()?;
        return Ok(IntervalEditorPath {
            top_index: path.top_index + rep_index * repeat.steps.len() + inner_index,
            repeat_inner_index: None,
            repeat_rep_index: None,
        });
    }

    match spec.steps.get_mut(path.top_index) {
        Some(WorkoutStep::Atomic(current)) if path.repeat_inner_index.is_none() => {
            *current = updated;
        }
        Some(WorkoutStep::Repeat(repeat)) => {
            let inner_index = path
                .repeat_inner_index
                .ok_or_else(|| tr(locale, "workouts.editor_err_repeat_invalid").to_owned())?;
            let current = repeat
                .steps
                .get_mut(inner_index)
                .ok_or_else(|| tr(locale, "workouts.editor_err_repeat_missing").to_owned())?;
            *current = updated;
        }
        _ => return Err(tr(locale, "workouts.editor_err_missing").to_owned()),
    }

    spec.validate()?;
    Ok(path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steady(duration_s: u32, ftp: f64, label: &str) -> AtomicStep {
        AtomicStep::Steady(SteadyStep {
            duration_s,
            target_ftp: Some(ftp),
            target_watts: None,
            cadence_rpm: Some(90),
            label: Some(label.to_owned()),
            text_cue: None,
        })
    }

    #[test]
    fn loading_edit_state_returns_the_selected_record_spec() {
        let first = WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "First workout".to_owned(),
            description: "First description".to_owned(),
            category: WorkoutCategory::Endurance,
            steps: vec![WorkoutStep::Atomic(steady(300, 0.55, "Warm-up"))],
        };
        let selected = WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Selected workout".to_owned(),
            description: "Selected description".to_owned(),
            category: WorkoutCategory::Vo2max,
            steps: vec![WorkoutStep::Atomic(steady(600, 1.18, "VO2 effort"))],
        };

        let Ok(spec_value) = serde_json::to_value(AnyWorkoutSpec::Cycling(selected.clone())) else {
            panic!("failed to serialize selected workout");
        };
        let record = WorkoutRecord {
            id: "selected-id".to_owned(),
            sport: Some("cycling".to_owned()),
            name: selected.name.clone(),
            description: selected.description.clone(),
            category: selected.category.as_str().to_owned(),
            spec: Some(spec_value),
            ..WorkoutRecord::default()
        };

        assert_ne!(first, selected);
        assert_eq!(cycling_spec_from_record(&record), Some(selected));
    }

    #[test]
    fn repeated_effort_can_be_edited_as_one_individual_interval() {
        let mut spec = WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Three reps".to_owned(),
            description: String::new(),
            category: WorkoutCategory::Threshold,
            steps: vec![
                WorkoutStep::Atomic(steady(300, 0.55, "Warm-up")),
                WorkoutStep::repeat(
                    Some("Main set".to_owned()),
                    3,
                    vec![steady(480, 1.0, "Effort"), steady(120, 0.55, "Recovery")],
                ),
                WorkoutStep::Atomic(steady(300, 0.50, "Cool-down")),
            ],
        };
        assert!(spec.validate().is_ok());

        let items = interval_editor_items(&spec, 250);
        assert_eq!(items.len(), 8);

        let Some(first_effort) = items.iter().find(|item| {
            item.path.repeat_rep_index == Some(0) && item.path.repeat_inner_index == Some(0)
        }) else {
            panic!("missing first effort item");
        };
        let selected = first_effort.path.clone();
        let Some(atomic) = get_interval_atomic_step(&spec, &selected) else {
            panic!("missing first effort atomic step");
        };
        let mut draft = interval_draft_from_atomic(&atomic, 250);
        draft.duration_s = 600;
        draft.start_pct = 110;

        let Ok(new_path) = apply_interval_edit_draft(&mut spec, &selected, &draft, Locale::FrCa)
        else {
            panic!("apply selected effort edit failed");
        };
        assert_eq!(new_path.repeat_rep_index, None);
        assert_eq!(new_path.repeat_inner_index, None);
        assert_eq!(spec.steps.len(), 8);

        match spec.steps.get(new_path.top_index) {
            Some(WorkoutStep::Atomic(AtomicStep::Steady(step))) => {
                assert_eq!(step.duration_s, 600);
                assert_eq!(step.target_ftp, Some(1.10));
            }
            other => panic!("expected edited steady step, got {other:?}"),
        }

        match spec.steps.get(3) {
            Some(WorkoutStep::Atomic(AtomicStep::Steady(step))) => {
                assert_eq!(step.duration_s, 480);
                assert_eq!(step.target_ftp, Some(1.0));
            }
            other => panic!("expected second effort to remain unchanged, got {other:?}"),
        }
    }

    #[test]
    fn validation_errors_are_localized_in_fr_ca_and_en() {
        let mut spec = WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Validation test".to_owned(),
            description: String::new(),
            category: WorkoutCategory::Custom,
            steps: vec![WorkoutStep::Atomic(steady(300, 0.85, "Block"))],
        };
        let path = IntervalEditorPath {
            top_index: 0,
            repeat_inner_index: None,
            repeat_rep_index: None,
        };
        let Some(atomic) = get_interval_atomic_step(&spec, &path) else {
            panic!("missing atomic step");
        };
        let mut draft = interval_draft_from_atomic(&atomic, 250);
        draft.start_pct = 400;

        let err_fr = apply_interval_edit_draft(&mut spec, &path, &draft, Locale::FrCa);
        let err_en = apply_interval_edit_draft(&mut spec, &path, &draft, Locale::En);
        assert_eq!(
            err_fr,
            Err(tr(Locale::FrCa, "workouts.editor_err_ftp_range").to_owned())
        );
        assert_eq!(
            err_en,
            Err(tr(Locale::En, "workouts.editor_err_ftp_range").to_owned())
        );
        assert_ne!(err_fr, err_en);
    }
}
