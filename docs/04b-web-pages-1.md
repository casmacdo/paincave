This file is a merged representation of a subset of the codebase, containing specifically included files, combined into a single document by Repomix.

<file_summary>
This section contains a summary of this file.

<purpose>
This file contains a packed representation of a subset of the repository's contents that is considered the most important context.
It is designed to be easily consumable by AI systems for analysis, code review,
or other automated processes.
</purpose>

<file_format>
The content is organized as follows:
1. This summary section
2. Repository information
3. Directory structure
4. Repository files (if enabled)
5. Multiple file entries, each consisting of:
  - File path as an attribute
  - Full contents of the file
</file_format>

<usage_guidelines>
- This file should be treated as read-only. Any changes should be made to the
  original repository files, not this packed version.
- When processing this file, use the file path to distinguish
  between different files in the repository.
- Be aware that this file may contain sensitive information. Handle it with
  the same level of security as you would the original repository.
</usage_guidelines>

<notes>
- Some files may have been excluded based on .gitignore rules and Repomix's configuration
- Binary files are not included in this packed representation. Please refer to the Repository Structure section for a complete list of file paths, including binary files
- Only files matching these patterns are included: crates/paincave-web/src/pages/mod.rs, crates/paincave-web/src/pages/overview.rs, crates/paincave-web/src/pages/ride.rs, crates/paincave-web/src/pages/workouts.rs, crates/paincave-web/src/pages/trainer_workspace.rs
- Files matching patterns in .gitignore are excluded
- Files matching default ignore patterns are excluded
- Files are sorted by Git change count (files with more changes are at the bottom)
</notes>

</file_summary>

<directory_structure>
crates/
  paincave-web/
    src/
      pages/
        mod.rs
        overview.rs
        ride.rs
        trainer_workspace.rs
        workouts.rs
</directory_structure>

<files>
This section contains the contents of the repository's files.

<file path="crates/paincave-web/src/pages/trainer_workspace.rs">
//! Unified Single-Page Trainer Workspace syncing deep links into Live Ride + collapsible Routes & Bridge drawers.

use leptos::prelude::*;

use crate::api::AthleteThreshold;
use crate::bridge_client::wasm::BridgeHandle;
use crate::i18n::Locale;
use crate::pages::ride::RidePage;
use crate::state_helpers::AppRoute;

#[component]
pub fn TrainerWorkspacePage(
    locale: RwSignal<Locale>,
    route: RwSignal<AppRoute>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    bridge: BridgeHandle,
    audio_enabled: RwSignal<bool>,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let show_routes_drawer =
        RwSignal::new(matches!(route.get_untracked(), AppRoute::TrainerRoutes));
    let show_bridge_drawer =
        RwSignal::new(matches!(route.get_untracked(), AppRoute::TrainerBridge));
    let routes_refresh_tick = RwSignal::new(0_u32);

    Effect::new(move |_| match route.get() {
        AppRoute::TrainerRoutes => {
            show_routes_drawer.set(true);
            show_bridge_drawer.set(false);
        }
        AppRoute::TrainerBridge => {
            show_bridge_drawer.set(true);
            show_routes_drawer.set(false);
        }
        _ => {}
    });

    view! {
        <RidePage
            locale=locale
            bridge=bridge
            audio_enabled=audio_enabled
            latest_thresholds=latest_thresholds
            on_navigate=on_navigate
            show_routes_drawer=show_routes_drawer
            show_bridge_drawer=show_bridge_drawer
            routes_refresh_tick=routes_refresh_tick
        />
    }
}
</file>

<file path="crates/paincave-web/src/pages/overview.rs">
//! Apple-like unified dashboard for health, training load, and upcoming work.

use chrono::{Datelike, Utc};
use leptos::prelude::*;
use paincave_core::physiology::js_round;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{get_biometrics, get_calendar, get_fitness_overview, get_rides};
use crate::api::{
    AthleteThreshold, BiometricsDayRow, BiometricsResponse, FitnessOverviewResponse,
    PlannedSessionRecord, RideRecord,
};
use crate::bridge_client::wasm::BridgeHandle;
use crate::components::activity_detail_modal::ActivityDetailModal;
use crate::i18n::{Locale, tr, tr_sport};
use crate::pages::shared::launch_workout_on_trainer;
use crate::state_helpers::{AppRoute, format_duration_clock, format_pace_per_km};

#[component]
pub fn OverviewPage(
    locale: RwSignal<Locale>,
    indoor_trainer_enabled: Signal<bool>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let fitness = RwSignal::new(Option::<FitnessOverviewResponse>::None);
    let biometrics = RwSignal::new(Option::<BiometricsResponse>::None);
    let upcoming = RwSignal::new(Vec::<PlannedSessionRecord>::new());
    let recent = RwSignal::new(Vec::<RideRecord>::new());
    let selected_ride_uuid = RwSignal::new(Option::<String>::None);
    let hovered_bio_day = RwSignal::new(Option::<BiometricsDayRow>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);
    let load_seq = RwSignal::new(0_u64);
    let today = Utc::now().date_naive();
    let today_s = today.format("%Y-%m-%d").to_string();
    let today_s_effect = today_s.clone();
    let today_s_train = today_s.clone();
    let today_s_hero = today_s.clone();
    let today_s_week = today_s.clone();

    Effect::new(move |_| {
        let _tick = refresh_tick.get();
        let seq = load_seq.get_untracked().wrapping_add(1);
        load_seq.set(seq);
        let end_day = today + chrono::Duration::days(7);
        let start_s = today_s_effect.clone();
        let end_s = end_day.format("%Y-%m-%d").to_string();
        spawn_local(async move {
            if let Ok(ov) = get_fitness_overview(42).await
                && load_seq.try_get_untracked() == Some(seq)
            {
                let _ = fitness.try_set(Some(ov));
            }
        });
        spawn_local(async move {
            let b = get_biometrics(30).await;
            if load_seq.try_get_untracked() == Some(seq) {
                let _ = biometrics.try_set(b);
            }
        });
        spawn_local(async move {
            if let Ok(cal) = get_calendar(&start_s, &end_s).await
                && load_seq.try_get_untracked() == Some(seq)
            {
                let _ = upcoming.try_set(cal.planned_sessions);
            }
        });
        spawn_local(async move {
            if let Ok(r) = get_rides(8).await
                && load_seq.try_get_untracked() == Some(seq)
            {
                let _ = recent.try_set(r);
            }
        });
    });

    let train_now = move |_| {
        let loc_now = locale.get_untracked();
        if !indoor_trainer_enabled.get_untracked() {
            on_navigate.run(AppRoute::Workouts);
            return;
        }
        let session = upcoming
            .try_get_untracked()
            .unwrap_or_default()
            .into_iter()
            .find(|s| {
                s.status == "planned"
                    && s.scheduled_date == today_s_train
                    && s.workout_sport.as_deref().unwrap_or("cycling") == "cycling"
            });
        match session {
            Some(sess) => {
                let wid = sess.workout_id;
                let sid = sess.id;
                spawn_local(async move {
                    if let Err(err) =
                        launch_workout_on_trainer(wid, Some(sid), loc_now, bridge, on_navigate)
                            .await
                    {
                        let _ = error_msg.try_set(Some(err));
                    }
                });
            }
            None => on_navigate.run(AppRoute::TrainerRide),
        }
    };

    view! {
        <div class="pc-dashboard">
            {move || error_msg.get().map(|e| view! { <div class="pc-alert pc-alert-error">{e}</div> })}

            <div class="pc-dashboard-hero pc-card">
                <div class="pc-dashboard-today">
                    <div class="pc-dashboard-kicker">
                        {move || tr(locale.get(), "overview.today_label")}
                        <span>{today.format("%Y-%m-%d").to_string()}</span>
                    </div>
                    {move || {
                        let loc = locale.get();
                        let session = upcoming
                            .get()
                            .into_iter()
                            .find(|s| s.status == "planned" && s.scheduled_date == today_s_hero);
                        match session {
                            Some(sess) => view! {
                                <div class="pc-dashboard-today-content">
                                    <span class="pc-dashboard-eyebrow">
                                        {tr(loc, "overview.today_session")}
                                    </span>
                                    <h2>{sess.workout_name.clone()}</h2>
                                    <p>
                                        {format!(
                                            "{} · {}",
                                            tr_sport(loc, sess.workout_sport.as_deref().unwrap_or("cycling")),
                                            format_duration_clock(sess.planned_duration_s)
                                        )}
                                        {sess.predicted_tss.map(|t| format!(" · {:.0} TSS", t)).unwrap_or_default()}
                                    </p>
                                </div>
                            }.into_any(),
                            None => view! {
                                <div class="pc-dashboard-today-content">
                                    <span class="pc-dashboard-eyebrow">
                                        {tr(loc, "overview.ready_to_start")}
                                    </span>
                                    <h2>{tr(loc, "overview.no_today_session")}</h2>
                                </div>
                            }.into_any(),
                        }
                    }}
                    <button
                        class="pc-btn pc-btn-primary pc-dashboard-primary"
                        on:click=train_now
                    >
                        {move || tr(locale.get(), "overview.train_now")}
                    </button>
                </div>

                <div class="pc-dashboard-actions" aria-label={move || tr(locale.get(), "common.actions")}>
                    <button
                        class="pc-action-card pc-action-primary"
                        on:click=move |_| on_navigate.run(AppRoute::Measurements)
                    >
                        <span class="pc-action-title">{move || tr(locale.get(), "overview.take_hrv")}</span>
                        <span class="pc-action-hint">{move || tr(locale.get(), "overview.take_hrv_hint")}</span>
                    </button>
                    <button
                        class="pc-action-card"
                        on:click=move |_| on_navigate.run(AppRoute::Calendar)
                    >
                        <span class="pc-action-title">{move || tr(locale.get(), "overview.open_calendar")}</span>
                        <span class="pc-action-hint">{move || tr(locale.get(), "overview.open_calendar_hint")}</span>
                    </button>
                    <button
                        class="pc-action-card"
                        on:click=move |_| on_navigate.run(AppRoute::Workouts)
                    >
                        <span class="pc-action-title">{move || tr(locale.get(), "nav.workouts")}</span>
                        <span class="pc-action-hint">{move || tr(locale.get(), "overview.open_workouts_hint")}</span>
                    </button>
                </div>
            </div>

            <div class="pc-dashboard-main-grid">
                <div class="pc-card pc-dashboard-section pc-readiness-card">
                    <div class="pc-dashboard-section-header">
                        <h2 class="pc-h2">{move || tr(locale.get(), "overview.readiness_title")}</h2>
                        <button
                            class="pc-btn pc-btn-sm pc-btn-secondary"
                            on:click=move |_| on_navigate.run(AppRoute::Trends)
                        >
                            {move || tr(locale.get(), "nav.trends")}
                        </button>
                    </div>
                    {move || {
                        let loc = locale.get();
                        match biometrics.get() {
                            Some(b) if b.summary.latest.is_some() || b.summary.hrv_7d_avg.is_some() => {
                                let s = b.summary;
                                let latest_bb = s.latest.as_ref().and_then(|l| l.body_battery_high);
                                let delta = s.hrv_delta_pct
                                    .map(|d| format!("{d:+.1}% {}", tr(loc, "overview.vs_baseline")))
                                    .unwrap_or_default();
                                let mut recent_bio: Vec<BiometricsDayRow> =
                                    b.biometrics.into_iter().take(14).collect();
                                recent_bio.sort_by(|a, b| a.day.cmp(&b.day));
                                let max_hrv = recent_bio
                                    .iter()
                                    .filter_map(|d| d.hrv_rmssd_ms)
                                    .fold(60.0_f64, f64::max);

                                view! {
                                    <>
                                        <div class="pc-dashboard-metrics">
                                            <div class="pc-dashboard-metric">
                                                <span class="pc-kpi-label">{tr(loc, "overview.hrv_7d")}</span>
                                                <strong>{s.hrv_7d_avg.map_or_else(|| "--".to_owned(), |v| format!("{v:.0} ms"))}</strong>
                                                <small>{delta}</small>
                                            </div>
                                            <div class="pc-dashboard-metric">
                                                <span class="pc-kpi-label">{tr(loc, "overview.rhr_7d")}</span>
                                                <strong>{s.resting_hr_7d_avg.map_or_else(|| "--".to_owned(), |v| format!("{v:.0} bpm"))}</strong>
                                            </div>
                                            <div class="pc-dashboard-metric">
                                                <span class="pc-kpi-label">{tr(loc, "overview.sleep_7d")}</span>
                                                <strong>{s.sleep_hours_7d_avg.map_or_else(|| "--".to_owned(), |v| format!("{v:.1} h"))}</strong>
                                            </div>
                                            <div class="pc-dashboard-metric">
                                                <span class="pc-kpi-label">{tr(loc, "overview.body_battery")}</span>
                                                <strong>{latest_bb.map_or_else(|| "--".to_owned(), |v| format!("{v:.0}"))}</strong>
                                            </div>
                                        </div>

                                        {(!recent_bio.is_empty()).then(|| view! {
                                            <div class="pc-dashboard-spark">
                                                <div class="pc-spark-row" on:mouseleave=move |_| hovered_bio_day.set(None)>
                                                    {recent_bio.into_iter().map(|day_row| {
                                                        let pct = day_row
                                                            .hrv_rmssd_ms
                                                            .map_or(20.0, |h| ((h / max_hrv) * 100.0).clamp(12.0, 100.0));
                                                        let r_hover = day_row.clone();
                                                        view! {
                                                            <div
                                                                class="pc-spark-col"
                                                                title=day_row.day.clone()
                                                                on:mouseenter=move |_| hovered_bio_day.set(Some(r_hover.clone()))
                                                            >
                                                                <div
                                                                    class="pc-spark-bar"
                                                                    style=format!("height: {pct:.1}%;")
                                                                ></div>
                                                            </div>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                                <div class="pc-hover-bar">
                                                    {move || match hovered_bio_day.get() {
                                                        Some(d) => view! {
                                                            <div class="pc-row">
                                                                <strong>{d.day}</strong>
                                                                {d.hrv_rmssd_ms.map(|v| view! { <span class="pc-pill pc-pill-green">{format!("{} {v:.0} ms", tr(loc, "overview.hrv_short"))}</span> })}
                                                                {d.resting_hr_bpm.map(|v| view! { <span class="pc-pill pc-pill-red">{format!("{} {v:.0} bpm", tr(loc, "overview.rhr_short"))}</span> })}
                                                            </div>
                                                        }.into_any(),
                                                        None => view! {
                                                            <span class="pc-muted">{tr(loc, "overview.bio_hover_hint")}</span>
                                                        }.into_any(),
                                                    }}
                                                </div>
                                            </div>
                                        })}
                                    </>
                                }.into_any()
                            }
                            _ => view! {
                                <div class="pc-dashboard-empty">
                                    <p class="pc-muted">{tr(loc, "overview.no_biometrics")}</p>
                                    <button
                                        class="pc-btn pc-btn-primary"
                                        on:click=move |_| on_navigate.run(AppRoute::Measurements)
                                    >
                                        {tr(loc, "overview.take_hrv")}
                                    </button>
                                </div>
                            }.into_any(),
                        }
                    }}
                </div>

                <div class="pc-card pc-dashboard-section pc-load-card">
                    <div class="pc-dashboard-section-header">
                        <h2 class="pc-h2">{move || tr(locale.get(), "overview.training_load_title")}</h2>
                        <button
                            class="pc-btn pc-btn-sm pc-btn-secondary"
                            on:click=move |_| on_navigate.run(AppRoute::Trends)
                        >
                            {move || tr(locale.get(), "nav.trends")}
                        </button>
                    </div>
                    {move || {
                        let loc = locale.get();
                        let pmc = fitness.get().map(|f| f.current_pmc).unwrap_or_default();
                        let th = latest_thresholds.get();
                        view! {
                            <div class="pc-dashboard-load-grid">
                                <div class="pc-dashboard-metric">
                                    <span class="pc-kpi-label">{tr(loc, "overview.ctl")}</span>
                                    <strong>{format!("{:.1}", pmc.ctl)}</strong>
                                </div>
                                <div class="pc-dashboard-metric">
                                    <span class="pc-kpi-label">{tr(loc, "overview.atl")}</span>
                                    <strong>{format!("{:.1}", pmc.atl)}</strong>
                                </div>
                                <div class="pc-dashboard-metric">
                                    <span class="pc-kpi-label">{tr(loc, "overview.tsb")}</span>
                                    <strong>{format!("{:+.1}", pmc.tsb)}</strong>
                                </div>
                                <div class="pc-dashboard-metric">
                                    <span class="pc-kpi-label">"FTP"</span>
                                    <strong>{th.as_ref().and_then(|t| t.ftp_watts).unwrap_or(250)}" W"</strong>
                                </div>
                                <div class="pc-dashboard-metric">
                                    <span class="pc-kpi-label">"LTHR"</span>
                                    <strong>{th.as_ref().and_then(|t| t.lthr_bpm).map_or_else(|| "--".to_owned(), |l| format!("{l} bpm"))}</strong>
                                </div>
                            </div>
                        }
                    }}
                </div>
            </div>

            <div class="pc-dashboard-content-grid">
                <div class="pc-card pc-dashboard-section">
                    <div class="pc-dashboard-section-header">
                        <h2 class="pc-h2">{move || tr(locale.get(), "overview.what_done")}</h2>
                        <button
                            class="pc-btn pc-btn-sm pc-btn-secondary"
                            on:click=move |_| on_navigate.run(AppRoute::Trends)
                        >
                            {move || tr(locale.get(), "overview.view_all")}
                        </button>
                    </div>
                    {move || {
                        let loc = locale.get();
                        let list = recent.get();
                        if list.is_empty() {
                            return view! { <p class="pc-muted">{tr(loc, "overview.no_recent")}</p> }.into_any();
                        }
                        view! {
                            <div class="pc-dashboard-recent-list">
                                {list.into_iter().take(5).map(|ride| {
                                    let uuid_click = ride.ride_uuid.clone();
                                    let sport = tr_sport(loc, ride.sport.as_deref().unwrap_or("cycling"));
                                    let pace = ride.avg_pace_s_per_km.map(format_pace_per_km);
                                    let value = ride.np_watts
                                        .map(|w| format!("{} W", js_round(w) as i64))
                                        .or(pace)
                                        .unwrap_or_else(|| format!("{} TSS", js_round(ride.tss) as i64));
                                    view! {
                                        <button
                                            type="button"
                                            class="pc-dashboard-recent-row"
                                            on:click=move |_| selected_ride_uuid.set(Some(uuid_click.clone()))
                                        >
                                            <div class="pc-dashboard-recent-main">
                                                <span class="pc-dashboard-recent-sport">{sport}</span>
                                                <strong>{ride.name.clone()}</strong>
                                                <span class="pc-muted">{ride.ride_day}</span>
                                            </div>
                                            <div class="pc-dashboard-recent-meta">
                                                <strong>{format_duration_clock(ride.duration_s)}</strong>
                                                <span>{value}</span>
                                            </div>
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }}
                </div>

                <div class="pc-card pc-dashboard-section pc-week-card">
                    <div class="pc-dashboard-section-header">
                        <h2 class="pc-h2">{move || tr(locale.get(), "overview.week_title")}</h2>
                        <button
                            class="pc-btn pc-btn-sm pc-btn-secondary"
                            on:click=move |_| on_navigate.run(AppRoute::Calendar)
                        >
                            {move || tr(locale.get(), "nav.calendar")}
                        </button>
                    </div>
                    {move || {
                        let loc = locale.get();
                        let list = upcoming.get();
                        let mut sorted = list.clone();
                        sorted.sort_by(|a, b| a.scheduled_date.cmp(&b.scheduled_date));
                        view! {
                            <>
                                <div class="pc-mini-week">
                                    {(0..7).map(|offset| {
                                        let day = today + chrono::Duration::days(offset);
                                        let day_s = day.format("%Y-%m-%d").to_string();
                                        let count = list.iter().filter(|s| s.status == "planned" && s.scheduled_date == day_s).count();
                                        let is_today = day_s == today_s_week;
                                        let weekday_key = match day.weekday().num_days_from_monday() {
                                            0 => "overview.weekday_mon",
                                            1 => "overview.weekday_tue",
                                            2 => "overview.weekday_wed",
                                            3 => "overview.weekday_thu",
                                            4 => "overview.weekday_fri",
                                            5 => "overview.weekday_sat",
                                            _ => "overview.weekday_sun",
                                        };
                                        let day_class = if is_today {
                                            "pc-mini-day pc-mini-day-today"
                                        } else {
                                            "pc-mini-day"
                                        };
                                        let dot_class = if count > 0 {
                                            "pc-mini-dot pc-mini-dot-active"
                                        } else {
                                            "pc-mini-dot"
                                        };
                                        view! {
                                            <button
                                                type="button"
                                                class=day_class
                                                aria-label=day_s.clone()
                                                on:click=move |_| on_navigate.run(AppRoute::Calendar)
                                            >
                                                <span>{tr(loc, weekday_key)}</span>
                                                <strong>{day.format("%d").to_string()}</strong>
                                                <span class=dot_class></span>
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                                <div class="pc-dashboard-upcoming">
                                    <div class="pc-dashboard-subtitle">
                                        {tr(loc, "overview.next_up")}
                                    </div>
                                    {if sorted.is_empty() {
                                        view! { <p class="pc-muted">{tr(loc, "overview.no_week_sessions")}</p> }.into_any()
                                    } else {
                                        view! {
                                            <div class="pc-dashboard-session-list">
                                                {sorted.into_iter().take(3).map(|sess| {
                                                    let wid = sess.workout_id.clone();
                                                    let sid = sess.id.clone();
                                                    let is_cycling = sess.workout_sport.as_deref().unwrap_or("cycling") == "cycling";
                                                    view! {
                                                        <div class="pc-dashboard-session-row">
                                                            <div>
                                                                <span class="pc-muted">{sess.scheduled_date}</span>
                                                                <strong>{sess.workout_name}</strong>
                                                                <span>{format_duration_clock(sess.planned_duration_s)}</span>
                                                            </div>
                                                            {(indoor_trainer_enabled.get() && is_cycling).then(|| view! {
                                                                <button
                                                                    class="pc-btn pc-btn-sm pc-btn-primary"
                                                                    on:click=move |_| {
                                                                        let wid = wid.clone();
                                                                        let sid = sid.clone();
                                                                        let loc_now = locale.get_untracked();
                                                                        spawn_local(async move {
                                                                            if let Err(err) = launch_workout_on_trainer(wid, Some(sid), loc_now, bridge, on_navigate).await {
                                                                                let _ = error_msg.try_set(Some(err));
                                                                            }
                                                                        });
                                                                    }
                                                                >
                                                                    {tr(loc, "calendar.load_trainer")}
                                                                </button>
                                                            })}
                                                        </div>
                                                    }
                                                }).collect_view()}
                                            </div>
                                        }.into_any()
                                    }}
                                </div>
                            </>
                        }.into_any()
                    }}
                </div>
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
                        recent.update(|list| list.retain(|r| r.ride_uuid != deleted_uuid));
                    })
                    on_changed=Callback::new(move |_| refresh_tick.update(|v| *v += 1))
                    on_navigate=on_navigate
                />
            }
        })}
    }
}
</file>

<file path="crates/paincave-web/src/pages/mod.rs">
//! Shared helpers and top-level page modules for PainCave web UI.

#[cfg(target_arch = "wasm32")]
pub mod analytics;
#[cfg(target_arch = "wasm32")]
pub mod calendar;
#[cfg(target_arch = "wasm32")]
pub mod measurements;
#[cfg(target_arch = "wasm32")]
pub mod overview;
#[cfg(target_arch = "wasm32")]
pub mod ride;
#[cfg(target_arch = "wasm32")]
pub mod routes;
#[cfg(target_arch = "wasm32")]
pub mod settings;
#[cfg(target_arch = "wasm32")]
pub mod trainer_workspace;
#[cfg(target_arch = "wasm32")]
pub mod workouts;

#[cfg(target_arch = "wasm32")]
pub mod shared {
    use chrono::Utc;
    use js_sys::Uint8Array;
    use leptos::prelude::*;
    use paincave_core::crypto::generate_uuid_v4;
    use paincave_core::fit::{NormalizedFitSport, parse_fit_records, unwrap_fit_zip_bytes_checked};
    use paincave_core::physiology::compute_ride_metrics;
    use paincave_core::protocol::{BridgeCommand, RideUploadSummary};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::File;

    use crate::api::AthleteThreshold;
    use crate::api::client::{get_default_route, get_flattened_workout, upload_ride_multipart};
    use crate::bridge_client::wasm::BridgeHandle;
    use crate::i18n::{Locale, tr};
    use crate::state_helpers::AppRoute;

    /// Read a browser `File` into bytes cleanly without `FileReader` callbacks.
    pub async fn read_file_bytes(file: &File) -> Result<Vec<u8>, String> {
        let ab_val = JsFuture::from(file.array_buffer())
            .await
            .map_err(|_| "Failed to read file bytes".to_owned())?;
        let arr = Uint8Array::new(&ab_val);
        let mut buf = vec![0_u8; arr.length() as usize];
        arr.copy_to(&mut buf);
        Ok(buf)
    }

    /// Parse a local `.fit` or `.zip` archive in WASM and upload summary + `.fit` to the Worker.
    pub async fn parse_and_upload_fit_file(
        file: &File,
        thresholds: Option<&AthleteThreshold>,
    ) -> Result<String, String> {
        let raw_bytes = read_file_bytes(file).await?;
        let fit_bytes = unwrap_fit_zip_bytes_checked(&raw_bytes)?;
        let parsed = parse_fit_records(&fit_bytes)?;
        let ftp = thresholds.and_then(|t| t.ftp_watts).unwrap_or(250).max(50);
        let lthr = thresholds.and_then(|t| t.lthr_bpm);
        let hrmax = thresholds.and_then(|t| t.hrmax_bpm);
        let weight = thresholds.and_then(|t| t.weight_kg);

        let metrics = compute_ride_metrics(&parsed.samples, ftp, lthr, hrmax, weight, None);
        let ride_uuid = generate_uuid_v4();
        let started_at = parsed
            .start_time_iso
            .clone()
            .unwrap_or_else(|| Utc::now().to_rfc3339());
        let ride_day = started_at
            .get(..10)
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());

        let base_name = file.name();
        let stem = base_name
            .trim_end_matches(".zip")
            .trim_end_matches(".fit")
            .trim_end_matches(".FIT")
            .trim();
        let sport_label = match parsed.sport {
            NormalizedFitSport::Running => "Run",
            NormalizedFitSport::Strength => "Strength",
            NormalizedFitSport::Mobility => "Mobility",
            _ => "Ride",
        };
        let display_name = if stem.is_empty() {
            format!("Outdoor {sport_label} ({ride_day})")
        } else {
            stem.to_owned()
        };

        let summary = RideUploadSummary {
            ride_uuid: ride_uuid.clone(),
            name: display_name,
            source: "manual_fit".to_owned(),
            workout_id: None,
            planned_session_id: None,
            started_at,
            ride_day,
            duration_s: metrics
                .duration_s
                .max(parsed.total_timer_time_s.unwrap_or(1)),
            elapsed_s: metrics
                .elapsed_s
                .max(parsed.total_elapsed_time_s.unwrap_or(1)),
            work_kj: metrics.work_kj,
            distance_m: parsed.total_distance_m,
            elevation_gain_m: parsed.total_ascent_m,
            elevation_loss_m: parsed.total_descent_m,
            avg_power: metrics.avg_power,
            np_watts: metrics.np_watts,
            intensity_factor: metrics.intensity_factor,
            tss: metrics.tss,
            variability_index: metrics.variability_index,
            avg_hr: metrics.avg_hr,
            max_hr: metrics.max_hr,
            efficiency_factor: metrics.efficiency_factor,
            pw_hr_decoupling: metrics.pw_hr_decoupling,
            hrr_60s: metrics.hrr_60s,
            time_gt_90_hrmax_s: metrics.time_gt_90_hrmax_s,
            avg_cadence: metrics.avg_cadence,
            compliance_pct: metrics.compliance_pct,
            power_zones: metrics.power_zones,
            hr_zones: metrics.hr_zones,
            quality_flags: metrics.quality_flags,
            ftp_snapshot: ftp,
            lthr_snapshot: lthr,
            hrmax_snapshot: hrmax,
            weight_kg_snapshot: weight,
            rpe: None,
            feel: None,
            notes: String::new(),
            upload_strava: None,
            intervals: metrics.intervals,
            peaks: metrics.peaks,
        };

        let resp = upload_ride_multipart(&summary, &fit_bytes).await?;
        Ok(resp.ride_uuid)
    }

    /// Fetch flattened steps from Worker, queue/send `LoadWorkout` to bridge, and open Live Ride.
    pub async fn launch_workout_on_trainer(
        workout_id: String,
        planned_session_id: Option<String>,
        locale: Locale,
        bridge: BridgeHandle,
        on_navigate: Callback<AppRoute>,
    ) -> Result<(), String> {
        if bridge.snapshot.get_untracked().has_active_ride() {
            return Err(tr(locale, "ride.active_ride_guard").to_owned());
        }
        let flat = get_flattened_workout(&workout_id).await?;
        let default_route = get_default_route().await.ok().map(|det| {
            let mut payload = det.route.to_route_payload(det.points, false, 100);
            payload.loop_route = true;
            payload
        });
        bridge.send(BridgeCommand::LoadWorkout {
            workout_id: Some(flat.workout_id),
            planned_session_id,
            name: flat.name,
            ftp_watts: flat.ftp_watts,
            lthr_bpm: flat.lthr_bpm,
            hrmax_bpm: flat.hrmax_bpm,
            weight_kg: flat.weight_kg,
            steps: flat.steps,
            route: default_route,
        });
        on_navigate.run(AppRoute::TrainerRide);
        Ok(())
    }
}
</file>

<file path="crates/paincave-web/src/pages/workouts.rs">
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
</file>

<file path="crates/paincave-web/src/pages/ride.rs">
//! Live Indoor Ride HUD: zone-accented telemetry, unified ERG/SIM/RES map physics, default loop route & Finish & Save modal.

use chrono::Utc;
use leptos::prelude::*;
use paincave_core::protocol::{
    BridgeCommand, SensorConnectionState, WorkoutExecutionState, WorkoutStepMode,
};
use paincave_core::routes::haversine_meters;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{
    get_calendar, get_default_route, get_route, get_routes, get_strava_status, get_workouts,
};
use crate::api::{AthleteThreshold, PlannedSessionRecord, RouteRecord, WorkoutRecord};
use crate::audio_cues::{play_countdown_beep, play_transition_chime};
use crate::bridge_client::wasm::BridgeHandle;
use crate::chart_math::classify_power_zone;
use crate::components::activity_detail_modal::ActivityDetailModal;
use crate::components::finish_ride_modal::FinishRideModal;
use crate::components::live_workout_chart::LiveWorkoutChart;
use crate::components::maplibre_map::MapLibreMap;
use crate::components::route_elevation_map::RouteElevationMap;
use crate::i18n::{Locale, tr};
use crate::pages::routes::RoutesPage;
use crate::pages::shared::launch_workout_on_trainer;
use crate::state_helpers::{
    AppRoute, CadenceFeedback, evaluate_cadence_feedback, format_duration_clock,
    is_synthetic_sim_cue,
};

fn toggle_fullscreen_and_wakelock(want_fs: bool) {
    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };
    if want_fs {
        if let Some(el) = doc.document_element()
            && let Ok(func) = js_sys::Reflect::get(&el, &"requestFullscreen".into())
            && let Ok(f) = func.dyn_into::<js_sys::Function>()
        {
            let _ = f.call0(&el);
        }
        if let Ok(wl) = js_sys::Reflect::get(&win.navigator(), &"wakeLock".into())
            && !wl.is_undefined()
            && let Ok(req_fn) = js_sys::Reflect::get(&wl, &"request".into())
            && let Ok(f) = req_fn.dyn_into::<js_sys::Function>()
        {
            let _ = f.call1(&wl, &"screen".into());
        }
    } else if let Ok(exit_fn) = js_sys::Reflect::get(&doc, &"exitFullscreen".into())
        && let Ok(f) = exit_fn.dyn_into::<js_sys::Function>()
    {
        let _ = f.call0(&doc);
    }
}

#[component]
pub fn RidePage(
    locale: RwSignal<Locale>,
    bridge: BridgeHandle,
    audio_enabled: RwSignal<bool>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    on_navigate: Callback<AppRoute>,
    #[prop(default = RwSignal::new(false))] show_routes_drawer: RwSignal<bool>,
    #[prop(default = RwSignal::new(false))] show_bridge_drawer: RwSignal<bool>,
    #[prop(default = RwSignal::new(0_u32))] routes_refresh_tick: RwSignal<u32>,
) -> impl IntoView {
    let fullscreen_hud = RwSignal::new(false);
    let manual_watts = RwSignal::new(200_u16);
    let manual_grade = RwSignal::new(2.0_f64);
    let manual_res = RwSignal::new(25.0_f64);
    let sim_difficulty = RwSignal::new(100_u8);
    let ws_input = RwSignal::new(bridge.url());
    let mode_override = RwSignal::new(Option::<WorkoutStepMode>::None);

    let show_finish_modal = RwSignal::new(false);
    let auto_prompted_uuid = RwSignal::new(Option::<String>::None);
    let review_ride_uuid = RwSignal::new(Option::<String>::None);
    let confirm_hud_discard = RwSignal::new(false);
    let default_autoloaded = RwSignal::new(false);

    let strava_connected = RwSignal::new(false);
    let today_session = RwSignal::new(Option::<PlannedSessionRecord>::None);
    let cycling_workouts = RwSignal::new(Vec::<WorkoutRecord>::new());
    let avail_routes = RwSignal::new(Vec::<RouteRecord>::new());
    let quick_workout_id = RwSignal::new(String::new());
    let quick_route_id = RwSignal::new(String::new());

    Effect::new(move |_| {
        let desired = mode_override.get();
        let snap = bridge.snapshot.get();
        let applied_state = snap.telemetry.as_ref().map(|t| t.state);
        let applied = snap.telemetry.as_ref().map(|t| t.mode);
        if desired.is_some()
            && (desired == applied
                || matches!(applied_state, None | Some(WorkoutExecutionState::Idle)))
        {
            mode_override.set(None);
        }
    });
    let quick_error = RwSignal::new(Option::<String>::None);
    let routes_req_seq = RwSignal::new(0_u64);

    let load_default_loop_on_bridge = move || {
        let th = latest_thresholds.get_untracked();
        let ftp = th.as_ref().and_then(|t| t.ftp_watts).unwrap_or(250).max(50);
        let lthr = th.as_ref().and_then(|t| t.lthr_bpm);
        let hrmax = th.as_ref().and_then(|t| t.hrmax_bpm);
        let weight = th.as_ref().and_then(|t| t.weight_kg);
        quick_error.set(None);
        spawn_local(async move {
            match get_default_route().await {
                Ok(det) => {
                    if quick_error.try_get_untracked().is_none() {
                        return;
                    }
                    let mut payload = det.route.to_route_payload(det.points, true, 100);
                    payload.loop_route = true;
                    bridge.send(BridgeCommand::LoadRoute {
                        name: det.route.name,
                        ftp_watts: ftp,
                        lthr_bpm: lthr,
                        hrmax_bpm: hrmax,
                        weight_kg: weight,
                        route: payload,
                    });
                }
                Err(e) => {
                    let _ = quick_error.try_set(Some(e));
                }
            }
        });
    };

    Effect::new(move |_| {
        let today = Utc::now().format("%Y-%m-%d").to_string();
        spawn_local(async move {
            let connected = get_strava_status().await.connected;
            let _ = strava_connected.try_set(connected);
        });
        spawn_local(async move {
            if let Ok(cal) = get_calendar(&today, &today).await {
                let first_cycling = cal.planned_sessions.into_iter().find(|s| {
                    s.status == "planned"
                        && s.workout_sport.as_deref().unwrap_or("cycling") == "cycling"
                });
                let _ = today_session.try_set(first_cycling);
            }
        });
        spawn_local(async move {
            if let Ok(wkts) = get_workouts().await {
                let cycling: Vec<WorkoutRecord> = wkts
                    .into_iter()
                    .filter(|w| w.effective_sport() == "cycling")
                    .collect();
                if quick_workout_id
                    .try_get_untracked()
                    .is_some_and(|s| s.is_empty())
                    && let Some(first) = cycling.first()
                {
                    let _ = quick_workout_id.try_set(first.id.clone());
                }
                let _ = cycling_workouts.try_set(cycling);
            }
        });
    });

    Effect::new(move |_| {
        let _tick = routes_refresh_tick.get();
        let seq = routes_req_seq.get_untracked().wrapping_add(1);
        routes_req_seq.set(seq);
        spawn_local(async move {
            if let Ok(rts) = get_routes().await
                && routes_req_seq.try_get_untracked() == Some(seq)
            {
                let cur_id = quick_route_id.try_get_untracked().unwrap_or_default();
                if (cur_id.is_empty() || !rts.iter().any(|r| r.id == cur_id))
                    && let Some(def) = rts.iter().find(|r| r.is_default).or_else(|| rts.first())
                {
                    let _ = quick_route_id.try_set(def.id.clone());
                }
                let _ = avail_routes.try_set(rts);
            }
        });
    });

    // Auto-attach the user's default looping route whenever bridge connects in clean Idle state
    Effect::new(move |_| {
        let snap = bridge.snapshot.get();
        if snap.connected
            && snap.is_workout_idle()
            && snap.loaded_route.is_none()
            && snap.loaded_workout_name.is_none()
            && !default_autoloaded.get_untracked()
        {
            default_autoloaded.set(true);
            load_default_loop_on_bridge();
        } else if !snap.connected {
            default_autoloaded.set(false);
        }
    });

    // Keep local difficulty slider synced with loaded route
    Effect::new(move |_| {
        if let Some(ref r) = bridge.snapshot.get().loaded_route {
            sim_difficulty.set(r.trainer_difficulty_pct.clamp(10, 100));
        }
    });

    // Audio cues on countdown (3..1s) & step advances, suppressing synthetic SIM cues
    let last_cue_step = RwSignal::new(Option::<usize>::None);
    let last_countdown_s = RwSignal::new(Option::<u32>::None);
    Effect::new(move |_| {
        let snap = bridge.snapshot.get();
        let Some(ref t) = snap.telemetry else {
            last_cue_step.set(None);
            last_countdown_s.set(None);
            return;
        };
        if !audio_enabled.get_untracked() || t.state != WorkoutExecutionState::Running {
            return;
        }
        if let Some(ref cue) = t.text_cue
            && is_synthetic_sim_cue(cue)
        {
            return;
        }
        if t.synthetic_route && t.total_steps <= 1 {
            return;
        }
        if (1..=3).contains(&t.step_remaining_s)
            && last_countdown_s.get_untracked() != Some(t.step_remaining_s)
        {
            last_countdown_s.set(Some(t.step_remaining_s));
            play_countdown_beep();
        }
        let prev = last_cue_step.get_untracked();
        if prev.is_some_and(|p| p != t.step_index) {
            last_countdown_s.set(None);
            play_transition_chime();
        }
        last_cue_step.set(Some(t.step_index));
    });

    // Auto-open FinishRideModal once when a ride completes cleanly
    Effect::new(move |_| {
        let snap = bridge.snapshot.get();
        let Some(ref t) = snap.telemetry else {
            return;
        };
        match t.state {
            WorkoutExecutionState::Idle => {
                auto_prompted_uuid.set(None);
                confirm_hud_discard.set(false);
            }
            WorkoutExecutionState::Running => {
                if auto_prompted_uuid.get_untracked().is_some() {
                    auto_prompted_uuid.set(None);
                }
            }
            WorkoutExecutionState::Completed => {
                if let Some(ref uuid) = t.ride_uuid
                    && auto_prompted_uuid.get_untracked().as_deref() != Some(uuid.as_str())
                {
                    auto_prompted_uuid.set(Some(uuid.clone()));
                    bridge.send(BridgeCommand::RequestRideSummary);
                    show_finish_modal.set(true);
                }
            }
            _ => {}
        }
    });

    let ftp_sig = Signal::derive(move || {
        latest_thresholds
            .get()
            .and_then(|t| t.ftp_watts)
            .unwrap_or(250)
    });
    let steps_sig = Memo::new(move |_| bridge.snapshot.get().loaded_steps);
    let elapsed_sig =
        Signal::derive(move || bridge.snapshot.get().telemetry.map_or(0, |t| t.elapsed_s));
    let step_index_sig =
        Signal::derive(move || bridge.snapshot.get().telemetry.map_or(0, |t| t.step_index));
    let step_elapsed_sig = Signal::derive(move || {
        bridge
            .snapshot
            .get()
            .telemetry
            .map_or(0, |t| t.step_elapsed_s)
    });
    let history_sig = Signal::derive(move || bridge.snapshot.get().live_history);
    let loaded_route_sig = Memo::new(move |_| bridge.snapshot.get().loaded_route);
    let route_points_sig =
        Memo::new(move |_| loaded_route_sig.get().map(|r| r.points).unwrap_or_default());
    let map_points_sig = Memo::new(move |_| {
        route_points_sig
            .get()
            .into_iter()
            .map(|point| (point.lon_deg, point.lat_deg))
            .filter(|&(lon, lat)| lon.is_finite() && lat.is_finite() && !(lon == 0.0 && lat == 0.0))
            .collect::<Vec<(f64, f64)>>()
    });
    let has_route_sig = Memo::new(move |_| route_points_sig.get().len() >= 2);
    let has_map_points = Memo::new(move |_| map_points_sig.get().len() >= 2);
    let hover_map_pos = RwSignal::new(Option::<(f64, f64)>::None);
    Effect::new(move |_| {
        if !has_map_points.get() {
            hover_map_pos.set(None);
        }
    });
    let route_total_m_sig = Memo::new(move |_| {
        let pts = route_points_sig.get();
        pts.windows(2)
            .map(|w| haversine_meters(&w[0], &w[1]))
            .sum::<f64>()
    });
    let rider_pos_sig = Memo::new(move |_| {
        let tel_pos = bridge
            .snapshot
            .get()
            .telemetry
            .and_then(|t| match (t.lon_deg, t.lat_deg) {
                (Some(lon), Some(lat))
                    if lon.is_finite() && lat.is_finite() && !(lat == 0.0 && lon == 0.0) =>
                {
                    Some((lon, lat))
                }
                _ => None,
            });
        tel_pos.or_else(|| map_points_sig.get().first().copied())
    });
    let rider_dist_sig =
        Signal::derive(move || bridge.snapshot.get().telemetry.and_then(|t| t.distance_m));
    let loc_sig = Signal::derive(move || locale.get());
    let strava_sig = Signal::derive(move || strava_connected.get());

    let open_finish_modal = move || {
        let snap = bridge.snapshot.get_untracked();
        let Some(ref tel) = snap.telemetry else {
            return;
        };
        if tel.ride_uuid.is_none()
            || matches!(
                tel.state,
                WorkoutExecutionState::Idle | WorkoutExecutionState::Armed
            )
        {
            return;
        }
        if tel.state == WorkoutExecutionState::Running {
            bridge.send(BridgeCommand::Pause);
        }
        bridge.send(BridgeCommand::RequestRideSummary);
        confirm_hud_discard.set(false);
        show_finish_modal.set(true);
    };

    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if show_finish_modal.get_untracked() || review_ride_uuid.get_untracked().is_some() {
            return;
        }
        if let Some(target) = ev.target()
            && let Ok(el) = target.dyn_into::<web_sys::Element>()
        {
            let tag = el.tag_name().to_ascii_uppercase();
            if matches!(tag.as_str(), "INPUT" | "TEXTAREA" | "SELECT") {
                return;
            }
        }
        let key = ev.key();
        let snap = bridge.snapshot.get_untracked();
        let st = snap.telemetry.as_ref().map(|t| t.state);
        let bias = snap.telemetry.as_ref().map_or(100, |t| t.erg_bias_pct);
        match key.as_str() {
            " " => {
                ev.prevent_default();
                match st {
                    Some(WorkoutExecutionState::Running) => {
                        bridge.send(BridgeCommand::Pause);
                    }
                    Some(WorkoutExecutionState::Paused | WorkoutExecutionState::AutoPaused) => {
                        bridge.send(BridgeCommand::Resume);
                    }
                    Some(WorkoutExecutionState::Completed) => {}
                    _ => {
                        bridge.send(BridgeCommand::Start);
                    }
                }
            }
            "ArrowUp" => {
                ev.prevent_default();
                bridge.send(BridgeCommand::SetErgBias {
                    bias_pct: bias.saturating_add(5).min(150),
                });
            }
            "ArrowDown" => {
                ev.prevent_default();
                bridge.send(BridgeCommand::SetErgBias {
                    bias_pct: bias.saturating_sub(5).max(50),
                });
            }
            "ArrowRight" => {
                ev.prevent_default();
                bridge.send(BridgeCommand::SkipStep);
            }
            "m" | "M" => {
                audio_enabled.update(|v| *v = !*v);
            }
            "f" | "F" => {
                let next = !fullscreen_hud.get_untracked();
                fullscreen_hud.set(next);
                toggle_fullscreen_and_wakelock(next);
            }
            "Escape" if fullscreen_hud.get_untracked() => {
                fullscreen_hud.set(false);
                toggle_fullscreen_and_wakelock(false);
            }
            _ => {}
        }
    };

    let keys = window_event_listener(leptos::ev::keydown, on_keydown);
    on_cleanup(move || keys.remove());

    view! {
        <div
            class=move || if fullscreen_hud.get() { "pc-fullscreen-hud pc-stack" } else { "pc-stack" }
        >
            // Header + Sensor Status Strip
            <div class="pc-card pc-between pc-trainer-status" style="gap: 0.6rem;">
                <div>
                    <div class="pc-row" style="flex-wrap: wrap;">
                        <strong style="font-size: 1.15rem;">
                            {move || {
                                let loc = locale.get();
                                bridge
                                    .snapshot
                                    .get()
                                    .loaded_workout_name
                                    .unwrap_or_else(|| tr(loc, "ride.free_ride").to_owned())
                            }}
                        </strong>
                        {move || {
                            let loc = locale.get();
                            let snap = bridge.snapshot.get();
                            let t = snap.telemetry;
                            let tr_ok = t.as_ref().is_some_and(|v| v.sensors.trainer == SensorConnectionState::Connected);
                            let hr_ok = t.as_ref().is_some_and(|v| v.sensors.hr == SensorConnectionState::Connected);
                            let battery_pct = t.as_ref().and_then(|v| v.sensors.live_stream.battery_pct);
                            let mode_pill = t.as_ref().map(|v| match v.mode {
                                WorkoutStepMode::Erg => tr(loc, "ride.mode_erg"),
                                WorkoutStepMode::Slope => tr(loc, "ride.mode_sim"),
                                WorkoutStepMode::Resistance => tr(loc, "ride.mode_res"),
                            });
                            view! {
                                <>
                                    {mode_pill.map(|mp| view! {
                                        <span class="pc-pill pc-pill-blue">{mp}</span>
                                    })}
                                    <span class=if tr_ok { "pc-pill pc-pill-green" } else { "pc-pill" }>
                                        {if tr_ok { tr(loc, "ride.trainer_ready") } else { tr(loc, "ride.trainer_waiting") }}
                                    </span>
                                    <span class=if hr_ok { "pc-pill pc-pill-green" } else { "pc-pill" }>
                                        {if hr_ok { tr(loc, "ride.hr_connected") } else { tr(loc, "ride.hr_waiting") }}
                                    </span>
                                    {(hr_ok).then_some(battery_pct).flatten().map(|pct| view! {
                                        <span class="pc-pill pc-pill-blue">
                                            {format!("{}: {pct}%", tr(loc, "measurements.battery"))}
                                        </span>
                                    })}
                                </>
                            }
                        }}
                    </div>
                    {move || bridge.snapshot.get().last_error.map(|e| view! {
                        <div class="pc-alert pc-alert-error pc-between" style="margin-top: 0.45rem; margin-bottom: 0;">
                            <span>{e}</span>
                            <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| bridge.clear_error()>"×"</button>
                        </div>
                    })}
                    {move || quick_error.get().map(|e| view! {
                        <div class="pc-alert pc-alert-error pc-between" style="margin-top: 0.45rem; margin-bottom: 0;">
                            <span>{e}</span>
                            <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| quick_error.set(None)>"×"</button>
                        </div>
                    })}
                </div>
                <div class="pc-row pc-trainer-header-actions">
                    {move || {
                        let loc = locale.get();
                        let state = bridge.snapshot.get().telemetry.as_ref().map(|t| t.state);
                        match state {
                            Some(WorkoutExecutionState::Running) => view! {
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm pc-btn-primary"
                                    on:click=move |_| { bridge.send(BridgeCommand::Pause); }
                                >
                                    {tr(loc, "ride.pause_btn")}
                                </button>
                            }.into_any(),
                            Some(WorkoutExecutionState::Paused | WorkoutExecutionState::AutoPaused) => view! {
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm pc-btn-primary"
                                    on:click=move |_| { bridge.send(BridgeCommand::Resume); }
                                >
                                    {tr(loc, "ride.resume_btn")}
                                </button>
                            }.into_any(),
                            Some(WorkoutExecutionState::Completed) => view! {
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm pc-btn-primary"
                                    on:click=move |_| open_finish_modal()
                                >
                                    {tr(loc, "ride.stop_save_btn")}
                                </button>
                            }.into_any(),
                            _ => view! {
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm pc-btn-primary"
                                    on:click=move |_| { bridge.send(BridgeCommand::Start); }
                                >
                                    {tr(loc, "ride.start_btn")}
                                </button>
                            }.into_any(),
                        }
                    }}
                    <button
                        type="button"
                        class=move || {
                            if show_bridge_drawer.get() {
                                "pc-btn pc-btn-sm pc-btn-primary pc-row"
                            } else {
                                "pc-btn pc-btn-sm pc-row"
                            }
                        }
                        on:click=move |_| {
                            let next = !show_bridge_drawer.get_untracked();
                            show_bridge_drawer.set(next);
                            if next {
                                show_routes_drawer.set(false);
                            } else {
                                on_navigate.run(AppRoute::TrainerRide);
                            }
                        }
                    >
                        <span class=move || {
                            if bridge.snapshot.get().connected {
                                "pc-dot pc-dot-online"
                            } else {
                                "pc-dot pc-dot-offline"
                            }
                        }></span>
                        <span>
                            {move || {
                                let loc = locale.get();
                                if bridge.snapshot.get().connected {
                                    tr(loc, "nav.bridge_connected")
                                } else {
                                    tr(loc, "nav.bridge_offline")
                                }
                            }}
                        </span>
                    </button>
                    <button
                        type="button"
                        class=move || if show_routes_drawer.get() { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                        on:click=move |_| {
                            let next = !show_routes_drawer.get_untracked();
                            show_routes_drawer.set(next);
                            if next {
                                show_bridge_drawer.set(false);
                            } else {
                                on_navigate.run(AppRoute::TrainerRide);
                            }
                        }
                    >
                        {move || {
                            let loc = locale.get();
                            if show_routes_drawer.get() {
                                tr(loc, "routes.close_editor")
                            } else {
                                tr(loc, "trainer.routes_editor")
                            }
                        }}
                    </button>
                    <details class="pc-ride-tools">
                        <summary class="pc-btn pc-btn-sm">{move || tr(locale.get(), "ride.tools")}</summary>
                        <div class="pc-ride-tools-content">
                            <button
                                class="pc-btn pc-btn-sm"
                                on:click=move |_| { bridge.send(BridgeCommand::ScanSensors); }
                            >
                                {move || tr(locale.get(), "ride.scan_sensors")}
                            </button>
                            <button
                                class=move || if audio_enabled.get() { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                on:click=move |_| audio_enabled.update(|v| *v = !*v)
                            >
                                {move || {
                                    let loc = locale.get();
                                    if audio_enabled.get() { tr(loc, "ride.audio_on") } else { tr(loc, "ride.audio_muted") }
                                }}
                            </button>
                            <button
                                class="pc-btn pc-btn-sm"
                                on:click=move |_| {
                                    let next = !fullscreen_hud.get();
                                    fullscreen_hud.set(next);
                                    toggle_fullscreen_and_wakelock(next);
                                }
                            >
                                {move || {
                                    let loc = locale.get();
                                    if fullscreen_hud.get() { tr(loc, "ride.exit_fullscreen") } else { tr(loc, "ride.fullscreen") }
                                }}
                            </button>
                        </div>
                    </details>
                </div>
            </div>

            // Inline Bridge Connection Prompt (when offline & drawer closed)
            <Show when=move || !fullscreen_hud.get() && !bridge.snapshot.get().connected && !show_bridge_drawer.get()>
                <div class="pc-alert pc-alert-warn pc-between" style="margin: 0;">
                    <span>{move || tr(locale.get(), "trainer.bridge_offline_hint")}</span>
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm pc-btn-primary"
                        on:click=move |_| {
                            show_routes_drawer.set(false);
                            show_bridge_drawer.set(true);
                        }
                    >{move || tr(locale.get(), "trainer.configure_bridge")}</button>
                </div>
            </Show>

            // Collapsible Bridge Connection & Diagnostics Drawer (replaces standalone Bridge tab)
            <Show when=move || !fullscreen_hud.get() && show_bridge_drawer.get()>
                <div class="pc-trainer-drawer pc-stack">
                    <div class="pc-between">
                        <h2 class="pc-h2" style="margin: 0;">{move || tr(locale.get(), "nav.bridge")}</h2>
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm"
                            aria-label="Close bridge panel"
                            on:click=move |_| {
                                show_bridge_drawer.set(false);
                                on_navigate.run(AppRoute::TrainerRide);
                            }
                        >"×"</button>
                    </div>
                    <p class="pc-muted" style="margin: 0; font-size: 0.85rem;">
                        {move || tr(locale.get(), "bridge.desc")}
                    </p>
                    <div class="pc-row" style="flex-wrap: wrap;">
                        <span class="pc-muted" style="font-size: 0.82rem;">{move || tr(locale.get(), "bridge.presets")}</span>
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm"
                            on:click=move |_| {
                                let url = "ws://127.0.0.1:8765/ws".to_owned();
                                ws_input.set(url.clone());
                                bridge.set_url(&url);
                            }
                        >{move || tr(locale.get(), "bridge.preset_ble")}</button>
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm"
                            on:click=move |_| {
                                let url = "ws://127.0.0.1:18765/ws".to_owned();
                                ws_input.set(url.clone());
                                bridge.set_url(&url);
                            }
                        >{move || tr(locale.get(), "bridge.preset_mock")}</button>
                    </div>
                    <div class="pc-row" style="flex-wrap: wrap;">
                        <input
                            class="pc-input"
                            style="max-width: 360px;"
                            prop:value=move || ws_input.get()
                            on:input=move |ev| ws_input.set(event_target_value(&ev))
                        />
                        <button
                            type="button"
                            class="pc-btn pc-btn-primary"
                            on:click=move |_| bridge.set_url(&ws_input.get())
                        >{move || tr(locale.get(), "bridge.connect")}</button>
                        <button
                            type="button"
                            class="pc-btn"
                            on:click=move |_| bridge.reconnect()
                        >{move || tr(locale.get(), "bridge.reconnect")}</button>
                        <button
                            type="button"
                            class="pc-btn"
                            on:click=move |_| { bridge.send(BridgeCommand::ScanSensors); }
                        >{move || tr(locale.get(), "ride.scan_sensors")}</button>
                    </div>
                    <div class="pc-inset pc-stack" style="gap: 0.45rem;">
                        <div style="font-weight: 600;">{move || tr(locale.get(), "bridge.diagnostics")}</div>
                        <div class="pc-muted" style="font-size: 0.85rem;">
                            {move || {
                                let loc = locale.get();
                                let snap = bridge.snapshot.get();
                                let url = bridge.url();
                                let pending = snap.telemetry.as_ref().map_or(0, |t| t.pending_uploads);
                                let transport = snap.telemetry.map(|t| t.sensors.transport).unwrap_or_else(|| "--".to_owned());
                                let st_lbl = if snap.connected { tr(loc, "bridge.connected") } else { tr(loc, "bridge.disconnected") };
                                format!(
                                    "{} {st_lbl} · URL: {url} · {} {transport} · {} {pending}",
                                    tr(loc, "bridge.status_label"),
                                    tr(loc, "bridge.transport_label"),
                                    tr(loc, "bridge.pending_uploads"),
                                )
                            }}
                        </div>
                        {move || {
                            let loc = locale.get();
                            let snap = bridge.snapshot.get();
                            let pending = snap.telemetry.as_ref().map_or(0, |t| t.pending_uploads);
                            let last_err = snap.last_upload_update.and_then(|u| u.error);
                            (pending > 0 || last_err.is_some()).then(|| view! {
                                <div class="pc-between" style="flex-wrap: wrap; gap: 0.4rem;">
                                    <span class="pc-muted" style="font-size: 0.78rem;">
                                        {last_err.unwrap_or_else(|| format!("{} {pending}", tr(loc, "ride.pending_uploads_banner")))}
                                    </span>
                                    <button
                                        type="button"
                                        class="pc-btn pc-btn-sm pc-btn-primary"
                                        on:click=move |_| { bridge.send(BridgeCommand::RetryUploads); }
                                    >{tr(loc, "ride.retry_upload")}</button>
                                </div>
                            })
                        }}
                    </div>
                </div>
            </Show>

            // Collapsible Integrated Routes & Trim Editor Drawer
            <Show when=move || !fullscreen_hud.get() && show_routes_drawer.get()>
                <div class="pc-trainer-drawer pc-stack">
                    <div class="pc-between">
                        <span class="pc-kpi-label">{move || tr(locale.get(), "trainer.routes_editor")}</span>
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm"
                            aria-label="Close routes drawer"
                            on:click=move |_| {
                                show_routes_drawer.set(false);
                                on_navigate.run(AppRoute::TrainerRide);
                            }
                        >"×"</button>
                    </div>
                    <RoutesPage
                        locale=locale
                        latest_thresholds=latest_thresholds
                        bridge=bridge
                        on_navigate=on_navigate
                        embedded=true
                        on_route_loaded=Some(Callback::new(move |_| {
                            show_routes_drawer.set(false);
                            routes_refresh_tick.update(|v| *v += 1);
                            on_navigate.run(AppRoute::TrainerRide);
                        }))
                        on_routes_changed=Some(Callback::new(move |_| {
                            routes_refresh_tick.update(|v| *v += 1);
                        }))
                    />
                </div>
            </Show>

            // Pending Uploads Recovery Banner
            {move || {
                let loc = locale.get();
                let snap = bridge.snapshot.get();
                let pending = snap.telemetry.as_ref().map_or(0, |t| t.pending_uploads);
                let last_err = snap.last_upload_update.and_then(|u| u.error);
                (pending > 0 && !show_finish_modal.get()).then(|| view! {
                    <div class="pc-alert pc-alert-warn pc-between" style="margin: 0;">
                        <div>
                            <strong>{format!("{} {pending}", tr(loc, "ride.pending_uploads_banner"))}</strong>
                            {last_err.map(|err| view! {
                                <span style="margin-left: 0.45rem; font-size: 0.8rem;">{err}</span>
                            })}
                        </div>
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm pc-btn-primary"
                            on:click=move |_| { bridge.send(BridgeCommand::RetryUploads); }
                        >{tr(loc, "ride.retry_upload")}</button>
                    </div>
                })
            }}

            // Quick-Load Strip when Idle or Armed
            <Show when=move || {
                let snap = bridge.snapshot.get();
                !fullscreen_hud.get() && !snap.has_active_ride()
            }>
                <div class="pc-card pc-row pc-trainer-quick-start" style="justify-content: space-between; gap: 0.65rem; flex-wrap: wrap;">
                    <div class="pc-row" style="flex-wrap: wrap;">
                        <strong style="font-size: 0.86rem;">{move || tr(locale.get(), "ride.quick_load_title")}</strong>
                        {move || today_session.get().map(|sess| {
                            let loc = locale.get();
                            let wid = sess.workout_id.clone();
                            let sid = sess.id.clone();
                            let label = format!("{} {}", tr(loc, "ride.load_today"), sess.workout_name);
                            view! {
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm pc-btn-primary"
                                    on:click=move |_| {
                                        let w = wid.clone();
                                        let s = sid.clone();
                                        let loc_now = locale.get_untracked();
                                        quick_error.set(None);
                                        spawn_local(async move {
                                            if let Err(e) = launch_workout_on_trainer(w, Some(s), loc_now, bridge, on_navigate).await {
                                                let _ = quick_error.try_set(Some(e));
                                            }
                                        });
                                    }
                                >{label}</button>
                            }
                        })}
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm"
                            on:click=move |_| load_default_loop_on_bridge()
                        >{move || tr(locale.get(), "ride.load_default_route")}</button>
                        <Show when=move || {
                            bridge.snapshot.get().telemetry.as_ref().is_some_and(|t| t.state == WorkoutExecutionState::Armed)
                        }>
                            <button
                                type="button"
                                class="pc-btn pc-btn-sm"
                                on:click=move |_| { bridge.send(BridgeCommand::Discard); }
                            >{move || tr(locale.get(), "common.clear")}</button>
                        </Show>
                    </div>

                    <div class="pc-row" style="flex-wrap: wrap;">
                        <Show when=move || !cycling_workouts.get().is_empty()>
                            <select
                                class="pc-select"
                                style="width: auto; max-width: 220px;"
                                aria-label="Quick workout select"
                                prop:value=move || quick_workout_id.get()
                                on:change=move |ev| quick_workout_id.set(event_target_value(&ev))
                            >
                                {move || cycling_workouts.get().into_iter().map(|w| view! {
                                    <option value=w.id.clone()>{w.name}</option>
                                }).collect_view()}
                            </select>
                            <button
                                type="button"
                                class="pc-btn pc-btn-sm"
                                on:click=move |_| {
                                    let wid = quick_workout_id.get_untracked();
                                    let loc_now = locale.get_untracked();
                                    if wid.is_empty() {
                                        return;
                                    }
                                    quick_error.set(None);
                                    spawn_local(async move {
                                        if let Err(e) = launch_workout_on_trainer(wid, None, loc_now, bridge, on_navigate).await {
                                            let _ = quick_error.try_set(Some(e));
                                        }
                                    });
                                }
                            >{move || tr(locale.get(), "common.load")}</button>
                        </Show>

                        <Show when=move || !avail_routes.get().is_empty()>
                            <select
                                class="pc-select"
                                style="width: auto; max-width: 220px;"
                                aria-label="Quick route select"
                                prop:value=move || quick_route_id.get()
                                on:change=move |ev| quick_route_id.set(event_target_value(&ev))
                            >
                                {move || avail_routes.get().into_iter().map(|r| view! {
                                    <option value=r.id.clone()>{r.name}</option>
                                }).collect_view()}
                            </select>
                            <button
                                type="button"
                                class="pc-btn pc-btn-sm"
                                on:click=move |_| {
                                    let rid = quick_route_id.get_untracked();
                                    let loc_now = locale.get_untracked();
                                    if rid.is_empty() {
                                        return;
                                    }
                                    if bridge.snapshot.get_untracked().has_active_ride() {
                                        quick_error.set(Some(tr(loc_now, "ride.active_ride_guard").to_owned()));
                                        return;
                                    }
                                    let th = latest_thresholds.get_untracked();
                                    let ftp = th.as_ref().and_then(|t| t.ftp_watts).unwrap_or(250).max(50);
                                    let lthr = th.as_ref().and_then(|t| t.lthr_bpm);
                                    let hrmax = th.as_ref().and_then(|t| t.hrmax_bpm);
                                    let weight = th.as_ref().and_then(|t| t.weight_kg);
                                    let diff = sim_difficulty.get_untracked().clamp(10, 100);
                                    quick_error.set(None);
                                    spawn_local(async move {
                                        match get_route(&rid).await {
                                            Ok(det) => {
                                                if quick_error.try_get_untracked().is_none() {
                                                    return;
                                                }
                                                let mut payload = det.route.to_route_payload(det.points, true, diff);
                                                payload.loop_route = true;
                                                bridge.send(BridgeCommand::LoadRoute {
                                                    name: det.route.name,
                                                    ftp_watts: ftp,
                                                    lthr_bpm: lthr,
                                                    hrmax_bpm: hrmax,
                                                    weight_kg: weight,
                                                    route: payload,
                                                });
                                            }
                                            Err(e) => {
                                                let _ = quick_error.try_set(Some(e));
                                            }
                                        }
                                    });
                                }
                            >{move || tr(locale.get(), "common.load")}</button>
                        </Show>

                        <button
                            type="button"
                            class="pc-btn pc-btn-sm"
                            on:click=move |_| {
                                show_bridge_drawer.set(false);
                                show_routes_drawer.update(|v| *v = !*v);
                            }
                        >{move || tr(locale.get(), "trainer.routes_editor")}</button>
                    </div>
                </div>
            </Show>

            // Completion Banner when Completed & Modal dismissed
            <Show when=move || {
                bridge.snapshot.get().telemetry.as_ref().is_some_and(|t| t.state == WorkoutExecutionState::Completed)
                    && !show_finish_modal.get()
            }>
                <div class="pc-alert pc-alert-ok pc-between" style="margin: 0;">
                    <strong>{move || tr(locale.get(), "ride.completed_banner")}</strong>
                    <div class="pc-row">
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm"
                            on:click=move |_| { bridge.send(BridgeCommand::ExtendStep { seconds: 300 }); }
                        >{move || tr(locale.get(), "ride.cooldown_5m")}</button>
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm pc-btn-primary"
                            on:click=move |_| open_finish_modal()
                        >{move || tr(locale.get(), "ride.stop_save_btn")}</button>
                    </div>
                </div>
            </Show>

            // Live 1Hz Zone-Accented Telemetry Grid
            {move || {
                let loc = locale.get();
                let snap = bridge.snapshot.get();
                let ftp = f64::from(ftp_sig.get().max(50));
                let t = snap.telemetry;
                let watts = t.as_ref().and_then(|v| v.watts_3s.or(v.watts));
                let target_w = t.as_ref().and_then(|v| v.target_watts);
                let grade = t.as_ref().and_then(|v| v.grade_pct.or(v.target_grade_pct));
                let hr = t.as_ref().and_then(|v| v.hr_bpm);
                let cad = t.as_ref().and_then(|v| v.cadence_rpm);
                let target_cad = t.as_ref().and_then(|v| v.target_cadence_rpm);
                let speed = t.as_ref().and_then(|v| v.speed_kph);
                let elapsed = t.as_ref().map_or(0, |v| v.elapsed_s);
                let open_ended_route =
                    t.as_ref().is_some_and(|v| v.synthetic_route && v.total_steps <= 1);
                let rem = t.as_ref().map_or(0, |v| v.step_remaining_s);
                let bias = t.as_ref().map_or(100, |v| v.erg_bias_pct);
                let step_lbl = t
                    .as_ref()
                    .and_then(|v| v.step_label.clone())
                    .unwrap_or_else(|| tr(loc, "ride.ready").to_owned());

                let power_ratio = watts.map(|w| f64::from(w) / ftp).unwrap_or(0.0);
                let p_zone = classify_power_zone(power_ratio, WorkoutStepMode::Erg);
                let zone_border = if watts.is_some() { p_zone.fill_hex } else { "var(--pc-border)" };

                let cad_badge = match (cad, target_cad) {
                    (Some(c), Some(tc)) => Some(match evaluate_cadence_feedback(u16::from(c), tc) {
                        CadenceFeedback::SpinUp(_) => ("pc-pill pc-pill-amber", format!("{} {tc} · {}", tr(loc, "common.target"), tr(loc, "ride.cadence_spin_up"))),
                        CadenceFeedback::Ease(_) => ("pc-pill pc-pill-blue", format!("{} {tc} · {}", tr(loc, "common.target"), tr(loc, "ride.cadence_ease"))),
                        CadenceFeedback::OnTarget => ("pc-pill pc-pill-green", format!("{} ({tc} rpm)", tr(loc, "ride.cadence_on_target"))),
                    }),
                    _ => None,
                };

                view! {
                    <div class="pc-grid pc-grid-5">
                        <div class="pc-card pc-hud-kpi" style=format!("border-top: 3px solid {zone_border};")>
                            <div class="pc-between">
                                <span class="pc-kpi-label">{tr(loc, "ride.power_3s")}</span>
                                {watts.map(|_| view! {
                                    <span class="pc-pill" style=format!("border-color: {}; color: {}; padding: 0.08rem 0.45rem; font-size: 0.72rem;", p_zone.fill_hex, p_zone.fill_hex)>
                                        {p_zone.zone_label}
                                    </span>
                                })}
                            </div>
                            <div class="pc-hud-value">{watts.map_or_else(|| "--".to_owned(), |w| format!("{w} W"))}</div>
                            <div class="pc-muted" style="font-size: 0.8rem;">
                                {target_w.map(|tw| format!("{} {tw} W ({bias}%)", tr(loc, "ride.target_label")))
                                    .or_else(|| grade.map(|g| format!("{} {g:+.1}%", tr(loc, "ride.grade_label"))))
                                    .unwrap_or_default()}
                            </div>
                        </div>
                        <div class="pc-card pc-hud-kpi">
                            <div class="pc-kpi-label">{tr(loc, "common.heart_rate")}</div>
                            <div class="pc-hud-value">{hr.map_or_else(|| "--".to_owned(), |h| format!("{h}"))}</div>
                            <div class="pc-muted" style="font-size: 0.8rem;">"bpm"</div>
                        </div>
                        <div class="pc-card pc-hud-kpi">
                            <div class="pc-kpi-label">{tr(loc, "common.cadence")}</div>
                            <div class="pc-hud-value">{cad.map_or_else(|| "--".to_owned(), |c| format!("{c}"))}</div>
                            <div>
                                {cad_badge.map_or_else(
                                    || view! { <span class="pc-muted" style="font-size: 0.8rem;">"rpm"</span> }.into_any(),
                                    |(cls, msg)| view! { <span class=cls>{msg}</span> }.into_any(),
                                )}
                            </div>
                        </div>
                        <div class="pc-card pc-hud-kpi">
                            <div class="pc-kpi-label">{step_lbl}</div>
                            <div class="pc-hud-value">
                                {format_duration_clock(if open_ended_route { elapsed } else { rem })}
                            </div>
                            <div class="pc-muted" style="font-size: 0.8rem;">{format!("{} {}", tr(loc, "ride.elapsed"), format_duration_clock(elapsed))}</div>
                        </div>
                        <div class="pc-card pc-hud-kpi">
                            <div class="pc-kpi-label">{tr(loc, "common.speed")}</div>
                            <div class="pc-hud-value">{speed.map_or_else(|| "--".to_owned(), |s| format!("{s:.1}"))}</div>
                            <div class="pc-muted" style="font-size: 0.8rem;">
                                {match grade {
                                    Some(g) => format!("km/h · {g:+.1}%"),
                                    None => "km/h".to_owned(),
                                }}
                            </div>
                        </div>
                    </div>
                }
            }}

            // 2-Column Interactive Workout + Route Stage (expands full width when no GPS route)
            <div class=move || if has_map_points.get() { "pc-ride-stage" } else { "pc-ride-stage pc-ride-stage-solo" }>
                <div class="pc-ride-stage-main pc-stack">
                    <LiveWorkoutChart
                        steps=steps_sig
                        ftp_watts=ftp_sig
                        elapsed_s=elapsed_sig
                        step_index=step_index_sig
                        step_elapsed_s=step_elapsed_sig
                        history=history_sig
                        height=210.0
                        interactive=true
                        locale=loc_sig
                    />

                    // Live Cue / Auto-Pause + Step Progress & Up Next Strip
                    {move || {
                        let snap = bridge.snapshot.get();
                        let loc = locale.get();
                        let t = snap.telemetry;
                        let auto_paused = t.as_ref().is_some_and(|v| v.state == WorkoutExecutionState::AutoPaused);
                        let live_cue = t.as_ref().and_then(|v| v.text_cue.clone()).filter(|c| !is_synthetic_sim_cue(c));
                        let step_progress = t.as_ref().and_then(|v| {
                            let cur = snap.loaded_steps.get(v.step_index);
                            let total = snap.loaded_steps.len().max(v.total_steps);
                            if v.synthetic_route && total <= 1 {
                                return None;
                            }
                            if total <= 1 && cur.is_none() {
                                return None;
                            }
                            let dur_s = cur.map_or(v.step_elapsed_s + v.step_remaining_s, |s| s.duration_s);
                            let pct = if dur_s > 0 {
                                ((f64::from(v.step_elapsed_s) / f64::from(dur_s)) * 100.0).clamp(0.0, 100.0)
                            } else {
                                0.0
                            };
                            let step_name = cur
                                .map(|s| s.label.clone())
                                .or_else(|| v.step_label.clone())
                                .unwrap_or_else(|| tr(loc, "common.step").to_owned());
                            let next_info = snap.loaded_steps.get(v.step_index + 1).map(|nxt| {
                                let w_hint = nxt.watts_start.map(|w| format!(" · {w} W")).unwrap_or_default();
                                format!("{} ({}{w_hint})", nxt.label, format_duration_clock(nxt.duration_s))
                            });
                            Some((v.step_index + 1, total, pct, step_name, next_info))
                        });

                        (auto_paused || live_cue.is_some() || step_progress.is_some()).then(|| view! {
                            <div class="pc-card pc-stack" style="padding: 0.7rem 0.9rem;">
                                {auto_paused.then(|| view! {
                                    <div class="pc-alert" style="margin: 0; background: #fef3c7; border-color: #f59e0b; color: #92400e;">
                                        <strong>{tr(loc, "ride.auto_paused")}</strong>
                                        {format!(" — {}", tr(loc, "ride.auto_paused_hint"))}
                                    </div>
                                })}
                                {live_cue.map(|cue| view! {
                                    <div class="pc-alert pc-alert-ok" style="margin: 0;">
                                        {cue}
                                    </div>
                                })}
                                {step_progress.map(|(idx, total, pct, step_name, next_info)| view! {
                                    <div class="pc-stack" style="gap: 0.4rem;">
                                        <div class="pc-between" style="font-size: 0.84rem; flex-wrap: wrap; gap: 0.35rem;">
                                            <span>
                                                <strong>{step_name}</strong>
                                                <span class="pc-muted" style="margin-left: 0.45rem;">{format!("{} {idx}/{total}", tr(loc, "ride.step_counter"))}</span>
                                            </span>
                                            {next_info.map(|nxt| view! {
                                                <span class="pc-pill">
                                                    {format!("{}: {nxt}", tr(loc, "ride.up_next"))}
                                                </span>
                                            })}
                                        </div>
                                        <div class="pc-step-progress-track">
                                            <div class="pc-step-progress-fill" style=format!("width: {pct:.1}%;")></div>
                                        </div>
                                    </div>
                                })}
                            </div>
                        })
                    }}

                    <Show when=move || has_route_sig.get()>
                        <RouteElevationMap
                            points=route_points_sig
                            rider_distance_m=rider_dist_sig
                            on_hover_point=Some(Callback::new(move |pos| hover_map_pos.set(pos)))
                            locale=loc_sig
                        />
                    </Show>
                </div>

                <Show when=move || has_map_points.get()>
                    <div class="pc-ride-stage-map pc-stack">
                        {move || {
                            let loc = locale.get();
                            let route = loaded_route_sig.get()?;
                            let total_m = route_total_m_sig.get().max(1.0);
                            let tel = bridge.snapshot.get().telemetry;
                            let dist_m = tel.as_ref().and_then(|t| t.distance_m).unwrap_or(0.0);
                            let elev_m = tel.as_ref().and_then(|t| t.elevation_m);
                            let grade_pct = tel.as_ref().and_then(|t| t.grade_pct.or(t.target_grade_pct));
                            let sim_lbl = if route.sim_mode { "SIM" } else { "ERG" };
                            Some(view! {
                                <div class="pc-card pc-between" style="padding: 0.6rem 0.85rem; font-size: 0.84rem; flex-wrap: wrap; gap: 0.4rem;">
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <strong>{route.name}</strong>
                                        <span class="pc-pill pc-pill-green">{sim_lbl}</span>
                                        {route.loop_route.then(|| view! {
                                            <span class="pc-pill">{tr(loc, "ride.lap_loop_badge")}</span>
                                        })}
                                    </div>
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <span style="font-variant-numeric: tabular-nums;">{format!("{:.2} / {:.2} km", dist_m / 1000.0, total_m / 1000.0)}</span>
                                        {elev_m.map(|e| view! { <span>{format!("{} {e:.0} m", tr(loc, "chart.elev"))}</span> })}
                                        {grade_pct.map(|g| view! { <span class="pc-pill">{format!("{g:+.1}% {}", tr(loc, "chart.grade"))}</span> })}
                                    </div>
                                </div>
                            })
                        }}
                        <MapLibreMap
                            points=map_points_sig
                            rider_pos=rider_pos_sig
                            hover_pos=hover_map_pos
                            locale=loc_sig
                            height=340.0
                        />
                    </div>
                </Show>
            </div>

            // Workout Transport, Segmented Mode Switcher (ERG/SIM/RES) & Manual Controls
            <div class="pc-card pc-stack pc-trainer-controls">
                {move || {
                    let loc = locale.get();
                    let snap = bridge.snapshot.get();
                    let st = snap.telemetry.as_ref().map(|t| t.state);
                    let active_mode = mode_override
                        .get()
                        .or_else(|| snap.telemetry.as_ref().map(|t| t.mode));
                    let route_loaded = snap.loaded_route.is_some();
                    let has_ride = snap
                        .telemetry
                        .as_ref()
                        .is_some_and(|t| t.ride_uuid.is_some() && !matches!(t.state, WorkoutExecutionState::Idle | WorkoutExecutionState::Armed));
                    let has_session = snap.telemetry.as_ref().is_some_and(|t| t.state != WorkoutExecutionState::Idle);
                    let bias = snap.telemetry.as_ref().map_or(100, |t| t.erg_bias_pct);
                    view! {
                        <div class="pc-between" style="flex-wrap: wrap; gap: 0.6rem;">
                            <div class="pc-row" style="flex-wrap: wrap;">
                                {match st {
                                    Some(WorkoutExecutionState::Running) => view! {
                                        <button class="pc-btn pc-btn-primary" on:click=move |_| { bridge.send(BridgeCommand::Pause); }>{tr(loc, "ride.pause_btn")}</button>
                                    }.into_any(),
                                    Some(WorkoutExecutionState::Paused | WorkoutExecutionState::AutoPaused) => view! {
                                        <button class="pc-btn pc-btn-primary" on:click=move |_| { bridge.send(BridgeCommand::Resume); }>{tr(loc, "ride.resume_btn")}</button>
                                    }.into_any(),
                                    Some(WorkoutExecutionState::Completed) => view! {
                                        <button class="pc-btn pc-btn-primary" on:click=move |_| { bridge.send(BridgeCommand::ExtendStep { seconds: 300 }); }>{tr(loc, "ride.cooldown_5m")}</button>
                                    }.into_any(),
                                    _ => view! {
                                        <button class="pc-btn pc-btn-primary" on:click=move |_| { bridge.send(BridgeCommand::Start); }>{tr(loc, "ride.start_btn")}</button>
                                    }.into_any(),
                                }}
                                <button class="pc-btn" on:click=move |_| { bridge.send(BridgeCommand::PrevStep); }>{tr(loc, "ride.prev_btn")}</button>
                                <button class="pc-btn" on:click=move |_| { bridge.send(BridgeCommand::SkipStep); }>{tr(loc, "ride.skip_btn")}</button>
                                <button class="pc-btn" on:click=move |_| { bridge.send(BridgeCommand::ExtendStep { seconds: 30 }); }>"+30s"</button>
                                <button class="pc-btn" on:click=move |_| { bridge.send(BridgeCommand::SetErgBias { bias_pct: bias.saturating_sub(5).max(50) }); }>"-5%"</button>
                                <span class="pc-pill">{format!("ERG {bias}%")}</span>
                                <button class="pc-btn" on:click=move |_| { bridge.send(BridgeCommand::SetErgBias { bias_pct: bias.saturating_add(5).min(150) }); }>"+5%"</button>
                            </div>

                            <div class="pc-row" style="flex-wrap: wrap;">
                                // Segmented Trainer Mode Switcher
                                <div class="pc-mode-group">
                                    <button
                                        type="button"
                                        class=if active_mode == Some(WorkoutStepMode::Erg) { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                        on:click=move |_| {
                                            mode_override.set(Some(WorkoutStepMode::Erg));
                                            bridge.send(BridgeCommand::SetRouteMode {
                                                sim_mode: false,
                                                trainer_difficulty_pct: None,
                                            });
                                            let is_structured =
                                                bridge.snapshot.get_untracked().loaded_steps.len() > 1;
                                            if is_structured {
                                                bridge.send(BridgeCommand::ClearManualTarget);
                                            } else {
                                                let erg_target = bridge
                                                    .snapshot
                                                    .get_untracked()
                                                    .telemetry
                                                    .and_then(|t| t.target_watts)
                                                    .unwrap_or_else(|| {
                                                        (u32::from(ftp_sig.get_untracked()) * 65 / 100)
                                                            .clamp(50, 2000)
                                                            as u16
                                                    });
                                                bridge.send(BridgeCommand::SetManualTarget {
                                                    mode: WorkoutStepMode::Erg,
                                                    watts: Some(erg_target),
                                                    grade_pct: None,
                                                    resistance_pct: None,
                                                });
                                            }
                                        }
                                    >{tr(loc, "ride.mode_erg")}</button>
                                    <button
                                        type="button"
                                        class=if active_mode == Some(WorkoutStepMode::Slope) { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                        disabled=!route_loaded
                                        on:click=move |_| {
                                            mode_override.set(Some(WorkoutStepMode::Slope));
                                            bridge.send(BridgeCommand::SetRouteMode {
                                                sim_mode: true,
                                                trainer_difficulty_pct: Some(sim_difficulty.get_untracked().clamp(10, 100)),
                                            });
                                        }
                                    >{tr(loc, "ride.mode_sim")}</button>
                                    <button
                                        type="button"
                                        class=if active_mode == Some(WorkoutStepMode::Resistance) { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                        on:click=move |_| {
                                            mode_override.set(Some(WorkoutStepMode::Resistance));
                                            bridge.send(BridgeCommand::SetManualTarget {
                                                mode: WorkoutStepMode::Resistance,
                                                watts: None,
                                                grade_pct: None,
                                                resistance_pct: Some(manual_res.get_untracked()),
                                            });
                                        }
                                    >{tr(loc, "ride.mode_res")}</button>
                                </div>

                                {(active_mode == Some(WorkoutStepMode::Slope) && route_loaded).then(|| view! {
                                    <div class="pc-row" style="font-size: 0.78rem;">
                                        <span class="pc-muted">{format!("{} {}%", tr(loc, "ride.difficulty_short"), sim_difficulty.get())}</span>
                                        <input
                                            type="range"
                                            min="10"
                                            max="100"
                                            style="width: 84px;"
                                            prop:value=move || sim_difficulty.get().to_string()
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                                    let clamped = v.clamp(10, 100);
                                                    sim_difficulty.set(clamped);
                                                    mode_override.set(Some(WorkoutStepMode::Slope));
                                                    bridge.send(BridgeCommand::SetRouteMode {
                                                        sim_mode: true,
                                                        trainer_difficulty_pct: Some(clamped),
                                                    });
                                                }
                                            }
                                        />
                                    </div>
                                })}

                                <button
                                    type="button"
                                    class="pc-btn pc-btn-primary"
                                    disabled=!has_ride
                                    on:click=move |_| open_finish_modal()
                                >{tr(loc, "ride.stop_save_btn")}</button>
                                {if confirm_hud_discard.get() {
                                    view! {
                                        <div class="pc-row">
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm pc-btn-danger"
                                                on:click=move |_| {
                                                    confirm_hud_discard.set(false);
                                                    show_finish_modal.set(false);
                                                    bridge.send(BridgeCommand::Discard);
                                                }
                                            >{tr(loc, "activity.confirm_delete")}</button>
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click=move |_| confirm_hud_discard.set(false)
                                            >{tr(loc, "activity.cancel")}</button>
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <button
                                            type="button"
                                            class="pc-btn pc-btn-danger"
                                            disabled=!has_session
                                            on:click=move |_| confirm_hud_discard.set(true)
                                        >{tr(loc, "ride.discard_btn")}</button>
                                    }.into_any()
                                }}
                            </div>
                        </div>
                    }
                }}

                <hr class="pc-divider" />
                <div class="pc-grid pc-grid-4">
                    <div class="pc-row">
                        <input type="number" class="pc-input" style="max-width: 95px;" prop:value=move || manual_watts.get().to_string() on:input=move |ev| {
                            if let Ok(v) = event_target_value(&ev).parse::<u16>() { manual_watts.set(v); }
                        } />
                        <button class="pc-btn pc-btn-sm" on:click=move |_| {
                            mode_override.set(Some(WorkoutStepMode::Erg));
                            bridge.send(BridgeCommand::SetManualTarget {
                                mode: WorkoutStepMode::Erg,
                                watts: Some(manual_watts.get_untracked()),
                                grade_pct: None,
                                resistance_pct: None,
                            });
                        }>{move || tr(locale.get(), "ride.set_erg")}</button>
                    </div>
                    <div class="pc-row">
                        <input type="number" step="0.5" class="pc-input" style="max-width: 95px;" prop:value=move || format!("{:.1}", manual_grade.get()) on:input=move |ev| {
                            if let Ok(v) = event_target_value(&ev).parse::<f64>() { manual_grade.set(v); }
                        } />
                        <button class="pc-btn pc-btn-sm" on:click=move |_| {
                            mode_override.set(Some(WorkoutStepMode::Slope));
                            bridge.send(BridgeCommand::SetManualTarget {
                                mode: WorkoutStepMode::Slope,
                                watts: None,
                                grade_pct: Some(manual_grade.get_untracked()),
                                resistance_pct: None,
                            });
                        }>{move || tr(locale.get(), "ride.set_slope")}</button>
                    </div>
                    <div class="pc-row">
                        <input type="number" step="5" class="pc-input" style="max-width: 95px;" prop:value=move || format!("{:.0}", manual_res.get()) on:input=move |ev| {
                            if let Ok(v) = event_target_value(&ev).parse::<f64>() { manual_res.set(v); }
                        } />
                        <button class="pc-btn pc-btn-sm" on:click=move |_| {
                            mode_override.set(Some(WorkoutStepMode::Resistance));
                            bridge.send(BridgeCommand::SetManualTarget {
                                mode: WorkoutStepMode::Resistance,
                                watts: None,
                                grade_pct: None,
                                resistance_pct: Some(manual_res.get_untracked()),
                            });
                        }>{move || tr(locale.get(), "ride.set_resistance")}</button>
                    </div>
                    <div class="pc-row" style="justify-content: flex-end;">
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm"
                            on:click=move |_| {
                                mode_override.set(None);
                                bridge.send(BridgeCommand::ClearManualTarget);
                            }
                        >{move || tr(locale.get(), "ride.return_auto")}</button>
                    </div>
                </div>
                <div class="pc-muted" style="font-size: 0.78rem;">
                    {move || tr(locale.get(), "ride.shortcuts_hint")}
                </div>
            </div>

            <Show when=move || show_finish_modal.get()>
                <FinishRideModal
                    bridge=bridge
                    locale=locale
                    ftp_watts=ftp_sig
                    strava_connected=strava_sig
                    on_close=Callback::new(move |_| {
                        show_finish_modal.set(false);
                    })
                    on_view_activity=Callback::new(move |uuid: String| {
                        show_finish_modal.set(false);
                        review_ride_uuid.set(Some(uuid));
                    })
                />
            </Show>

            {move || review_ride_uuid.get().map(|uuid| {
                let uuid_sig = Signal::derive(move || uuid.clone());
                view! {
                    <ActivityDetailModal
                        ride_uuid=uuid_sig
                        locale=locale
                        on_close=Callback::new(move |_| review_ride_uuid.set(None))
                        on_navigate=on_navigate
                    />
                }
            })}
        </div>
    }
}
</file>

</files>
