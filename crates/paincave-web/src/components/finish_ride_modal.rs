//! Live Finish, Review & Upload modal: inspect metrics before saving, keep ride live on dismiss.

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use paincave_core::protocol::{
    BridgeCommand, RideUploadSummary, UploadStatus, WorkoutExecutionState,
};
use wasm_bindgen_futures::spawn_local;

use crate::bridge_client::wasm::BridgeHandle;
use crate::calendar_templates::rpe_descriptor;
use crate::chart_math::{build_power_zone_bars, format_mmp_duration};
use crate::components::live_workout_chart::LiveWorkoutChart;
use crate::components::maplibre_map::MapLibreMap;
use crate::i18n::{Locale, tr, tr_status};
use crate::state_helpers::{format_duration_clock, sleep_ms};

#[derive(Debug, Clone, PartialEq)]
enum FinishPhase {
    Review,
    Saving,
    Result {
        ride_uuid: String,
        status: UploadStatus,
        error: Option<String>,
        strava_status: Option<String>,
    },
}

#[derive(Debug, Clone)]
struct DisplayKpis {
    duration_s: u32,
    np_watts: Option<u16>,
    avg_power: Option<u16>,
    intensity_factor: Option<f64>,
    tss: f64,
    avg_hr: Option<u16>,
    max_hr: Option<u16>,
    work_kj: f64,
    avg_cadence: Option<u16>,
    distance_m: Option<f64>,
    elevation_gain_m: Option<f64>,
    compliance_pct: Option<f64>,
}

fn fallback_kpis_from_snapshot(
    snap: &crate::bridge_client::BridgeClientSnapshot,
    ftp_watts: u16,
) -> DisplayKpis {
    let dur = snap.telemetry.as_ref().map_or_else(
        || {
            snap.live_history
                .last()
                .map_or(0, |p| p.t_s.saturating_add(1))
        },
        |t| t.elapsed_s,
    );
    let mut w_sum = 0_u64;
    let mut w_cnt = 0_u64;
    let mut hr_sum = 0_u64;
    let mut hr_cnt = 0_u64;
    let mut hr_max: Option<u16> = None;
    for pt in &snap.live_history {
        if let Some(w) = pt.watts {
            w_sum += u64::from(w);
            w_cnt += 1;
        }
        if let Some(h) = pt.hr_bpm {
            let h16 = u16::from(h);
            hr_sum += u64::from(h16);
            hr_cnt += 1;
            hr_max = Some(hr_max.map_or(h16, |cur| cur.max(h16)));
        }
    }
    let avg_power = (w_cnt > 0).then(|| (w_sum / w_cnt) as u16);
    let work_kj = (w_sum as f64) / 1000.0;
    let ftp_f = f64::from(ftp_watts.max(50));
    let intensity_factor = avg_power.map(|w| f64::from(w) / ftp_f);
    let tss = intensity_factor.map_or(0.0, |if_val| {
        ((f64::from(dur) * f64::from(avg_power.unwrap_or(0)) * if_val) / (ftp_f * 36.0)).max(0.0)
    });
    DisplayKpis {
        duration_s: dur,
        np_watts: avg_power,
        avg_power,
        intensity_factor,
        tss,
        avg_hr: (hr_cnt > 0).then(|| (hr_sum / hr_cnt) as u16),
        max_hr: hr_max,
        work_kj,
        avg_cadence: snap
            .telemetry
            .as_ref()
            .and_then(|t| t.cadence_rpm.map(u16::from)),
        distance_m: snap.telemetry.as_ref().and_then(|t| t.distance_m),
        elevation_gain_m: None,
        compliance_pct: None,
    }
}

fn kpis_from_summary(s: &RideUploadSummary) -> DisplayKpis {
    DisplayKpis {
        duration_s: s.duration_s,
        np_watts: s.np_watts,
        avg_power: s.avg_power,
        intensity_factor: s.intensity_factor,
        tss: s.tss,
        avg_hr: s.avg_hr,
        max_hr: s.max_hr,
        work_kj: s.work_kj,
        avg_cadence: s.avg_cadence,
        distance_m: s.distance_m,
        elevation_gain_m: s.elevation_gain_m,
        compliance_pct: s.compliance_pct,
    }
}

#[component]
pub fn FinishRideModal(
    bridge: BridgeHandle,
    locale: RwSignal<Locale>,
    ftp_watts: Signal<u16>,
    strava_connected: Signal<bool>,
    on_close: Callback<()>,
    on_view_activity: Callback<String>,
) -> impl IntoView {
    let initial_snap = bridge.snapshot.get_untracked();
    let initial_title = initial_snap
        .summary_preview
        .as_ref()
        .map(|p| p.summary.name.clone())
        .or_else(|| initial_snap.loaded_workout_name.clone())
        .unwrap_or_else(|| tr(locale.get_untracked(), "ride.free_ride").to_owned());

    let phase = RwSignal::new(FinishPhase::Review);
    let title_input = RwSignal::new(initial_title);
    let title_edited = RwSignal::new(false);
    let rpe = RwSignal::new(Some(7_u8));
    let want_strava = RwSignal::new(true);
    let confirm_discard = RwSignal::new(false);
    let error_msg = RwSignal::new(Option::<String>::None);

    let baseline_saved_uuid = RwSignal::new(initial_snap.last_saved.map(|s| s.ride_uuid));
    let expected_ride_uuid = RwSignal::new(initial_snap.telemetry.and_then(|t| t.ride_uuid));
    let pending_saved_uuid = RwSignal::new(Option::<String>::None);
    let error_baseline = RwSignal::new(initial_snap.last_error);
    let save_attempt = RwSignal::new(0_u64);

    let dismiss_modal = move || match phase.get_untracked() {
        FinishPhase::Review => {
            on_close.run(());
        }
        FinishPhase::Result { .. } => {
            bridge.clear_saved_ride();
            on_close.run(());
        }
        FinishPhase::Saving => {}
    };

    let esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            dismiss_modal();
        }
    });
    on_cleanup(move || esc.remove());

    let summary_preview_memo = Memo::new(move |_| bridge.snapshot.get().summary_preview);

    // Keep title synced with summary_preview before user edits it
    Effect::new(move |_| {
        if let Some(ref prev) = summary_preview_memo.get()
            && !title_edited.get_untracked()
            && !prev.summary.name.trim().is_empty()
            && prev.summary.name != title_input.get_untracked()
        {
            title_input.set(prev.summary.name.clone());
        }
    });

    // Track RideSaved, UploadStatusUpdate, and any bridge Error while saving
    Effect::new(move |_| {
        let snap = bridge.snapshot.get();
        if phase.get_untracked() == FinishPhase::Saving
            && snap.last_error.is_some()
            && snap.last_error != error_baseline.get_untracked()
        {
            error_msg.set(snap.last_error.clone());
            phase.set(FinishPhase::Review);
            return;
        }

        if let Some(ref saved) = snap.last_saved
            && baseline_saved_uuid.get_untracked().as_deref() != Some(saved.ride_uuid.as_str())
            && pending_saved_uuid.get_untracked().as_deref() != Some(saved.ride_uuid.as_str())
        {
            let uuid = saved.ride_uuid.clone();
            pending_saved_uuid.set(Some(uuid.clone()));
            if let Some(ref upd) = snap.last_upload_update
                && upd.ride_uuid == uuid
            {
                phase.set(FinishPhase::Result {
                    ride_uuid: uuid,
                    status: upd.upload_status,
                    error: upd.error.clone(),
                    strava_status: upd.strava_upload_status.clone(),
                });
                return;
            }
            // Fallback so modal never stalls if uploader api_url is unconfigured locally
            spawn_local(async move {
                sleep_ms(4000).await;
                if matches!(phase.try_get_untracked(), Some(FinishPhase::Saving)) {
                    let _ = phase.try_set(FinishPhase::Result {
                        ride_uuid: uuid,
                        status: UploadStatus::Queued,
                        error: None,
                        strava_status: None,
                    });
                }
            });
            return;
        }

        if let Some(ref upd) = snap.last_upload_update {
            let matches_pending =
                pending_saved_uuid.get_untracked().as_deref() == Some(upd.ride_uuid.as_str());
            let matches_expected =
                expected_ride_uuid.get_untracked().as_deref() == Some(upd.ride_uuid.as_str());
            if (matches_pending || matches_expected) && phase.get_untracked() != FinishPhase::Review
            {
                phase.set(FinishPhase::Result {
                    ride_uuid: upd.ride_uuid.clone(),
                    status: upd.upload_status,
                    error: upd.error.clone(),
                    strava_status: upd.strava_upload_status.clone(),
                });
            }
        }
    });

    let steps_sig = Memo::new(move |_| bridge.snapshot.get().loaded_steps);
    let elapsed_sig =
        Signal::derive(move || bridge.snapshot.get().telemetry.map_or(0, |t| t.elapsed_s));
    let history_sig = Signal::derive(move || bridge.snapshot.get().live_history);
    let map_points_sig = Memo::new(move |_| {
        bridge
            .snapshot
            .get()
            .loaded_route
            .map(|r| {
                r.points
                    .into_iter()
                    .map(|p| (p.lon_deg, p.lat_deg))
                    .filter(|&(lon, lat)| {
                        lon.is_finite() && lat.is_finite() && !(lon == 0.0 && lat == 0.0)
                    })
                    .collect::<Vec<(f64, f64)>>()
            })
            .unwrap_or_default()
    });
    let has_map_points = Memo::new(move |_| map_points_sig.get().len() >= 2);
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
    let loc_sig = Signal::derive(move || locale.get());

    let on_save_upload = move |_| {
        error_msg.set(None);
        let snap_now = bridge.snapshot.get_untracked();
        error_baseline.set(snap_now.last_error);
        if let Some(uid) = snap_now.telemetry.and_then(|t| t.ride_uuid) {
            expected_ride_uuid.set(Some(uid));
        }
        phase.set(FinishPhase::Saving);
        let attempt = save_attempt.get_untracked().saturating_add(1);
        save_attempt.set(attempt);

        spawn_local(async move {
            sleep_ms(15000).await;
            if save_attempt.try_get_untracked() == Some(attempt)
                && matches!(phase.try_get_untracked(), Some(FinishPhase::Saving))
                && pending_saved_uuid.try_get_untracked().flatten().is_none()
            {
                let _ = error_msg.try_set(Some(
                    tr(
                        locale.try_get_untracked().unwrap_or(Locale::FrCa),
                        "finish.save_timeout",
                    )
                    .to_owned(),
                ));
                let _ = phase.try_set(FinishPhase::Review);
            }
        });

        let clean_name = title_input.get_untracked().trim().to_owned();
        let upload_strava = if strava_connected.get_untracked() {
            Some(want_strava.get_untracked())
        } else {
            None
        };
        if !bridge.send(BridgeCommand::StopAndSave {
            name: (!clean_name.is_empty()).then_some(clean_name),
            rpe: rpe.get_untracked(),
            feel: None,
            notes: None,
            upload_strava,
        }) {
            error_msg.set(Some(
                tr(locale.get_untracked(), "finish.retry_send_failed").to_owned(),
            ));
            phase.set(FinishPhase::Review);
        }
    };

    let on_continue = move |_| {
        let st = bridge.snapshot.get_untracked().telemetry.map(|t| t.state);
        match st {
            Some(WorkoutExecutionState::Completed) => {
                if bridge.snapshot.get_untracked().loaded_route.is_some() {
                    bridge.send(BridgeCommand::ContinueOnRoute);
                } else {
                    bridge.send(BridgeCommand::ExtendStep { seconds: 300 });
                }
            }
            Some(WorkoutExecutionState::Paused | WorkoutExecutionState::AutoPaused) => {
                bridge.send(BridgeCommand::Resume);
            }
            _ => {}
        }
        on_close.run(());
    };

    view! {
        <div
            class="pc-modal-backdrop"
            on:click=move |_| dismiss_modal()
        >
            <div class="pc-modal pc-modal-lg" on:click=move |ev| ev.stop_propagation()>
                <div class="pc-between pc-sec">
                    <div>
                        <div class="pc-kpi-label">{move || tr(locale.get(), "finish.title")}</div>
                        <h2 class="pc-h2" style="margin: 0;">
                            {move || {
                                let t = title_input.get();
                                if t.trim().is_empty() {
                                    tr(locale.get(), "activity.ride_summary").to_owned()
                                } else {
                                    t
                                }
                            }}
                        </h2>
                    </div>
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm"
                        aria-label=move || tr(locale.get(), "common.close")
                        disabled=move || phase.get() == FinishPhase::Saving
                        on:click=move |_| dismiss_modal()
                    >"×"</button>
                </div>

                {move || error_msg.get().map(|e| view! {
                    <div class="pc-alert pc-alert-error pc-between">
                        <span>{e}</span>
                        <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| error_msg.set(None)>"×"</button>
                    </div>
                })}

                {move || match phase.get() {
                    FinishPhase::Saving => view! {
                        <div class="pc-card pc-stack" style="text-align: center; padding: 2rem 1rem;">
                            <strong>{tr(locale.get(), "finish.saving_title")}</strong>
                            <p class="pc-muted" style="margin: 0;">{tr(locale.get(), "finish.saving_hint")}</p>
                        </div>
                    }.into_any(),
                    FinishPhase::Result { ride_uuid, status, error, strava_status } => {
                        let loc = locale.get();
                        let uuid_view = ride_uuid.clone();
                        match status {
                            UploadStatus::Uploaded => view! {
                                <div class="pc-stack">
                                    <div class="pc-alert pc-alert-ok">
                                        <strong>{tr(loc, "finish.uploaded_title")}</strong>
                                        {strava_status.map(|st| view! {
                                            <span class="pc-pill" style="margin-left: 0.5rem;">
                                                {format!("Strava: {}", tr_status(loc, &st))}
                                            </span>
                                        })}
                                    </div>
                                    <div class="pc-between">
                                        <button
                                            type="button"
                                            class="pc-btn pc-btn-primary"
                                            on:click=move |_| {
                                                bridge.clear_saved_ride();
                                                on_view_activity.run(uuid_view.clone());
                                            }
                                        >{tr(loc, "finish.view_activity")}</button>
                                        <button
                                            type="button"
                                            class="pc-btn"
                                            on:click=move |_| {
                                                bridge.clear_saved_ride();
                                                on_close.run(());
                                            }
                                        >{tr(loc, "common.close")}</button>
                                    </div>
                                </div>
                            }.into_any(),
                            UploadStatus::Queued | UploadStatus::Failed => {
                                let retry_uuid = ride_uuid.clone();
                                let retry_strava = strava_status.clone();
                                view! {
                                <div class="pc-stack">
                                    <div class="pc-alert pc-alert-warn">
                                        <strong>{tr(loc, "finish.queued_title")}</strong>
                                        {error.map(|err| view! {
                                            <div style="margin-top: 0.35rem; font-size: 0.82rem;">{err}</div>
                                        })}
                                    </div>
                                    <div class="pc-between">
                                        <button
                                            type="button"
                                            class="pc-btn pc-btn-primary"
                                            on:click=move |_| {
                                                let loc_now = locale.get_untracked();
                                                if !bridge.send(BridgeCommand::RetryUploads) {
                                                    phase.set(FinishPhase::Result {
                                                        ride_uuid: retry_uuid.clone(),
                                                        status,
                                                        error: Some(tr(loc_now, "finish.retry_send_failed").to_owned()),
                                                        strava_status: retry_strava.clone(),
                                                    });
                                                    return;
                                                }
                                                let attempt = save_attempt.get_untracked().saturating_add(1);
                                                save_attempt.set(attempt);
                                                phase.set(FinishPhase::Saving);
                                                let fallback_uuid = retry_uuid.clone();
                                                let fallback_strava = retry_strava.clone();
                                                spawn_local(async move {
                                                    sleep_ms(15000).await;
                                                    if save_attempt.try_get_untracked() == Some(attempt)
                                                        && matches!(phase.try_get_untracked(), Some(FinishPhase::Saving))
                                                    {
                                                        let loc_after = locale.try_get_untracked().unwrap_or(Locale::FrCa);
                                                        let _ = phase.try_set(FinishPhase::Result {
                                                            ride_uuid: fallback_uuid,
                                                            status,
                                                            error: Some(tr(loc_after, "finish.save_timeout").to_owned()),
                                                            strava_status: fallback_strava,
                                                        });
                                                    }
                                                });
                                            }
                                        >{tr(loc, "finish.retry_upload")}</button>
                                        <button
                                            type="button"
                                            class="pc-btn"
                                            on:click=move |_| {
                                                bridge.clear_saved_ride();
                                                on_close.run(());
                                            }
                                        >{tr(loc, "common.close")}</button>
                                    </div>
                                </div>
                            }.into_any()
                            }
                        }
                    }
                    FinishPhase::Review => {
                        view! {
                            <div class="pc-stack">
                                <div>
                                    <label class="pc-label">{move || tr(locale.get(), "finish.workout_title")}</label>
                                    <input
                                        type="text"
                                        class="pc-input"
                                        maxlength="200"
                                        prop:value=move || title_input.get()
                                        on:input=move |ev| {
                                            title_edited.set(true);
                                            title_input.set(event_target_value(&ev));
                                        }
                                    />
                                </div>

                                {move || {
                                    let loc = locale.get();
                                    let summary_opt = summary_preview_memo.get().map(|p| p.summary);
                                    let kpis = summary_opt
                                        .as_ref()
                                        .map(kpis_from_summary)
                                        .unwrap_or_else(|| {
                                            fallback_kpis_from_snapshot(
                                                &bridge.snapshot.get_untracked(),
                                                ftp_watts.get(),
                                            )
                                        });
                                    view! {
                                        <div class="pc-grid pc-grid-6">
                                            <div class="pc-inset">
                                                <div class="pc-kpi-label">{tr(loc, "common.duration")}</div>
                                                <div style="font-weight: 700;">{format_duration_clock(kpis.duration_s)}</div>
                                            </div>
                                            <div class="pc-inset">
                                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_np_avg")}</div>
                                                <div style="font-weight: 700;">
                                                    {format!(
                                                        "{} / {}",
                                                        kpis.np_watts.map_or_else(|| "--".to_owned(), |w| format!("{w} W")),
                                                        kpis.avg_power.map_or_else(|| "--".to_owned(), |w| format!("{w} W"))
                                                    )}
                                                </div>
                                            </div>
                                            <div class="pc-inset">
                                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_tss_if")}</div>
                                                <div style="font-weight: 700;">
                                                    {format!(
                                                        "{}{}",
                                                        js_round(kpis.tss) as i64,
                                                        kpis.intensity_factor.map_or_else(String::new, |v| format!(" · IF {v:.2}"))
                                                    )}
                                                </div>
                                            </div>
                                            <div class="pc-inset">
                                                <div class="pc-kpi-label">{tr(loc, "activity.avg_hr")}</div>
                                                <div style="font-weight: 700;">
                                                    {format!(
                                                        "{} / {}",
                                                        kpis.avg_hr.map_or_else(|| "--".to_owned(), |h| format!("{h}")),
                                                        kpis.max_hr.map_or_else(|| "--".to_owned(), |h| format!("{h} bpm"))
                                                    )}
                                                </div>
                                            </div>
                                            <div class="pc-inset">
                                                <div class="pc-kpi-label">{tr(loc, "activity.work")}</div>
                                                <div style="font-weight: 700;">
                                                    {format!(
                                                        "{} kJ{}",
                                                        js_round(kpis.work_kj) as i64,
                                                        kpis.avg_cadence.map_or_else(String::new, |c| format!(" · {c} rpm"))
                                                    )}
                                                </div>
                                            </div>
                                            <div class="pc-inset">
                                                <div class="pc-kpi-label">
                                                    {if kpis.distance_m.is_some_and(|d| d > 0.0) {
                                                        tr(loc, "common.distance")
                                                    } else {
                                                        tr(loc, "activity.compliance")
                                                    }}
                                                </div>
                                                <div style="font-weight: 700;">
                                                    {if let Some(d) = kpis.distance_m.filter(|d| *d > 0.0) {
                                                        format!(
                                                            "{:.2} km{}",
                                                            d / 1000.0,
                                                            kpis.elevation_gain_m.map_or_else(String::new, |e| format!(" · +{e:.0} m"))
                                                        )
                                                    } else {
                                                        kpis.compliance_pct.map_or_else(|| "--".to_owned(), |c| format!("{}%", js_round(c) as i64))
                                                    }}
                                                </div>
                                            </div>
                                        </div>
                                    }
                                }}

                                <LiveWorkoutChart
                                    steps=steps_sig
                                    ftp_watts=ftp_watts
                                    elapsed_s=elapsed_sig
                                    history=history_sig
                                    height=145.0
                                    interactive=true
                                    locale=loc_sig
                                />

                                <Show when=move || has_map_points.get()>
                                    <MapLibreMap
                                        points=map_points_sig
                                        rider_pos=rider_pos_sig
                                        locale=loc_sig
                                        height=210.0
                                    />
                                </Show>

                                {move || {
                                    let loc = locale.get();
                                    let summary_opt = summary_preview_memo.get().map(|p| p.summary);
                                    let top_peaks: Vec<_> = summary_opt
                                        .as_ref()
                                        .map(|s| {
                                            s.peaks
                                                .iter()
                                                .filter(|pk| matches!(pk.duration_s, 5 | 60 | 300 | 1200))
                                                .cloned()
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    let power_bars = summary_opt
                                        .as_ref()
                                        .map(|s| build_power_zone_bars(&s.power_zones, loc))
                                        .unwrap_or_default();
                                    let has_zones = power_bars.iter().any(|b| b.seconds > 0);
                                    (!top_peaks.is_empty() || has_zones).then(|| view! {
                                        <div class="pc-stack">
                                            {(!top_peaks.is_empty()).then(|| view! {
                                                <div class="pc-row" style="flex-wrap: wrap;">
                                                    <span class="pc-kpi-label" style="margin-right: 0.35rem;">{tr(loc, "activity.peak_power")}</span>
                                                    {top_peaks.into_iter().map(|pk| view! {
                                                        <span class="pc-pill">
                                                            {format!("{}: {} W", format_mmp_duration(pk.duration_s), pk.watts)}
                                                        </span>
                                                    }).collect_view()}
                                                </div>
                                            })}
                                            {has_zones.then(|| view! {
                                                <div class="pc-row" style="flex-wrap: wrap; gap: 0.35rem;">
                                                    <span class="pc-kpi-label" style="margin-right: 0.25rem;">{tr(loc, "activity.power_zones")}</span>
                                                    {power_bars.into_iter().filter(|b| b.seconds > 0).map(|b| view! {
                                                        <span
                                                            class="pc-pill"
                                                            style=format!("border-color: {};", b.color_hex)
                                                        >
                                                            {format!("{} {} ({:.0}%)", b.label, format_duration_clock(b.seconds), b.pct)}
                                                        </span>
                                                    }).collect_view()}
                                                </div>
                                            })}
                                        </div>
                                    })
                                }}

                                <div>
                                    <div class="pc-between" style="margin-bottom: 0.35rem;">
                                        <label class="pc-label" style="margin: 0;">{move || tr(locale.get(), "activity.rpe_title")}</label>
                                        {move || rpe.get().map(|n| view! {
                                            <span class="pc-pill">
                                                {format!("{n}/10 · {}", rpe_descriptor(n, locale.get()))}
                                            </span>
                                        })}
                                    </div>
                                    <div class="pc-row">
                                        {(1_u8..=10).map(|n| {
                                            view! {
                                                <button
                                                    type="button"
                                                    class=move || if rpe.get() == Some(n) { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                                    on:click=move |_| rpe.set(Some(n))
                                                >{n}</button>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>

                                <Show when=move || strava_connected.get()>
                                    <label class="pc-row" style="cursor: pointer; font-size: 0.88rem;">
                                        <input
                                            type="checkbox"
                                            prop:checked=move || want_strava.get()
                                            on:change=move |ev| want_strava.set(event_target_checked(&ev))
                                        />
                                        <span>{move || tr(locale.get(), "finish.strava_checkbox")}</span>
                                    </label>
                                </Show>

                                <div class="pc-between" style="margin-top: 0.4rem; flex-wrap: wrap; gap: 0.5rem;">
                                    <div class="pc-row">
                                        <button
                                            type="button"
                                            class="pc-btn"
                                            on:click=on_continue
                                        >{move || {
                                            let snap = bridge.snapshot.get();
                                            if snap.telemetry.as_ref().is_some_and(|t| t.state == WorkoutExecutionState::Completed)
                                                && snap.loaded_route.is_some()
                                            {
                                                tr(locale.get(), "finish.continue_route_btn")
                                            } else {
                                                tr(locale.get(), "finish.continue_btn")
                                            }
                                        }}</button>
                                        {move || if confirm_discard.get() {
                                            view! {
                                                <div class="pc-row">
                                                    <button
                                                        type="button"
                                                        class="pc-btn pc-btn-sm pc-btn-danger"
                                                        on:click=move |_| {
                                                            bridge.send(BridgeCommand::Discard);
                                                            bridge.clear_saved_ride();
                                                            bridge.clear_summary_preview();
                                                            on_close.run(());
                                                        }
                                                    >{move || tr(locale.get(), "activity.confirm_delete")}</button>
                                                    <button
                                                        type="button"
                                                        class="pc-btn pc-btn-sm"
                                                        on:click=move |_| confirm_discard.set(false)
                                                    >{move || tr(locale.get(), "activity.cancel")}</button>
                                                </div>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <button
                                                    type="button"
                                                    class="pc-btn pc-btn-danger"
                                                    on:click=move |_| confirm_discard.set(true)
                                                >{move || tr(locale.get(), "ride.discard_btn")}</button>
                                            }.into_any()
                                        }}
                                    </div>
                                    <button
                                        type="button"
                                        class="pc-btn pc-btn-primary"
                                        on:click=on_save_upload
                                    >{move || tr(locale.get(), "finish.save_upload_btn")}</button>
                                </div>
                            </div>
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}
