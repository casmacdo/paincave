//! Post-ride modal with live in-app summary KPIs, timeseries scrub, RPE rating, and Strava sync.

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{get_ride_detail, get_ride_timeseries, patch_ride, retry_strava_upload};
use crate::api::{PatchRidePayload, RideDetailResponse, RideRecord, RideTimeseriesPoint};
use crate::calendar_templates::rpe_descriptor;
use crate::components::analytics_charts::RideTimeseriesChart;
use crate::components::maplibre_map::MapLibreMap;
use crate::i18n::{Locale, tr, tr_status};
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
    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);

    let _esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            on_close.run(());
        }
    });

    let uuid_load = ride_uuid.clone();
    Effect::new(move |_| {
        let u = uuid_load.clone();
        spawn_local(async move {
            if let Ok(det) = get_ride_detail(&u).await {
                rpe.set(det.ride.rpe.or(Some(7)));
                let has_fit = det.ride.has_fit_file();
                let dur = det.ride.duration_s;
                detail.set(Some(det));
                if has_fit {
                    let bucket = if dur < 30 {
                        1
                    } else if dur < 180 {
                        5
                    } else {
                        10
                    };
                    if let Ok(ts) = get_ride_timeseries(&u, bucket).await {
                        ts_points.set(ts.points);
                    }
                }
            }
        });
    });

    let ride_uuid_save = ride_uuid.clone();
    let ride_uuid_strava = ride_uuid.clone();

    let on_submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        saving.set(true);
        error_msg.set(None);
        let uuid = ride_uuid_save.clone();
        spawn_local(async move {
            let payload = PatchRidePayload {
                rpe: rpe.get(),
                feel: None,
                notes: None,
            };
            match patch_ride(&uuid, &payload).await {
                Ok(updated) => {
                    saving.set(false);
                    on_saved.run(updated);
                }
                Err(err) => {
                    saving.set(false);
                    error_msg.set(Some(err));
                }
            }
        });
    };

    let on_retry_strava = move |_| {
        let uuid = ride_uuid_strava.clone();
        let loc_now = locale.get_untracked();
        spawn_local(async move {
            match retry_strava_upload(&uuid).await {
                Ok(res) => {
                    status_msg.set(Some(format!("Strava: {}", tr_status(loc_now, &res.status))))
                }
                Err(err) => error_msg.set(Some(err)),
            }
        });
    };

    let ts_sig = Signal::derive(move || ts_points.get());
    let map_points_sig = Signal::derive(move || {
        ts_points
            .get()
            .into_iter()
            .filter_map(|point| match (point.lon_deg, point.lat_deg) {
                (Some(lon), Some(lat)) => Some((lon, lat)),
                _ => None,
            })
            .collect()
    });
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
                {move || status_msg.get().map(|m| view! { <div class="pc-alert pc-alert-ok">{m}</div> })}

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
                        <RideTimeseriesChart points=ts_sig locale=loc_sig />
                        <MapLibreMap points=map_points_sig locale=loc_sig height=300.0 />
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
                        <div class="pc-row">
                            {strava_connected.then(|| view! {
                                <button type="button" class="pc-btn" on:click=on_retry_strava>
                                    {move || tr(loc_sig.get(), "activity.upload_strava")}
                                </button>
                            })}
                        </div>
                        <button type="submit" class="pc-btn pc-btn-primary" disabled=move || saving.get()>
                            {move || {
                                let loc = loc_sig.get();
                                if saving.get() {
                                    tr(loc, "common.saving")
                                } else {
                                    tr(loc, "activity.save_review")
                                }
                            }}
                        </button>
                    </div>
                </form>
            </div>
        </div>
    }
}
