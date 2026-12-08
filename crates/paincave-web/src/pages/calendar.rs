//! Interactive Drag-and-Drop Training Calendar & Workout Dock Planner.

use chrono::{Datelike, Duration, NaiveDate};
use leptos::prelude::*;
use paincave_core::physiology::js_round;
use paincave_core::workout::{AnyWorkoutSpec, flatten_run_workout, flatten_workout};
use std::collections::HashSet;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{
    create_workout, delete_calendar_session, get_calendar, get_workouts, schedule_session,
    update_calendar_session,
};
use crate::api::{
    AthleteThreshold, PlannedSessionRecord, RideRecord, ScheduleSessionPayload,
    UpdateCalendarSessionPayload, WorkoutRecord, workout_export_fit_url,
};
use crate::bridge_client::wasm::BridgeHandle;
use crate::calendar_templates::{
    build_template_spec, format_calendar_day_badge, monday_of_week, quick_templates,
    weekday_headers,
};
use crate::chart_math::build_workout_profile_polygons;
use crate::components::activity_detail_modal::ActivityDetailModal;
use crate::components::live_workout_chart::LiveWorkoutChart;
use crate::i18n::{Locale, tr, tr_category, tr_sport, tr_status};
use crate::pages::shared::launch_workout_on_trainer;
use crate::state_helpers::{AppRoute, format_duration_clock, local_today_naive};
use crate::workout_filters::{
    CATEGORY_FILTER_OPTIONS, DURATION_FILTER_OPTIONS, DurationFilter, INTENSITY_FILTER_OPTIONS,
    IntensityFilter, WorkoutFilterCriteria, WorkoutSort, canonical_category_group,
    estimate_workout_if, template_category_and_if,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum CalendarDrag {
    LibraryWorkout {
        workout_id: String,
        name: String,
        sport: String,
    },
    QuickTemplate {
        template_id: &'static str,
        name: String,
        sport: String,
    },
    PlannedSession {
        session_id: String,
        workout_id: String,
        name: String,
        from_day: String,
    },
    RepeatRide {
        workout_id: String,
        name: String,
    },
}

impl CalendarDrag {
    fn key(&self) -> String {
        match self {
            Self::LibraryWorkout { workout_id, .. } => format!("lib:{workout_id}"),
            Self::QuickTemplate { template_id, .. } => format!("tpl:{template_id}"),
            Self::PlannedSession { session_id, .. } => format!("plan:{session_id}"),
            Self::RepeatRide { workout_id, .. } => format!("rep:{workout_id}"),
        }
    }

    fn display_name(&self) -> &str {
        match self {
            Self::LibraryWorkout { name, .. }
            | Self::QuickTemplate { name, .. }
            | Self::PlannedSession { name, .. }
            | Self::RepeatRide { name, .. } => name,
        }
    }
}

fn sport_accent_class(sport: &str) -> &'static str {
    match sport {
        "running" => "pc-sport-running",
        "strength" | "mobility" => "pc-sport-strength",
        _ => "pc-sport-cycling",
    }
}

fn format_compact_mins(dur_s: u32) -> String {
    format!("{}m", dur_s.div_ceil(60).max(1))
}

#[component]
fn MiniCyclingProfile(spec: AnyWorkoutSpec) -> impl IntoView {
    let AnyWorkoutSpec::Cycling(ref bike) = spec else {
        return view! { <span></span> }.into_any();
    };
    let Ok(flat) = flatten_workout(bike, 250) else {
        return view! { <span></span> }.into_any();
    };
    if flat.is_empty() {
        return view! { <span></span> }.into_any();
    }
    let (_, polys) = build_workout_profile_polygons(&flat, 250, 22.0);
    view! {
        <svg viewBox="0 0 800 22" preserveAspectRatio="none" class="pc-mini-profile">
            {polys.into_iter().map(|p| view! {
                <polygon points=p.points_attr fill=p.fill_hex opacity="0.88" />
            }).collect_view()}
        </svg>
    }
    .into_any()
}

fn start_drag_transfer(ev: &web_sys::DragEvent, key: &str) {
    if let Some(dt) = ev.data_transfer() {
        let _ = dt.set_data("text/plain", key);
        dt.set_effect_allowed("copyMove");
    }
}

#[allow(clippy::too_many_arguments)]
fn render_dock_expanded_details(
    loc: Locale,
    ftp_sig: Signal<u16>,
    loc_sig: Signal<Locale>,
    description: Option<String>,
    category_label: &str,
    if_val: f64,
    spec_opt: Option<AnyWorkoutSpec>,
    arm_item: CalendarDrag,
    armed_drag: RwSignal<Option<CalendarDrag>>,
    launch_wid: Option<String>,
    indoor_trainer_enabled: Signal<bool>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
    error_msg: RwSignal<Option<String>>,
) -> AnyView {
    let ftp = ftp_sig.get_untracked().max(50);
    let cycling_steps = match spec_opt {
        Some(AnyWorkoutSpec::Cycling(ref c)) => flatten_workout(c, ftp).ok(),
        _ => None,
    };
    let run_steps = match spec_opt {
        Some(AnyWorkoutSpec::Running(ref r)) => flatten_run_workout(r, 270.0).ok(),
        _ => None,
    };
    let strength_blocks = match spec_opt {
        Some(AnyWorkoutSpec::Strength(ref s)) => Some(s.blocks.clone()),
        _ => None,
    };
    let key_cmp = arm_item.key();
    let key_lbl = arm_item.key();
    let cat_owned = category_label.to_owned();
    let can_load = indoor_trainer_enabled.get() && launch_wid.is_some();

    view! {
        <div
            class="pc-dock-expanded"
            on:click=move |ev| ev.stop_propagation()
        >
            {description.filter(|d| !d.trim().is_empty()).map(|d| view! {
                <div class="pc-muted" style="font-size: 0.75rem; line-height: 1.38;">{d}</div>
            })}
            <div class="pc-row" style="gap: 0.25rem; flex-wrap: wrap;">
                <span class="pc-pill" style="font-size: 0.68rem;">{cat_owned}</span>
                {(if_val > 0.0).then(|| view! {
                    <span class="pc-pill" style="font-size: 0.68rem;">{format!("IF {if_val:.2}")}</span>
                })}
            </div>
            {cycling_steps.map(|steps| {
                let total_steps = steps.len();
                let preview: Vec<_> = steps.iter().take(5).cloned().collect();
                let extra = total_steps.saturating_sub(preview.len());
                let step_sig = Signal::derive(move || steps.clone());
                view! {
                    <div class="pc-stack" style="gap: 0.3rem;">
                        <LiveWorkoutChart
                            steps=step_sig
                            ftp_watts=ftp_sig
                            height=74.0
                            interactive=true
                            compact=true
                            locale=loc_sig
                        />
                        <div class="pc-dock-step-list">
                            {preview.into_iter().map(|st| {
                                let tgt = match (st.watts_start, st.watts_end) {
                                    (Some(a), Some(b)) if a != b => format!("{a}–{b} W"),
                                    (Some(a), _) => format!("{a} W"),
                                    _ => tr(loc, "common.open").to_owned(),
                                };
                                view! {
                                    <div class="pc-dock-step-row">
                                        <span style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{st.label}</span>
                                        <span>{format!("{} · {tgt}", format_duration_clock(st.duration_s))}</span>
                                    </div>
                                }
                            }).collect_view()}
                            {(extra > 0).then(|| view! {
                                <div class="pc-muted" style="font-size: 0.69rem;">
                                    {format!("+{extra} {}", tr(loc, "calendar.steps_more"))}
                                </div>
                            })}
                        </div>
                    </div>
                }
            })}
            {run_steps.map(|rsteps| {
                let preview: Vec<_> = rsteps.iter().take(4).cloned().collect();
                let extra = rsteps.len().saturating_sub(preview.len());
                view! {
                    <div class="pc-dock-step-list">
                        {preview.into_iter().map(|st| view! {
                            <div class="pc-dock-step-row">
                                <span>{st.label}</span>
                                <span>{format_duration_clock(st.duration_s)}</span>
                            </div>
                        }).collect_view()}
                        {(extra > 0).then(|| view! {
                            <div class="pc-muted" style="font-size: 0.69rem;">
                                {format!("+{extra} {}", tr(loc, "calendar.steps_more"))}
                            </div>
                        })}
                    </div>
                }
            })}
            {strength_blocks.map(|blocks| view! {
                <div class="pc-dock-step-list">
                    {blocks.into_iter().take(4).map(|blk| view! {
                        <div class="pc-dock-step-row">
                            <span>{blk.label}</span>
                            <span>{format!("{} ex.", blk.exercises.len())}</span>
                        </div>
                    }).collect_view()}
                </div>
            })}
            <div class="pc-row" style="gap: 0.3rem; flex-wrap: wrap;">
                <button
                    type="button"
                    class=move || {
                        if armed_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp) {
                            "pc-btn pc-btn-sm pc-btn-primary"
                        } else {
                            "pc-btn pc-btn-sm"
                        }
                    }
                    on:click=move |_| {
                        let next = arm_item.clone();
                        armed_drag.update(|cur| {
                            *cur = if cur.as_ref().is_some_and(|c| c.key() == next.key()) {
                                None
                            } else {
                                Some(next)
                            };
                        });
                    }
                >
                    {move || {
                        let loc_now = loc_sig.get();
                        if armed_drag.get().as_ref().is_some_and(|a| a.key() == key_lbl) {
                            tr(loc_now, "calendar.stamp_active")
                        } else {
                            tr(loc_now, "calendar.stamp_multi")
                        }
                    }}
                </button>
                {can_load.then(|| {
                    let wid = launch_wid.unwrap_or_default();
                    view! {
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm pc-btn-primary"
                            on:click=move |_| {
                                let w = wid.clone();
                                let loc_now = loc_sig.get_untracked();
                                spawn_local(async move {
                                    if let Err(e) = launch_workout_on_trainer(w, None, loc_now, bridge, on_navigate).await {
                                        let _ = error_msg.try_set(Some(e));
                                    }
                                });
                            }
                        >{tr(loc, "calendar.load_trainer")}</button>
                    }
                })}
            </div>
        </div>
    }.into_any()
}

#[component]
pub fn CalendarPage(
    locale: RwSignal<Locale>,
    indoor_trainer_enabled: Signal<bool>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let today = local_today_naive();
    let window_start = RwSignal::new(monday_of_week(today - Duration::days(7)));
    let planned = RwSignal::new(Vec::<PlannedSessionRecord>::new());
    let rides = RwSignal::new(Vec::<RideRecord>::new());
    let workouts = RwSignal::new(Vec::<WorkoutRecord>::new());

    let selected_ride_uuid = RwSignal::new(Option::<String>::None);
    let expanded_session_id = RwSignal::new(Option::<String>::None);

    let show_dock = RwSignal::new(true);
    let dock_tab = RwSignal::new("library");
    let dock_sport = RwSignal::new("all".to_owned());
    let dock_category = RwSignal::new("all".to_owned());
    let dock_duration = RwSignal::new(DurationFilter::All);
    let dock_intensity = RwSignal::new(IntensityFilter::All);
    let dock_search = RwSignal::new(String::new());
    let expanded_dock_key = RwSignal::new(Option::<String>::None);

    let ftp_sig = Signal::derive(move || {
        latest_thresholds
            .get()
            .and_then(|t| t.ftp_watts)
            .unwrap_or(250)
            .max(50)
    });
    let loc_sig = Signal::derive(move || locale.get());

    let active_drag = RwSignal::new(Option::<CalendarDrag>::None);
    let drag_over_day = RwSignal::new(Option::<String>::None);
    let drag_over_trash = RwSignal::new(false);
    let armed_drag = RwSignal::new(Option::<CalendarDrag>::None);

    let status_msg = RwSignal::new(Option::<String>::None);
    let warnings = RwSignal::new(Vec::<String>::new());
    let error_msg = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);
    let cal_load_seq = RwSignal::new(0_u64);
    let wkts_load_seq = RwSignal::new(0_u64);
    let pending_deleted_ids = RwSignal::new(HashSet::<String>::new());

    Effect::new(move |_| {
        let _tick = refresh_tick.get();
        let start = window_start.get();
        let end = start + Duration::days(27);
        let start_s = start.format("%Y-%m-%d").to_string();
        let end_s = end.format("%Y-%m-%d").to_string();
        let cal_seq = cal_load_seq.get_untracked().wrapping_add(1);
        cal_load_seq.set(cal_seq);
        let wkt_seq = wkts_load_seq.get_untracked().wrapping_add(1);
        wkts_load_seq.set(wkt_seq);
        spawn_local(async move {
            match get_calendar(&start_s, &end_s).await {
                Ok(res) => {
                    if cal_load_seq.try_get_untracked() != Some(cal_seq) {
                        return;
                    }
                    let blocked = pending_deleted_ids.try_get_untracked().unwrap_or_default();
                    let _ = planned.try_set(
                        res.planned_sessions
                            .into_iter()
                            .filter(|s| !blocked.contains(&s.id))
                            .collect(),
                    );
                    let _ = rides.try_set(res.completed_rides);
                }
                Err(e) => {
                    if cal_load_seq.try_get_untracked() == Some(cal_seq) {
                        let _ = error_msg.try_set(Some(e));
                    }
                }
            }
        });
        spawn_local(async move {
            if let Ok(wkts) = get_workouts().await
                && wkts_load_seq.try_get_untracked() == Some(wkt_seq)
            {
                let _ = workouts.try_set(wkts);
            }
        });
    });

    let remove_planned_session = move |session_id: String, name: String| {
        let loc_now = locale.get_untracked();
        pending_deleted_ids.update(|set| {
            set.insert(session_id.clone());
        });
        planned.update(|list| list.retain(|s| s.id != session_id));
        if expanded_session_id.get_untracked().as_deref() == Some(session_id.as_str()) {
            expanded_session_id.set(None);
        }
        spawn_local(async move {
            match delete_calendar_session(&session_id).await {
                Ok(()) => {
                    if pending_deleted_ids
                        .try_update(|set| {
                            set.remove(&session_id);
                        })
                        .is_none()
                    {
                        return;
                    }
                    let _ = status_msg.try_set(Some(format!(
                        "{} {name}",
                        tr(loc_now, "calendar.removed_msg")
                    )));
                    if pending_deleted_ids
                        .try_get_untracked()
                        .is_some_and(|s| s.is_empty())
                    {
                        let _ = refresh_tick.try_update(|v| *v += 1);
                    }
                }
                Err(e) => {
                    let _ = pending_deleted_ids.try_update(|set| {
                        set.remove(&session_id);
                    });
                    let _ = error_msg.try_set(Some(e));
                    let _ = refresh_tick.try_update(|v| *v += 1);
                }
            }
        });
    };

    let apply_item_to_day = move |drag: CalendarDrag, target_day: String, alt_copy: bool| {
        error_msg.set(None);
        warnings.set(Vec::new());
        status_msg.set(None);
        let loc_now = locale.get_untracked();
        let existing_on_target = planned
            .get_untracked()
            .into_iter()
            .find(|p| p.scheduled_date == target_day && p.status == "planned");
        let existing_workouts = workouts.get_untracked();

        spawn_local(async move {
            match drag {
                CalendarDrag::LibraryWorkout {
                    workout_id, name, ..
                }
                | CalendarDrag::RepeatRide { workout_id, name } => {
                    let payload = ScheduleSessionPayload {
                        scheduled_date: target_day.clone(),
                        workout_id,
                        coach_rationale: None,
                        replace_existing: Some(existing_on_target.is_some()),
                    };
                    match schedule_session(&payload).await {
                        Ok(res) => {
                            let _ = warnings.try_set(res.warnings);
                            let _ = status_msg.try_set(Some(format!(
                                "{} {name} ({target_day})",
                                tr(loc_now, "calendar.scheduled_msg")
                            )));
                            let _ = refresh_tick.try_update(|v| *v += 1);
                        }
                        Err(e) => {
                            let _ = error_msg.try_set(Some(e));
                        }
                    }
                }
                CalendarDrag::QuickTemplate {
                    template_id, name, ..
                } => {
                    let tpl_meta = quick_templates().iter().find(|t| t.id == template_id);
                    let workout_id = if let Some(existing_w) = existing_workouts.iter().find(|w| {
                        w.name.eq_ignore_ascii_case(&name)
                            || tpl_meta.is_some_and(|t| {
                                w.name.eq_ignore_ascii_case(t.name)
                                    || w.name.eq_ignore_ascii_case(t.name_fr)
                            })
                    }) {
                        existing_w.id.clone()
                    } else {
                        let Some(spec) = build_template_spec(template_id, loc_now) else {
                            let _ = error_msg.try_set(Some(format!(
                                "{}: {template_id}",
                                tr(loc_now, "calendar.unknown_template")
                            )));
                            return;
                        };
                        match create_workout(&spec, None).await {
                            Ok(res) => res.workout.id,
                            Err(e) => {
                                let _ = error_msg.try_set(Some(e));
                                return;
                            }
                        }
                    };
                    let payload = ScheduleSessionPayload {
                        scheduled_date: target_day.clone(),
                        workout_id,
                        coach_rationale: None,
                        replace_existing: Some(existing_on_target.is_some()),
                    };
                    match schedule_session(&payload).await {
                        Ok(res) => {
                            let _ = warnings.try_set(res.warnings);
                            let _ = status_msg.try_set(Some(format!(
                                "{} {name} ({target_day})",
                                tr(loc_now, "calendar.scheduled_msg")
                            )));
                            let _ = refresh_tick.try_update(|v| *v += 1);
                        }
                        Err(e) => {
                            let _ = error_msg.try_set(Some(e));
                        }
                    }
                }
                CalendarDrag::PlannedSession {
                    session_id,
                    workout_id,
                    name,
                    from_day,
                } => {
                    if alt_copy {
                        let payload = ScheduleSessionPayload {
                            scheduled_date: target_day.clone(),
                            workout_id,
                            coach_rationale: None,
                            replace_existing: Some(existing_on_target.is_some()),
                        };
                        match schedule_session(&payload).await {
                            Ok(res) => {
                                let _ = warnings.try_set(res.warnings);
                                let _ = status_msg.try_set(Some(format!(
                                    "{} {name} ({target_day})",
                                    tr(loc_now, "calendar.copied_msg")
                                )));
                                let _ = refresh_tick.try_update(|v| *v += 1);
                            }
                            Err(e) => {
                                let _ = error_msg.try_set(Some(e));
                            }
                        }
                        return;
                    }
                    if target_day == from_day {
                        return;
                    }
                    if let Some(other) = existing_on_target.filter(|o| o.id != session_id) {
                        let res_a = update_calendar_session(
                            &session_id,
                            &UpdateCalendarSessionPayload {
                                scheduled_date: Some(target_day.clone()),
                                ..Default::default()
                            },
                        )
                        .await;
                        let res_b = update_calendar_session(
                            &other.id,
                            &UpdateCalendarSessionPayload {
                                scheduled_date: Some(from_day.clone()),
                                ..Default::default()
                            },
                        )
                        .await;
                        match (res_a, res_b) {
                            (Ok(_), Ok(_)) => {
                                let _ = status_msg.try_set(Some(format!(
                                    "{} {name} ↔ {} ({target_day} ↔ {from_day})",
                                    tr(loc_now, "calendar.swapped_msg"),
                                    other.workout_name
                                )));
                                let _ = refresh_tick.try_update(|v| *v += 1);
                            }
                            (Err(e), _) | (_, Err(e)) => {
                                let _ = error_msg.try_set(Some(e));
                                let _ = refresh_tick.try_update(|v| *v += 1);
                            }
                        }
                    } else {
                        match update_calendar_session(
                            &session_id,
                            &UpdateCalendarSessionPayload {
                                scheduled_date: Some(target_day.clone()),
                                ..Default::default()
                            },
                        )
                        .await
                        {
                            Ok(_) => {
                                let _ = status_msg.try_set(Some(format!(
                                    "{} {name} → {target_day}",
                                    tr(loc_now, "calendar.moved_msg")
                                )));
                                let _ = refresh_tick.try_update(|v| *v += 1);
                            }
                            Err(e) => {
                                let _ = error_msg.try_set(Some(e));
                            }
                        }
                    }
                }
            }
        });
    };

    let esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            armed_drag.set(None);
            active_drag.set(None);
            drag_over_day.set(None);
            drag_over_trash.set(false);
        }
    });
    on_cleanup(move || esc.remove());

    let today_str = today.format("%Y-%m-%d").to_string();

    view! {
        <div>
            <div class="pc-page-header">
                <div>
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm pc-btn-secondary pc-page-back"
                        on:click=move |_| on_navigate.run(AppRoute::Overview)
                    >
                        {move || tr(locale.get(), "nav.back_to_overview")}
                    </button>
                    <h1 class="pc-h1">{move || tr(locale.get(), "calendar.title")}</h1>
                    <p class="pc-subtitle">
                        {move || {
                            let loc = locale.get();
                            let s = window_start.get();
                            let e = s + Duration::days(27);
                            let completed_cnt = rides.get().len();
                            let total_tss: f64 = rides.get().iter().map(|r| r.tss).sum();
                            format!(
                                "{} → {} · {} {} ({} TSS)",
                                s.format("%Y-%m-%d"),
                                e.format("%Y-%m-%d"),
                                completed_cnt,
                                tr(loc, "calendar.completed_short"),
                                js_round(total_tss) as i64
                            )
                        }}
                    </p>
                </div>
                <div class="pc-row">
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm"
                        on:click=move |_| on_navigate.run(AppRoute::Workouts)
                    >
                        {move || tr(locale.get(), "nav.workouts")}
                    </button>
                    <button class="pc-btn" on:click=move |_| window_start.update(|d| *d -= Duration::days(7))>{move || tr(locale.get(), "calendar.prev_week")}</button>
                    <button class="pc-btn" on:click=move |_| window_start.set(monday_of_week(today - Duration::days(7)))>{move || tr(locale.get(), "common.today")}</button>
                    <button class="pc-btn" on:click=move |_| window_start.update(|d| *d += Duration::days(7))>{move || tr(locale.get(), "calendar.next_week")}</button>
                    <button
                        class=move || if show_dock.get() { "pc-btn pc-btn-primary" } else { "pc-btn" }
                        on:click=move |_| show_dock.update(|v| *v = !*v)
                    >
                        {move || {
                            let loc = locale.get();
                            if show_dock.get() {
                                tr(loc, "calendar.hide_dock")
                            } else {
                                tr(loc, "calendar.show_dock")
                            }
                        }}
                    </button>
                </div>
            </div>

            {move || error_msg.get().map(|e| view! {
                <div class="pc-alert pc-alert-error pc-between">
                    <span>{e}</span>
                    <button class="pc-btn pc-btn-sm" on:click=move |_| error_msg.set(None)>"×"</button>
                </div>
            })}
            {move || status_msg.get().map(|m| view! {
                <div class="pc-alert pc-alert-ok pc-between">
                    <span>{m}</span>
                    <button class="pc-btn pc-btn-sm" on:click=move |_| status_msg.set(None)>"×"</button>
                </div>
            })}
            {move || {
                let ws = warnings.get();
                (!ws.is_empty()).then(|| view! {
                    <div class="pc-alert pc-alert-warn pc-between">
                        <span>{ws.join(" · ")}</span>
                        <button class="pc-btn pc-btn-sm" on:click=move |_| warnings.set(Vec::new())>"×"</button>
                    </div>
                })
            }}
            {move || armed_drag.get().map(|d| view! {
                <div class="pc-alert pc-alert-ok pc-between">
                    <span>
                        <strong>{tr(locale.get(), "calendar.armed_hint")}</strong>
                        {format!(" {}", d.display_name())}
                    </span>
                    <button class="pc-btn pc-btn-sm" on:click=move |_| armed_drag.set(None)>
                        {tr(locale.get(), "calendar.done")}
                    </button>
                </div>
            })}

            <div class=move || if show_dock.get() { "pc-cal-studio" } else { "pc-cal-studio dock-hidden" }>
                // Left Workout Dock Palette
                <Show when=move || show_dock.get()>
                    <aside class="pc-card pc-cal-dock">
                        <div class="pc-between">
                            <strong style="font-size: 0.95rem;">{move || tr(locale.get(), "calendar.dock_title")}</strong>
                            <div class="pc-row" style="gap: 0.25rem;">
                                <button
                                    type="button"
                                    class=move || if dock_tab.get() == "library" { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                    on:click=move |_| dock_tab.set("library")
                                >{move || tr(locale.get(), "calendar.tab_library")}</button>
                                <button
                                    type="button"
                                    class=move || if dock_tab.get() == "templates" { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                    on:click=move |_| dock_tab.set("templates")
                                >{move || tr(locale.get(), "calendar.tab_templates")}</button>
                            </div>
                        </div>

                        <div class="pc-muted" style="font-size: 0.74rem; line-height: 1.35;">
                            {move || tr(locale.get(), "calendar.drag_hint")}
                        </div>

                        <div class="pc-stack" style="gap: 0.4rem;">
                            <input
                                type="search"
                                class="pc-input"
                                style="font-size: 0.82rem; padding: 0.35rem 0.55rem;"
                                placeholder=move || tr(locale.get(), "calendar.filter_placeholder")
                                prop:value=move || dock_search.get()
                                on:input=move |ev| dock_search.set(event_target_value(&ev))
                            />
                            <div class="pc-row" style="gap: 0.25rem; flex-wrap: wrap;">
                                {["all", "cycling", "running", "strength"].into_iter().map(|val| {
                                    let v_cmp = val.to_owned();
                                    let v_set = val.to_owned();
                                    view! {
                                        <button
                                            type="button"
                                            class=move || if dock_sport.get() == v_cmp { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                            on:click=move |_| dock_sport.set(v_set.clone())
                                        >{move || if val == "all" { tr(locale.get(), "common.all") } else { tr_sport(locale.get(), val) }}</button>
                                    }
                                }).collect_view()}
                            </div>
                            <div class="pc-dock-filters">
                                <select
                                    class="pc-select"
                                    aria-label="Dock workout type"
                                    prop:value=move || dock_category.get()
                                    on:change=move |ev| dock_category.set(event_target_value(&ev))
                                >
                                    {CATEGORY_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                                <select
                                    class="pc-select"
                                    aria-label="Dock workout length"
                                    prop:value=move || dock_duration.get().as_str()
                                    on:change=move |ev| dock_duration.set(DurationFilter::from_code(&event_target_value(&ev)))
                                >
                                    {DURATION_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                                <select
                                    class="pc-select"
                                    aria-label="Dock workout intensity"
                                    prop:value=move || dock_intensity.get().as_str()
                                    on:change=move |ev| dock_intensity.set(IntensityFilter::from_code(&event_target_value(&ev)))
                                >
                                    {INTENSITY_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                            </div>
                            {move || {
                                let loc = locale.get();
                                let criteria = WorkoutFilterCriteria {
                                    query: dock_search.get(),
                                    sport: dock_sport.get(),
                                    category: dock_category.get(),
                                    duration: dock_duration.get(),
                                    intensity: dock_intensity.get(),
                                    sort: WorkoutSort::Recent,
                                };
                                criteria.is_active().then(|| view! {
                                    <div class="pc-between" style="font-size: 0.72rem;">
                                        <button
                                            type="button"
                                            class="pc-btn pc-btn-sm"
                                            on:click=move |_| {
                                                dock_sport.set("all".to_owned());
                                                dock_category.set("all".to_owned());
                                                dock_duration.set(DurationFilter::All);
                                                dock_intensity.set(IntensityFilter::All);
                                                dock_search.set(String::new());
                                            }
                                        >{tr(loc, "workouts.reset_filters")}</button>
                                    </div>
                                })
                            }}
                        </div>

                        <div class="pc-cal-dock-list">
                            {move || {
                                let loc = locale.get();
                                let criteria = WorkoutFilterCriteria {
                                    query: dock_search.get(),
                                    sport: dock_sport.get(),
                                    category: dock_category.get(),
                                    duration: dock_duration.get(),
                                    intensity: dock_intensity.get(),
                                    sort: WorkoutSort::Recent,
                                };
                                if dock_tab.get() == "library" {
                                    let items = criteria.filter_and_sort_workouts(&workouts.get());

                                    if items.is_empty() {
                                        return view! {
                                            <div class="pc-muted" style="font-size: 0.8rem; padding: 0.5rem 0;">
                                                {tr(loc, "workouts.empty")}
                                            </div>
                                        }.into_any();
                                    }

                                    items.into_iter().map(|w| {
                                        let sport = w.effective_sport().to_owned();
                                        let drag_item = CalendarDrag::LibraryWorkout {
                                            workout_id: w.id.clone(),
                                            name: w.name.clone(),
                                            sport: sport.clone(),
                                        };
                                        let drag_start_item = drag_item.clone();
                                        let arm_item = drag_item.clone();
                                        let stamp_arm_item = drag_item.clone();
                                        let drag_key = drag_item.key();
                                        let key_cmp = drag_key.clone();
                                        let key_cmp_drag = drag_key.clone();
                                        let key_expand = drag_key.clone();
                                        let is_expanded = expanded_dock_key.get().as_deref() == Some(drag_key.as_str());
                                        let spec_opt = w.parsed_spec();
                                        let dur = format_compact_mins(w.duration_s);
                                        let tss_lbl = w.predicted_tss.map(|t| format!(" · ~{} TSS", js_round(t) as i64)).unwrap_or_default();
                                        let if_val = estimate_workout_if(&w);
                                        let cat_lbl = tr_category(
                                            loc,
                                            canonical_category_group(&w.category, &sport),
                                        );
                                        let desc_opt = (!w.description.trim().is_empty()).then(|| w.description.clone());
                                        let launch_wid = (is_expanded && sport == "cycling").then(|| w.id.clone());
                                        let base_cls = format!("pc-drag-card {}", sport_accent_class(&sport));

                                        view! {
                                            <div
                                                draggable="true"
                                                title=tr(loc, "calendar.alt_click_hint")
                                                class=move || {
                                                    let is_armed = armed_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp);
                                                    let is_dragging = active_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp_drag);
                                                    match (is_armed, is_dragging) {
                                                        (true, true) => format!("{base_cls} armed dragging"),
                                                        (true, false) => format!("{base_cls} armed"),
                                                        (false, true) => format!("{base_cls} dragging"),
                                                        (false, false) => base_cls.clone(),
                                                    }
                                                }
                                                on:dragstart=move |ev: web_sys::DragEvent| {
                                                    ev.stop_propagation();
                                                    start_drag_transfer(&ev, &drag_key);
                                                    armed_drag.set(None);
                                                    active_drag.set(Some(drag_start_item.clone()));
                                                }
                                                on:dragend=move |_| {
                                                    active_drag.set(None);
                                                    drag_over_day.set(None);
                                                    drag_over_trash.set(false);
                                                }
                                                on:click=move |ev: web_sys::MouseEvent| {
                                                    if ev.alt_key() {
                                                        ev.prevent_default();
                                                        let next = arm_item.clone();
                                                        armed_drag.update(|cur| {
                                                            *cur = if cur.as_ref().is_some_and(|c| c.key() == next.key()) {
                                                                None
                                                            } else {
                                                                Some(next)
                                                            };
                                                        });
                                                    } else {
                                                        let k = key_expand.clone();
                                                        expanded_dock_key.update(|cur| {
                                                            *cur = if cur.as_deref() == Some(k.as_str()) {
                                                                None
                                                            } else {
                                                                Some(k)
                                                            };
                                                        });
                                                    }
                                                }
                                            >
                                                <div class="pc-between" style="flex-wrap: nowrap; gap: 0.35rem;">
                                                    <div class="pc-row" style="gap: 0.35rem; min-width: 0; flex: 1;">
                                                        <span class="pc-drag-grip">"⋮⋮"</span>
                                                        <strong style="font-size: 0.82rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{w.name}</strong>
                                                    </div>
                                                    <div class="pc-row" style="gap: 0.2rem; flex-shrink: 0;">
                                                        <span class="pc-pill pc-drag-pill-sport">{tr_sport(loc, &sport)}</span>
                                                        <span class="pc-muted" style="font-size: 0.72rem;">{if is_expanded { "▴" } else { "▾" }}</span>
                                                    </div>
                                                </div>
                                                <div class="pc-muted" style="font-size: 0.74rem;">
                                                    {format!("{dur}{tss_lbl}")}
                                                </div>
                                                {(!is_expanded).then(|| spec_opt.clone().map(|s| view! { <MiniCyclingProfile spec=s /> })).flatten()}
                                                {is_expanded.then(|| render_dock_expanded_details(
                                                    loc,
                                                    ftp_sig,
                                                    loc_sig,
                                                    desc_opt,
                                                    cat_lbl,
                                                    if_val,
                                                    spec_opt,
                                                    stamp_arm_item,
                                                    armed_drag,
                                                    launch_wid,
                                                    indoor_trainer_enabled,
                                                    bridge,
                                                    on_navigate,
                                                    error_msg,
                                                ))}
                                            </div>
                                        }
                                    }).collect_view().into_any()
                                } else {
                                    let templates: Vec<_> = quick_templates()
                                        .iter()
                                        .filter(|tpl| criteria.matches_template(tpl))
                                        .collect();

                                    if templates.is_empty() {
                                        return view! {
                                            <div class="pc-muted" style="font-size: 0.8rem; padding: 0.5rem 0;">
                                                {tr(loc, "workouts.empty")}
                                            </div>
                                        }.into_any();
                                    }

                                    templates.into_iter().map(|tpl| {
                                        let tpl_name = tpl.display_name(loc);
                                        let tpl_sub = tpl.display_subtitle(loc);
                                        let drag_item = CalendarDrag::QuickTemplate {
                                            template_id: tpl.id,
                                            name: tpl_name.to_owned(),
                                            sport: tpl.sport.to_owned(),
                                        };
                                        let drag_start_item = drag_item.clone();
                                        let arm_item = drag_item.clone();
                                        let stamp_arm_item = drag_item.clone();
                                        let drag_key = drag_item.key();
                                        let key_cmp = drag_key.clone();
                                        let key_cmp_drag = drag_key.clone();
                                        let key_expand = drag_key.clone();
                                        let is_expanded = expanded_dock_key.get().as_deref() == Some(drag_key.as_str());
                                        let spec_opt = build_template_spec(tpl.id, loc);
                                        let (cat_slug, if_val) = template_category_and_if(tpl.id);
                                        let cat_lbl = tr_category(loc, cat_slug);
                                        let base_cls = format!("pc-drag-card {}", sport_accent_class(tpl.sport));

                                        view! {
                                            <div
                                                draggable="true"
                                                title=tr(loc, "calendar.alt_click_hint")
                                                class=move || {
                                                    let is_armed = armed_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp);
                                                    let is_dragging = active_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp_drag);
                                                    match (is_armed, is_dragging) {
                                                        (true, true) => format!("{base_cls} armed dragging"),
                                                        (true, false) => format!("{base_cls} armed"),
                                                        (false, true) => format!("{base_cls} dragging"),
                                                        (false, false) => base_cls.clone(),
                                                    }
                                                }
                                                on:dragstart=move |ev: web_sys::DragEvent| {
                                                    ev.stop_propagation();
                                                    start_drag_transfer(&ev, &drag_key);
                                                    armed_drag.set(None);
                                                    active_drag.set(Some(drag_start_item.clone()));
                                                }
                                                on:dragend=move |_| {
                                                    active_drag.set(None);
                                                    drag_over_day.set(None);
                                                    drag_over_trash.set(false);
                                                }
                                                on:click=move |ev: web_sys::MouseEvent| {
                                                    if ev.alt_key() {
                                                        ev.prevent_default();
                                                        let next = arm_item.clone();
                                                        armed_drag.update(|cur| {
                                                            *cur = if cur.as_ref().is_some_and(|c| c.key() == next.key()) {
                                                                None
                                                            } else {
                                                                Some(next)
                                                            };
                                                        });
                                                    } else {
                                                        let k = key_expand.clone();
                                                        expanded_dock_key.update(|cur| {
                                                            *cur = if cur.as_deref() == Some(k.as_str()) {
                                                                None
                                                            } else {
                                                                Some(k)
                                                            };
                                                        });
                                                    }
                                                }
                                            >
                                                <div class="pc-between" style="flex-wrap: nowrap; gap: 0.35rem;">
                                                    <div class="pc-row" style="gap: 0.35rem; min-width: 0; flex: 1;">
                                                        <span class="pc-drag-grip">"⋮⋮"</span>
                                                        <strong style="font-size: 0.82rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{tpl_name}</strong>
                                                    </div>
                                                    <div class="pc-row" style="gap: 0.2rem; flex-shrink: 0;">
                                                        <span class="pc-pill pc-drag-pill-sport">{tr_sport(loc, tpl.sport)}</span>
                                                        <span class="pc-muted" style="font-size: 0.72rem;">{if is_expanded { "▴" } else { "▾" }}</span>
                                                    </div>
                                                </div>
                                                <div class="pc-muted" style="font-size: 0.74rem;">
                                                    {format!("{tpl_sub} · {} · ~{} TSS", format_compact_mins(tpl.duration_s), tpl.estimated_tss)}
                                                </div>
                                                {(!is_expanded).then(|| spec_opt.clone().map(|s| view! { <MiniCyclingProfile spec=s /> })).flatten()}
                                                {is_expanded.then(|| render_dock_expanded_details(
                                                    loc,
                                                    ftp_sig,
                                                    loc_sig,
                                                    Some(tpl_sub.to_owned()),
                                                    cat_lbl,
                                                    if_val,
                                                    spec_opt,
                                                    stamp_arm_item,
                                                    armed_drag,
                                                    None,
                                                    indoor_trainer_enabled,
                                                    bridge,
                                                    on_navigate,
                                                    error_msg,
                                                ))}
                                            </div>
                                        }
                                    }).collect_view().into_any()
                                }
                            }}
                        </div>
                    </aside>
                </Show>

                // Main 4-Week Monday-Aligned Calendar Area
                <div class="pc-stack" style="gap: 0.75rem; min-width: 0;">
                    <Show when=move || matches!(active_drag.get(), Some(CalendarDrag::PlannedSession { .. }))>
                        <div
                            class=move || if drag_over_trash.get() { "pc-drop-trash over" } else { "pc-drop-trash" }
                            on:dragover=move |ev: web_sys::DragEvent| {
                                ev.prevent_default();
                                if drag_over_day.get_untracked().is_some() {
                                    drag_over_day.set(None);
                                }
                                if !drag_over_trash.get_untracked() {
                                    drag_over_trash.set(true);
                                }
                            }
                            on:dragleave=move |_| {
                                if drag_over_trash.get_untracked() {
                                    drag_over_trash.set(false);
                                }
                            }
                            on:drop=move |ev: web_sys::DragEvent| {
                                ev.prevent_default();
                                let drag_opt = active_drag.get_untracked();
                                active_drag.set(None);
                                drag_over_day.set(None);
                                drag_over_trash.set(false);
                                if let Some(CalendarDrag::PlannedSession { session_id, name, .. }) = drag_opt {
                                    remove_planned_session(session_id, name);
                                }
                            }
                        >
                            {move || tr(locale.get(), "calendar.drop_unschedule")}
                        </div>
                    </Show>

                    <div class="pc-cal-weekdays">
                        {move || weekday_headers(locale.get()).into_iter().map(|lbl| view! {
                            <div class="pc-cal-weekday-hdr">{lbl}</div>
                        }).collect_view()}
                    </div>

                    {move || {
                        let start = window_start.get();
                        let all_planned = planned.get();
                        let all_rides = rides.get();
                        let all_workouts = workouts.get();
                        let loc = locale.get();

                        (0_i64..4).map(|week_idx| {
                            let wk_start = start + Duration::days(week_idx * 7);
                            let wk_end = wk_start + Duration::days(6);
                            let wk_start_s = wk_start.format("%Y-%m-%d").to_string();
                            let wk_end_s = wk_end.format("%Y-%m-%d").to_string();

                            let wk_completed: Vec<&RideRecord> = all_rides
                                .iter()
                                .filter(|r| r.ride_day >= wk_start_s && r.ride_day <= wk_end_s)
                                .collect();
                            let wk_completed_tss: f64 = wk_completed.iter().map(|r| r.tss).sum();
                            let wk_planned: Vec<&PlannedSessionRecord> = all_planned
                                .iter()
                                .filter(|p| p.scheduled_date >= wk_start_s && p.scheduled_date <= wk_end_s && p.status == "planned")
                                .collect();
                            let wk_planned_tss: f64 = wk_planned.iter().filter_map(|p| p.predicted_tss).sum();

                            view! {
                                <div class="pc-stack" style="gap: 0.4rem;">
                                    <div class="pc-cal-week-bar">
                                        <strong>
                                            {format!(
                                                "{} – {}",
                                                format_calendar_day_badge(wk_start, true, loc),
                                                format_calendar_day_badge(wk_end, true, loc)
                                            )}
                                        </strong>
                                        <span class="pc-muted">
                                            {format!(
                                                "{} {} ({} TSS) · {} {} (~{} TSS)",
                                                wk_completed.len(),
                                                tr(loc, "calendar.done_short"),
                                                js_round(wk_completed_tss) as i64,
                                                wk_planned.len(),
                                                tr(loc, "calendar.planned_short"),
                                                js_round(wk_planned_tss) as i64
                                            )}
                                        </span>
                                    </div>

                                    <div class="pc-calendar-grid">
                                        {(0_i64..7).map(|dow| {
                                            let offset = week_idx * 7 + dow;
                                            let day: NaiveDate = start + Duration::days(offset);
                                            let day_s = day.format("%Y-%m-%d").to_string();
                                            let is_today = day_s == today_str;
                                            let badge = format_calendar_day_badge(day, offset == 0 || day.day() == 1, loc);

                                            let day_planned: Vec<PlannedSessionRecord> = all_planned
                                                .iter()
                                                .filter(|p| p.scheduled_date == day_s)
                                                .cloned()
                                                .collect();
                                            let day_rides: Vec<RideRecord> = all_rides
                                                .iter()
                                                .filter(|r| r.ride_day == day_s)
                                                .cloned()
                                                .collect();
                                            let has_planned_active = day_planned.iter().any(|p| p.status == "planned");

                                            let day_over = day_s.clone();
                                            let day_drop = day_s.clone();
                                            let day_click = day_s.clone();
                                            let day_cls = day_s.clone();
                                            let day_cue = day_s.clone();

                                            view! {
                                                <div
                                                    class=move || {
                                                        let mut cls = if is_today {
                                                            "pc-calendar-cell today".to_owned()
                                                        } else {
                                                            "pc-calendar-cell".to_owned()
                                                        };
                                                        if armed_drag.get().is_some() {
                                                            cls.push_str(" armed-ready");
                                                        }
                                                        if drag_over_day.get().as_deref() == Some(day_cls.as_str())
                                                            && let Some(ref d) = active_drag.get()
                                                        {
                                                            match d {
                                                                CalendarDrag::PlannedSession { from_day, .. } => {
                                                                    if from_day != &day_cls {
                                                                        if has_planned_active {
                                                                            cls.push_str(" drop-swap");
                                                                        } else {
                                                                            cls.push_str(" drop-target");
                                                                        }
                                                                    }
                                                                }
                                                                _ => {
                                                                    if has_planned_active {
                                                                        cls.push_str(" drop-replace");
                                                                    } else {
                                                                        cls.push_str(" drop-target");
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        cls
                                                    }
                                                    on:dragover=move |ev: web_sys::DragEvent| {
                                                        ev.prevent_default();
                                                        if drag_over_trash.get_untracked() {
                                                            drag_over_trash.set(false);
                                                        }
                                                        if drag_over_day.get_untracked().as_deref() != Some(day_over.as_str()) {
                                                            drag_over_day.set(Some(day_over.clone()));
                                                        }
                                                    }
                                                    on:drop=move |ev: web_sys::DragEvent| {
                                                        ev.prevent_default();
                                                        let alt_copy = ev.alt_key();
                                                        let drag_opt = active_drag.get_untracked();
                                                        active_drag.set(None);
                                                        drag_over_day.set(None);
                                                        drag_over_trash.set(false);
                                                        if let Some(drag) = drag_opt {
                                                            apply_item_to_day(drag, day_drop.clone(), alt_copy);
                                                        }
                                                    }
                                                    on:click=move |_| {
                                                        if let Some(armed) = armed_drag.get_untracked() {
                                                            apply_item_to_day(armed, day_click.clone(), false);
                                                        }
                                                    }
                                                >
                                                    <div class="pc-between" style="font-size: 0.76rem; gap: 0.25rem;">
                                                        <strong>{badge}</strong>
                                                        {is_today.then(|| view! {
                                                            <span class="pc-pill pc-pill-green" style="font-size: 0.65rem; padding: 0.08rem 0.35rem;">{tr(loc, "common.today")}</span>
                                                        })}
                                                    </div>

                                                    {move || {
                                                        if drag_over_day.get().as_deref() != Some(day_cue.as_str()) {
                                                            return None;
                                                        }
                                                        let d = active_drag.get()?;
                                                        let cue_key = match d {
                                                            CalendarDrag::PlannedSession { from_day, .. } => {
                                                                if from_day == day_cue {
                                                                    return None;
                                                                } else if has_planned_active {
                                                                    "calendar.drop_swap"
                                                                } else {
                                                                    "calendar.drop_move"
                                                                }
                                                            }
                                                            _ => {
                                                                if has_planned_active {
                                                                    "calendar.drop_replace"
                                                                } else {
                                                                    "calendar.drop_schedule"
                                                                }
                                                            }
                                                        };
                                                        Some(view! { <div class="pc-drop-cue">{tr(loc, cue_key)}</div> })
                                                    }}

                                                    {day_planned.into_iter().map(|s| {
                                                        let wid = s.workout_id.clone();
                                                        let sid_launch = s.id.clone();
                                                        let sid_toggle = s.id.clone();
                                                        let sid_expand = s.id.clone();
                                                        let sid_resched = s.id.clone();
                                                        let sid_del = s.id.clone();
                                                        let s_name_del = s.workout_name.clone();
                                                        let next_status = if s.status == "skipped" { "planned" } else { "skipped" };
                                                        let sport = s.workout_sport.clone().unwrap_or_else(|| "cycling".to_owned());
                                                        let is_cycling = sport == "cycling";
                                                        let is_exp = expanded_session_id.get().as_deref() == Some(&s.id);
                                                        let cur_sched_date = s.scheduled_date.clone();
                                                        let drag_planned = CalendarDrag::PlannedSession {
                                                            session_id: s.id.clone(),
                                                            workout_id: s.workout_id.clone(),
                                                            name: s.workout_name.clone(),
                                                            from_day: s.scheduled_date.clone(),
                                                        };
                                                        let drag_key = drag_planned.key();
                                                        let key_cmp = drag_key.clone();
                                                        let base_cls = format!("pc-cal-session-card {}", sport_accent_class(&sport));

                                                        view! {
                                                            <div
                                                                draggable="true"
                                                                class=move || {
                                                                    if active_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp) {
                                                                        format!("{base_cls} dragging")
                                                                    } else {
                                                                        base_cls.clone()
                                                                    }
                                                                }
                                                                on:dragstart=move |ev: web_sys::DragEvent| {
                                                                    ev.stop_propagation();
                                                                    start_drag_transfer(&ev, &drag_key);
                                                                    armed_drag.set(None);
                                                                    active_drag.set(Some(drag_planned.clone()));
                                                                }
                                                                on:dragend=move |_| {
                                                                    active_drag.set(None);
                                                                    drag_over_day.set(None);
                                                                    drag_over_trash.set(false);
                                                                }
                                                            >
                                                                <div
                                                                    style="font-weight: 600; cursor: pointer; display: flex; gap: 0.25rem; align-items: center;"
                                                                    on:click=move |ev| {
                                                                        ev.stop_propagation();
                                                                        let id = sid_expand.clone();
                                                                        expanded_session_id.update(|v| {
                                                                            *v = if v.as_deref() == Some(&id) { None } else { Some(id) };
                                                                        });
                                                                    }
                                                                >
                                                                    <span class="pc-drag-grip" style="font-size: 0.7rem;">"⋮⋮"</span>
                                                                    <span style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{s.workout_name.clone()}</span>
                                                                </div>
                                                                <div class="pc-muted">
                                                                    {format!(
                                                                        "{} · {}{}",
                                                                        tr_status(loc, &s.status),
                                                                        format_compact_mins(s.planned_duration_s),
                                                                        s.predicted_tss.map(|t| format!(" · ~{} TSS", js_round(t) as i64)).unwrap_or_default()
                                                                    )}
                                                                </div>
                                                                <div class="pc-row pc-cal-actions" style="margin-top: 0.25rem; gap: 0.2rem;">
                                                                    {(indoor_trainer_enabled.get() && is_cycling).then(|| view! {
                                                                        <button
                                                                            class="pc-btn pc-btn-sm pc-btn-primary"
                                                                            on:click=move |ev| {
                                                                                ev.stop_propagation();
                                                                                let wid = wid.clone();
                                                                                let sid = sid_launch.clone();
                                                                                let loc_now = locale.get_untracked();
                                                  spawn_local(async move {
                                                      if let Err(e) = launch_workout_on_trainer(wid, Some(sid), loc_now, bridge, on_navigate).await {
                                                          let _ = error_msg.try_set(Some(e));
                                                      }
                                                  });
                                              }
                                          >{tr(loc, "calendar.go")}</button>
                                      })}
                                      <a
                                          class="pc-btn pc-btn-sm"
                                          href=workout_export_fit_url(&s.workout_id)
                                          download=""
                                          on:click=move |ev| ev.stop_propagation()
                                      >".FIT"</a>
                                      <button
                                          class="pc-btn pc-btn-sm"
                                          on:click=move |ev| {
                                              ev.stop_propagation();
                                              let sid = sid_toggle.clone();
                                              let ns = next_status.to_owned();
                                              spawn_local(async move {
                                                  if let Err(e) = update_calendar_session(&sid, &UpdateCalendarSessionPayload {
                                                      status: Some(ns),
                                                      ..Default::default()
                                                  }).await {
                                                      let _ = error_msg.try_set(Some(e));
                                                  }
                                                  let _ = refresh_tick.try_update(|v| *v += 1);
                                              });
                                          }
                                      >
                                          {if s.status == "skipped" { tr(loc, "calendar.restore") } else { tr(loc, "calendar.skip") }}
                                      </button>
                                      <button
                                          class="pc-btn pc-btn-sm pc-btn-danger"
                                          on:click=move |ev| {
                                              ev.stop_propagation();
                                              remove_planned_session(sid_del.clone(), s_name_del.clone());
                                          }
                                      >"×"</button>
                                  </div>
                                  {is_exp.then(|| view! {
                                      <div style="margin-top: 0.3rem; border-top: 1px solid var(--pc-border); padding-top: 0.3rem;" on:click=move |ev| ev.stop_propagation()>
                                          <input
                                              type="date"
                                              class="pc-input"
                                              style="font-size: 0.72rem; padding: 0.2rem 0.35rem;"
                                              prop:value=cur_sched_date
                                              on:change=move |ev| {
                                                  let next_d = event_target_value(&ev);
                                                  let sid = sid_resched.clone();
                                                  spawn_local(async move {
                                                      if let Err(e) = update_calendar_session(&sid, &UpdateCalendarSessionPayload {
                                                          scheduled_date: Some(next_d),
                                                          ..Default::default()
                                                      }).await {
                                                          let _ = error_msg.try_set(Some(e));
                                                      }
                                                      let _ = refresh_tick.try_update(|v| *v += 1);
                                                  });
                                              }
                                          />
                                      </div>
                                  })}
                                                            </div>
                                                        }
                                                    }).collect_view()}

                                                    // Completed Activities — clickable to inspect, draggable if backed by a library workout
                                                    {day_rides.into_iter().map(|r| {
                                                        let uuid_click = r.ride_uuid.clone();
                                                        let repeat_wid = r.workout_id.clone().or_else(|| {
                                                            all_workouts
                                                                .iter()
                                                                .find(|w| w.name.eq_ignore_ascii_case(&r.name))
                                                                .map(|w| w.id.clone())
                                                        });
                                                        let r_name = r.name.clone();
                                                        let repeat_drag = repeat_wid.map(|wid| CalendarDrag::RepeatRide {
                                                            workout_id: wid,
                                                            name: r_name.clone(),
                                                        });
                                                        let can_drag = repeat_drag.is_some();

                                                        view! {
                                                            <button
                                                                type="button"
                                                                draggable=if can_drag { "true" } else { "false" }
                                                                class="pc-pill pc-pill-green pc-clickable-row pc-cal-ride-pill"
                                                                style="justify-content: space-between; width: 100%; border-radius: 0.45rem; text-align: left;"
                                                                title=tr(loc, "activity.click_hint")
                                                                on:dragstart=move |ev: web_sys::DragEvent| {
                                                                    if let Some(ref rd) = repeat_drag {
                                                                        ev.stop_propagation();
                                                                        start_drag_transfer(&ev, &rd.key());
                                                                        armed_drag.set(None);
                                                                        active_drag.set(Some(rd.clone()));
                                                                    }
                                                                }
                                                                on:dragend=move |_| {
                                                                    active_drag.set(None);
                                                                    drag_over_day.set(None);
                                                                    drag_over_trash.set(false);
                                                                }
                                                                on:click=move |ev| {
                                                                    ev.stop_propagation();
                                                                    selected_ride_uuid.set(Some(uuid_click.clone()));
                                                                }
                                                            >
                                                                <span style="overflow-wrap: break-word; min-width: 0; overflow: hidden;">{r.name}</span>
                                                                <span style="flex-shrink: 0;">{format!("{} TSS", js_round(r.tss) as i64)}</span>
                                                            </button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            }
                        }).collect_view()
                    }}
                </div>
            </div>

            {move || selected_ride_uuid.get().map(|uuid| {
                let uuid_sig = Signal::derive(move || uuid.clone());
                view! {
                    <ActivityDetailModal
                        ride_uuid=uuid_sig
                        locale=locale
                        on_close=Callback::new(move |_| selected_ride_uuid.set(None))
                        on_deleted=Callback::new(move |deleted_uuid: String| {
                            rides.update(|list| list.retain(|r| r.ride_uuid != deleted_uuid));
                        })
                        on_changed=Callback::new(move |_| refresh_tick.update(|v| *v += 1))
                        on_navigate=on_navigate
                    />
                }
            })}
        </div>
    }
}
