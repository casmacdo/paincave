//! Live Polar H10 HR/RR/ECG measurements and resting-HRV capture.

use leptos::prelude::*;
use paincave_core::protocol::{BridgeCommand, HrvMeasurementPhase, LiveStreamKind};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::save_polar_hrv;
use crate::bridge_client::wasm::BridgeHandle;
use crate::i18n::{Locale, tr};
use crate::state_helpers::AppRoute;

#[component]
fn LiveLineChart(
    values: Signal<Vec<f64>>,
    title_key: &'static str,
    unit: &'static str,
    color: &'static str,
    locale: Signal<Locale>,
) -> impl IntoView {
    let hover_idx = RwSignal::new(Option::<usize>::None);
    view! {
        {move || {
            let loc = locale.get();
            let mut values = values.get();
            if values.is_empty() {
                return view! {
                    <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "measurements.waiting_data")}</p>
                }.into_any();
            }
            if values.len() > 2600 {
                values.drain(0..values.len() - 2600);
            }
            let raw_min = values.iter().copied().fold(f64::INFINITY, f64::min);
            let raw_max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let (min_val, max_val) = if (raw_max - raw_min).abs() < 1.0 {
                let center = (raw_min + raw_max) * 0.5;
                (center - 10.0, center + 10.0)
            } else {
                (raw_min, raw_max)
            };
            let span = (max_val - min_val).max(1.0);
            let count = values.len();
            let raw_values = values.clone();
            let points: Vec<(f64, f64)> = values
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    let x = if count == 1 {
                        392.0
                    } else {
                        36.0 + (index as f64 / (count - 1) as f64) * 712.0
                    };
                    let y = 14.0 + ((max_val - value) / span) * 176.0;
                    (x, y)
                })
                .collect();
            let path = points
                .iter()
                .enumerate()
                .map(|(index, (x, y))| {
                    format!("{} {:.1} {:.1}", if index == 0 { "M" } else { "L" }, x, y)
                })
                .collect::<Vec<_>>()
                .join(" ");

            view! {
                <div class="pc-card" style="padding: 0.75rem;">
                    <div class="pc-between" style="margin-bottom: 0.35rem;">
                        <h3 class="pc-h2" style="font-size: 1rem; margin: 0;">{tr(loc, title_key)}</h3>
                        <span class="pc-muted" style="font-size: 0.78rem;">{unit}</span>
                    </div>
                    <svg
                        viewBox="0 0 760 210"
                        class="pc-svg-responsive"
                        role="img"
                        aria-label=move || tr(locale.get(), title_key)
                        on:mousemove=move |ev| {
                            let Some(target) = ev.current_target() else {
                                return;
                            };
                            let Ok(el) = target.dyn_into::<web_sys::Element>() else {
                                return;
                            };
                            let rect = el.get_bounding_client_rect();
                            if rect.width() <= 0.0 {
                                return;
                            }
                            let rel = ((f64::from(ev.client_x()) - rect.left()) / rect.width()).clamp(0.0, 1.0);
                            let index = if count == 1 {
                                0
                            } else {
                                (rel * (count - 1) as f64).round() as usize
                            };
                            hover_idx.set(Some(index));
                        }
                        on:mouseleave=move |_| hover_idx.set(None)
                    >
                        <text x="38" y="10" fill="var(--pc-chart-axis)" font-size="10">{unit}</text>
                        <line x1="36" y1="14" x2="748" y2="14" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="102" x2="748" y2="102" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="190" x2="748" y2="190" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="14" x2="36" y2="190" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <text x="38" y="27" fill="var(--pc-chart-axis)" font-size="9">{format!("{max_val:.0}")}</text>
                        <text x="38" y="188" fill="var(--pc-chart-axis)" font-size="9">{format!("{min_val:.0}")}</text>
                        <text x="392" y="208" fill="var(--pc-chart-axis)" font-size="10" text-anchor="middle">{tr(loc, "measurements.recent_samples")}</text>
                        <path d=path fill="none" stroke=color stroke-width="2.2" />
                    </svg>
                    <div class="pc-hover-bar">
                        {match hover_idx.get().and_then(|index| raw_values.get(index).copied()) {
                            Some(value) => view! {
                                <span class="pc-pill">{format!("{value:.0} {unit}")}</span>
                            }.into_any(),
                            None => view! {
                                <span class="pc-muted">{format!("{}: {:.0} {unit}", tr(loc, "measurements.latest"), raw_values.last().copied().unwrap_or_default())}</span>
                            }.into_any(),
                        }}
                    </div>
                </div>
            }.into_any()
        }}
    }
}

#[component]
pub fn MeasurementsPage(
    locale: RwSignal<Locale>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let polar_hrv_run_id = RwSignal::new(0_u64);
    let polar_hrv_attempted_key = RwSignal::new(Option::<(u64, u32, u32, u32)>::None);
    let polar_hrv_saving = RwSignal::new(false);
    let polar_hrv_save_error = RwSignal::new(Option::<String>::None);
    let polar_hrv_duration_s = RwSignal::new(300_u32);
    let stream_hr = RwSignal::new(true);
    let stream_rr = RwSignal::new(true);
    let stream_ecg = RwSignal::new(true);
    let stream_acc = RwSignal::new(false);

    let hr_values_sig = Signal::derive(move || {
        bridge
            .snapshot
            .get()
            .live_stream
            .recent_hr_bpm
            .into_iter()
            .map(f64::from)
            .collect::<Vec<_>>()
    });
    let rr_values_sig = Signal::derive(move || {
        bridge
            .snapshot
            .get()
            .live_stream
            .recent_rr_ms
            .into_iter()
            .map(f64::from)
            .collect::<Vec<_>>()
    });
    let ecg_values_sig = Signal::derive(move || {
        bridge
            .snapshot
            .get()
            .live_stream
            .recent_ecg_uv
            .into_iter()
            .map(f64::from)
            .collect::<Vec<_>>()
    });
    let acc_x_sig = Signal::derive(move || {
        bridge
            .snapshot
            .get()
            .live_stream
            .recent_acc
            .into_iter()
            .map(|sample| f64::from(sample.x_mg))
            .collect::<Vec<_>>()
    });
    let acc_y_sig = Signal::derive(move || {
        bridge
            .snapshot
            .get()
            .live_stream
            .recent_acc
            .into_iter()
            .map(|sample| f64::from(sample.y_mg))
            .collect::<Vec<_>>()
    });
    let acc_z_sig = Signal::derive(move || {
        bridge
            .snapshot
            .get()
            .live_stream
            .recent_acc
            .into_iter()
            .map(|sample| f64::from(sample.z_mg))
            .collect::<Vec<_>>()
    });

    let trigger_save_hrv = move |status: paincave_core::protocol::HrvMeasurementStatus| {
        let Some(rmssd_ms) = status.rmssd_ms else {
            return;
        };
        let key = (
            polar_hrv_run_id.get_untracked(),
            status.elapsed_s,
            status.rr_count,
            rmssd_ms,
        );
        polar_hrv_attempted_key.set(Some(key));
        polar_hrv_saving.set(true);
        polar_hrv_save_error.set(None);
        let average_hr_bpm = status.average_hr_bpm;
        let rr_count = status.rr_count;
        let duration_s = status.elapsed_s;
        spawn_local(async move {
            let res = save_polar_hrv(None, rmssd_ms, average_hr_bpm, rr_count, duration_s).await;
            if polar_hrv_saving.try_set(false).is_some() {
                return;
            }
            match res {
                Ok(()) => {
                    let _ = polar_hrv_save_error.try_set(None);
                }
                Err(error) => {
                    let _ = polar_hrv_save_error.try_set(Some(error));
                }
            }
        });
    };

    Effect::new(move |_| {
        let status = bridge.snapshot.with(|s| s.hrv_measurement.clone());
        if status.phase == HrvMeasurementPhase::Complete
            && let Some(rmssd_ms) = status.rmssd_ms
        {
            let key = (
                polar_hrv_run_id.get_untracked(),
                status.elapsed_s,
                status.rr_count,
                rmssd_ms,
            );
            if polar_hrv_attempted_key.get_untracked() != Some(key) {
                trigger_save_hrv(status);
            }
        }
    });

    view! {
        <div class="pc-page-header">
            <div>
                <button
                    type="button"
                    class="pc-btn pc-btn-sm pc-btn-secondary pc-page-back"
                    on:click=move |_| on_navigate.run(AppRoute::Overview)
                >
                    {move || tr(locale.get(), "nav.back_to_overview")}
                </button>
                <h1 class="pc-h1">{move || tr(locale.get(), "measurements.title")}</h1>
                <p class="pc-subtitle">{move || tr(locale.get(), "measurements.subtitle")}</p>
            </div>
            <div class="pc-row">
                <button class="pc-btn" on:click=move |_| on_navigate.run(AppRoute::Trends)>
                    {move || tr(locale.get(), "measurements.view_trends")}
                </button>
            </div>
        </div>

        <div class="pc-card pc-stack pc-sec">
            <div class="pc-between">
                <h2 class="pc-h2" style="margin: 0;">{move || tr(locale.get(), "measurements.polar_title")}</h2>
                {move || {
                    let status = bridge.snapshot.get().hrv_measurement;
                    let loc = locale.get();
                    let label = match status.phase {
                        HrvMeasurementPhase::Measuring => tr(loc, "measurements.measuring"),
                        HrvMeasurementPhase::Complete => tr(loc, "measurements.complete"),
                        HrvMeasurementPhase::Cancelled => tr(loc, "measurements.cancelled"),
                        HrvMeasurementPhase::InsufficientData => tr(loc, "measurements.insufficient"),
                        HrvMeasurementPhase::Idle => tr(loc, "measurements.ready"),
                    };
                    let pill = if status.phase == HrvMeasurementPhase::Complete {
                        "pc-pill pc-pill-green"
                    } else {
                        "pc-pill"
                    };
                    view! { <span class=pill>{label}</span> }.into_any()
                }}
            </div>

            <div class="pc-grid pc-grid-4">
                {move || {
                    let status = bridge.snapshot.get().hrv_measurement;
                    let live = bridge.snapshot.get().live_stream;
                    let loc = locale.get();
                    let hr = live.recent_hr_bpm.last().map(|v| format!("{v} bpm")).unwrap_or_else(|| "--".to_owned());
                    let rr = live.recent_rr_ms.last().map(|v| format!("{v} ms")).unwrap_or_else(|| "--".to_owned());
                    let rmssd = status.rmssd_ms.map(|v| format!("{v} ms")).unwrap_or_else(|| "--".to_owned());
                    let ecg = if live.ecg_running {
                        tr(loc, "measurements.ecg_streaming")
                    } else {
                        tr(loc, "measurements.ecg_unavailable")
                    };
                    view! {
                        <>
                            <div class="pc-inset"><div class="pc-kpi-label">{tr(loc, "measurements.current_hr")}</div><div class="pc-kpi-value">{hr}</div></div>
                            <div class="pc-inset"><div class="pc-kpi-label">{tr(loc, "measurements.last_rr")}</div><div class="pc-kpi-value">{rr}</div></div>
                            <div class="pc-inset"><div class="pc-kpi-label">"RMSSD"</div><div class="pc-kpi-value">{rmssd}</div></div>
                            <div class="pc-inset"><div class="pc-kpi-label">"ECG"</div><div class="pc-kpi-value" style="font-size: 0.9rem;">{ecg}</div></div>
                            <div class="pc-inset"><div class="pc-kpi-label">{tr(loc, "measurements.battery")}</div><div class="pc-kpi-value">{live.battery_pct.map_or_else(|| "--".to_owned(), |v| format!("{v}%"))}</div></div>
                        </>
                    }.into_any()
                }}
            </div>

            <div class="pc-row">
                <label class="pc-muted" style="font-size: 0.78rem;">{move || tr(locale.get(), "measurements.duration")}</label>
                <select
                    class="pc-input"
                    prop:value=move || polar_hrv_duration_s.get().to_string()
                    on:change=move |ev| {
                        if let Ok(duration) = event_target_value(&ev).parse::<u32>() {
                            polar_hrv_duration_s.set(duration);
                        }
                    }
                >
                    <option value="60">"1 min"</option>
                    <option value="120">"2 min"</option>
                    <option value="300" selected>"5 min"</option>
                    <option value="600">"10 min"</option>
                    <option value="900">"15 min"</option>
                </select>
                <label class="pc-row" style="gap: 0.35rem;">
                    <input type="checkbox" prop:checked=move || stream_hr.get() on:change=move |ev| stream_hr.set(event_target_checked(&ev)) />
                    <span class="pc-muted" style="font-size: 0.78rem;">{move || tr(locale.get(), "measurements.stream_hr")}</span>
                </label>
                <label class="pc-row" style="gap: 0.35rem;">
                    <input type="checkbox" prop:checked=move || stream_rr.get() on:change=move |ev| stream_rr.set(event_target_checked(&ev)) />
                    <span class="pc-muted" style="font-size: 0.78rem;">"RR"</span>
                </label>
                <label class="pc-row" style="gap: 0.35rem;">
                    <input type="checkbox" prop:checked=move || stream_ecg.get() on:change=move |ev| stream_ecg.set(event_target_checked(&ev)) />
                    <span class="pc-muted" style="font-size: 0.78rem;">"ECG"</span>
                </label>
                <label class="pc-row" style="gap: 0.35rem;">
                    <input type="checkbox" prop:checked=move || stream_acc.get() on:change=move |ev| stream_acc.set(event_target_checked(&ev)) />
                    <span class="pc-muted" style="font-size: 0.78rem;">"ACC"</span>
                </label>
                <button
                    class="pc-btn"
                    disabled=move || !(stream_hr.get() || stream_rr.get() || stream_ecg.get() || stream_acc.get())
                    on:click=move |_| {
                        let mut streams = Vec::new();
                        if stream_hr.get_untracked() { streams.push(LiveStreamKind::HeartRate); }
                        if stream_rr.get_untracked() { streams.push(LiveStreamKind::RrIntervals); }
                        if stream_ecg.get_untracked() { streams.push(LiveStreamKind::Ecg); }
                        if stream_acc.get_untracked() { streams.push(LiveStreamKind::Accelerometer); }
                        let _ = bridge.send(BridgeCommand::StartLiveStreams { streams });
                    }
                >{move || tr(locale.get(), "measurements.stream_selected")}</button>
                <button
                    class="pc-btn"
                    disabled=move || !(stream_hr.get() || stream_rr.get() || stream_ecg.get() || stream_acc.get())
                    on:click=move |_| {
                        let streams = vec![
                            LiveStreamKind::HeartRate,
                            LiveStreamKind::RrIntervals,
                            LiveStreamKind::Ecg,
                            LiveStreamKind::Accelerometer,
                        ];
                        let _ = bridge.send(BridgeCommand::StopLiveStreams { streams });
                    }
                >{move || tr(locale.get(), "measurements.stop_streams")}</button>
                {move || {
                    let status = bridge.snapshot.get().hrv_measurement;
                    match status.phase {
                        HrvMeasurementPhase::Measuring => view! {
                            <>
                                <strong>{format!("{} s", status.remaining_s)}</strong>
                                <span class="pc-muted">{format!("{} {}", status.rr_count, tr(locale.get(), "measurements.rr_count"))}</span>
                                <button
                                    class="pc-btn pc-btn-danger"
                                    on:click=move |_| {
                                        let _ = bridge.send(BridgeCommand::CancelHrvMeasurement);
                                    }
                                >{tr(locale.get(), "common.cancel")}</button>
                            </>
                        }.into_any(),
                        HrvMeasurementPhase::Complete
                        | HrvMeasurementPhase::InsufficientData
                        | HrvMeasurementPhase::Cancelled
                        | HrvMeasurementPhase::Idle => view! {
                            <button
                                class="pc-btn pc-btn-primary"
                                on:click=move |_| {
                                    polar_hrv_run_id.update(|id| *id = id.wrapping_add(1));
                                    polar_hrv_attempted_key.set(None);
                                    polar_hrv_save_error.set(None);
                                    let duration = polar_hrv_duration_s.get_untracked();
                                    let _ = bridge.send(BridgeCommand::StartHrvMeasurement { duration_s: duration });
                                }
                            >{tr(locale.get(), "measurements.start")}</button>
                        }.into_any(),
                    }
                }}
            </div>

            {move || polar_hrv_save_error.get().map(|error| view! {
                <div class="pc-alert pc-alert-error pc-between">
                    <span>{error}</span>
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm"
                        disabled=move || polar_hrv_saving.get()
                        on:click=move |_| {
                            let status = bridge.snapshot.with_untracked(|s| s.hrv_measurement.clone());
                            trigger_save_hrv(status);
                        }
                    >{move || tr(locale.get(), "common.retry")}</button>
                </div>
            })}
        </div>

        <div class="pc-grid pc-grid-2 pc-sec">
            <LiveLineChart
                values=hr_values_sig
                title_key="measurements.hr_chart"
                unit="bpm"
                color="var(--pc-rust)"
                locale=locale.into()
            />
            <LiveLineChart
                values=rr_values_sig
                title_key="measurements.rr_chart"
                unit="ms"
                color="var(--pc-accent)"
                locale=locale.into()
            />
        </div>

        <div class="pc-card pc-sec">
            <LiveLineChart
                values=ecg_values_sig
                title_key="measurements.ecg_chart"
                unit="uV"
                color="var(--pc-accent)"
                locale=locale.into()
            />
        </div>
        <div class="pc-grid pc-grid-3 pc-sec">
            <LiveLineChart
                values=acc_x_sig
                title_key="measurements.acc_x"
                unit="mG"
                color="var(--pc-rust)"
                locale=locale.into()
            />
            <LiveLineChart
                values=acc_y_sig
                title_key="measurements.acc_y"
                unit="mG"
                color="var(--pc-accent)"
                locale=locale.into()
            />
            <LiveLineChart
                values=acc_z_sig
                title_key="measurements.acc_z"
                unit="mG"
                color="var(--pc-ochre)"
                locale=locale.into()
            />
        </div>
    }
}
