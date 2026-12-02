//! Post-ride modal with live in-app summary KPIs, timeseries scrub, RPE rating, and Strava sync.

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{get_ride_detail, get_ride_timeseries, patch_ride};
use crate::api::{PatchRidePayload, RideDetailResponse, RideRecord, RideTimeseriesPoint};
use crate::calendar_templates::rpe_descriptor;
use crate::components::analytics_charts::RideTimeseriesChart;
use crate::components::maplibre_map::MapLibreMap;
use crate::i18n::{Locale, tr};
use crate::state_helpers::format_duration_clock;

#[component]
pub fn PostRideModal(
    ride_uuid: String,
    locale: RwSignal<Locale>,
    strava_connected: bool,
    on_close: Callback<()>,
    on_saved: Callback<RideRecord>,
) -> impl IntoView {
    let rpe = RwSignal::new(Some(7_u8));
    let saving = RwSignal::new(false);
    let detail = RwSignal::new(Option::<RideDetailResponse>::None);
    let ts_points = RwSignal::new(Vec::<RideTimeseriesPoint>::new());
    let error_msg = RwSignal::new(Option::<String>::None);

    let esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            on_close.run(());
        }
    });
    on_cleanup(move || esc.remove());

    let uuid_load = ride_uuid.clone();
    Effect::new(move |_| {
        let u = uuid_load.clone();
        spawn_local(async move {
            if let Ok(det) = get_ride_detail(&u).await {
                if rpe.try_set(det.ride.rpe.or(Some(7))).is_some() {
                    return;
                }
                let has_fit = det.ride.has_fit_file();
                let dur = det.ride.duration_s;
                if detail.try_set(Some(det)).is_some() {
                    return;
                }
                if has_fit {
                    let bucket = if dur < 30 {
                        1
                    } else if dur < 180 {
                        5
                    } else {
                        10
                    };
                    if let Ok(ts) = get_ride_timeseries(&u, bucket).await {
                        let _ = ts_points.try_set(ts.points);
                    }
                }
            }
        });
    });

    let ride_uuid_save = ride_uuid.clone();

    let on_submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        saving.set(true);
        error_msg.set(None);
        let uuid = ride_uuid_save.clone();
        let cur_rpe = rpe.get_untracked();
        spawn_local(async move {
            let payload = PatchRidePayload {
                rpe: cur_rpe,
                feel: None,
                notes: None,
                upload_strava: strava_connected,
            };
            match patch_ride(&uuid, &payload).await {
                Ok(updated) => {
                    if saving.try_set(false).is_none() {
                        on_saved.run(updated);
                    }
                }
                Err(err) => {
                    let _ = saving.try_set(false);
                    let _ = error_msg.try_set(Some(err));
                }
            }
        });
    };

    let ts_sig = Signal::derive(move || ts_points.get());
    let map_points_sig = Memo::new(move |_| {
        ts_points
            .get()
            .into_iter()
            .filter_map(|point| match (point.lon_deg, point.lat_deg) {
                (Some(lon), Some(lat))
                    if lon.is_finite() && lat.is_finite() && !(lon == 0.0 && lat == 0.0) =>
                {
                    Some((lon, lat))
                }
                _ => None,
            })
            .collect::<Vec<(f64, f64)>>()
    });
    let has_map_points = Memo::new(move |_| map_points_sig.get().len() >= 2);
    let hover_map_pos = RwSignal::new(Option::<(f64, f64)>::None);
    let loc_sig = Signal::derive(move || locale.get());

    view! {
        <div
            class="pc-modal-backdrop"
            on:click=move |_| on_close.run(())
        >
            <div class="pc-modal pc-modal-lg" on:click=move |ev| ev.stop_propagation()>
                <div class="pc-between pc-sec">
                    <h2 class="pc-h2" style="margin: 0;">
                        {move || detail.get().map_or_else(|| tr(locale.get(), "activity.ride_summary").to_owned(), |d| d.ride.name)}
                    </h2>
                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| on_close.run(())>"×"</button>
                </div>

                {move || error_msg.get().map(|e| view! { <div class="pc-alert pc-alert-error">{e}</div> })}

                {move || detail.get().map(|det| {
                    let loc = locale.get();
                    let r = det.ride;
                    view! {
                        <div class="pc-grid pc-grid-6 pc-sec">
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "common.duration")}</div>
                                <div style="font-weight: 700;">{format_duration_clock(r.duration_s)}</div>
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">"NP"</div>
                                <div style="font-weight: 700;">{r.np_watts.map_or_else(|| "--".to_owned(), |w| format!("{} W", js_round(w) as i64))}</div>
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">"IF / TSS"</div>
                                <div style="font-weight: 700;">
                                    {format!(
                                        "{} / {}",
                                        r.intensity_factor.map_or_else(|| "--".to_owned(), |v| format!("{v:.2}")),
                                        js_round(r.tss) as i64
                                    )}
                                </div>
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.avg_hr")}</div>
                                <div style="font-weight: 700;">{r.avg_hr.map_or_else(|| "--".to_owned(), |h| format!("{} bpm", js_round(h) as i64))}</div>
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.work")}</div>
                                <div style="font-weight: 700;">{format!("{} kJ", js_round(r.work_kj) as i64)}</div>
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.compliance")}</div>
                                <div style="font-weight: 700;">{r.compliance_pct.map_or_else(|| "--".to_owned(), |c| format!("{}%", js_round(c) as i64))}</div>
                            </div>
                        </div>
                    }
                })}

                <Show when=move || !ts_points.get().is_empty()>
                    <div class="pc-sec">
                        <RideTimeseriesChart
                            points=ts_sig
                            on_hover_point=Some(Callback::new(move |pos| hover_map_pos.set(pos)))
                            locale=loc_sig
                        />
                        <Show when=move || has_map_points.get()>
                            <MapLibreMap
                                points=map_points_sig
                                hover_pos=hover_map_pos
                                locale=loc_sig
                                height=300.0
                            />
                        </Show>
                    </div>
                </Show>

                <form class="pc-stack" on:submit=on_submit>
                    <div>
                        <div class="pc-between" style="margin-bottom: 0.35rem;">
                            <label class="pc-label" style="margin: 0;">{move || tr(loc_sig.get(), "activity.rpe_title")}</label>
                            {move || rpe.get().map(|n| view! {
                                <span class="pc-pill">
                                    {format!("{n}/10 · {}", rpe_descriptor(n, loc_sig.get()))}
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
                                    >
                                        {n}
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    </div>

                    <div class="pc-between" style="margin-top: 0.4rem;">
                        <button type="submit" class="pc-btn pc-btn-primary" disabled=move || saving.get()>
                            {move || {
                                let loc = loc_sig.get();
                                if saving.get() {
                                    tr(loc, "common.saving")
                                } else if strava_connected {
                                    tr(loc, "activity.save_rpe_upload")
                                } else {
                                    tr(loc, "activity.save_rpe")
                                }
                            }}
                        </button>
                    </div>
                </form>
            </div>
        </div>
    }
}
