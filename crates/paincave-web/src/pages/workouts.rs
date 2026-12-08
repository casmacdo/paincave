//! Multi-sport Workout Library: templates, live builder preview, `.zwo/.erg/.mrc` import, step inspector.

use leptos::prelude::*;
use paincave_core::workout::{
    AnyWorkoutSpec, WorkoutCategory, WorkoutSpec, flatten_run_workout, flatten_workout,
    import_workout_file,
};
use std::collections::HashSet;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::api::client::{
    create_workout, delete_workout, get_workout, get_workouts, schedule_session, update_workout,
};
use crate::api::{
    AthleteThreshold, ScheduleSessionPayload, WorkoutRecord, workout_export_erg_url,
    workout_export_fit_url, workout_export_zwo_url,
};
use crate::bridge_client::wasm::BridgeHandle;
use crate::components::live_workout_chart::LiveWorkoutChart;
use crate::i18n::{Locale, tr, tr_category, tr_sport};
use crate::pages::shared::{launch_workout_on_trainer, read_file_bytes};
use crate::pages::workouts_editor::{
    IntervalEditDraft, IntervalEditorPath, IntervalTargetMode, apply_interval_edit_draft,
    build_quick_spec, cycling_spec_from_record, get_interval_atomic_step,
    interval_draft_from_atomic, interval_editor_items,
};
use crate::state_helpers::{
    AppRoute, format_duration_clock, format_pace_per_km, local_today_naive,
};
use crate::workout_filters::{
    CATEGORY_FILTER_OPTIONS, DURATION_FILTER_OPTIONS, DurationFilter, INTENSITY_FILTER_OPTIONS,
    IntensityFilter, SORT_FILTER_OPTIONS, WorkoutFilterCriteria, WorkoutSort, copy_workout_name,
};

#[component]
pub fn WorkoutsPage(
    locale: RwSignal<Locale>,
    indoor_trainer_enabled: Signal<bool>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let workouts = RwSignal::new(Vec::<WorkoutRecord>::new());
    let sport_filter = RwSignal::new("all".to_owned());
    let category_filter = RwSignal::new("all".to_owned());
    let duration_filter = RwSignal::new(DurationFilter::All);
    let intensity_filter = RwSignal::new(IntensityFilter::All);
    let sort_by = RwSignal::new(WorkoutSort::Recent);
    let search_q = RwSignal::new(String::new());
    let schedule_date = RwSignal::new(local_today_naive().format("%Y-%m-%d").to_string());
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
    let draft_target_mode =
        Memo::new(move |_| interval_draft.with(|d| d.as_ref().map(|draft| draft.target_mode)));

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
                <button
                    type="button"
                    class="pc-btn pc-btn-sm pc-btn-secondary pc-page-back"
                    on:click=move |_| on_navigate.run(AppRoute::Overview)
                >
                    {move || tr(locale.get(), "nav.back_to_overview")}
                </button>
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

                            <Show when=move || selected_interval_path.get().is_some() && draft_target_mode.get().is_some()>
                                <div class="pc-inset pc-stack pc-interval-fields">
                                    <div class="pc-between">
                                        <strong>{move || tr(locale.get(), "workouts.edit_interval")}</strong>
                                        <button
                                            type="button"
                                            class="pc-btn pc-btn-sm"
                                            on:click=move |_| {
                                                if let Some(path) = selected_interval_path.get_untracked() {
                                                    open_interval_editor(path);
                                                }
                                            }
                                        >{move || tr(locale.get(), "workouts.reset_interval")}</button>
                                    </div>
                                    <div class="pc-grid pc-grid-5">
                                        <div>
                                            <label class="pc-label">{move || tr(locale.get(), "common.name")}</label>
                                            <input
                                                type="text"
                                                class="pc-input"
                                                prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.label.clone()).unwrap_or_default())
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
                                            <label class="pc-label">{move || tr(locale.get(), "workouts.duration_seconds")}</label>
                                            <input
                                                type="number"
                                                class="pc-input"
                                                min="5"
                                                prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.duration_s.to_string()).unwrap_or_default())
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

                                        {move || match draft_target_mode.get() {
                                            Some(
                                                mode @ (IntervalTargetMode::SteadyFtp
                                                | IntervalTargetMode::SteadyWatts
                                                | IntervalTargetMode::RampFtp
                                                | IntervalTargetMode::RampWatts),
                                            ) => view! {
                                                <div>
                                                    <label class="pc-label">{move || tr(locale.get(), "workouts.target_mode")}</label>
                                                    <select
                                                        class="pc-select"
                                                        prop:value=move || draft_target_mode.get().map_or("", IntervalTargetMode::as_str)
                                                        on:change=move |ev| {
                                                            let next_mode = event_target_value(&ev);
                                                            interval_draft.update(|cur| {
                                                                if let Some(cur) = cur {
                                                                    cur.target_mode = match cur.target_mode {
                                                                        IntervalTargetMode::SteadyFtp |
                                                                        IntervalTargetMode::SteadyWatts =>
                                                                            if next_mode == "steady_watts" {
                                                                                IntervalTargetMode::SteadyWatts
                                                                            } else {
                                                                                IntervalTargetMode::SteadyFtp
                                                                            },
                                                                        IntervalTargetMode::RampFtp |
                                                                        IntervalTargetMode::RampWatts =>
                                                                            if next_mode == "ramp_watts" {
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
                                                        ].into_iter().map(|(opt, key)| view! {
                                                            <option value=match mode {
                                                                IntervalTargetMode::SteadyFtp |
                                                                IntervalTargetMode::SteadyWatts =>
                                                                    if opt == "ftp" { "steady_ftp" } else { "steady_watts" },
                                                                IntervalTargetMode::RampFtp |
                                                                IntervalTargetMode::RampWatts =>
                                                                    if opt == "ftp" { "ramp_ftp" } else { "ramp_watts" },
                                                                _ => "",
                                                            }>{move || tr(locale.get(), key)}</option>
                                                        }).collect_view()}
                                                    </select>
                                                </div>
                                            }.into_any(),
                                            Some(IntervalTargetMode::Slope) => view! {
                                                <div>
                                                    <label class="pc-label">{move || tr(locale.get(), "workouts.grade_percent")}</label>
                                                    <input
                                                        type="number"
                                                        class="pc-input"
                                                        step="0.1"
                                                        min="-10"
                                                        max="20"
                                                        prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.grade_pct.to_string()).unwrap_or_default())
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
                                            Some(IntervalTargetMode::FreeRide) => view! {
                                                <div>
                                                    <label class="pc-label">{move || tr(locale.get(), "workouts.resistance_percent")}</label>
                                                    <input
                                                        type="number"
                                                        class="pc-input"
                                                        step="0.1"
                                                        min="0"
                                                        max="100"
                                                        prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.resistance_pct.to_string()).unwrap_or_default())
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
                                            None => view! { <div></div> }.into_any(),
                                        }}

                                        {move || match draft_target_mode.get() {
                                            Some(IntervalTargetMode::SteadyFtp) => view! {
                                                <div>
                                                    <label class="pc-label">{move || tr(locale.get(), "workouts.target_ftp")}</label>
                                                    <input
                                                        type="number"
                                                        class="pc-input"
                                                        min="1"
                                                        max="300"
                                                        prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.start_pct.to_string()).unwrap_or_default())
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
                                            Some(IntervalTargetMode::SteadyWatts) => view! {
                                                <div>
                                                    <label class="pc-label">{move || tr(locale.get(), "workouts.target_watts")}</label>
                                                    <input
                                                        type="number"
                                                        class="pc-input"
                                                        min="1"
                                                        max="2500"
                                                        prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.start_watts.to_string()).unwrap_or_default())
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
                                            Some(IntervalTargetMode::RampFtp) => view! {
                                                <>
                                                    <div>
                                                        <label class="pc-label">{move || tr(locale.get(), "workouts.start_ftp")}</label>
                                                        <input type="number" class="pc-input" min="1" max="300"
                                                            prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.start_pct.to_string()).unwrap_or_default())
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
                                                        <label class="pc-label">{move || tr(locale.get(), "workouts.end_ftp")}</label>
                                                        <input type="number" class="pc-input" min="1" max="300"
                                                            prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.end_pct.to_string()).unwrap_or_default())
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
                                            Some(IntervalTargetMode::RampWatts) => view! {
                                                <>
                                                    <div>
                                                        <label class="pc-label">{move || tr(locale.get(), "workouts.start_watts")}</label>
                                                        <input type="number" class="pc-input" min="1" max="2500"
                                                            prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.start_watts.to_string()).unwrap_or_default())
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
                                                        <label class="pc-label">{move || tr(locale.get(), "workouts.end_watts")}</label>
                                                        <input type="number" class="pc-input" min="1" max="2500"
                                                            prop:value=move || interval_draft.with(|d| d.as_ref().map(|x| x.end_watts.to_string()).unwrap_or_default())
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
                                            Some(IntervalTargetMode::Slope | IntervalTargetMode::FreeRide) | None => view! { <div></div> }.into_any(),
                                        }}

                                        <div>
                                            <label class="pc-label">{move || tr(locale.get(), "workouts.cadence")}</label>
                                            <input
                                                type="number"
                                                class="pc-input"
                                                min="40"
                                                max="140"
                                                prop:value=move || interval_draft.with(|d| d.as_ref().and_then(|x| x.cadence_rpm).map_or_else(String::new, |v| v.to_string()))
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
                                                let loc_now = locale.get_untracked();
                                                match apply_interval_edit_draft(
                                                    &mut spec,
                                                    &path,
                                                    &draft,
                                                    loc_now,
                                                ) {
                                                    Ok(new_path) => {
                                                        editing_spec.set(Some(spec));
                                                        open_interval_editor(new_path);
                                                        status_msg.set(Some(tr(
                                                            loc_now,
                                                            "workouts.interval_updated",
                                                        ).to_owned()));
                                                        error_msg.set(None);
                                                    }
                                                    Err(error) => error_msg.set(Some(error)),
                                                }
                                            }
                                        >{move || tr(locale.get(), "workouts.apply_interval")}</button>
                                    </div>
                                </div>
                            </Show>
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
                            Some(AnyWorkoutSpec::Running(ref spec)) => flatten_run_workout(spec, tp).ok(),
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

                                                        let Some(current_loading) =
                                                            loading_edit_id.try_get_untracked()
                                                        else {
                                                            return;
                                                        };
                                                        if current_loading.as_deref()
                                                            != Some(workout_id.as_str())
                                                        {
                                                            return;
                                                        }

                                                        if let Some(spec) =
                                                            cycling_spec_from_record(&record)
                                                        {
                                                            let _ = editing_id
                                                                .try_set(Some(workout_id.clone()));
                                                            let _ = editing_original_name
                                                                .try_set(record.name.clone());
                                                            let _ = editing_description
                                                                .try_set(spec.description.clone());
                                                            let _ = editing_category
                                                                .try_set(spec.category);
                                                            let _ = editing_spec
                                                                .try_set(Some(spec.clone()));
                                                            let _ = new_name
                                                                .try_set(spec.name.clone());
                                                            let _ = new_minutes.try_set(
                                                                (record.duration_s / 60)
                                                                    .clamp(15, 240),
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
                                                                let _ = selected_interval_path
                                                                    .try_set(Some(
                                                                        item.path.clone(),
                                                                    ));
                                                                let _ = interval_draft.try_set(
                                                                    Some(
                                                                        interval_draft_from_atomic(
                                                                            &atomic,
                                                                            ftp,
                                                                        ),
                                                                    ),
                                                                );
                                                            } else {
                                                                let _ = selected_interval_path
                                                                    .try_set(None);
                                                                let _ = interval_draft.try_set(None);
                                                            }
                                                            let suffix = tr(
                                                                loc_now,
                                                                "workouts.copy_name_suffix",
                                                            );
                                                            let _ = copy_name.try_set(
                                                                copy_workout_name(
                                                                    &spec.name,
                                                                    suffix,
                                                                ),
                                                            );
                                                            if let Some(error) = fallback_error {
                                                                let _ =
                                                                    error_msg.try_set(Some(error));
                                                            } else {
                                                                let _ = error_msg.try_set(None);
                                                            }
                                                            let _ = status_msg.try_set(None);
                                                        } else {
                                                            let _ = error_msg.try_set(Some(
                                                                tr(
                                                                    loc_now,
                                                                    "workouts.edit_only_cycling",
                                                                )
                                                                .to_owned(),
                                                            ));
                                                        }
                                                        let _ = loading_edit_id.try_set(None);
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
