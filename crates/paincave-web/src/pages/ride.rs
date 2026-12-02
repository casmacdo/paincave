//! Live Indoor Ride HUD: 1Hz telemetry, cadence feedback, ERG/Slope/Resistance, shortcuts, cues.

use leptos::prelude::*;
use paincave_core::protocol::{
    BridgeCommand, SensorConnectionState, WorkoutExecutionState, WorkoutStepMode,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use crate::api::AthleteThreshold;
use crate::api::client::get_strava_status;
use crate::audio_cues::{play_countdown_beep, play_transition_chime};
use crate::bridge_client::wasm::BridgeHandle;
use crate::components::live_workout_chart::LiveWorkoutChart;
use crate::components::maplibre_map::MapLibreMap;
use crate::components::post_ride_modal::PostRideModal;
use crate::components::route_elevation_map::RouteElevationMap;
use crate::i18n::{Locale, tr};
use crate::state_helpers::{
    CadenceFeedback, evaluate_cadence_feedback, format_duration_clock, is_synthetic_sim_cue,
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
) -> impl IntoView {
    let fullscreen_hud = RwSignal::new(false);
    let manual_watts = RwSignal::new(200_u16);
    let manual_grade = RwSignal::new(2.0_f64);
    let manual_res = RwSignal::new(25.0_f64);
    let saved_modal_uuid = RwSignal::new(Option::<String>::None);
    let last_shown_saved_uuid = RwSignal::new(Option::<String>::None);
    let strava_connected = RwSignal::new(false);

    Effect::new(move |_| {
        spawn_local(async move {
            strava_connected.set(get_strava_status().await.connected);
        });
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

    // Open PostRideModal when a new RideSaved arrives
    Effect::new(move |_| {
        let snap = bridge.snapshot.get();
        if let Some(ref saved) = snap.last_saved
            && last_shown_saved_uuid.get_untracked().as_deref() != Some(&saved.ride_uuid)
        {
            last_shown_saved_uuid.set(Some(saved.ride_uuid.clone()));
            saved_modal_uuid.set(Some(saved.ride_uuid.clone()));
        }
    });

    let ftp_sig = Signal::derive(move || {
        latest_thresholds
            .get()
            .and_then(|t| t.ftp_watts)
            .unwrap_or(250)
    });
    let steps_sig = Signal::derive(move || bridge.snapshot.get().loaded_steps);
    let elapsed_sig =
        Signal::derive(move || bridge.snapshot.get().telemetry.map_or(0, |t| t.elapsed_s));
    let history_sig = Signal::derive(move || bridge.snapshot.get().live_history);
    let route_points_sig = Signal::derive(move || {
        bridge
            .snapshot
            .get()
            .loaded_route
            .map(|r| r.points)
            .unwrap_or_default()
    });
    let map_points_sig = Signal::derive(move || {
        route_points_sig
            .get()
            .into_iter()
            .map(|point| (point.lon_deg, point.lat_deg))
            .collect()
    });
    let rider_dist_sig =
        Signal::derive(move || bridge.snapshot.get().telemetry.and_then(|t| t.distance_m));
    let loc_sig = Signal::derive(move || locale.get());

    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if saved_modal_uuid.get_untracked().is_some() {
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
                    Some(WorkoutExecutionState::Paused)
                    | Some(WorkoutExecutionState::AutoPaused) => {
                        bridge.send(BridgeCommand::Resume);
                    }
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

    let _keys = window_event_listener(leptos::ev::keydown, on_keydown);

    view! {
        <div
            class=move || if fullscreen_hud.get() { "pc-fullscreen-hud pc-stack" } else { "pc-stack" }
        >
            // Header + Status Strip
            <div class="pc-card pc-between">
                <div>
                    <div class="pc-row">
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
                            view! {
                                <>
                                    <span class=if tr_ok { "pc-pill pc-pill-green" } else { "pc-pill" }>
                                        {if tr_ok { tr(loc, "ride.trainer_ready") } else { tr(loc, "ride.trainer_waiting") }}
                                    </span>
                                    <span class=if hr_ok { "pc-pill pc-pill-green" } else { "pc-pill" }>
                                        {if hr_ok { tr(loc, "ride.hr_connected") } else { tr(loc, "ride.hr_waiting") }}
                                    </span>
                                </>
                            }
                        }}
                    </div>
                    {move || bridge.snapshot.get().last_error.map(|e| view! {
                        <div class="pc-alert pc-alert-error" style="margin-top: 0.45rem; margin-bottom: 0;">{e}</div>
                    })}
                </div>
                <div class="pc-row">
                    <button class="pc-btn pc-btn-sm" on:click=move |_| { bridge.send(BridgeCommand::ScanSensors); }>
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
            </div>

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
                    if total == 0 {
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
                                <div class="pc-between" style="font-size: 0.84rem;">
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

            // Live 1Hz Telemetry Grid
            {move || {
                let loc = locale.get();
                let snap = bridge.snapshot.get();
                let t = snap.telemetry;
                let watts = t.as_ref().and_then(|v| v.watts_3s.or(v.watts));
                let target_w = t.as_ref().and_then(|v| v.target_watts);
                let grade = t.as_ref().and_then(|v| v.grade_pct.or(v.target_grade_pct));
                let hr = t.as_ref().and_then(|v| v.hr_bpm);
                let cad = t.as_ref().and_then(|v| v.cadence_rpm);
                let target_cad = t.as_ref().and_then(|v| v.target_cadence_rpm);
                let speed = t.as_ref().and_then(|v| v.speed_kph);
                let elapsed = t.as_ref().map_or(0, |v| v.elapsed_s);
                let rem = t.as_ref().map_or(0, |v| v.step_remaining_s);
                let bias = t.as_ref().map_or(100, |v| v.erg_bias_pct);
                let step_lbl = t
                    .as_ref()
                    .and_then(|v| v.step_label.clone())
                    .unwrap_or_else(|| tr(loc, "ride.ready").to_owned());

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
                        <div class="pc-card">
                            <div class="pc-kpi-label">{tr(loc, "ride.power_3s")}</div>
                            <div class="pc-hud-value">{watts.map_or_else(|| "--".to_owned(), |w| format!("{w} W"))}</div>
                            <div class="pc-muted" style="font-size: 0.8rem;">
                                {target_w.map(|tw| format!("{} {tw} W ({bias}%)", tr(loc, "ride.target_label")))
                                    .or_else(|| grade.map(|g| format!("{} {g:.1}%", tr(loc, "ride.grade_label"))))
                                    .unwrap_or_default()}
                            </div>
                        </div>
                        <div class="pc-card">
                            <div class="pc-kpi-label">{tr(loc, "common.heart_rate")}</div>
                            <div class="pc-hud-value">{hr.map_or_else(|| "--".to_owned(), |h| format!("{h}"))}</div>
                            <div class="pc-muted" style="font-size: 0.8rem;">"bpm"</div>
                        </div>
                        <div class="pc-card">
                            <div class="pc-kpi-label">{tr(loc, "common.cadence")}</div>
                            <div class="pc-hud-value">{cad.map_or_else(|| "--".to_owned(), |c| format!("{c}"))}</div>
                            <div>{cad_badge.map(|(cls, msg)| view! { <span class=cls>{msg}</span> })}</div>
                        </div>
                        <div class="pc-card">
                            <div class="pc-kpi-label">{step_lbl}</div>
                            <div class="pc-hud-value">{format_duration_clock(rem)}</div>
                            <div class="pc-muted" style="font-size: 0.8rem;">{format!("{} {}", tr(loc, "ride.elapsed"), format_duration_clock(elapsed))}</div>
                        </div>
                        <div class="pc-card">
                            <div class="pc-kpi-label">{tr(loc, "common.speed")}</div>
                            <div class="pc-hud-value">{speed.map_or_else(|| "--".to_owned(), |s| format!("{s:.1}"))}</div>
                            <div class="pc-muted" style="font-size: 0.8rem;">"km/h"</div>
                        </div>
                    </div>
                }
            }}

            <LiveWorkoutChart
                steps=steps_sig
                ftp_watts=ftp_sig
                elapsed_s=elapsed_sig
                history=history_sig
                height=210.0
                interactive=true
                locale=loc_sig
            />

            <Show when=move || !route_points_sig.get().is_empty()>
                <RouteElevationMap points=route_points_sig rider_distance_m=rider_dist_sig locale=loc_sig />
                <MapLibreMap points=map_points_sig locale=loc_sig height=300.0 />
            </Show>

            // Workout Transport & ERG Bias + Manual Target Controls
            <div class="pc-card pc-stack">
                {move || {
                    let loc = locale.get();
                    let snap = bridge.snapshot.get();
                    let st = snap.telemetry.as_ref().map(|t| t.state);
                    let bias = snap.telemetry.as_ref().map_or(100, |t| t.erg_bias_pct);
                    view! {
                        <div class="pc-between">
                            <div class="pc-row">
                                {match st {
                                    Some(WorkoutExecutionState::Running) => view! {
                                        <button class="pc-btn pc-btn-primary" on:click=move |_| { bridge.send(BridgeCommand::Pause); }>{tr(loc, "ride.pause_btn")}</button>
                                    }.into_any(),
                                    Some(WorkoutExecutionState::Paused) | Some(WorkoutExecutionState::AutoPaused) => view! {
                                        <button class="pc-btn pc-btn-primary" on:click=move |_| { bridge.send(BridgeCommand::Resume); }>{tr(loc, "ride.resume_btn")}</button>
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
                            <div class="pc-row">
                                <button
                                    class="pc-btn pc-btn-primary"
                                    on:click=move |_| {
                                        bridge.send(BridgeCommand::StopAndSave { rpe: None, feel: None, notes: None });
                                    }
                                >{tr(loc, "ride.stop_save_btn")}</button>
                                <button
                                    class="pc-btn pc-btn-danger"
                                    on:click=move |_| { bridge.send(BridgeCommand::Discard); }
                                >{tr(loc, "ride.discard_btn")}</button>
                            </div>
                        </div>
                    }
                }}

                <hr class="pc-divider" />
                <div class="pc-grid pc-grid-3">
                    <div class="pc-row">
                        <input type="number" class="pc-input" style="max-width: 95px;" prop:value=move || manual_watts.get().to_string() on:input=move |ev| {
                            if let Ok(v) = event_target_value(&ev).parse::<u16>() { manual_watts.set(v); }
                        } />
                        <button class="pc-btn pc-btn-sm" on:click=move |_| {
                            bridge.send(BridgeCommand::SetManualTarget {
                                mode: WorkoutStepMode::Erg,
                                watts: Some(manual_watts.get()),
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
                            bridge.send(BridgeCommand::SetManualTarget {
                                mode: WorkoutStepMode::Slope,
                                watts: None,
                                grade_pct: Some(manual_grade.get()),
                                resistance_pct: None,
                            });
                        }>{move || tr(locale.get(), "ride.set_slope")}</button>
                    </div>
                    <div class="pc-row">
                        <input type="number" step="5" class="pc-input" style="max-width: 95px;" prop:value=move || format!("{:.0}", manual_res.get()) on:input=move |ev| {
                            if let Ok(v) = event_target_value(&ev).parse::<f64>() { manual_res.set(v); }
                        } />
                        <button class="pc-btn pc-btn-sm" on:click=move |_| {
                            bridge.send(BridgeCommand::SetManualTarget {
                                mode: WorkoutStepMode::Resistance,
                                watts: None,
                                grade_pct: None,
                                resistance_pct: Some(manual_res.get()),
                            });
                        }>{move || tr(locale.get(), "ride.set_resistance")}</button>
                    </div>
                </div>
                <div class="pc-muted" style="font-size: 0.78rem;">
                    {move || tr(locale.get(), "ride.shortcuts_hint")}
                </div>
            </div>

            {move || saved_modal_uuid.get().map(|uuid| view! {
                <PostRideModal
                    ride_uuid=uuid
                    locale=locale
                    strava_connected=strava_connected.get()
                    on_close=Callback::new(move |_| {
                        saved_modal_uuid.set(None);
                        bridge.clear_saved_ride();
                    })
                    on_saved=Callback::new(move |_| {
                        saved_modal_uuid.set(None);
                        bridge.clear_saved_ride();
                    })
                />
            })}
        </div>
    }
}
