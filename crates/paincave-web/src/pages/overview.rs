//! Apple-like unified dashboard for health, training load, and upcoming work.

use chrono::{Datelike, Utc};
use leptos::prelude::*;
use paincave_core::physiology::js_round;
use std::collections::HashSet;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::api::client::{
    archive_note, browser_origin, copy_to_clipboard, get_biometrics, get_calendar,
    get_fitness_overview, get_notes, get_rides,
};
use crate::api::{
    AthleteNoteRecord, AthleteThreshold, BiometricsDayRow, BiometricsResponse,
    FitnessOverviewResponse, PlannedSessionRecord, RideRecord,
};
use crate::bridge_client::wasm::BridgeHandle;
use crate::components::activity_detail_modal::ActivityDetailModal;
use crate::i18n::{Locale, tr, tr_sport};
use crate::pages::shared::{launch_workout_on_trainer, parse_and_upload_fit_file};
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
    let notes = RwSignal::new(Vec::<AthleteNoteRecord>::new());
    let selected_ride_uuid = RwSignal::new(Option::<String>::None);
    let hovered_bio_day = RwSignal::new(Option::<BiometricsDayRow>::None);
    let busy_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let copied_mcp = RwSignal::new(false);
    let refresh_tick = RwSignal::new(0_u32);
    let load_seq = RwSignal::new(0_u64);
    let pending_archived_notes = RwSignal::new(HashSet::<String>::new());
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
        spawn_local(async move {
            if let Ok(n) = get_notes().await
                && load_seq.try_get_untracked() == Some(seq)
            {
                let blocked = pending_archived_notes
                    .try_get_untracked()
                    .unwrap_or_default();
                let _ = notes.try_set(
                    n.into_iter()
                        .filter(|note| !blocked.contains(&note.id))
                        .collect(),
                );
            }
        });
    });

    let on_upload_fit = move |ev: web_sys::Event| {
        let Some(target) = ev.target() else { return };
        let Ok(input) = target.dyn_into::<HtmlInputElement>() else {
            return;
        };
        let Some(files) = input.files() else { return };
        let Some(file) = files.get(0) else { return };
        input.set_value("");
        let th = latest_thresholds.get_untracked();
        let loc_now = locale.get_untracked();
        busy_msg.set(Some(tr(loc_now, "overview.uploading").to_owned()));
        error_msg.set(None);
        spawn_local(async move {
            match parse_and_upload_fit_file(&file, th.as_ref()).await {
                Ok(uuid) => {
                    let _ = busy_msg.try_set(Some(format!(
                        "{} ({uuid})",
                        tr(loc_now, "overview.uploaded")
                    )));
                    let _ = refresh_tick.try_update(|v| *v += 1);
                }
                Err(err) => {
                    let _ = busy_msg.try_set(None);
                    let _ = error_msg.try_set(Some(err));
                }
            }
        });
    };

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

    let mcp_url = move || format!("{}/mcp", browser_origin());

    view! {
        <div class="pc-dashboard">
            <div class="pc-page-header pc-dashboard-header">
                <div>
                    <h1 class="pc-h1">{move || tr(locale.get(), "overview.dashboard_title")}</h1>
                    <p class="pc-subtitle">{move || tr(locale.get(), "overview.dashboard_subtitle")}</p>
                </div>
                <label class="pc-btn pc-btn-secondary">
                    {move || tr(locale.get(), "trends.upload_fit")}
                    <input
                        type="file"
                        accept=".fit,.FIT,.zip"
                        style="display: none;"
                        on:change=on_upload_fit
                    />
                </label>
            </div>

            {move || error_msg.get().map(|e| view! { <div class="pc-alert pc-alert-error">{e}</div> })}
            {move || busy_msg.get().map(|m| view! { <div class="pc-alert pc-alert-ok">{m}</div> })}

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

            <div class="pc-dashboard-footer-grid">
                <div class="pc-card pc-dashboard-section">
                    <h2 class="pc-h2">{move || tr(locale.get(), "overview.memory_section")}</h2>
                    {move || {
                        let loc = locale.get();
                        let list = notes.get();
                        if list.is_empty() {
                            return view! { <p class="pc-muted">{tr(loc, "overview.no_memory")}</p> }.into_any();
                        }
                        view! {
                            <div class="pc-stack">
                                {list.into_iter().take(2).map(|n| {
                                    let nid = n.id.clone();
                                    view! {
                                        <div class="pc-dashboard-memory-row">
                                            <div>
                                                <span class="pc-pill" style="margin-right: 0.4rem;">{n.category.clone()}</span>
                                                <span>{n.content.clone()}</span>
                                            </div>
                                            <button
                                                class="pc-btn pc-btn-sm pc-btn-secondary"
                                                on:click=move |_| {
                                                    let nid = nid.clone();
                                                    pending_archived_notes.update(|set| {
                                                        set.insert(nid.clone());
                                                    });
                                                    notes.update(|list| list.retain(|item| item.id != nid));
                                                    spawn_local(async move {
                                                        match archive_note(&nid).await {
                                                            Ok(()) => {
                                                                let _ = pending_archived_notes.try_update(|set| {
                                                                    set.remove(&nid);
                                                                });
                                                                if pending_archived_notes.try_get_untracked().is_some_and(|s| s.is_empty()) {
                                                                    let _ = refresh_tick.try_update(|v| *v += 1);
                                                                }
                                                            }
                                                            Err(e) => {
                                                                let _ = pending_archived_notes.try_update(|set| {
                                                                    set.remove(&nid);
                                                                });
                                                                let _ = error_msg.try_set(Some(e));
                                                                let _ = refresh_tick.try_update(|v| *v += 1);
                                                            }
                                                        }
                                                    });
                                                }
                                            >
                                                {tr(loc, "overview.archive")}
                                            </button>
                                        </div>
                                    }
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }}
                </div>

                <div class="pc-card pc-dashboard-section">
                    <h2 class="pc-h2">{move || tr(locale.get(), "overview.mcp_section")}</h2>
                    <p class="pc-muted pc-dashboard-copy">{move || tr(locale.get(), "overview.mcp_hint")}</p>
                    <div class="pc-code-block">{mcp_url}</div>
                    <div class="pc-row">
                        <button
                            class="pc-btn pc-btn-primary"
                            on:click=move |_| {
                                let u = mcp_url();
                                spawn_local(async move {
                                    if copy_to_clipboard(&u).await.is_ok() {
                                        let _ = copied_mcp.try_set(true);
                                    }
                                });
                            }
                        >
                            {move || {
                                let loc = locale.get();
                                if copied_mcp.get() {
                                    tr(loc, "overview.copied")
                                } else {
                                    tr(loc, "overview.copy_url")
                                }
                            }}
                        </button>
                        <button
                            class="pc-btn pc-btn-secondary"
                            on:click=move |_| on_navigate.run(AppRoute::Settings)
                        >
                            {move || tr(locale.get(), "overview.go_settings")}
                        </button>
                    </div>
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
