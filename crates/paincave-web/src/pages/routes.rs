//! Routes & SIM Launcher page: built-in presets, GPX upload, elevation map, SIM or ERG+Route launch.

use leptos::prelude::*;
use paincave_core::protocol::BridgeCommand;
use paincave_core::routes::parse_gpx_route;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::api::client::{
    delete_route, get_flattened_workout, get_route, get_routes, get_workouts, upload_gpx_route,
};
use crate::api::{AthleteThreshold, RouteDetailResponse, RouteRecord, WorkoutRecord};
use crate::bridge_client::wasm::BridgeHandle;
use crate::components::maplibre_map::MapLibreMap;
use crate::components::route_elevation_map::RouteElevationMap;
use crate::i18n::{Locale, tr};
use crate::pages::shared::read_file_bytes;
use crate::state_helpers::AppRoute;

#[component]
pub fn RoutesPage(
    locale: RwSignal<Locale>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let routes = RwSignal::new(Vec::<RouteRecord>::new());
    let selected = RwSignal::new(Option::<RouteDetailResponse>::None);
    let workouts = RwSignal::new(Vec::<WorkoutRecord>::new());
    let launch_mode = RwSignal::new("sim".to_owned());
    let selected_workout_id = RwSignal::new(String::new());
    let difficulty_pct = RwSignal::new(100_u8);
    let search_q = RwSignal::new(String::new());
    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);

    let select_route = move |id: String| {
        spawn_local(async move {
            match get_route(&id).await {
                Ok(detail) => selected.set(Some(detail)),
                Err(e) => error_msg.set(Some(e)),
            }
        });
    };

    Effect::new(move |_| {
        let _t = refresh_tick.get();
        spawn_local(async move {
            match get_routes().await {
                Ok(list) => {
                    if selected.get_untracked().is_none()
                        && let Some(first) = list.first()
                    {
                        select_route(first.id.clone());
                    }
                    routes.set(list);
                }
                Err(e) => error_msg.set(Some(e)),
            }
            if let Ok(wkts) = get_workouts().await {
                let cycling: Vec<WorkoutRecord> = wkts
                    .into_iter()
                    .filter(|w| w.effective_sport() == "cycling")
                    .collect();
                if selected_workout_id.get_untracked().is_empty()
                    && let Some(first) = cycling.first()
                {
                    selected_workout_id.set(first.id.clone());
                }
                workouts.set(cycling);
            }
        });
    });

    let on_upload_gpx = move |ev: web_sys::Event| {
        let Some(target) = ev.target() else { return };
        let Ok(input) = target.dyn_into::<HtmlInputElement>() else {
            return;
        };
        let Some(files) = input.files() else { return };
        let Some(file) = files.get(0) else { return };
        input.set_value("");
        error_msg.set(None);
        let loc_now = locale.get_untracked();

        spawn_local(async move {
            match read_file_bytes(&file).await {
                Ok(bytes) => {
                    let xml = String::from_utf8_lossy(&bytes).into_owned();
                    let fallback = file.name().trim_end_matches(".gpx").to_owned();
                    match parse_gpx_route(&xml, &fallback) {
                        Ok(analyzed) => match upload_gpx_route(&xml, Some(&analyzed.name)).await {
                            Ok(detail) => {
                                status_msg.set(Some(format!(
                                    "{} {}",
                                    tr(loc_now, "routes.uploaded_gpx"),
                                    detail.route.name
                                )));
                                selected.set(Some(detail));
                                refresh_tick.update(|v| *v += 1);
                            }
                            Err(e) => error_msg.set(Some(e)),
                        },
                        Err(e) => error_msg.set(Some(e)),
                    }
                }
                Err(e) => error_msg.set(Some(e)),
            }
        });
    };

    let on_launch = Callback::new(move |_: web_sys::MouseEvent| {
        let loc_now = locale.get_untracked();
        let Some(det) = selected.get() else {
            error_msg.set(Some(tr(loc_now, "routes.select_route_first").to_owned()));
            return;
        };
        let th = latest_thresholds.get();
        let ftp = th.as_ref().and_then(|t| t.ftp_watts).unwrap_or(250).max(50);
        let lthr = th.as_ref().and_then(|t| t.lthr_bpm);
        let hrmax = th.as_ref().and_then(|t| t.hrmax_bpm);
        let weight = th.as_ref().and_then(|t| t.weight_kg);
        let diff = difficulty_pct.get().clamp(10, 100);
        let is_sim = launch_mode.get() == "sim";
        let payload = det.route.to_route_payload(det.points, is_sim, diff);

        if is_sim {
            bridge.send(BridgeCommand::LoadRoute {
                name: det.route.name,
                ftp_watts: ftp,
                lthr_bpm: lthr,
                hrmax_bpm: hrmax,
                weight_kg: weight,
                route: payload,
            });
            on_navigate.run(AppRoute::TrainerRide);
        } else {
            let wid = selected_workout_id.get();
            if wid.is_empty() {
                error_msg.set(Some(tr(loc_now, "routes.select_erg_workout").to_owned()));
                return;
            }
            spawn_local(async move {
                match get_flattened_workout(&wid).await {
                    Ok(flat) => {
                        bridge.send(BridgeCommand::LoadWorkout {
                            workout_id: Some(flat.workout_id),
                            planned_session_id: None,
                            name: flat.name,
                            ftp_watts: flat.ftp_watts,
                            lthr_bpm: flat.lthr_bpm,
                            hrmax_bpm: flat.hrmax_bpm,
                            weight_kg: flat.weight_kg,
                            steps: flat.steps,
                            route: Some(payload),
                        });
                        on_navigate.run(AppRoute::TrainerRide);
                    }
                    Err(e) => error_msg.set(Some(e)),
                }
            });
        }
    });

    let sel_points = Signal::derive(move || selected.get().map(|d| d.points).unwrap_or_default());
    let map_points = Signal::derive(move || {
        sel_points
            .get()
            .into_iter()
            .map(|point| (point.lon_deg, point.lat_deg))
            .collect()
    });
    let loc_sig = Signal::derive(move || locale.get());

    view! {
        <div class="pc-stack">
            <div class="pc-between">
                <div>
                    <h2 class="pc-h2" style="margin: 0;">{move || tr(locale.get(), "routes.title")}</h2>
                    <p class="pc-muted" style="margin: 0.2rem 0 0; font-size: 0.85rem;">
                        {move || tr(locale.get(), "routes.subtitle")}
                    </p>
                </div>
                <label class="pc-btn pc-btn-primary">
                    {move || tr(locale.get(), "routes.upload_gpx")}
                    <input
                        type="file"
                        accept=".gpx,.GPX"
                        style="display: none;"
                        on:change=on_upload_gpx
                    />
                </label>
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

            <div class="pc-grid pc-grid-2">
                <div class="pc-card pc-stack">
                    <div class="pc-between">
                        <h3 class="pc-h2" style="margin: 0;">{move || tr(locale.get(), "routes.available_routes")}</h3>
                        <span class="pc-muted" style="font-size: 0.8rem;">
                            {move || format!("{} {}", routes.get().len(), tr(locale.get(), "routes.routes_count"))}
                        </span>
                    </div>
                    <input
                        class="pc-input"
                        placeholder=move || tr(locale.get(), "routes.search_placeholder")
                        prop:value=move || search_q.get()
                        on:input=move |ev| search_q.set(event_target_value(&ev))
                    />
                    {move || {
                        let loc = locale.get();
                        let cur_id = selected.get().map(|d| d.route.id);
                        let q = search_q.get().trim().to_ascii_lowercase();
                        let filtered: Vec<_> = routes.get().into_iter().filter(|r| {
                            q.is_empty() || r.name.to_ascii_lowercase().contains(&q)
                        }).collect();
                        if filtered.is_empty() {
                            return view! { <div class="pc-muted">{tr(loc, "routes.no_matches")}</div> }.into_any();
                        }
                        filtered.into_iter().map(|r| {
                            let rid = r.id.clone();
                            let rid_del = r.id.clone();
                            let is_sel = cur_id.as_deref() == Some(rid.as_str());
                            let is_preset = r.is_preset;
                            view! {
                                <div class="pc-row" style="align-items: stretch;">
                                    <button
                                        class=if is_sel { "pc-list-btn selected" } else { "pc-list-btn" }
                                        style="flex: 1;"
                                        on:click=move |_| select_route(rid.clone())
                                    >
                                        <div>
                                            <div style="font-weight: 600;">{r.name}</div>
                                            <div class="pc-muted" style="font-size: 0.78rem;">
                                                {format!("{:.1} km · +{:.0} m · max {:.1}%", r.distance_m / 1000.0, r.total_ascent_m, r.max_grade_pct)}
                                            </div>
                                        </div>
                                        <span class="pc-pill">{if is_preset { tr(loc, "routes.preset") } else { "GPX" }}</span>
                                    </button>
                                    {(!is_preset).then(|| view! {
                                        <button
                                            class="pc-btn pc-btn-sm pc-btn-danger"
                                            on:click=move |_| {
                                                let d_id = rid_del.clone();
                                                spawn_local(async move {
                                                    if delete_route(&d_id).await.is_ok() {
                                                        selected.set(None);
                                                        refresh_tick.update(|v| *v += 1);
                                                    }
                                                });
                                            }
                                        >"×"</button>
                                    })}
                                </div>
                            }
                        }).collect_view().into_any()
                    }}
                </div>

                <div class="pc-card pc-stack">
                    {move || {
                        let loc = locale.get();
                        match selected.get() {
                        Some(det) => view! {
                            <>
                                <div class="pc-between">
                                    <strong>{det.route.name}</strong>
                                    <span class="pc-muted" style="font-size: 0.8rem;">
                                        {format!("{} pts", det.route.point_count)}
                                    </span>
                                </div>
                                <RouteElevationMap points=sel_points locale=loc_sig />
                                <MapLibreMap points=map_points locale=loc_sig height=300.0 />
                                <div class="pc-grid pc-grid-2">
                                    <div>
                                        <label class="pc-label">{tr(loc, "routes.trainer_mode")}</label>
                                        <select
                                            class="pc-select"
                                            prop:value=move || launch_mode.get()
                                            on:change=move |ev| launch_mode.set(event_target_value(&ev))
                                        >
                                            <option value="sim">{tr(loc, "routes.mode_sim")}</option>
                                            <option value="erg_route">{tr(loc, "routes.mode_erg_route")}</option>
                                        </select>
                                    </div>
                                    <div>
                                        <label class="pc-label">{move || format!("{} {}%", tr(locale.get(), "routes.trainer_difficulty"), difficulty_pct.get())}</label>
                                        <input
                                            type="range"
                                            min="10"
                                            max="100"
                                            class="pc-input"
                                            prop:value=move || difficulty_pct.get().to_string()
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                                    difficulty_pct.set(v);
                                                }
                                            }
                                        />
                                    </div>
                                </div>
                                <Show when=move || launch_mode.get() == "erg_route">
                                    <div>
                                        <label class="pc-label">{tr(loc, "routes.erg_workout")}</label>
                                        <select
                                            class="pc-select"
                                            prop:value=move || selected_workout_id.get()
                                            on:change=move |ev| selected_workout_id.set(event_target_value(&ev))
                                        >
                                            {move || workouts.get().into_iter().map(|w| {
                                                view! { <option value=w.id.clone()>{w.name}</option> }
                                            }).collect_view()}
                                        </select>
                                    </div>
                                </Show>
                                <button class="pc-btn pc-btn-primary" on:click=move |ev| on_launch.run(ev)>
                                    {tr(loc, "routes.load_and_ride")}
                                </button>
                            </>
                        }.into_any(),
                        None => view! { <p class="pc-muted">{tr(loc, "routes.select_prompt")}</p> }.into_any(),
                    }}}
                </div>
            </div>
        </div>
    }
}
