//! Routes & SIM Launcher page: GPX upload, interactive route editor (trim/loop/copy/default), elevation & MapLibre view.

use leptos::prelude::*;
use paincave_core::protocol::{BridgeCommand, RoutePoint};
use paincave_core::routes::{haversine_meters, parse_gpx_route};
use std::collections::HashSet;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::api::client::{
    delete_route, duplicate_route, get_flattened_workout, get_route, get_routes, get_workouts,
    set_default_route, update_route, upload_gpx_route,
};
use crate::api::{
    AthleteThreshold, DuplicateRoutePayload, RouteDetailResponse, RouteRecord, UpdateRoutePayload,
    WorkoutRecord,
};
use crate::bridge_client::wasm::BridgeHandle;
use crate::components::maplibre_map::MapLibreMap;
use crate::components::route_elevation_map::RouteElevationMap;
use crate::i18n::{Locale, tr};
use crate::pages::shared::read_file_bytes;
use crate::state_helpers::AppRoute;

fn cumulative_distances_m(points: &[RoutePoint]) -> Vec<f64> {
    let mut out = Vec::with_capacity(points.len());
    let mut total = 0.0_f64;
    for (i, pt) in points.iter().enumerate() {
        if i > 0 {
            total += haversine_meters(&points[i - 1], pt);
        }
        out.push(total);
    }
    out
}

fn preview_slice_stats(points: &[RoutePoint]) -> (f64, f64, f64) {
    let mut dist = 0.0_f64;
    let mut ascent = 0.0_f64;
    let mut max_g = 0.0_f64;
    for pair in points.windows(2) {
        let seg = haversine_meters(&pair[0], &pair[1]);
        if seg < 0.5 {
            continue;
        }
        dist += seg;
        let de = pair[1].elevation_m - pair[0].elevation_m;
        if de > 0.0 {
            ascent += de;
        }
        let g = ((de / seg) * 100.0).clamp(-15.0, 22.0);
        if g > max_g {
            max_g = g;
        }
    }
    (dist, ascent, max_g)
}

#[component]
pub fn RoutesPage(
    locale: RwSignal<Locale>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
    #[prop(default = false)] embedded: bool,
    #[prop(default = None)] on_route_loaded: Option<Callback<()>>,
    #[prop(default = None)] on_routes_changed: Option<Callback<()>>,
) -> impl IntoView {
    let routes = RwSignal::new(Vec::<RouteRecord>::new());
    let selected = RwSignal::new(Option::<RouteDetailResponse>::None);
    let workouts = RwSignal::new(Vec::<WorkoutRecord>::new());
    let launch_mode = RwSignal::new("sim".to_owned());
    let selected_workout_id = RwSignal::new(String::new());
    let difficulty_pct = RwSignal::new(100_u8);
    let search_q = RwSignal::new(String::new());
    let confirm_delete_id = RwSignal::new(Option::<String>::None);
    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);
    let routes_load_seq = RwSignal::new(0_u64);
    let select_seq = RwSignal::new(0_u64);
    let pending_deleted_ids = RwSignal::new(HashSet::<String>::new());

    // Inline route editor state
    let edit_open = RwSignal::new(false);
    let edit_name = RwSignal::new(String::new());
    let edit_loop = RwSignal::new(true);
    let edit_trim_start = RwSignal::new(0_usize);
    let edit_trim_end = RwSignal::new(1_usize);
    let saving_edit = RwSignal::new(false);

    let reset_editor_from_detail = move |det: &RouteDetailResponse| {
        let _ = edit_name.try_set(det.route.name.clone());
        let _ = edit_loop.try_set(det.route.loop_route);
        let _ = edit_trim_start.try_set(0);
        let _ = edit_trim_end.try_set(det.points.len().saturating_sub(1).max(1));
    };

    let select_route = move |id: String| {
        let Some(seq) = select_seq.try_get_untracked().map(|s| s.wrapping_add(1)) else {
            return;
        };
        if select_seq.try_set(seq).is_some() {
            return;
        }
        spawn_local(async move {
            match get_route(&id).await {
                Ok(detail) => {
                    if select_seq.try_get_untracked() != Some(seq) {
                        return;
                    }
                    reset_editor_from_detail(&detail);
                    let _ = edit_open.try_set(false);
                    let _ = selected.try_set(Some(detail));
                }
                Err(e) => {
                    if select_seq.try_get_untracked() == Some(seq) {
                        let _ = error_msg.try_set(Some(e));
                    }
                }
            }
        });
    };

    Effect::new(move |_| {
        let _t = refresh_tick.get();
        let seq = routes_load_seq.get_untracked().wrapping_add(1);
        routes_load_seq.set(seq);
        spawn_local(async move {
            match get_routes().await {
                Ok(list) => {
                    if routes_load_seq.try_get_untracked() != Some(seq) {
                        return;
                    }
                    let blocked = pending_deleted_ids.try_get_untracked().unwrap_or_default();
                    let visible: Vec<RouteRecord> = list
                        .into_iter()
                        .filter(|r| !blocked.contains(&r.id))
                        .collect();
                    if selected
                        .try_get_untracked()
                        .is_some_and(|cur| cur.is_none())
                        && let Some(first) = visible
                            .iter()
                            .find(|r| r.is_default)
                            .or_else(|| visible.first())
                    {
                        select_route(first.id.clone());
                    }
                    let _ = routes.try_set(visible);
                }
                Err(e) => {
                    if routes_load_seq.try_get_untracked() == Some(seq) {
                        let _ = error_msg.try_set(Some(e));
                    }
                }
            }
            if let Ok(wkts) = get_workouts().await
                && routes_load_seq.try_get_untracked() == Some(seq)
            {
                let cycling: Vec<WorkoutRecord> = wkts
                    .into_iter()
                    .filter(|w| w.effective_sport() == "cycling")
                    .collect();
                if selected_workout_id
                    .try_get_untracked()
                    .is_some_and(|s| s.is_empty())
                    && let Some(first) = cycling.first()
                {
                    let _ = selected_workout_id.try_set(first.id.clone());
                }
                let _ = workouts.try_set(cycling);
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
                    let raw_name = file.name();
                    let fallback =
                        if raw_name.to_ascii_lowercase().ends_with(".gpx") && raw_name.len() > 4 {
                            raw_name[..raw_name.len() - 4].to_owned()
                        } else {
                            raw_name
                        };
                    match parse_gpx_route(&xml, &fallback) {
                        Ok(analyzed) => match upload_gpx_route(&xml, Some(&analyzed.name)).await {
                            Ok(detail) => {
                                let _ = select_seq.try_update(|s| *s = s.wrapping_add(1));
                                if status_msg
                                    .try_set(Some(format!(
                                        "{} {}",
                                        tr(loc_now, "routes.uploaded_gpx"),
                                        detail.route.name
                                    )))
                                    .is_some()
                                {
                                    return;
                                }
                                reset_editor_from_detail(&detail);
                                let _ = edit_open.try_set(false);
                                let _ = selected.try_set(Some(detail));
                                let _ = refresh_tick.try_update(|v| *v += 1);
                                if let Some(cb) = on_routes_changed {
                                    cb.run(());
                                }
                            }
                            Err(e) => {
                                let _ = error_msg.try_set(Some(e));
                            }
                        },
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

    let on_save_route_edit = move |save_as_copy: bool| {
        let Some(det) = selected.get_untracked() else {
            return;
        };
        let loc_now = locale.get_untracked();
        let n = det.points.len();
        if n < 2 {
            return;
        }
        let s = edit_trim_start.get_untracked().min(n - 2);
        let e = edit_trim_end.get_untracked().clamp(s + 1, n - 1);
        let is_trimmed = s > 0 || e + 1 < n;
        let payload = UpdateRoutePayload {
            name: {
                let cleaned = edit_name.get_untracked().trim().to_owned();
                (!cleaned.is_empty()).then_some(cleaned)
            },
            loop_route: Some(edit_loop.get_untracked()),
            trim_start_idx: is_trimmed.then_some(s),
            trim_end_idx: is_trimmed.then_some(e),
            save_as_copy: Some(save_as_copy),
            set_default: None,
        };
        let id = det.route.id;
        saving_edit.set(true);
        error_msg.set(None);
        spawn_local(async move {
            match update_route(&id, &payload).await {
                Ok(updated) => {
                    let _ = select_seq.try_update(|s| *s = s.wrapping_add(1));
                    let msg_key = if save_as_copy {
                        "routes.copied_saved"
                    } else {
                        "routes.edited_saved"
                    };
                    if status_msg
                        .try_set(Some(format!(
                            "{} {}",
                            tr(loc_now, msg_key),
                            updated.route.name
                        )))
                        .is_some()
                    {
                        return;
                    }
                    reset_editor_from_detail(&updated);
                    let _ = edit_open.try_set(false);
                    let _ = selected.try_set(Some(updated));
                    let _ = refresh_tick.try_update(|v| *v += 1);
                    if let Some(cb) = on_routes_changed {
                        cb.run(());
                    }
                }
                Err(err) => {
                    let _ = error_msg.try_set(Some(err));
                }
            }
            let _ = saving_edit.try_set(false);
        });
    };

    let on_duplicate_route = Callback::new(move |id: String| {
        let loc_now = locale.get_untracked();
        error_msg.set(None);
        spawn_local(async move {
            match duplicate_route(
                &id,
                &DuplicateRoutePayload {
                    name: None,
                    loop_route: None,
                    set_default: None,
                },
            )
            .await
            {
                Ok(duplicated) => {
                    let _ = select_seq.try_update(|s| *s = s.wrapping_add(1));
                    let _ = status_msg.try_set(Some(format!(
                        "{} {}",
                        tr(loc_now, "routes.copied_saved"),
                        duplicated.route.name
                    )));
                    reset_editor_from_detail(&duplicated);
                    let _ = edit_open.try_set(false);
                    let _ = selected.try_set(Some(duplicated));
                    let _ = refresh_tick.try_update(|v| *v += 1);
                    if let Some(cb) = on_routes_changed {
                        cb.run(());
                    }
                }
                Err(err) => {
                    let _ = error_msg.try_set(Some(err));
                }
            }
        });
    });

    let on_launch = Callback::new(move |_: web_sys::MouseEvent| {
        let loc_now = locale.get_untracked();
        if bridge.snapshot.get_untracked().has_active_ride() {
            error_msg.set(Some(tr(loc_now, "ride.active_ride_guard").to_owned()));
            return;
        }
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
            if let Some(cb) = on_route_loaded {
                cb.run(());
            } else if !embedded {
                on_navigate.run(AppRoute::TrainerRide);
            }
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
                        if selected.try_get_untracked().is_some()
                            && let Some(cb) = on_route_loaded
                        {
                            cb.run(());
                        } else if !embedded {
                            on_navigate.run(AppRoute::TrainerRide);
                        }
                    }
                    Err(e) => {
                        let _ = error_msg.try_set(Some(e));
                    }
                }
            });
        }
    });

    let sel_points = Memo::new(move |_| selected.get().map(|d| d.points).unwrap_or_default());
    let trim_range_sig = Signal::derive(move || {
        if edit_open.get() {
            let n = sel_points.get().len();
            if n >= 2 {
                let s = edit_trim_start.get().min(n - 2);
                let e = edit_trim_end.get().clamp(s + 1, n - 1);
                return Some((s, e));
            }
        }
        None
    });
    let effective_map_points = Memo::new(move |_| {
        let pts = sel_points.get();
        if let Some((s, e)) = trim_range_sig.get()
            && e < pts.len()
        {
            pts[s..=e]
                .iter()
                .map(|point| (point.lon_deg, point.lat_deg))
                .filter(|&(lon, lat)| {
                    lon.is_finite() && lat.is_finite() && !(lon == 0.0 && lat == 0.0)
                })
                .collect::<Vec<(f64, f64)>>()
        } else {
            pts.into_iter()
                .map(|point| (point.lon_deg, point.lat_deg))
                .filter(|&(lon, lat)| {
                    lon.is_finite() && lat.is_finite() && !(lon == 0.0 && lat == 0.0)
                })
                .collect::<Vec<(f64, f64)>>()
        }
    });
    let has_map_points = Memo::new(move |_| effective_map_points.get().len() >= 2);
    let hover_map_pos = RwSignal::new(Option::<(f64, f64)>::None);
    let loc_sig = Signal::derive(move || locale.get());
    Effect::new(move |_| {
        let _ = selected.get();
        hover_map_pos.set(None);
    });
    let on_elevation_range = Callback::new(move |(s, e): (usize, usize)| {
        if edit_open.get_untracked() {
            let n = sel_points.get_untracked().len();
            if n >= 2 {
                let lo = s.min(e).min(n - 2);
                let hi = s.max(e).clamp(lo + 1, n - 1);
                edit_trim_start.set(lo);
                edit_trim_end.set(hi);
            }
        }
    });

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
                            let rid_confirm = r.id.clone();
                            let rid_del = r.id.clone();
                            let rid_arm = r.id.clone();
                            let rid_duplicate = r.id.clone();
                            let is_sel = cur_id.as_deref() == Some(rid.as_str());
                            let is_preset = r.is_preset;
                            let is_def = r.is_default;
                            let is_confirm_del = confirm_delete_id.get().as_deref() == Some(rid_confirm.as_str());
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
                                        <div class="pc-row" style="gap: 0.3rem;">
                                            {is_def.then(|| view! {
                                                <span class="pc-pill pc-pill-green">{tr(loc, "routes.default_badge")}</span>
                                            })}
                                            <span class="pc-pill">{if is_preset { tr(loc, "routes.preset") } else { "GPX" }}</span>
                                        </div>
                                    </button>
                                    <button
                                        class="pc-btn pc-btn-sm"
                                        on:click=move |_| on_duplicate_route.run(rid_duplicate.clone())
                                    >{tr(loc, "routes.duplicate_btn")}</button>
                                    {(!is_preset).then(|| if is_confirm_del {
                                        view! {
                                            <div class="pc-row">
                                                <button
                                                    class="pc-btn pc-btn-sm pc-btn-danger"
                                                    on:click=move |_| {
                                                        let d_id = rid_del.clone();
                                                        confirm_delete_id.set(None);
                                                        error_msg.set(None);
                                                        if selected.get_untracked().as_ref().is_some_and(|d| d.route.id == d_id) {
                                                            selected.set(None);
                                                        }
                                                        pending_deleted_ids.update(|set| {
                                                            set.insert(d_id.clone());
                                                        });
                                                        routes.update(|list| list.retain(|item| item.id != d_id));
                                                        spawn_local(async move {
                                                            match delete_route(&d_id).await {
                                                                Ok(()) => {
                                                                    if pending_deleted_ids
                                                                        .try_update(|set| {
                                                                            set.remove(&d_id);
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
                                                                    if let Some(cb) = on_routes_changed {
                                                                        cb.run(());
                                                                    }
                                                                }
                                                                Err(e) => {
                                                                    let _ = pending_deleted_ids.try_update(|set| {
                                                                        set.remove(&d_id);
                                                                    });
                                                                    let _ = error_msg.try_set(Some(e));
                                                                    let _ = refresh_tick.try_update(|v| *v += 1);
                                                                }
                                                            }
                                                        });
                                                    }
                                                >{tr(loc, "activity.confirm_delete")}</button>
                                                <button
                                                    class="pc-btn pc-btn-sm"
                                                    on:click=move |_| confirm_delete_id.set(None)
                                                >{tr(loc, "activity.cancel")}</button>
                                            </div>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <button
                                                class="pc-btn pc-btn-sm pc-btn-danger"
                                                on:click=move |_| confirm_delete_id.set(Some(rid_arm.clone()))
                                            >"×"</button>
                                        }.into_any()
                                    })}
                                </div>
                            }
                        }).collect_view().into_any()
                    }}
                </div>

                <div class="pc-card pc-stack">
                    <Show when=move || selected.get().is_none()>
                        <p class="pc-muted">{move || tr(locale.get(), "routes.select_prompt")}</p>
                    </Show>

                    {move || {
                        let loc = locale.get();
                        selected.get().map(|det| {
                            let id_def = det.route.id.clone();
                            let name_def = det.route.name.clone();
                            let rid_duplicate_detail = id_def.clone();
                            let is_def = det.route.is_default;
                            view! {
                                <div class="pc-stack" style="gap: 0.45rem;">
                                    <div class="pc-between" style="flex-wrap: wrap; gap: 0.4rem;">
                                        <strong>{det.route.name.clone()}</strong>
                                        <div class="pc-row">
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click=move |_| on_duplicate_route.run(rid_duplicate_detail.clone())
                                            >{tr(loc, "routes.duplicate_btn")}</button>
                                            {(!is_def).then(|| view! {
                                                <button
                                                    type="button"
                                                    class="pc-btn pc-btn-sm"
                                                    on:click=move |_| {
                                                        let id = id_def.clone();
                                                        let nm = name_def.clone();
                                                        let loc_now = locale.get_untracked();
                                                        let req_seq = select_seq.get_untracked();
                                                        spawn_local(async move {
                                                            match set_default_route(&id).await {
                                                                Ok(()) => {
                                                                    if status_msg
                                                                        .try_set(Some(format!("{} {nm}", tr(loc_now, "routes.default_updated"))))
                                                                        .is_some()
                                                                    {
                                                                        return;
                                                                    }
                                                                    if let Ok(refreshed) = get_route(&id).await
                                                                        && select_seq.try_get_untracked() == Some(req_seq)
                                                                    {
                                                                        let _ = selected.try_set(Some(refreshed));
                                                                    }
                                                                    let _ = refresh_tick.try_update(|v| *v += 1);
                                                                    if selected.try_get_untracked().is_some()
                                                                        && let Some(cb) = on_routes_changed
                                                                    {
                                                                        cb.run(());
                                                                    }
                                                                }
                                                                Err(e) => {
                                                                    let _ = error_msg.try_set(Some(e));
                                                                }
                                                            }
                                                        });
                                                    }
                                                >{tr(loc, "routes.set_default")}</button>
                                            })}
                                            <button
                                                type="button"
                                                class=move || if edit_open.get() { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                                on:click=move |_| {
                                                    if !edit_open.get_untracked()
                                                        && let Some(ref cur) = selected.get_untracked()
                                                    {
                                                        reset_editor_from_detail(cur);
                                                    }
                                                    edit_open.update(|v| *v = !*v);
                                                }
                                            >{tr(loc, "routes.edit_btn")}</button>
                                        </div>
                                    </div>
                                    {(!det.route.description.trim().is_empty()).then(|| view! {
                                        <p class="pc-muted" style="margin: 0; font-size: 0.82rem;">{det.route.description}</p>
                                    })}
                                    <div class="pc-row" style="font-size: 0.78rem; flex-wrap: wrap;">
                                        {is_def.then(|| view! {
                                            <span class="pc-pill pc-pill-green">{tr(loc, "routes.default_badge")}</span>
                                        })}
                                        <span class="pc-pill">{format!("{:.1} km", det.route.distance_m / 1000.0)}</span>
                                        <span class="pc-pill">{format!("{} {:.0} m", tr(loc, "routes.ascent_label"), det.route.total_ascent_m)}</span>
                                        <span class="pc-pill">{format!("{} {:.1}%", tr(loc, "routes.max_grade_label"), det.route.max_grade_pct)}</span>
                                        <span class="pc-pill">{if det.route.loop_route { tr(loc, "routes.loop_label") } else { tr(loc, "routes.point_to_point") }}</span>
                                        <span class="pc-muted">{format!("{} pts", det.route.point_count)}</span>
                                    </div>
                                </div>
                            }
                        })
                    }}

                    <Show when=move || edit_open.get() && selected.get().is_some()>
                        {move || {
                            let det = selected.get()?;
                            let pts = det.points;
                            let n = pts.len();
                            if n < 2 {
                                return None;
                            }
                            let cum = std::sync::Arc::new(cumulative_distances_m(&pts));
                            let pts_arc = std::sync::Arc::new(pts);
                            let cum_start = std::sync::Arc::clone(&cum);
                            let cum_end = std::sync::Arc::clone(&cum);
                            let pts_stats = std::sync::Arc::clone(&pts_arc);
                            let is_preset = det.route.is_preset;
                            Some(view! {
                                <div class="pc-inset pc-stack" style="gap: 0.55rem;">
                                    <div class="pc-muted" style="font-size: 0.78rem;">
                                        {move || tr(locale.get(), "routes.trim_hint")}
                                    </div>
                                    <div class="pc-grid pc-grid-2">
                                        <div>
                                            <label class="pc-label">{move || tr(locale.get(), "common.name")}</label>
                                            <input
                                                type="text"
                                                class="pc-input"
                                                maxlength="140"
                                                prop:value=move || edit_name.get()
                                                on:input=move |ev| edit_name.set(event_target_value(&ev))
                                            />
                                        </div>
                                        <div style="display: flex; align-items: flex-end; padding-bottom: 0.35rem;">
                                            <label class="pc-row" style="cursor: pointer; font-size: 0.85rem;">
                                                <input
                                                    type="checkbox"
                                                    prop:checked=move || edit_loop.get()
                                                    on:change=move |ev| edit_loop.set(event_target_checked(&ev))
                                                />
                                                <span>{move || tr(locale.get(), "routes.loop_route_toggle")}</span>
                                            </label>
                                        </div>
                                    </div>
                                    <div class="pc-grid pc-grid-2">
                                        <div>
                                            <label class="pc-label">
                                                {move || {
                                                    let s = edit_trim_start.get().min(n - 2);
                                                    let start_km = cum_start.get(s).copied().unwrap_or(0.0) / 1000.0;
                                                    format!("{} · {start_km:.2} km (#{s})", tr(locale.get(), "routes.trim_start"))
                                                }}
                                            </label>
                                            <input
                                                type="range"
                                                min="0"
                                                max=(n.saturating_sub(2)).to_string()
                                                class="pc-input"
                                                prop:value=move || edit_trim_start.get().min(n - 2).to_string()
                                                on:input=move |ev| {
                                                    if let Ok(v) = event_target_value(&ev).parse::<usize>() {
                                                        let cur_e = edit_trim_end.get_untracked().min(n - 1);
                                                        edit_trim_start.set(v.min(cur_e.saturating_sub(1)));
                                                    }
                                                }
                                            />
                                        </div>
                                        <div>
                                            <label class="pc-label">
                                                {move || {
                                                    let s = edit_trim_start.get().min(n - 2);
                                                    let e = edit_trim_end.get().clamp(s + 1, n - 1);
                                                    let end_km = cum_end.get(e).copied().unwrap_or(0.0) / 1000.0;
                                                    format!("{} · {end_km:.2} km (#{e})", tr(locale.get(), "routes.trim_end"))
                                                }}
                                            </label>
                                            <input
                                                type="range"
                                                min="1"
                                                max=(n.saturating_sub(1)).to_string()
                                                class="pc-input"
                                                prop:value=move || {
                                                    let s = edit_trim_start.get_untracked().min(n - 2);
                                                    edit_trim_end.get().clamp(s + 1, n - 1).to_string()
                                                }
                                                on:input=move |ev| {
                                                    if let Ok(v) = event_target_value(&ev).parse::<usize>() {
                                                        let cur_s = edit_trim_start.get_untracked();
                                                        edit_trim_end.set(v.clamp(cur_s + 1, n - 1));
                                                    }
                                                }
                                            />
                                        </div>
                                    </div>
                                    <div class="pc-between" style="flex-wrap: wrap; gap: 0.45rem;">
                                        {move || {
                                            let s = edit_trim_start.get().min(n - 2);
                                            let e = edit_trim_end.get().clamp(s + 1, n - 1);
                                            let (tdist, tasc, tmaxg) = preview_slice_stats(&pts_stats[s..=e]);
                                            view! {
                                                <div class="pc-row" style="font-size: 0.78rem;">
                                                    <span class="pc-pill pc-pill-green">{format!("{:.2} km", tdist / 1000.0)}</span>
                                                    <span class="pc-pill">{format!("+{tasc:.0} m")}</span>
                                                    <span class="pc-pill">{format!("max {tmaxg:.1}%")}</span>
                                                    <span class="pc-muted">{format!("{} pts", e - s + 1)}</span>
                                                </div>
                                            }
                                        }}
                                        <div class="pc-row">
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click=move |_| {
                                                    edit_trim_start.set(0);
                                                    edit_trim_end.set(n.saturating_sub(1).max(1));
                                                }
                                            >{move || tr(locale.get(), "routes.reset_trim")}</button>
                                            {(!is_preset).then(|| view! {
                                                <button
                                                    type="button"
                                                    class="pc-btn pc-btn-sm pc-btn-primary"
                                                    disabled=move || saving_edit.get()
                                                    on:click=move |_| on_save_route_edit(false)
                                                >{move || tr(locale.get(), "routes.save_edit")}</button>
                                            })}
                                            <button
                                                type="button"
                                                class=if is_preset { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                                disabled=move || saving_edit.get()
                                                on:click=move |_| on_save_route_edit(true)
                                            >{move || tr(locale.get(), "routes.save_as_copy")}</button>
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click=move |_| edit_open.set(false)
                                            >{move || tr(locale.get(), "activity.cancel")}</button>
                                        </div>
                                    </div>
                                </div>
                            })
                        }}
                    </Show>

                    <Show when=move || selected.get().is_some()>
                        <RouteElevationMap
                            points=sel_points
                            trim_range=trim_range_sig
                            on_range_selected=Some(on_elevation_range)
                            on_hover_point=Some(Callback::new(move |pos| hover_map_pos.set(pos)))
                            locale=loc_sig
                        />
                        <Show when=move || has_map_points.get()>
                            <MapLibreMap
                                points=effective_map_points
                                hover_pos=hover_map_pos
                                locale=loc_sig
                                height=300.0
                            />
                        </Show>
                        <div class="pc-grid pc-grid-2">
                            <div>
                                <label class="pc-label">{move || tr(locale.get(), "routes.trainer_mode")}</label>
                                <select
                                    class="pc-select"
                                    prop:value=move || launch_mode.get()
                                    on:change=move |ev| launch_mode.set(event_target_value(&ev))
                                >
                                    <option value="sim">{move || tr(locale.get(), "routes.mode_sim")}</option>
                                    <option value="erg_route">{move || tr(locale.get(), "routes.mode_erg_route")}</option>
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
                                <label class="pc-label">{move || tr(locale.get(), "routes.erg_workout")}</label>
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
                            {move || tr(locale.get(), "routes.load_and_ride")}
                        </button>
                    </Show>
                </div>
            </div>
        </div>
    }
}
