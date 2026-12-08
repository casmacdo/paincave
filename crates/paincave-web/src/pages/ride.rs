//! Live Indoor Ride HUD: zone-accented telemetry, unified ERG/SIM/RES map physics, default loop route & Finish & Save modal.

use leptos::prelude::*;
use paincave_core::protocol::{
    BridgeCommand, SensorConnectionState, WorkoutExecutionState, WorkoutStepMode,
};
use paincave_core::routes::haversine_meters;
use paincave_core::workout::{AnyWorkoutSpec, flatten_workout};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::api::client::{
    get_default_route, get_route, get_routes, get_strava_status, get_workouts,
};
use crate::api::{AthleteThreshold, RouteRecord, WorkoutRecord};
use crate::audio_cues::{play_countdown_beep, play_transition_chime};
use crate::bridge_client::wasm::BridgeHandle;
use crate::chart_math::classify_power_zone;
use crate::components::activity_detail_modal::ActivityDetailModal;
use crate::components::finish_ride_modal::FinishRideModal;
use crate::components::live_workout_chart::LiveWorkoutChart;
use crate::components::maplibre_map::MapLibreMap;
use crate::components::route_elevation_map::RouteElevationMap;
use crate::i18n::{Locale, tr, tr_category, tr_sport};
use crate::pages::routes::RoutesPage;
use crate::pages::shared::launch_workout_on_trainer;
use crate::state_helpers::{
    AppRoute, CadenceFeedback, evaluate_cadence_feedback, format_duration_clock,
    is_synthetic_sim_cue,
};
use crate::workout_filters::{
    CATEGORY_FILTER_OPTIONS, DURATION_FILTER_OPTIONS, DurationFilter, INTENSITY_FILTER_OPTIONS,
    IntensityFilter, SORT_FILTER_OPTIONS, WorkoutFilterCriteria, WorkoutSort,
};

fn release_wakelock(sentinel_slot: StoredValue<Option<wasm_bindgen::JsValue>, LocalStorage>) {
    let sentinel = sentinel_slot.try_update_value(|slot| slot.take()).flatten();
    if let Some(s) = sentinel
        && let Ok(rel_fn) = js_sys::Reflect::get(&s, &"release".into())
        && let Ok(f) = rel_fn.dyn_into::<js_sys::Function>()
    {
        let _ = f.call0(&s);
    }
}

fn toggle_fullscreen_and_wakelock(
    want_fs: bool,
    sentinel_slot: StoredValue<Option<wasm_bindgen::JsValue>, LocalStorage>,
) {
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
            && let Ok(promise_val) = f.call1(&wl, &"screen".into())
            && let Ok(promise) = promise_val.dyn_into::<js_sys::Promise>()
        {
            spawn_local(async move {
                if let Ok(sentinel) = JsFuture::from(promise).await {
                    let stored = sentinel_slot
                        .try_update_value(|slot| {
                            if let Some(prev) = slot.replace(sentinel.clone())
                                && let Ok(rel_fn) = js_sys::Reflect::get(&prev, &"release".into())
                                && let Ok(rf) = rel_fn.dyn_into::<js_sys::Function>()
                            {
                                let _ = rf.call0(&prev);
                            }
                        })
                        .is_some();
                    if !stored
                        && let Ok(rel_fn) = js_sys::Reflect::get(&sentinel, &"release".into())
                        && let Ok(rf) = rel_fn.dyn_into::<js_sys::Function>()
                    {
                        let _ = rf.call0(&sentinel);
                    }
                }
            });
        }
    } else {
        release_wakelock(sentinel_slot);
        if doc.fullscreen_element().is_some()
            && let Ok(exit_fn) = js_sys::Reflect::get(&doc, &"exitFullscreen".into())
            && let Ok(f) = exit_fn.dyn_into::<js_sys::Function>()
        {
            let _ = f.call0(&doc);
        }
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
    let wake_lock_sentinel = StoredValue::new_local(Option::<wasm_bindgen::JsValue>::None);
    let manual_watts = RwSignal::new(200_u16);
    let manual_grade = RwSignal::new(2.0_f64);
    let manual_res = RwSignal::new(25.0_f64);
    let sim_difficulty = RwSignal::new(100_u8);
    let ws_input = RwSignal::new(bridge.url());
    let mode_override = RwSignal::new(Option::<WorkoutStepMode>::None);
    let manual_mode_active = RwSignal::new(false);
    let show_workout_picker = RwSignal::new(false);
    let selected_workout_id = RwSignal::new(Option::<String>::None);
    let workout_search = RwSignal::new(String::new());
    let workout_category = RwSignal::new("all".to_owned());
    let workout_duration = RwSignal::new(DurationFilter::All);
    let workout_intensity = RwSignal::new(IntensityFilter::All);
    let workout_sort = RwSignal::new(WorkoutSort::Recent);

    let show_finish_modal = RwSignal::new(false);
    let auto_prompted_uuid = RwSignal::new(Option::<String>::None);
    let review_ride_uuid = RwSignal::new(Option::<String>::None);
    let confirm_hud_discard = RwSignal::new(false);
    let default_autoloaded = RwSignal::new(false);

    let strava_connected = RwSignal::new(false);
    let cycling_workouts = RwSignal::new(Vec::<WorkoutRecord>::new());
    let avail_routes = RwSignal::new(Vec::<RouteRecord>::new());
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
                    let _ = mode_override.try_set(Some(WorkoutStepMode::Slope));
                }
                Err(e) => {
                    let _ = quick_error.try_set(Some(e));
                }
            }
        });
    };

    Effect::new(move |_| {
        spawn_local(async move {
            let connected = get_strava_status().await.connected;
            let _ = strava_connected.try_set(connected);
        });
        spawn_local(async move {
            if let Ok(wkts) = get_workouts().await {
                let cycling: Vec<WorkoutRecord> = wkts
                    .into_iter()
                    .filter(|w| w.effective_sport() == "cycling")
                    .collect();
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
    let weight_kg_sig = Signal::derive(move || latest_thresholds.get().and_then(|t| t.weight_kg));
    let active_mode_sig = Memo::new(move |_| {
        mode_override
            .get()
            .or_else(|| bridge.snapshot.get().telemetry.map(|t| t.mode))
    });
    let stage_is_sim = Memo::new(move |_| active_mode_sig.get() == Some(WorkoutStepMode::Slope));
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
                let mode = active_mode_sig.get_untracked();
                if mode == Some(WorkoutStepMode::Slope) {
                    if snap.loaded_route.is_some() && !manual_mode_active.get_untracked() {
                        let next = sim_difficulty
                            .get_untracked()
                            .saturating_add(5)
                            .clamp(10, 100);
                        sim_difficulty.set(next);
                        bridge.send(BridgeCommand::SetRouteMode {
                            sim_mode: true,
                            trainer_difficulty_pct: Some(next),
                        });
                    } else {
                        let next = (manual_grade.get_untracked() + 0.5).clamp(-10.0, 20.0);
                        manual_grade.set(next);
                        bridge.send(BridgeCommand::SetManualTarget {
                            mode: WorkoutStepMode::Slope,
                            watts: None,
                            grade_pct: Some(next),
                            resistance_pct: None,
                        });
                    }
                } else {
                    bridge.send(BridgeCommand::SetErgBias {
                        bias_pct: bias.saturating_add(5).min(150),
                    });
                }
            }
            "ArrowDown" => {
                ev.prevent_default();
                let mode = active_mode_sig.get_untracked();
                if mode == Some(WorkoutStepMode::Slope) {
                    if snap.loaded_route.is_some() && !manual_mode_active.get_untracked() {
                        let next = sim_difficulty
                            .get_untracked()
                            .saturating_sub(5)
                            .clamp(10, 100);
                        sim_difficulty.set(next);
                        bridge.send(BridgeCommand::SetRouteMode {
                            sim_mode: true,
                            trainer_difficulty_pct: Some(next),
                        });
                    } else {
                        let next = (manual_grade.get_untracked() - 0.5).clamp(-10.0, 20.0);
                        manual_grade.set(next);
                        bridge.send(BridgeCommand::SetManualTarget {
                            mode: WorkoutStepMode::Slope,
                            watts: None,
                            grade_pct: Some(next),
                            resistance_pct: None,
                        });
                    }
                } else {
                    bridge.send(BridgeCommand::SetErgBias {
                        bias_pct: bias.saturating_sub(5).max(50),
                    });
                }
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
                toggle_fullscreen_and_wakelock(next, wake_lock_sentinel);
            }
            "Escape" if fullscreen_hud.get_untracked() => {
                fullscreen_hud.set(false);
                toggle_fullscreen_and_wakelock(false, wake_lock_sentinel);
            }
            _ => {}
        }
    };

    let keys = window_event_listener(leptos::ev::keydown, on_keydown);
    let fs_change = window_event_listener(leptos::ev::fullscreenchange, move |_| {
        let is_fs = web_sys::window()
            .and_then(|w| w.document())
            .is_some_and(|d| d.fullscreen_element().is_some());
        if !is_fs && fullscreen_hud.try_get_untracked() == Some(true) {
            let _ = fullscreen_hud.try_set(false);
            release_wakelock(wake_lock_sentinel);
        }
    });
    on_cleanup(move || {
        keys.remove();
        fs_change.remove();
        release_wakelock(wake_lock_sentinel);
    });

    view! {
        <div
            class=move || if fullscreen_hud.get() { "pc-fullscreen-hud pc-stack" } else { "pc-stack" }
        >
            // Header + Sensor Status Strip
            <div class="pc-card pc-between pc-trainer-status" style="gap: 0.6rem;">
                <div>
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm pc-btn-secondary pc-page-back"
                        on:click=move |_| on_navigate.run(AppRoute::Overview)
                    >
                        {move || tr(locale.get(), "nav.back_to_overview")}
                    </button>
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
                                    toggle_fullscreen_and_wakelock(next, wake_lock_sentinel);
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

            // Compact workout & route selection strip
            <Show when=move || {
                let snap = bridge.snapshot.get();
                !fullscreen_hud.get() && !snap.has_active_ride()
            }>
                <div class="pc-card pc-trainer-selector">
                    <div class="pc-trainer-selector-bar">
                        <button
                            type="button"
                            class=move || if show_workout_picker.get() { "pc-btn pc-btn-primary" } else { "pc-btn" }
                            on:click=move |_| show_workout_picker.update(|open| *open = !*open)
                        >
                            {move || tr(locale.get(), "ride.select_workout")}
                        </button>

                        <Show when=move || !avail_routes.get().is_empty()>
                            <select
                                class="pc-select"
                                aria-label=move || tr(locale.get(), "ride.select_route")
                                prop:value=move || quick_route_id.get()
                                on:change=move |ev| {
                                    let rid = event_target_value(&ev);
                                    quick_route_id.set(rid.clone());
                                    if rid.is_empty() {
                                        return;
                                    }
                                    manual_mode_active.set(false);
                                    if bridge.snapshot.get_untracked().has_active_ride() {
                                        quick_error.set(Some(tr(locale.get_untracked(), "ride.active_ride_guard").to_owned()));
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
                                                mode_override.set(Some(WorkoutStepMode::Slope));
                                            }
                                            Err(e) => {
                                                let _ = quick_error.try_set(Some(e));
                                            }
                                        }
                                    });
                                }
                            >
                                {move || avail_routes.get().into_iter().map(|r| view! {
                                    <option value=r.id.clone()>{r.name}</option>
                                }).collect_view()}
                            </select>
                        </Show>

                        <Show when=move || {
                            bridge.snapshot.get().telemetry.as_ref().is_some_and(|t| t.state == WorkoutExecutionState::Armed)
                        }>
                            <button
                                type="button"
                                class="pc-btn pc-btn-sm"
                                on:click=move |_| {
                                    bridge.send(BridgeCommand::Discard);
                                }
                            >
                                {move || tr(locale.get(), "common.clear")}
                            </button>
                        </Show>
                    </div>

                    <Show when=move || show_workout_picker.get()>
                        <div class="pc-trainer-workout-picker">
                            <div class="pc-between">
                                <div>
                                    <strong>{move || tr(locale.get(), "ride.select_workout")}</strong>
                                    <div class="pc-muted" style="font-size: 0.78rem;">
                                        {move || tr(locale.get(), "workouts.subtitle")}
                                    </div>
                                </div>
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm"
                                    on:click=move |_| show_workout_picker.set(false)
                                >
                                    {move || tr(locale.get(), "common.close")}
                                </button>
                            </div>

                            <div class="pc-trainer-workout-filters">
                                <input
                                    type="search"
                                    class="pc-input"
                                    placeholder=move || tr(locale.get(), "workouts.search_placeholder")
                                    prop:value=move || workout_search.get()
                                    on:input=move |ev| workout_search.set(event_target_value(&ev))
                                />
                                <select
                                    class="pc-select"
                                    prop:value=move || workout_category.get()
                                    on:change=move |ev| workout_category.set(event_target_value(&ev))
                                >
                                    {CATEGORY_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                                <select
                                    class="pc-select"
                                    prop:value=move || workout_duration.get().as_str()
                                    on:change=move |ev| workout_duration.set(DurationFilter::from_code(&event_target_value(&ev)))
                                >
                                    {DURATION_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                                <select
                                    class="pc-select"
                                    prop:value=move || workout_intensity.get().as_str()
                                    on:change=move |ev| workout_intensity.set(IntensityFilter::from_code(&event_target_value(&ev)))
                                >
                                    {INTENSITY_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                                <select
                                    class="pc-select"
                                    prop:value=move || workout_sort.get().as_str()
                                    on:change=move |ev| workout_sort.set(WorkoutSort::from_code(&event_target_value(&ev)))
                                >
                                    {SORT_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                            </div>

                            {move || {
                                let criteria = WorkoutFilterCriteria {
                                    query: workout_search.get(),
                                    sport: "cycling".to_owned(),
                                    category: workout_category.get(),
                                    duration: workout_duration.get(),
                                    intensity: workout_intensity.get(),
                                    sort: workout_sort.get(),
                                };
                                let filtered = criteria.filter_and_sort_workouts(&cycling_workouts.get());
                                let loc = locale.get();
                                if filtered.is_empty() {
                                    return view! {
                                        <div class="pc-card">
                                            <p class="pc-muted">{tr(loc, "workouts.empty")}</p>
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click=move |_| {
                                                    workout_search.set(String::new());
                                                    workout_category.set("all".to_owned());
                                                    workout_duration.set(DurationFilter::All);
                                                    workout_intensity.set(IntensityFilter::All);
                                                    workout_sort.set(WorkoutSort::Recent);
                                                }
                                            >
                                                {tr(loc, "workouts.reset_filters")}
                                            </button>
                                        </div>
                                    }.into_any();
                                }

                                view! {
                                    <div class="pc-trainer-workout-grid">
                                        {filtered.into_iter().map(|w| {
                                            let wid = w.id.clone();
                                            let wid_launch = w.id.clone();
                                            let wid_class = w.id.clone();
                                            let cycling_steps = match w.parsed_spec() {
                                                Some(AnyWorkoutSpec::Cycling(ref spec)) => flatten_workout(spec, ftp_sig.get_untracked()).ok(),
                                                _ => None,
                                            };
                                            view! {
                                                <button
                                                    type="button"
                                                    class=move || if selected_workout_id.get().as_deref() == Some(wid_class.as_str()) {
                                                        "pc-trainer-workout-card pc-trainer-workout-card-selected"
                                                    } else {
                                                        "pc-trainer-workout-card"
                                                    }
                                                    on:click=move |_| {
                                                        selected_workout_id.set(Some(wid.clone()));
                                                        quick_error.set(None);
                                                        manual_mode_active.set(false);
                                                        mode_override.set(Some(WorkoutStepMode::Erg));
                                                        let wid = wid_launch.clone();
                                                        let loc_now = locale.get_untracked();
                                                        spawn_local(async move {
                                                            if let Err(e) = launch_workout_on_trainer(wid, None, loc_now, bridge, on_navigate).await {
                                                                let _ = quick_error.try_set(Some(e));
                                                            }
                                                        });
                                                    }
                                                >
                                                    <div class="pc-trainer-workout-card-head">
                                                        <div class="pc-row">
                                                            <span class="pc-pill">{tr_sport(loc, w.effective_sport())}</span>
                                                            <span class="pc-pill">{tr_category(loc, &w.category)}</span>
                                                        </div>
                                                        <span class="pc-muted" style="font-size: 0.78rem;">
                                                            {format_duration_clock(w.duration_s)}
                                                            {w.predicted_tss.map(|t| format!(" · {:.0} TSS", t)).unwrap_or_default()}
                                                        </span>
                                                    </div>
                                                    <strong class="pc-trainer-workout-card-title">{w.name.clone()}</strong>
                                                    {(!w.description.is_empty()).then(|| view! {
                                                        <span class="pc-muted pc-trainer-workout-card-description">{w.description.clone()}</span>
                                                    })}
                                                    {cycling_steps.map(|steps| {
                                                        let selected_steps = steps.clone();
                                                        let compact_steps = steps.clone();
                                                        let wid_selected = wid.clone();
                                                        let wid_compact = wid.clone();
                                                        let selected_step_sig = RwSignal::new(selected_steps);
                                                        let compact_step_sig = RwSignal::new(compact_steps);
                                                        let selected_step_signal =
                                                            Signal::derive(move || selected_step_sig.get());
                                                        let compact_step_signal =
                                                            Signal::derive(move || compact_step_sig.get());
                                                        view! {
                                                            <>
                                                                <Show when=move || selected_workout_id.get().as_deref() == Some(wid_selected.as_str())>
                                                                    <LiveWorkoutChart
                                                                        steps=selected_step_signal
                                                                        ftp_watts=ftp_sig
                                                                        height=220.0
                                                                        interactive=true
                                                                        compact=false
                                                                        locale=locale
                                                                    />
                                                                </Show>
                                                                <Show when=move || selected_workout_id.get().as_deref() != Some(wid_compact.as_str())>
                                                                    <LiveWorkoutChart
                                                                        steps=compact_step_signal
                                                                        ftp_watts=ftp_sig
                                                                        height=105.0
                                                                        interactive=true
                                                                        compact=true
                                                                        locale=locale
                                                                    />
                                                                </Show>
                                                            </>
                                                        }
                                                    })}
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>
                                }.into_any()
                            }}
                        </div>
                    </Show>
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
                        <Show when=move || bridge.snapshot.get().loaded_route.is_some()>
                            <button
                                type="button"
                                class="pc-btn pc-btn-sm pc-btn-primary"
                                on:click=move |_| { bridge.send(BridgeCommand::ContinueOnRoute); }
                            >{move || tr(locale.get(), "ride.continue_route")}</button>
                        </Show>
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
                let open_ended_route =
                    t.as_ref().is_some_and(|v| v.synthetic_route && v.total_steps <= 1);
                let rem = t.as_ref().map_or(0, |v| v.step_remaining_s);
                let bias = t.as_ref().map_or(100, |v| v.erg_bias_pct);
                let weight_kg = weight_kg_sig.get();
                let watts_per_kg = watts
                    .zip(weight_kg)
                    .and_then(|(w, kg)| {
                        if kg > 0.0 {
                            Some(f64::from(w) / kg)
                        } else {
                            None
                        }
                    });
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
                    <div class=move || if open_ended_route { "pc-grid pc-grid-5" } else { "pc-grid pc-grid-6" }>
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
                            <div class="pc-kpi-label">{tr(loc, "ride.watts_per_kg")}</div>
                            <div class="pc-hud-value">
                                {watts_per_kg.map_or_else(|| "--".to_owned(), |value| format!("{value:.2}"))}
                            </div>
                            <div class="pc-muted" style="font-size: 0.8rem;">"W/kg"</div>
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
                        <Show when=move || !open_ended_route>
                            <div class="pc-card pc-hud-kpi">
                                <div class="pc-kpi-label">{step_lbl.clone()}</div>
                                <div class="pc-hud-value">{format_duration_clock(rem)}</div>
                            </div>
                        </Show>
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
            <div class=move || if stage_is_sim.get() && has_map_points.get() { "pc-ride-stage pc-ride-stage-sim" } else { "pc-ride-stage pc-ride-stage-solo" }>
                <Show when=move || !stage_is_sim.get() || !has_map_points.get()>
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
                </Show>

                <Show when=move || stage_is_sim.get() && has_map_points.get()>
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
                            height=440.0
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
                                        {if route_loaded {
                                            view! {
                                                <button class="pc-btn pc-btn-primary" on:click=move |_| { bridge.send(BridgeCommand::ContinueOnRoute); }>{tr(loc, "ride.continue_route")}</button>
                                            }.into_any()
                                        } else {
                                            view! { <span></span> }.into_any()
                                        }}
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
                                            manual_mode_active.set(false);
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
                                            manual_mode_active.set(false);
                                            mode_override.set(Some(WorkoutStepMode::Slope));
                                            bridge.send(BridgeCommand::SetRouteMode {
                                                sim_mode: true,
                                                trainer_difficulty_pct: Some(sim_difficulty.get_untracked().clamp(10, 100)),
                                            });
                                        }
                                    >{tr(loc, "ride.mode_sim")}</button>
                                    <button
                                        type="button"
                                        class=move || if manual_mode_active.get() { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                        on:click=move |_| {
                                            manual_mode_active.set(true);
                                        }
                                    >{tr(loc, "activity.source_manual")}</button>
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

                <Show when=move || manual_mode_active.get()>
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
                                    manual_mode_active.set(false);
                                    mode_override.set(None);
                                    bridge.send(BridgeCommand::ClearManualTarget);
                                }
                            >{move || tr(locale.get(), "ride.return_auto")}</button>
                        </div>
                    </div>
                    <div class="pc-muted" style="font-size: 0.78rem;">
                        {move || tr(locale.get(), "ride.shortcuts_hint")}
                    </div>
                </Show>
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
