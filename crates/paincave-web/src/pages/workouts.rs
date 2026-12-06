//! Multi-sport Workout Library: templates, live builder preview, `.zwo/.erg/.mrc` import, step inspector.

use chrono::Utc;
use leptos::prelude::*;
use paincave_core::workout::{
    AnyWorkoutSpec, AtomicStep, SteadyStep, WorkoutCategory, WorkoutSpec, WorkoutStep,
    flatten_run_workout, flatten_workout, import_workout_file,
};
use std::collections::HashSet;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::api::client::{
    create_workout, delete_workout, get_calendar, get_workouts, schedule_session, update_workout,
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
    derive_cycling_builder_params,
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
    let create_panel_open = RwSignal::new(false);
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
    // Original spec + the builder params derived from it when editing began. While the
    // builder controls still match, the original step structure is preserved verbatim so
    // that renaming an imported/complex workout never replaces it with a builder template.
    let editing_original_spec = RwSignal::new(Option::<WorkoutSpec>::None);
    let editing_builder_params = RwSignal::new(Option::<(u32, u32, u32)>::None);
    let preserved_edit_spec = move || -> Option<WorkoutSpec> {
        let params = (new_minutes.get(), new_target_pct.get(), new_intervals.get());
        if editing_id.get().is_some() && editing_builder_params.get() == Some(params) {
            editing_original_spec.get()
        } else {
            None
        }
    };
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
        let spec = preserved_edit_spec().unwrap_or_else(|| {
            build_quick_spec(
                label,
                new_minutes.get(),
                new_target_pct.get(),
                600,
                new_intervals.get(),
                locale.get(),
            )
        });
        flatten_workout(&spec, ftp_val.get()).unwrap_or_default()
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
                    let _ = create_panel_open.try_set(false);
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

        let mut bike = untrack(preserved_edit_spec).unwrap_or_else(|| {
            build_quick_spec(
                name.clone(),
                new_minutes.get_untracked().clamp(15, 240),
                new_target_pct.get_untracked().clamp(40, 150),
                600,
                new_intervals.get_untracked().clamp(1, 12),
                loc_now,
            )
        });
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
                    let _ = create_panel_open.try_set(false);
                    let _ = editing_id.try_set(None);
                    let _ = editing_original_name.try_set(String::new());
                    let _ = editing_description.try_set(String::new());
                    let _ = editing_category.try_set(WorkoutCategory::Custom);
                    let _ = editing_original_spec.try_set(None);
                    let _ = editing_builder_params.try_set(None);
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
                <button
                    type="button"
                    class="pc-btn pc-btn-primary"
                    on:click=move |_| {
                        create_panel_open.update(|open| *open = !*open);
                        if create_panel_open.get_untracked() {
                            editing_id.set(None);
                        }
                    }
                >
                    {move || tr(locale.get(), "workouts.create_new")}
                </button>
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
                    <button
                        type="button"
                        class="pc-btn pc-btn-primary"
                        on:click=move |_| create_panel_open.update(|open| *open = !*open)
                    >
                        {tr(locale.get(), "workouts.create_new")}
                    </button>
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
                            create_panel_open.set(false);
                            editing_id.set(None);
                            editing_original_name.set(String::new());
                            editing_description.set(String::new());
                            editing_category.set(WorkoutCategory::Custom);
                            editing_original_spec.set(None);
                            editing_builder_params.set(None);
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
                        <label class="pc-label">{tr(locale.get(), "workouts.copy_name")}</label>
                        <input
                            type="text"
                            class="pc-input"
                            prop:value=move || copy_name.get()
                            on:input=move |ev| copy_name.set(event_target_value(&ev))
                        />
                    </div>
                    <div style="display: flex; align-items: flex-end;">
                        <button
                            type="button"
                            class="pc-btn pc-btn-primary"
                            style="width: 100%;"
                            disabled=move || saving_edit.get()
                            on:click=move |_| on_save_workout_edit(false)
                        >{tr(locale.get(), "workouts.overwrite")}</button>
                    </div>
                    <div style="display: flex; align-items: flex-end;">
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

        // Library toolbar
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
                        aria-label=move || tr(locale.get(), "workouts.schedule_date")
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
        </div>

        <Show when=move || create_panel_open.get() || editing_id.get().is_some()>
            <div class="pc-card pc-sec pc-stack pc-workout-builder">
            <div class="pc-between">
                <strong>{move || tr(locale.get(), "workouts.create_new")}</strong>
                <button
                    type="button"
                    class="pc-btn pc-btn-sm"
                    on:click=move |_| {
                        create_panel_open.set(false);
                        editing_id.set(None);
                    }
                >
                    {move || tr(locale.get(), "common.close")}
                </button>
            </div>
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
                    {move || if editing_id.get().is_some() {
                        view! {
                            <div class="pc-muted" style="font-size: 0.78rem;">
                                {tr(locale.get(), "workouts.edit_title")}
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <button type="submit" class="pc-btn pc-btn-primary" style="width: 100%;">
                                {tr(locale.get(), "workouts.create_btn")}
                            </button>
                        }.into_any()
                    }}
                </div>
            </form>

            <LiveWorkoutChart
                steps=builder_preview_steps
                ftp_watts=ftp_val
                height=105.0
                interactive=true
                locale=loc_sig
            />
        </div>
        </Show>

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
                        let sport_for_primary = sport.clone();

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
                                            class=move || {
                                                if !(indoor_trainer_enabled.get() && sport_for_primary == "cycling") {
                                                    "pc-btn pc-btn-sm pc-btn-primary"
                                                } else {
                                                    "pc-btn pc-btn-sm"
                                                }
                                            }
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
                                    </div>
                                    <details class="pc-workout-menu">
                                        <summary class="pc-btn pc-btn-sm">{tr(loc, "workouts.more")}</summary>
                                        <div class="pc-workout-menu-content">
                                            <button
                                                class="pc-btn pc-btn-sm"
                                                on:click={
                                                    let wid_edit = wid_edit.clone();
                                                    move |_| {
                                                        let loc_now = locale.get_untracked();
                                                        let ftp = latest_thresholds
                                                            .get_untracked()
                                                            .and_then(|t| t.ftp_watts)
                                                            .unwrap_or(250);
                                                        if let Some(AnyWorkoutSpec::Cycling(spec)) =
                                                            workout_edit.parsed_spec()
                                                        {
                                                            let (minutes, target_pct, intervals) =
                                                                derive_cycling_builder_params(
                                                                    &workout_edit,
                                                                    ftp,
                                                                );
                                                            create_panel_open.set(true);
                                                            editing_id.set(Some(wid_edit.clone()));
                                                            editing_original_name.set(workout_edit.name.clone());
                                                            editing_description.set(spec.description.clone());
                                                            editing_category.set(spec.category);
                                                            editing_builder_params.set(Some((
                                                                minutes, target_pct, intervals,
                                                            )));
                                                            editing_original_spec.set(Some(spec));
                                                            new_name.set(workout_edit.name.clone());
                                                            new_minutes.set(minutes);
                                                            new_target_pct.set(target_pct);
                                                            new_intervals.set(intervals);
                                                            let suffix =
                                                                tr(loc_now, "workouts.copy_name_suffix");
                                                            copy_name.set(copy_workout_name(
                                                                &workout_edit.name,
                                                                suffix,
                                                            ));
                                                            error_msg.set(None);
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
                                            <a class="pc-btn pc-btn-sm" href=workout_export_fit_url(&w.id) download="">".FIT"</a>
                                            {(sport == "cycling").then(|| view! {
                                                <>
                                                    <a class="pc-btn pc-btn-sm" href=workout_export_zwo_url(&w.id) download="">".ZWO"</a>
                                                    <a class="pc-btn pc-btn-sm" href=workout_export_erg_url(&w.id) download="">".ERG"</a>
                                                </>
                                            })}
                                            {if is_confirm_del {
                                                view! {
                                                    <>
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
                                                        <button
                                                            class="pc-btn pc-btn-sm"
                                                            on:click=move |_| confirm_delete_id.set(None)
                                                        >{tr(loc, "activity.cancel")}</button>
                                                    </>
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
                                    </details>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            }.into_any()
        }}
    }
}
