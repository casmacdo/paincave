//! Multi-sport Workout Library: templates, live builder preview, `.zwo/.erg/.mrc` import, step inspector.

use chrono::Utc;
use leptos::prelude::*;
use paincave_core::protocol::FlattenedStep;
use paincave_core::workout::{
    AnyWorkoutSpec, AtomicStep, SteadyStep, WorkoutCategory, WorkoutSpec, WorkoutStep,
    flatten_run_workout, flatten_workout, import_workout_file,
};
use std::collections::HashSet;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::api::client::{
    create_workout, delete_workout, get_calendar, get_workout, get_workouts, schedule_session,
    update_workout,
};
use crate::api::{
    AthleteThreshold, PlannedSessionRecord, ScheduleSessionPayload, WorkoutRecord,
    workout_export_erg_url, workout_export_fit_url, workout_export_zwo_url,
};
use crate::bridge_client::wasm::BridgeHandle;
use crate::components::live_workout_chart::LiveWorkoutChart;
use crate::i18n::{Locale, tr, tr_category, tr_sport};
use crate::pages::shared::{launch_workout_on_trainer, read_file_bytes};
use crate::state_helpers::{AppRoute, format_duration_clock, format_pace_per_km};
use crate::workout_filters::{
    CATEGORY_FILTER_OPTIONS, DURATION_FILTER_OPTIONS, DurationFilter, INTENSITY_FILTER_OPTIONS,
    IntensityFilter, SORT_FILTER_OPTIONS, WorkoutFilterCriteria, WorkoutSort, copy_workout_name,
};

fn build_quick_spec(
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
                label: Some(warmup_label.clone()),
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
                        label: Some(work_label.clone()),
                        text_cue: None,
                    }),
                    AtomicStep::Steady(SteadyStep {
                        duration_s: rep_rest,
                        target_ftp: Some(0.55),
                        target_watts: None,
                        cadence_rpm: Some(85),
                        label: Some(recovery_label.clone()),
                        text_cue: None,
                    }),
                ],
            ),
            WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
                duration_s: 300,
                target_ftp: Some(0.50),
                target_watts: None,
                cadence_rpm: Some(84),
                label: Some(cooldown_label.clone()),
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

        let record = WorkoutRecord {
            id: "selected-id".to_owned(),
            sport: Some("cycling".to_owned()),
            name: selected.name.clone(),
            description: selected.description.clone(),
            category: selected.category.as_str().to_owned(),
            spec: Some(
                serde_json::to_value(AnyWorkoutSpec::Cycling(selected.clone()))
                    .expect("serialize selected workout"),
            ),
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
        spec.validate().expect("valid workout");

        let items = interval_editor_items(&spec, 250);
        assert_eq!(items.len(), 8);

        let first_effort = items
            .iter()
            .find(|item| {
                item.path.repeat_rep_index == Some(0) && item.path.repeat_inner_index == Some(0)
            })
            .expect("first effort item");
        let selected = first_effort.path.clone();
        let atomic = get_interval_atomic_step(&spec, &selected).expect("first effort atomic step");
        let mut draft = interval_draft_from_atomic(&atomic, 250);
        draft.duration_s = 600;
        draft.start_pct = 110;

        let new_path = apply_interval_edit_draft(&mut spec, &selected, &draft)
            .expect("apply selected effort edit");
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct IntervalEditorPath {
    top_index: usize,
    repeat_inner_index: Option<usize>,
    repeat_rep_index: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
struct IntervalEditorItem {
    path: IntervalEditorPath,
    flat_index: usize,
    step: FlattenedStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IntervalTargetMode {
    SteadyFtp,
    SteadyWatts,
    RampFtp,
    RampWatts,
    Slope,
    FreeRide,
}

impl IntervalTargetMode {
    fn as_str(self) -> &'static str {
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
struct IntervalEditDraft {
    duration_s: u32,
    target_mode: IntervalTargetMode,
    start_pct: u32,
    end_pct: u32,
    start_watts: u16,
    end_watts: u16,
    grade_pct: f64,
    resistance_pct: f64,
    cadence_rpm: Option<u16>,
    label: String,
}

fn cycling_spec_from_record(record: &WorkoutRecord) -> Option<WorkoutSpec> {
    match record.parsed_spec() {
        Some(AnyWorkoutSpec::Cycling(spec)) => Some(spec),
        _ => None,
    }
}

fn interval_editor_items(spec: &WorkoutSpec, ftp_watts: u16) -> Vec<IntervalEditorItem> {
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

fn get_interval_atomic_step(spec: &WorkoutSpec, path: &IntervalEditorPath) -> Option<AtomicStep> {
    match spec.steps.get(path.top_index)? {
        WorkoutStep::Atomic(atomic) if path.repeat_inner_index.is_none() => Some(atomic.clone()),
        WorkoutStep::Repeat(repeat) => {
            let inner_index = path.repeat_inner_index?;
            repeat.steps.get(inner_index).cloned()
        }
        _ => None,
    }
}

fn interval_draft_from_atomic(atomic: &AtomicStep, ftp_watts: u16) -> IntervalEditDraft {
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

fn apply_interval_edit_draft(
    spec: &mut WorkoutSpec,
    path: &IntervalEditorPath,
    draft: &IntervalEditDraft,
) -> Result<IntervalEditorPath, String> {
    let atomic = get_interval_atomic_step(spec, path)
        .ok_or_else(|| "Selected interval no longer exists.".to_owned())?;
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
                return Err("The steady-step target mode is invalid.".to_owned());
            }
            step.duration_s = draft.duration_s;
            match draft.target_mode {
                IntervalTargetMode::SteadyFtp => {
                    if !(1..=300).contains(&draft.start_pct) {
                        return Err("FTP target must be between 1% and 300%.".to_owned());
                    }
                    step.target_ftp = Some(f64::from(draft.start_pct) / 100.0);
                    step.target_watts = None;
                }
                IntervalTargetMode::SteadyWatts => {
                    if !(1..=2500).contains(&draft.start_watts) {
                        return Err("Target power must be between 1 and 2500 watts.".to_owned());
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
                return Err("The ramp-step target mode is invalid.".to_owned());
            }
            step.duration_s = draft.duration_s;
            match draft.target_mode {
                IntervalTargetMode::RampFtp => {
                    if !(1..=300).contains(&draft.start_pct) || !(1..=300).contains(&draft.end_pct)
                    {
                        return Err("Ramp FTP targets must be between 1% and 300%.".to_owned());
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
                        return Err(
                            "Ramp power targets must be between 1 and 2500 watts.".to_owned()
                        );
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
                return Err("The slope-step target mode is invalid.".to_owned());
            }
            step.duration_s = draft.duration_s;
            if !(-10.0..=20.0).contains(&draft.grade_pct) {
                return Err("Grade must be between -10% and 20%.".to_owned());
            }
            step.grade_pct = draft.grade_pct;
            step.cadence_rpm = draft.cadence_rpm;
            step.label = label;
        }
        AtomicStep::FreeRide(step) => {
            if draft.target_mode != IntervalTargetMode::FreeRide {
                return Err("The free-ride target mode is invalid.".to_owned());
            }
            step.duration_s = draft.duration_s;
            if !(0.0..=100.0).contains(&draft.resistance_pct) {
                return Err("Resistance must be between 0% and 100%.".to_owned());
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
            _ => return Err("Selected repeat interval no longer exists.".to_owned()),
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
                .ok_or_else(|| "Selected repeat interval is invalid.".to_owned())?;
            let current = repeat
                .steps
                .get_mut(inner_index)
                .ok_or_else(|| "Selected repeat interval no longer exists.".to_owned())?;
            *current = updated;
        }
        _ => return Err("Selected interval no longer exists.".to_owned()),
    }

    spec.validate()?;
    Ok(path.clone())
}

#[component]
pub fn WorkoutsPage(
    locale: RwSignal<Locale>,
    indoor_trainer_enabled: Signal<bool>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let workouts = RwSignal::new(Vec::<WorkoutRecord>::new());
    let today_session = RwSignal::new(Option::<PlannedSessionRecord>::None);
    let sport_filter = RwSignal::new("all".to_owned());
    let category_filter = RwSignal::new("all".to_owned());
    let duration_filter = RwSignal::new(DurationFilter::All);
    let intensity_filter = RwSignal::new(IntensityFilter::All);
    let sort_by = RwSignal::new(WorkoutSort::Recent);
    let search_q = RwSignal::new(String::new());
    let schedule_date = RwSignal::new(Utc::now().format("%Y-%m-%d").to_string());
    let new_name = RwSignal::new("Sweet Spot 3x8m".to_owned());
    let new_minutes = RwSignal::new(45_u32);
    let new_target_pct = RwSignal::new(90_u32);
    let new_intervals = RwSignal::new(3_u32);
    let inspected_id = RwSignal::new(Option::<String>::None);
    let confirm_delete_id = RwSignal::new(Option::<String>::None);
    let editing_id = RwSignal::new(Option::<String>::None);
    let editing_original_name = RwSignal::new(String::new());
    let copy_name = RwSignal::new(String::new());
    let editing_description = RwSignal::new(String::new());
    let editing_category = RwSignal::new(WorkoutCategory::Custom);
    let editing_spec = RwSignal::new(Option::<WorkoutSpec>::None);
    let selected_interval_path = RwSignal::new(Option::<IntervalEditorPath>::None);
    let interval_draft = RwSignal::new(Option::<IntervalEditDraft>::None);
    let loading_edit_id = RwSignal::new(Option::<String>::None);
    let saving_edit = RwSignal::new(false);
    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);
    let load_seq = RwSignal::new(0_u64);
    let pending_deleted_ids = RwSignal::new(HashSet::<String>::new());

    Effect::new(move |_| {
        let _t = refresh_tick.get();
        let seq = load_seq.get_untracked().wrapping_add(1);
        load_seq.set(seq);
        spawn_local(async move {
            match get_workouts().await {
                Ok(list) => {
                    if load_seq.try_get_untracked() != Some(seq) {
                        return;
                    }
                    let blocked = pending_deleted_ids.try_get_untracked().unwrap_or_default();
                    let _ = workouts.try_set(
                        list.into_iter()
                            .filter(|w| !blocked.contains(&w.id))
                            .collect(),
                    );
                }
                Err(e) => {
                    if load_seq.try_get_untracked() == Some(seq) {
                        let _ = error_msg.try_set(Some(e));
                    }
                }
            }
        });
    });

    Effect::new(move |_| {
        let today = Utc::now().format("%Y-%m-%d").to_string();
        spawn_local(async move {
            if let Ok(cal) = get_calendar(&today, &today).await {
                let planned = cal
                    .planned_sessions
                    .into_iter()
                    .find(|session| session.status == "planned");
                let _ = today_session.try_set(planned);
            }
        });
    });

    let on_import_file = move |ev: web_sys::Event| {
        let Some(target) = ev.target() else { return };
        let Ok(input) = target.dyn_into::<HtmlInputElement>() else {
            return;
        };
        let Some(files) = input.files() else { return };
        let Some(file) = files.get(0) else { return };
        input.set_value("");
        let ftp = latest_thresholds.get_untracked().and_then(|t| t.ftp_watts);
        let loc_now = locale.get_untracked();
        error_msg.set(None);
        status_msg.set(None);

        spawn_local(async move {
            match read_file_bytes(&file).await {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    match import_workout_file(&file.name(), &text, ftp) {
                        Ok(spec) => {
                            match create_workout(&AnyWorkoutSpec::Cycling(spec), Some("import"))
                                .await
                            {
                                Ok(created) => {
                                    let _ = status_msg.try_set(Some(format!(
                                        "{} {}",
                                        tr(loc_now, "workouts.imported"),
                                        created.workout.name
                                    )));
                                    let _ = refresh_tick.try_update(|v| *v += 1);
                                }
                                Err(e) => {
                                    let _ = error_msg.try_set(Some(e));
                                }
                            }
                        }
                        Err(e) => {
                            let _ = error_msg.try_set(Some(e));
                        }
                    }
                }
                Err(e) => {
                    let _ = error_msg.try_set(Some(e));
                }
            }
        });
    };

    let ftp_val = Signal::derive(move || {
        latest_thresholds
            .get()
            .and_then(|t| t.ftp_watts)
            .unwrap_or(250)
    });
    let loc_sig = Signal::derive(move || locale.get());
    let builder_preview_steps = Signal::derive(move || {
        let name = new_name.get();
        let label = if name.trim().is_empty() {
            tr(locale.get(), "workouts.builder_preview").to_owned()
        } else {
            name
        };
        let spec = build_quick_spec(
            label,
            new_minutes.get(),
            new_target_pct.get(),
            600,
            new_intervals.get(),
            locale.get(),
        );
        flatten_workout(&spec, ftp_val.get()).unwrap_or_default()
    });
    let editing_preview_steps = Signal::derive(move || {
        editing_spec
            .get()
            .and_then(|spec| flatten_workout(&spec, ftp_val.get()).ok())
            .unwrap_or_default()
    });
    let interval_items = Signal::derive(move || {
        editing_spec
            .get()
            .map(|spec| interval_editor_items(&spec, ftp_val.get()))
            .unwrap_or_default()
    });

    let open_interval_editor = move |path: IntervalEditorPath| {
        if let Some(spec) = editing_spec.get_untracked()
            && let Some(atomic) = get_interval_atomic_step(&spec, &path)
        {
            selected_interval_path.set(Some(path));
            interval_draft.set(Some(interval_draft_from_atomic(
                &atomic,
                ftp_val.get_untracked(),
            )));
            error_msg.set(None);
        }
    };

    let on_editor_step_click = Callback::new(move |flat_index: usize| {
        if let Some(item) = interval_items
            .get_untracked()
            .into_iter()
            .find(|item| item.flat_index == flat_index)
        {
            open_interval_editor(item.path);
        }
    });

    let on_quick_create = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if editing_id.get_untracked().is_some() {
            return;
        }
        let loc_now = locale.get_untracked();
        let name = new_name.get().trim().to_owned();
        if name.is_empty() {
            error_msg.set(Some(tr(loc_now, "workouts.enter_name").to_owned()));
            return;
        }
        let spec = AnyWorkoutSpec::Cycling(build_quick_spec(
            name,
            new_minutes.get().clamp(15, 240),
            new_target_pct.get().clamp(40, 150),
            600,
            new_intervals.get().clamp(1, 12),
            loc_now,
        ));
        error_msg.set(None);
        spawn_local(async move {
            match create_workout(&spec, None).await {
                Ok(created) => {
                    let _ = status_msg.try_set(Some(format!(
                        "{} {}",
                        tr(loc_now, "workouts.saved"),
                        created.workout.name
                    )));
                    let _ = refresh_tick.try_update(|v| *v += 1);
                }
                Err(e) => {
                    let _ = error_msg.try_set(Some(e));
                }
            }
        });
    };

    let on_save_workout_edit = move |save_as_copy: bool| {
        let Some(id) = editing_id.get_untracked() else {
            return;
        };
        let loc_now = locale.get_untracked();
        let overwrite_name = new_name.get_untracked().trim().to_owned();
        let copy_name_value = copy_name.get_untracked().trim().to_owned();
        let name = if save_as_copy {
            copy_name_value
        } else {
            overwrite_name
        };

        if name.is_empty() {
            error_msg.set(Some(tr(loc_now, "workouts.enter_name").to_owned()));
            return;
        }
        if save_as_copy && name.eq_ignore_ascii_case(editing_original_name.get_untracked().trim()) {
            error_msg.set(Some(tr(loc_now, "workouts.copy_name_required").to_owned()));
            return;
        }

        let Some(mut bike) = editing_spec.get_untracked() else {
            error_msg.set(Some(tr(loc_now, "workouts.edit_load_failed").to_owned()));
            return;
        };
        bike.name = name;
        bike.description = editing_description.get_untracked();
        bike.category = editing_category.get_untracked();
        let spec = AnyWorkoutSpec::Cycling(bike);

        saving_edit.set(true);
        error_msg.set(None);
        spawn_local(async move {
            let result = if save_as_copy {
                create_workout(&spec, None)
                    .await
                    .map(|created| (created.workout, true))
            } else {
                update_workout(&id, &spec)
                    .await
                    .map(|updated| (updated.workout, false))
            };

            match result {
                Ok((saved, copied)) => {
                    let msg_key = if copied {
                        "workouts.copied_saved"
                    } else {
                        "workouts.edited_saved"
                    };
                    let _ = status_msg.try_set(Some(format!(
                        "{} {}",
                        tr(loc_now, msg_key),
                        saved.name
                    )));
                    if !copied {
                        let saved_id = saved.id.clone();
                        let _ = workouts.try_update(|list| {
                            if let Some(existing) = list.iter_mut().find(|w| w.id == saved_id) {
                                *existing = saved;
                            }
                        });
                    }
                    let _ = editing_id.try_set(None);
                    let _ = editing_original_name.try_set(String::new());
                    let _ = editing_description.try_set(String::new());
                    let _ = editing_category.try_set(WorkoutCategory::Custom);
                    let _ = editing_spec.try_set(None);
                    let _ = selected_interval_path.try_set(None);
                    let _ = interval_draft.try_set(None);
                    let _ = loading_edit_id.try_set(None);
                    let _ = copy_name.try_set(String::new());
                    let _ = new_name.try_set("Sweet Spot 3x8m".to_owned());
                    let _ = new_minutes.try_set(45);
                    let _ = new_target_pct.try_set(90);
                    let _ = new_intervals.try_set(3);
                    let _ = saving_edit.try_set(false);
                    let _ = refresh_tick.try_update(|v| *v += 1);
                }
                Err(e) => {
                    let _ = saving_edit.try_set(false);
                    let _ = error_msg.try_set(Some(e));
                }
            }
        });
    };

    view! {
        <div class="pc-page-header pc-workouts-header">
            <div>
                <h1 class="pc-h1">{move || tr(locale.get(), "workouts.title")}</h1>
                <p class="pc-subtitle">{move || tr(locale.get(), "workouts.subtitle")}</p>
            </div>
            <div class="pc-row">
                <label class="pc-btn">
                    {move || tr(locale.get(), "workouts.import_btn")}
                    <input
                        type="file"
                        accept=".zwo,.erg,.mrc"
                        style="display: none;"
                        on:change=on_import_file
                    />
                </label>
            </div>
        </div>

        {move || error_msg.get().map(|e| view! {
            <div class="pc-alert pc-alert-error pc-between">
                <span>{e}</span>
                <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| error_msg.set(None)>"×"</button>
            </div>
        })}
        {move || status_msg.get().map(|m| view! {
            <div class="pc-alert pc-alert-ok pc-between">
                <span>{m}</span>
                <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| status_msg.set(None)>"×"</button>
            </div>
        })}

        {move || match today_session.get() {
            Some(session) => view! {
                <div class="pc-card pc-workouts-today">
                    <div class="pc-workouts-today-copy">
                        <span class="pc-kpi-label">{tr(locale.get(), "common.today")}</span>
                        <strong class="pc-workouts-today-title">{session.workout_name.clone()}</strong>
                        {(!session.coach_rationale.is_empty()).then(|| view! {
                            <p class="pc-subtitle">{session.coach_rationale.clone()}</p>
                        })}
                    </div>
                    {move || {
                        let sport = session.workout_sport.clone().unwrap_or_else(|| "cycling".to_owned());
                        let workout_id = session.workout_id.clone();
                        let session_id = session.id.clone();
                        if indoor_trainer_enabled.get() && sport == "cycling" {
                            view! {
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-primary"
                                    on:click=move |_| {
                                        let wid = workout_id.clone();
                                        let sid = session_id.clone();
                                        let loc_now = locale.get_untracked();
                                        spawn_local(async move {
                                            if let Err(e) = launch_workout_on_trainer(wid, Some(sid), loc_now, bridge, on_navigate).await {
                                                let _ = error_msg.try_set(Some(e));
                                            }
                                        });
                                    }
                                >
                                    {tr(locale.get(), "workouts.start_today")}
                                </button>
                            }.into_any()
                        } else {
                            view! {
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-primary"
                                    on:click=move |_| on_navigate.run(AppRoute::Calendar)
                                >
                                    {tr(locale.get(), "nav.calendar")}
                                </button>
                            }.into_any()
                        }
                    }}
                </div>
            }.into_any(),
            None => view! {
                <div class="pc-card pc-workouts-today">
                    <div class="pc-workouts-today-copy">
                        <span class="pc-kpi-label">{tr(locale.get(), "common.today")}</span>
                        <strong class="pc-workouts-today-title">{tr(locale.get(), "workouts.today_empty")}</strong>
                    </div>
                </div>
            }.into_any(),
        }}

        {move || editing_id.get().map(|_| view! {
            <div class="pc-card pc-sec pc-stack">
                <div class="pc-between">
                    <strong>{tr(locale.get(), "workouts.edit_title")}</strong>
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm"
                        disabled=move || saving_edit.get()
                        on:click=move |_| {
                            editing_id.set(None);
                            editing_original_name.set(String::new());
                            editing_description.set(String::new());
                            editing_category.set(WorkoutCategory::Custom);
                            editing_spec.set(None);
                            selected_interval_path.set(None);
                            interval_draft.set(None);
                            loading_edit_id.set(None);
                            copy_name.set(String::new());
                            new_name.set("Sweet Spot 3x8m".to_owned());
                            new_minutes.set(45);
                            new_target_pct.set(90);
                            new_intervals.set(3);
                            error_msg.set(None);
                        }
                    >{tr(locale.get(), "workouts.cancel_edit")}</button>
                </div>
                <div class="pc-grid pc-grid-3">
                    <div>
                        <label class="pc-label">{tr(locale.get(), "common.name")}</label>
                        <input
                            type="text"
                            class="pc-input"
                            prop:value=move || new_name.get()
                            on:input=move |ev| new_name.set(event_target_value(&ev))
                        />
                    </div>
                    <div>
                        <label class="pc-label">{tr(locale.get(), "workouts.copy_name")}</label>
                        <input
                            type="text"
                            class="pc-input"
                            prop:value=move || copy_name.get()
                            on:input=move |ev| copy_name.set(event_target_value(&ev))
                        />
                    </div>
                    <div>
                        <label class="pc-label">{tr(locale.get(), "common.category")}</label>
                        <select
                            class="pc-select"
                            prop:value=move || editing_category.get().as_str()
                            on:change=move |ev| {
                                editing_category.set(
                                    WorkoutCategory::from_slug(&event_target_value(&ev))
                                        .unwrap_or(WorkoutCategory::Custom),
                                );
                            }
                        >
                            {[
                                "recovery",
                                "endurance",
                                "tempo",
                                "sweet_spot",
                                "threshold",
                                "vo2max",
                                "anaerobic",
                                "sprint",
                                "test",
                                "custom",
                            ].into_iter().map(|category| view! {
                                <option value=category>{move || tr_category(locale.get(), category)}</option>
                            }).collect_view()}
                        </select>
                    </div>
                </div>
                <div>
                    <label class="pc-label">{tr(locale.get(), "workouts.description")}</label>
                    <textarea
                        class="pc-textarea"
                        prop:value=move || editing_description.get()
                        on:input=move |ev| editing_description.set(event_target_value(&ev))
                    />
                </div>
                <div class="pc-grid pc-grid-2">
                    <div>
                        <button
                            type="button"
                            class="pc-btn pc-btn-primary"
                            style="width: 100%;"
                            disabled=move || saving_edit.get()
                            on:click=move |_| on_save_workout_edit(false)
                        >{tr(locale.get(), "workouts.overwrite")}</button>
                    </div>
                    <div>
                        <button
                            type="button"
                            class="pc-btn"
                            style="width: 100%;"
                            disabled=move || saving_edit.get()
                            on:click=move |_| on_save_workout_edit(true)
                        >{tr(locale.get(), "workouts.save_as_copy")}</button>
                    </div>
                </div>
            </div>
        })}

        // Filter & Quick Cycling Builder with Templates & Live Preview
        <div class="pc-card pc-sec pc-stack pc-workouts-controls">
            <div class="pc-between">
                <div class="pc-row">
                    {[
                        ("all", "sport.all"),
                        ("cycling", "sport.cycling"),
                        ("running", "sport.running"),
                        ("strength", "sport.strength"),
                    ].into_iter().map(|(val, key)| {
                        let v_str = val.to_owned();
                        let v_cmp = val.to_owned();
                        view! {
                            <button
                                class=move || if sport_filter.get() == v_cmp { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                on:click=move |_| sport_filter.set(v_str.clone())
                            >
                                {move || tr(locale.get(), key)}
                            </button>
                        }
                    }).collect_view()}
                </div>
                <div class="pc-row" style="flex: 1; max-width: 440px; flex-wrap: nowrap;">
                    <input
                        type="search"
                        class="pc-input"
                        style="flex: 1; min-width: 160px;"
                        placeholder=move || tr(locale.get(), "workouts.search_placeholder")
                        prop:value=move || search_q.get()
                        on:input=move |ev| search_q.set(event_target_value(&ev))
                    />
                    <input
                        type="date"
                        class="pc-input"
                        style="width: auto;"
                        prop:value=move || schedule_date.get()
                        on:input=move |ev| schedule_date.set(event_target_value(&ev))
                    />
                </div>
            </div>

            <div class="pc-filter-bar">
                <select
                    class="pc-select"
                    aria-label=move || tr(locale.get(), "workouts.filter_type")
                    prop:value=move || category_filter.get()
                    on:change=move |ev| category_filter.set(event_target_value(&ev))
                >
                    {CATEGORY_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                        <option value=val>{move || tr(locale.get(), key)}</option>
                    }).collect_view()}
                </select>
                <select
                    class="pc-select"
                    aria-label=move || tr(locale.get(), "workouts.filter_duration")
                    prop:value=move || duration_filter.get().as_str()
                    on:change=move |ev| duration_filter.set(DurationFilter::from_code(&event_target_value(&ev)))
                >
                    {DURATION_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                        <option value=val>{move || tr(locale.get(), key)}</option>
                    }).collect_view()}
                </select>
                <select
                    class="pc-select"
                    aria-label=move || tr(locale.get(), "workouts.filter_intensity")
                    prop:value=move || intensity_filter.get().as_str()
                    on:change=move |ev| intensity_filter.set(IntensityFilter::from_code(&event_target_value(&ev)))
                >
                    {INTENSITY_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                        <option value=val>{move || tr(locale.get(), key)}</option>
                    }).collect_view()}
                </select>
                <select
                    class="pc-select"
                    aria-label=move || tr(locale.get(), "workouts.filter_sort")
                    prop:value=move || sort_by.get().as_str()
                    on:change=move |ev| sort_by.set(WorkoutSort::from_code(&event_target_value(&ev)))
                >
                    {SORT_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                        <option value=val>{move || tr(locale.get(), key)}</option>
                    }).collect_view()}
                </select>
                {move || {
                    let loc = locale.get();
                    let criteria = WorkoutFilterCriteria {
                        query: search_q.get(),
                        sport: sport_filter.get(),
                        category: category_filter.get(),
                        duration: duration_filter.get(),
                        intensity: intensity_filter.get(),
                        sort: sort_by.get(),
                    };
                    let total = workouts.get().len();
                    let shown = criteria.filter_and_sort_workouts(&workouts.get()).len();
                    view! {
                        <div class="pc-row" style="margin-left: auto;">
                            <span class="pc-muted" style="font-size: 0.78rem;">
                                {format!("{shown} / {total} {}", tr(loc, "filters.results_suffix"))}
                            </span>
                            {criteria.is_active().then(|| view! {
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm"
                                    on:click=move |_| {
                                        sport_filter.set("all".to_owned());
                                        category_filter.set("all".to_owned());
                                        duration_filter.set(DurationFilter::All);
                                        intensity_filter.set(IntensityFilter::All);
                                        sort_by.set(WorkoutSort::Recent);
                                        search_q.set(String::new());
                                    }
                                >{tr(loc, "workouts.reset_filters")}</button>
                            })}
                        </div>
                    }
                }}
            </div>

            {move || {
                if editing_spec.get().is_some() {
                    let items = interval_items.get();
                    let selected_path = selected_interval_path.get();
                    view! {
                        <div class="pc-stack pc-interval-editor">
                            <div class="pc-between">
                                <strong>{tr(locale.get(), "workouts.edit_intervals")}</strong>
                                <span class="pc-muted" style="font-size: 0.78rem;">
                                    {tr(locale.get(), "workouts.edit_interval_hint")}
                                </span>
                            </div>

                            <LiveWorkoutChart
                                steps=editing_preview_steps
                                ftp_watts=ftp_val
                                height=105.0
                                interactive=true
                                locale=loc_sig
                                on_step_click=Some(on_editor_step_click)
                            />

                            <div class="pc-interval-list">
                                {items.into_iter().map(|item| {
                                    let path = item.path.clone();
                                    let is_selected = selected_path.as_ref() == Some(&path);
                                    let target = match (item.step.watts_start, item.step.watts_end) {
                                        (Some(start), Some(end)) if start != end =>
                                            format!("{start} → {end} W"),
                                        (Some(start), _) => format!("{start} W"),
                                        _ => item.step.grade_pct.map_or_else(
                                            || item.step.resistance_pct.map_or_else(
                                                || tr(locale.get_untracked(), "common.open").to_owned(),
                                                |resistance| format!("{resistance:.0}%"),
                                            ),
                                            |grade| format!("{grade:+.1}%"),
                                        ),
                                    };
                                    let duration = format_duration_clock(item.step.duration_s);
                                    view! {
                                        <button
                                            type="button"
                                            class=if is_selected {
                                                "pc-interval-button pc-interval-selected"
                                            } else {
                                                "pc-interval-button"
                                            }
                                            on:click={
                                                let path = path.clone();
                                                move |_| open_interval_editor(path.clone())
                                            }
                                        >
                                            <span class="pc-interval-name">{item.step.label.clone()}</span>
                                            <span class="pc-muted">{duration}</span>
                                            <span class="pc-muted">{target}</span>
                                        </button>
                                    }
                                }).collect_view()}
                            </div>

                            {move || interval_draft.get().map(|draft| view! {
                                <div class="pc-inset pc-stack pc-interval-fields">
                                    <div class="pc-between">
                                        <strong>{tr(locale.get(), "workouts.edit_interval")}</strong>
                                        {move || selected_interval_path.get().map(|_| view! {
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click={
                                                    move |_| {
                                                        if let Some(path) = selected_interval_path.get_untracked() {
                                                            open_interval_editor(path);
                                                        }
                                                    }
                                                }
                                            >{tr(locale.get(), "workouts.reset_interval")}</button>
                                        })}
                                    </div>
                                    <div class="pc-grid pc-grid-5">
                                        <div>
                                            <label class="pc-label">{tr(locale.get(), "common.name")}</label>
                                            <input
                                                type="text"
                                                class="pc-input"
                                                prop:value=move || draft.label.clone()
                                                on:input=move |ev| {
                                                    let value = event_target_value(&ev);
                                                    interval_draft.update(|cur| {
                                                        if let Some(cur) = cur {
                                                            cur.label = value;
                                                        }
                                                    });
                                                }
                                            />
                                        </div>
                                        <div>
                                            <label class="pc-label">{tr(locale.get(), "workouts.duration_seconds")}</label>
                                            <input
                                                type="number"
                                                class="pc-input"
                                                min="5"
                                                prop:value=move || draft.duration_s.to_string()
                                                on:input=move |ev| {
                                                    if let Ok(value) = event_target_value(&ev).parse::<u32>() {
                                                        interval_draft.update(|cur| {
                                                            if let Some(cur) = cur {
                                                                cur.duration_s = value;
                                                            }
                                                        });
                                                    }
                                                }
                                            />
                                        </div>

                                        {move || match draft.target_mode {
                                            IntervalTargetMode::SteadyFtp |
                                            IntervalTargetMode::SteadyWatts |
                                            IntervalTargetMode::RampFtp |
                                            IntervalTargetMode::RampWatts => view! {
                                                <div>
                                                    <label class="pc-label">{tr(locale.get(), "workouts.target_mode")}</label>
                                                    <select
                                                        class="pc-select"
                                                        prop:value=move || draft.target_mode.as_str()
                                                        on:change=move |ev| {
                                                            let mode = event_target_value(&ev);
                                                            interval_draft.update(|cur| {
                                                                if let Some(cur) = cur {
                                                                    cur.target_mode = match cur.target_mode {
                                                                        IntervalTargetMode::SteadyFtp |
                                                                        IntervalTargetMode::SteadyWatts =>
                                                                            if mode == "steady_watts" {
                                                                                IntervalTargetMode::SteadyWatts
                                                                            } else {
                                                                                IntervalTargetMode::SteadyFtp
                                                                            },
                                                                        IntervalTargetMode::RampFtp |
                                                                        IntervalTargetMode::RampWatts =>
                                                                            if mode == "ramp_watts" {
                                                                                IntervalTargetMode::RampWatts
                                                                            } else {
                                                                                IntervalTargetMode::RampFtp
                                                                            },
                                                                        _ => cur.target_mode,
                                                                    };
                                                                }
                                                            });
                                                        }
                                                    >
                                                        {[
                                                            ("ftp", "workouts.target_ftp_short"),
                                                            ("watts", "workouts.target_watts"),
                                                        ].into_iter().map(|(mode, key)| view! {
                                                            <option value=move || {
                                                                match draft.target_mode {
                                                                    IntervalTargetMode::SteadyFtp |
                                                                    IntervalTargetMode::SteadyWatts =>
                                                                        if mode == "ftp" { "steady_ftp" } else { "steady_watts" },
                                                                    IntervalTargetMode::RampFtp |
                                                                    IntervalTargetMode::RampWatts =>
                                                                        if mode == "ftp" { "ramp_ftp" } else { "ramp_watts" },
                                                                    _ => "",
                                                                }
                                                            }>{move || tr(locale.get(), key)}</option>
                                                        }).collect_view()}
                                                    </select>
                                                </div>
                                            }.into_any(),
                                            IntervalTargetMode::Slope => view! {
                                                <div>
                                                    <label class="pc-label">{tr(locale.get(), "workouts.grade_percent")}</label>
                                                    <input
                                                        type="number"
                                                        class="pc-input"
                                                        step="0.1"
                                                        min="-10"
                                                        max="20"
                                                        prop:value=move || draft.grade_pct.to_string()
                                                        on:input=move |ev| {
                                                            if let Ok(value) = event_target_value(&ev).parse::<f64>() {
                                                                interval_draft.update(|cur| {
                                                                    if let Some(cur) = cur {
                                                                        cur.grade_pct = value;
                                                                    }
                                                                });
                                                            }
                                                        }
                                                    />
                                                </div>
                                            }.into_any(),
                                            IntervalTargetMode::FreeRide => view! {
                                                <div>
                                                    <label class="pc-label">{tr(locale.get(), "workouts.resistance_percent")}</label>
                                                    <input
                                                        type="number"
                                                        class="pc-input"
                                                        step="0.1"
                                                        min="0"
                                                        max="100"
                                                        prop:value=move || draft.resistance_pct.to_string()
                                                        on:input=move |ev| {
                                                            if let Ok(value) = event_target_value(&ev).parse::<f64>() {
                                                                interval_draft.update(|cur| {
                                                                    if let Some(cur) = cur {
                                                                        cur.resistance_pct = value;
                                                                    }
                                                                });
                                                            }
                                                        }
                                                    />
                                                </div>
                                            }.into_any(),
                                        }}

                                        {move || match draft.target_mode {
                                            IntervalTargetMode::SteadyFtp => view! {
                                                <div>
                                                    <label class="pc-label">{tr(locale.get(), "workouts.target_ftp")}</label>
                                                    <input
                                                        type="number"
                                                        class="pc-input"
                                                        min="1"
                                                        max="300"
                                                        prop:value=move || draft.start_pct.to_string()
                                                        on:input=move |ev| {
                                                            if let Ok(value) = event_target_value(&ev).parse::<u32>() {
                                                                interval_draft.update(|cur| {
                                                                    if let Some(cur) = cur {
                                                                        cur.start_pct = value;
                                                                        cur.start_watts = ((f64::from(value) / 100.0)
                                                                            * f64::from(ftp_val.get_untracked())).round()
                                                                            .clamp(1.0, 2500.0) as u16;
                                                                    }
                                                                });
                                                            }
                                                        }
                                                    />
                                                </div>
                                            }.into_any(),
                                            IntervalTargetMode::SteadyWatts => view! {
                                                <div>
                                                    <label class="pc-label">{tr(locale.get(), "workouts.target_watts")}</label>
                                                    <input
                                                        type="number"
                                                        class="pc-input"
                                                        min="1"
                                                        max="2500"
                                                        prop:value=move || draft.start_watts.to_string()
                                                        on:input=move |ev| {
                                                            if let Ok(value) = event_target_value(&ev).parse::<u16>() {
                                                                interval_draft.update(|cur| {
                                                                    if let Some(cur) = cur {
                                                                        cur.start_watts = value;
                                                                        if ftp_val.get_untracked() > 0 {
                                                                            cur.start_pct = ((f64::from(value)
                                                                                / f64::from(ftp_val.get_untracked())) * 100.0)
                                                                                .round().clamp(1.0, 300.0) as u32;
                                                                        }
                                                                    }
                                                                });
                                                            }
                                                        }
                                                    />
                                                </div>
                                            }.into_any(),
                                            IntervalTargetMode::RampFtp => view! {
                                                <>
                                                    <div>
                                                        <label class="pc-label">{tr(locale.get(), "workouts.start_ftp")}</label>
                                                        <input type="number" class="pc-input" min="1" max="300"
                                                            prop:value=move || draft.start_pct.to_string()
                                                            on:input=move |ev| {
                                                                if let Ok(value) = event_target_value(&ev).parse::<u32>() {
                                                                    interval_draft.update(|cur| {
                                                                        if let Some(cur) = cur {
                                                                            cur.start_pct = value;
                                                                        }
                                                                    });
                                                                }
                                                            }
                                                        />
                                                    </div>
                                                    <div>
                                                        <label class="pc-label">{tr(locale.get(), "workouts.end_ftp")}</label>
                                                        <input type="number" class="pc-input" min="1" max="300"
                                                            prop:value=move || draft.end_pct.to_string()
                                                            on:input=move |ev| {
                                                                if let Ok(value) = event_target_value(&ev).parse::<u32>() {
                                                                    interval_draft.update(|cur| {
                                                                        if let Some(cur) = cur {
                                                                            cur.end_pct = value;
                                                                        }
                                                                    });
                                                                }
                                                            }
                                                        />
                                                    </div>
                                                </>
                                            }.into_any(),
                                            IntervalTargetMode::RampWatts => view! {
                                                <>
                                                    <div>
                                                        <label class="pc-label">{tr(locale.get(), "workouts.start_watts")}</label>
                                                        <input type="number" class="pc-input" min="1" max="2500"
                                                            prop:value=move || draft.start_watts.to_string()
                                                            on:input=move |ev| {
                                                                if let Ok(value) = event_target_value(&ev).parse::<u16>() {
                                                                    interval_draft.update(|cur| {
                                                                        if let Some(cur) = cur {
                                                                            cur.start_watts = value;
                                                                        }
                                                                    });
                                                                }
                                                            }
                                                        />
                                                    </div>
                                                    <div>
                                                        <label class="pc-label">{tr(locale.get(), "workouts.end_watts")}</label>
                                                        <input type="number" class="pc-input" min="1" max="2500"
                                                            prop:value=move || draft.end_watts.to_string()
                                                            on:input=move |ev| {
                                                                if let Ok(value) = event_target_value(&ev).parse::<u16>() {
                                                                    interval_draft.update(|cur| {
                                                                        if let Some(cur) = cur {
                                                                            cur.end_watts = value;
                                                                        }
                                                                    });
                                                                }
                                                            }
                                                        />
                                                    </div>
                                                </>
                                            }.into_any(),
                                            IntervalTargetMode::Slope |
                                            IntervalTargetMode::FreeRide => view! { <div></div> }.into_any(),
                                        }}

                                        <div>
                                            <label class="pc-label">{tr(locale.get(), "workouts.cadence")}</label>
                                            <input
                                                type="number"
                                                class="pc-input"
                                                min="40"
                                                max="140"
                                                prop:value=move || draft.cadence_rpm.map_or_else(String::new, |v| v.to_string())
                                                on:input=move |ev| {
                                                    let raw = event_target_value(&ev);
                                                    interval_draft.update(|cur| {
                                                        if let Some(cur) = cur {
                                                            cur.cadence_rpm = raw.trim().parse::<u16>().ok();
                                                        }
                                                    });
                                                }
                                            />
                                        </div>
                                    </div>
                                    <div class="pc-row" style="justify-content: flex-end;">
                                        <button
                                            type="button"
                                            class="pc-btn pc-btn-primary pc-btn-sm"
                                            disabled=move || saving_edit.get()
                                            on:click=move |_| {
                                                let Some(path) = selected_interval_path.get_untracked() else {
                                                    return;
                                                };
                                                let Some(draft) = interval_draft.get_untracked() else {
                                                    return;
                                                };
                                                let Some(mut spec) = editing_spec.get_untracked() else {
                                                    return;
                                                };
                                                match apply_interval_edit_draft(
                                                    &mut spec,
                                                    &path,
                                                    &draft,
                                                ) {
                                                    Ok(new_path) => {
                                                        editing_spec.set(Some(spec));
                                                        open_interval_editor(new_path);
                                                        status_msg.set(Some(tr(
                                                            locale.get_untracked(),
                                                            "workouts.interval_updated",
                                                        ).to_owned()));
                                                        error_msg.set(None);
                                                    }
                                                    Err(error) => error_msg.set(Some(error)),
                                                }
                                            }
                                        >{tr(locale.get(), "workouts.apply_interval")}</button>
                                    </div>
                                </div>
                            })}
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <div class="pc-row" style="font-size: 0.78rem;">
                            <span class="pc-muted">{move || tr(locale.get(), "workouts.quick_templates")}</span>
                            {[
                                ("workouts.tpl_sweetspot", 45_u32, 90_u32, 3_u32),
                                ("workouts.tpl_threshold", 55, 100, 2),
                                ("workouts.tpl_vo2", 45, 118, 5),
                                ("workouts.tpl_endurance", 60, 68, 1),
                            ].into_iter().map(|(key, m, p, iv)| view! {
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm"
                                    on:click=move |_| {
                                        new_name.set(tr(locale.get_untracked(), key).to_owned());
                                        new_minutes.set(m);
                                        new_target_pct.set(p);
                                        new_intervals.set(iv);
                                    }
                                >{move || tr(locale.get(), key)}</button>
                            }).collect_view()}
                        </div>

                        <form class="pc-grid pc-grid-5" on:submit=on_quick_create>
                            <div>
                                <label class="pc-label">{move || tr(locale.get(), "common.name")}</label>
                                <input
                                    type="text"
                                    class="pc-input"
                                    prop:value=move || new_name.get()
                                    on:input=move |ev| new_name.set(event_target_value(&ev))
                                />
                            </div>
                            <div>
                                <label class="pc-label">{move || tr(locale.get(), "workouts.duration_min")}</label>
                                <input
                                    type="number"
                                    class="pc-input"
                                    min="15"
                                    max="240"
                                    prop:value=move || new_minutes.get().to_string()
                                    on:input=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            new_minutes.set(v);
                                        }
                                    }
                                />
                            </div>
                            <div>
                                <label class="pc-label">{move || tr(locale.get(), "workouts.target_ftp")}</label>
                                <input
                                    type="number"
                                    class="pc-input"
                                    min="40"
                                    max="150"
                                    prop:value=move || new_target_pct.get().to_string()
                                    on:input=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            new_target_pct.set(v);
                                        }
                                    }
                                />
                            </div>
                            <div>
                                <label class="pc-label">{move || tr(locale.get(), "workouts.intervals")}</label>
                                <input
                                    type="number"
                                    class="pc-input"
                                    min="1"
                                    max="12"
                                    prop:value=move || new_intervals.get().to_string()
                                    on:input=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            new_intervals.set(v);
                                        }
                                    }
                                />
                            </div>
                            <div style="display: flex; align-items: flex-end;">
                                <button type="submit" class="pc-btn pc-btn-primary" style="width: 100%;">
                                    {tr(locale.get(), "workouts.create_btn")}
                                </button>
                            </div>
                        </form>

                        <LiveWorkoutChart
                            steps=builder_preview_steps
                            ftp_watts=ftp_val
                            height=105.0
                            interactive=true
                            locale=loc_sig
                        />
                    }.into_any()
                }
            }}
        </div>

        // Filtered Workout Cards with Expandable Multi-Sport Steps/Blocks Inspector
        {move || {
            let loc = locale.get();
            let ftp = ftp_val.get();
            let tp = latest_thresholds
                .get()
                .and_then(|t| t.threshold_pace_s_per_km)
                .unwrap_or(270.0);
            let criteria = WorkoutFilterCriteria {
                query: search_q.get(),
                sport: sport_filter.get(),
                category: category_filter.get(),
                duration: duration_filter.get(),
                intensity: intensity_filter.get(),
                sort: sort_by.get(),
            };
            let filtered = criteria.filter_and_sort_workouts(&workouts.get());

            if filtered.is_empty() {
                return view! {
                    <div class="pc-card">
                        <p class="pc-muted">{tr(loc, "workouts.empty")}</p>
                        <button
                            class="pc-btn"
                            on:click=move |_| {
                                sport_filter.set("all".to_owned());
                                category_filter.set("all".to_owned());
                                duration_filter.set(DurationFilter::All);
                                intensity_filter.set(IntensityFilter::All);
                                sort_by.set(WorkoutSort::Recent);
                                search_q.set(String::new());
                            }
                        >
                            {tr(loc, "workouts.reset_filters")}
                        </button>
                    </div>
                }.into_any();
            }

            view! {
                <div class="pc-workouts-grid">
                    {filtered.into_iter().map(|w| {
                        let wid_sched = w.id.clone();
                        let wid_launch = w.id.clone();
                        let wid_del = w.id.clone();
                        let wid_del_btn = w.id.clone();
                        let wid_insp = w.id.clone();
                        let wid_edit = w.id.clone();
                        let wid_edit_disabled = w.id.clone();
                        let workout_edit = w.clone();
                        let is_inspected = inspected_id.get().as_deref() == Some(&w.id);
                        let is_confirm_del = confirm_delete_id.get().as_deref() == Some(&w.id);
                        let wname = w.name.clone();
                        let sport = w.effective_sport().to_owned();
                        let parsed = w.parsed_spec();
                        let cycling_steps = match parsed {
                            Some(AnyWorkoutSpec::Cycling(ref spec)) => flatten_workout(spec, ftp).ok(),
                            _ => None,
                        };
                        let run_steps = match parsed {
                            Some(AnyWorkoutSpec::Running(ref spec)) => Some(flatten_run_workout(spec, tp)),
                            _ => None,
                        };
                        let strength_blocks = match parsed {
                            Some(AnyWorkoutSpec::Strength(ref spec)) => Some(spec.blocks.clone()),
                            _ => None,
                        };
                        let cycling_steps_table = cycling_steps.clone();

                        view! {
                            <div class="pc-card pc-stack pc-workout-card">
                                <div class="pc-between">
                                    <div class="pc-row">
                                        <span class="pc-pill">{tr_sport(loc, &sport)}</span>
                                        <span class="pc-pill">{tr_category(loc, &w.category)}</span>
                                    </div>
                                    <span class="pc-muted" style="font-size: 0.82rem;">
                                        {format_duration_clock(w.duration_s)}
                                        {w.predicted_tss.map(|t| format!(" · {:.0} TSS", t)).unwrap_or_default()}
                                    </span>
                                </div>
                                <div>
                                    <strong style="font-size: 1.05rem;">{w.name.clone()}</strong>
                                    {(!w.description.is_empty()).then(|| view! {
                                        <p class="pc-muted" style="margin: 0.25rem 0 0; font-size: 0.84rem;">{w.description.clone()}</p>
                                    })}
                                </div>
                                {cycling_steps.map(|steps| {
                                    let step_sig = Signal::derive(move || steps.clone());
                                    view! {
                                        <LiveWorkoutChart
                                            steps=step_sig
                                            ftp_watts=ftp_val
                                            height=115.0
                                            interactive=true
                                            compact=true
                                            locale=loc_sig
                                        />
                                    }
                                })}

                                {is_inspected.then(|| view! {
                                    <div class="pc-inset pc-stack pc-steps-inspector">
                                        {cycling_steps_table.map(|steps| view! {
                                            <table class="pc-table">
                                                <thead><tr><th>{tr(loc, "common.step")}</th><th>{tr(loc, "common.duration")}</th><th>{tr(loc, "common.target")}</th><th>{tr(loc, "common.cadence")}</th></tr></thead>
                                                <tbody>
                                                    {steps.into_iter().map(|s| view! {
                                                        <tr>
                                                            <td>{s.label}</td>
                                                            <td>{format_duration_clock(s.duration_s)}</td>
                                                            <td>{match (s.watts_start, s.watts_end) {
                                                                (Some(a), Some(b)) if a != b => format!("{a} → {b} W"),
                                                                (Some(a), _) => format!("{a} W"),
                                                                _ => tr(loc, "common.open").to_owned(),
                                                            }}</td>
                                                            <td>{s.cadence_rpm.map_or_else(|| "--".to_owned(), |c| format!("{c} rpm"))}</td>
                                                        </tr>
                                                    }).collect_view()}
                                                </tbody>
                                            </table>
                                        })}
                                        {run_steps.map(|rsteps| view! {
                                            <table class="pc-table">
                                                <thead><tr><th>{tr(loc, "common.step")}</th><th>{tr(loc, "common.duration")}</th><th>{tr(loc, "common.distance")}</th><th>{tr(loc, "workouts.target_pace")}</th></tr></thead>
                                                <tbody>
                                                    {rsteps.into_iter().map(|s| view! {
                                                        <tr>
                                                            <td>{s.label}</td>
                                                            <td>{format_duration_clock(s.duration_s)}</td>
                                                            <td>{if s.distance_m > 0 { format!("{} m", s.distance_m) } else { "--".to_owned() }}</td>
                                                            <td>{format_pace_per_km(s.target_pace_s_per_km)}</td>
                                                        </tr>
                                                    }).collect_view()}
                                                </tbody>
                                            </table>
                                        })}
                                        {strength_blocks.map(|blocks| view! {
                                            <div class="pc-stack">
                                                {blocks.into_iter().map(|blk| view! {
                                                    <div>
                                                        <strong>{blk.label}</strong>
                                                        <table class="pc-table">
                                                            <thead><tr><th>{tr(loc, "common.exercise")}</th><th>{tr(loc, "common.sets_reps")}</th><th>{tr(loc, "common.effort")}</th><th>{tr(loc, "common.rest")}</th></tr></thead>
                                                            <tbody>
                                                                {blk.exercises.into_iter().map(|ex| view! {
                                                                    <tr>
                                                                        <td>{ex.name}</td>
                                                                        <td>{format!("{} × {}", ex.sets, ex.reps.display_short())}</td>
                                                                        <td>{ex.target_rpe_or_rir.unwrap_or_else(|| "--".to_owned())}</td>
                                                                        <td>{format!("{}s", ex.rest_s)}</td>
                                                                    </tr>
                                                                }).collect_view()}
                                                            </tbody>
                                                        </table>
                                                    </div>
                                                }).collect_view()}
                                            </div>
                                        })}
                                    </div>
                                })}

                                <div class="pc-workout-card-footer">
                                    <div class="pc-row">
                                        {(indoor_trainer_enabled.get() && sport == "cycling").then(|| view! {
                                            <button
                                                class="pc-btn pc-btn-sm pc-btn-primary"
                                                on:click=move |_| {
                                                    let wid = wid_launch.clone();
                                                    let loc_now = locale.get_untracked();
                                                    spawn_local(async move {
                                                        if let Err(e) = launch_workout_on_trainer(wid, None, loc_now, bridge, on_navigate).await {
                                                            let _ = error_msg.try_set(Some(e));
                                                        }
                                                    });
                                                }
                                            >
                                                {tr(loc, "workouts.load_trainer")}
                                            </button>
                                        })}
                                        <button
                                            class="pc-btn pc-btn-sm"
                                            disabled=move || {
                                                loading_edit_id
                                                    .get()
                                                    .as_deref()
                                                    .is_some_and(|id| id == wid_edit_disabled.as_str())
                                            }
                                            on:click={
                                                let wid_edit = wid_edit.clone();
                                                move |_| {
                                                    let loc_now = locale.get_untracked();
                                                    let ftp = latest_thresholds
                                                        .get_untracked()
                                                        .and_then(|t| t.ftp_watts)
                                                        .unwrap_or(250);
                                                    let workout_id = wid_edit.clone();
                                                    let fallback = workout_edit.clone();
                                                    loading_edit_id.set(Some(workout_id.clone()));
                                                    spawn_local(async move {
                                                        let mut fallback_error = None;
                                                        let record = match get_workout(&workout_id).await {
                                                            Ok(record) => record,
                                                            Err(e) => {
                                                                fallback_error = Some(format!(
                                                                    "{} {}",
                                                                    tr(loc_now, "workouts.edit_load_failed"),
                                                                    e,
                                                                ));
                                                                fallback
                                                            }
                                                        };

                                                        if loading_edit_id
                                                            .get_untracked()
                                                            .as_deref()
                                                            != Some(workout_id.as_str())
                                                        {
                                                            return;
                                                        }

                                                        if let Some(spec) =
                                                            cycling_spec_from_record(&record)
                                                        {
                                                            editing_id.set(Some(workout_id.clone()));
                                                            editing_original_name
                                                                .set(record.name.clone());
                                                            editing_description
                                                                .set(spec.description.clone());
                                                            editing_category.set(spec.category);
                                                            editing_spec.set(Some(spec.clone()));
                                                            new_name.set(spec.name.clone());
                                                            new_minutes.set(
                                                                (record.duration_s / 60).clamp(15, 240),
                                                            );
                                                            let items =
                                                                interval_editor_items(&spec, ftp);
                                                            if let Some(item) = items.first()
                                                                && let Some(atomic) =
                                                                    get_interval_atomic_step(
                                                                        &spec,
                                                                        &item.path,
                                                                    )
                                                            {
                                                                selected_interval_path
                                                                    .set(Some(item.path.clone()));
                                                                interval_draft.set(Some(
                                                                    interval_draft_from_atomic(
                                                                        &atomic,
                                                                        ftp,
                                                                    ),
                                                                ));
                                                            } else {
                                                                selected_interval_path.set(None);
                                                                interval_draft.set(None);
                                                            }
                                                            let suffix = tr(
                                                                loc_now,
                                                                "workouts.copy_name_suffix",
                                                            );
                                                            copy_name.set(copy_workout_name(
                                                                &spec.name,
                                                                suffix,
                                                            ));
                                                            if let Some(error) = fallback_error {
                                                                error_msg.set(Some(error));
                                                            } else {
                                                                error_msg.set(None);
                                                            }
                                                            status_msg.set(None);
                                                        } else {
                                                            error_msg.set(Some(
                                                                tr(
                                                                    loc_now,
                                                                    "workouts.edit_only_cycling",
                                                                )
                                                                .to_owned(),
                                                            ));
                                                        }
                                                        loading_edit_id.set(None);
                                                    });
                                                }
                                            }
                                        >{tr(loc, "workouts.edit")}</button>
                                        <button
                                            class="pc-btn pc-btn-sm"
                                            on:click=move |_| {
                                                let id = wid_insp.clone();
                                                inspected_id.update(|cur| {
                                                    *cur = if cur.as_deref() == Some(&id) { None } else { Some(id) };
                                                });
                                            }
                                        >
                                            {if is_inspected { tr(loc, "workouts.hide_steps") } else { tr(loc, "workouts.inspect_steps") }}
                                        </button>
                                        <button
                                            class="pc-btn pc-btn-sm pc-btn-primary"
                                            on:click=move |_| {
                                                let wid = wid_sched.clone();
                                                let day = schedule_date.get();
                                                let wn = wname.clone();
                                                spawn_local(async move {
                                                    match schedule_session(&ScheduleSessionPayload {
                                                        scheduled_date: day.clone(),
                                                        workout_id: wid,
                                                        coach_rationale: None,
                                                        replace_existing: Some(false),
                                                    }).await {
                                                        Ok(_) => {
                                                            let _ = status_msg.try_set(Some(format!("{} {wn} ({day})", tr(loc, "calendar.scheduled_msg"))));
                                                        }
                                                        Err(e) => {
                                                            let _ = error_msg.try_set(Some(e));
                                                        }
                                                    }
                                                });
                                            }
                                        >
                                            {tr(loc, "workouts.schedule")}
                                        </button>
                                        <a class="pc-btn pc-btn-sm" href=workout_export_fit_url(&w.id) download="">".FIT"</a>
                                        {(sport == "cycling").then(|| view! {
                                            <>
                                                <a class="pc-btn pc-btn-sm" href=workout_export_zwo_url(&w.id) download="">".ZWO"</a>
                                                <a class="pc-btn pc-btn-sm" href=workout_export_erg_url(&w.id) download="">".ERG"</a>
                                            </>
                                        })}
                                    </div>
                                    {if is_confirm_del {
                                        view! {
                                            <div class="pc-row">
                                                <button
                                                    class="pc-btn pc-btn-sm pc-btn-danger"
                                                    on:click=move |_| {
                                                        let wid = wid_del.clone();
                                                        confirm_delete_id.set(None);
                                                        error_msg.set(None);
                                                        status_msg.set(None);
                                                        pending_deleted_ids.update(|set| {
                                                            set.insert(wid.clone());
                                                        });
                                                        workouts.update(|list| list.retain(|item| item.id != wid));
                                                        spawn_local(async move {
                                                            match delete_workout(&wid).await {
                                                                Ok(()) => {
                                                                    if pending_deleted_ids
                                                                        .try_update(|set| {
                                                                            set.remove(&wid);
                                                                        })
                                                                        .is_none()
                                                                    {
                                                                        return;
                                                                    }
                                                                    if pending_deleted_ids
                                                                        .try_get_untracked()
                                                                        .is_some_and(|s| s.is_empty())
                                                                    {
                                                                        let _ = refresh_tick.try_update(|v| *v += 1);
                                                                    }
                                                                }
                                                                Err(e) => {
                                                                    let _ = pending_deleted_ids.try_update(|set| {
                                                                        set.remove(&wid);
                                                                    });
                                                                    let _ = error_msg.try_set(Some(e));
                                                                    let _ = refresh_tick.try_update(|v| *v += 1);
                                                                }
                                                            }
                                                        });
                                                    }
                                                >{tr(loc, "activity.confirm_delete")}</button>
                                                <button class="pc-btn pc-btn-sm" on:click=move |_| confirm_delete_id.set(None)>{tr(loc, "activity.cancel")}</button>
                                            </div>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <button
                                                class="pc-btn pc-btn-sm pc-btn-danger"
                                                on:click=move |_| confirm_delete_id.set(Some(wid_del_btn.clone()))
                                            >{tr(loc, "workouts.delete")}</button>
                                        }.into_any()
                                    }}
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            }.into_any()
        }}
    }
}
