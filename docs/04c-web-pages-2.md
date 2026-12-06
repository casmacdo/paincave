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
- Only files matching these patterns are included: crates/paincave-web/src/pages/calendar.rs, crates/paincave-web/src/pages/analytics.rs, crates/paincave-web/src/pages/measurements.rs, crates/paincave-web/src/pages/routes.rs, crates/paincave-web/src/pages/settings.rs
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
        analytics.rs
        calendar.rs
        measurements.rs
        routes.rs
        settings.rs
</directory_structure>

<files>
This section contains the contents of the repository's files.

<file path="crates/paincave-web/src/pages/routes.rs">
//! Routes & SIM Launcher page: presets, GPX upload, interactive route editor (trim/loop/copy/default), elevation & MapLibre view.

use leptos::prelude::*;
use paincave_core::protocol::{BridgeCommand, RoutePoint};
use paincave_core::routes::{haversine_meters, parse_gpx_route};
use std::collections::HashSet;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::api::client::{
    delete_route, get_flattened_workout, get_route, get_routes, get_workouts, set_default_route,
    update_route, upload_gpx_route,
};
use crate::api::{
    AthleteThreshold, RouteDetailResponse, RouteRecord, UpdateRoutePayload, WorkoutRecord,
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
                    let fallback = file.name().trim_end_matches(".gpx").to_owned();
                    match parse_gpx_route(&xml, &fallback) {
                        Ok(analyzed) => match upload_gpx_route(&xml, Some(&analyzed.name)).await {
                            Ok(detail) => {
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
                            let is_def = det.route.is_default;
                            view! {
                                <div class="pc-stack" style="gap: 0.45rem;">
                                    <div class="pc-between" style="flex-wrap: wrap; gap: 0.4rem;">
                                        <strong>{det.route.name.clone()}</strong>
                                        <div class="pc-row">
                                            {(!is_def).then(|| view! {
                                                <button
                                                    type="button"
                                                    class="pc-btn pc-btn-sm"
                                                    on:click=move |_| {
                                                        let id = id_def.clone();
                                                        let nm = name_def.clone();
                                                        let loc_now = locale.get_untracked();
                                                        spawn_local(async move {
                                                            match set_default_route(&id).await {
                                                                Ok(()) => {
                                                                    if status_msg
                                                                        .try_set(Some(format!("{} {nm}", tr(loc_now, "routes.default_updated"))))
                                                                        .is_some()
                                                                    {
                                                                        return;
                                                                    }
                                                                    if let Ok(refreshed) = get_route(&id).await {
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
                            let loc = locale.get();
                            let det = selected.get()?;
                            let pts = det.points;
                            let n = pts.len();
                            if n < 2 {
                                return None;
                            }
                            let cum = cumulative_distances_m(&pts);
                            let s = edit_trim_start.get().min(n - 2);
                            let e = edit_trim_end.get().clamp(s + 1, n - 1);
                            let start_km = cum.get(s).copied().unwrap_or(0.0) / 1000.0;
                            let end_km = cum.get(e).copied().unwrap_or(0.0) / 1000.0;
                            let (tdist, tasc, tmaxg) = preview_slice_stats(&pts[s..=e]);
                            let is_preset = det.route.is_preset;
                            Some(view! {
                                <div class="pc-inset pc-stack" style="gap: 0.55rem;">
                                    <div class="pc-muted" style="font-size: 0.78rem;">
                                        {tr(loc, "routes.trim_hint")}
                                    </div>
                                    <div class="pc-grid pc-grid-2">
                                        <div>
                                            <label class="pc-label">{tr(loc, "common.name")}</label>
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
                                                <span>{tr(loc, "routes.loop_route_toggle")}</span>
                                            </label>
                                        </div>
                                    </div>
                                    <div class="pc-grid pc-grid-2">
                                        <div>
                                            <label class="pc-label">{format!("{} · {start_km:.2} km (#{s})", tr(loc, "routes.trim_start"))}</label>
                                            <input
                                                type="range"
                                                min="0"
                                                max=(n.saturating_sub(2)).to_string()
                                                class="pc-input"
                                                prop:value=move || edit_trim_start.get().to_string()
                                                on:input=move |ev| {
                                                    if let Ok(v) = event_target_value(&ev).parse::<usize>() {
                                                        let cur_e = edit_trim_end.get_untracked().min(n - 1);
                                                        edit_trim_start.set(v.min(cur_e.saturating_sub(1)));
                                                    }
                                                }
                                            />
                                        </div>
                                        <div>
                                            <label class="pc-label">{format!("{} · {end_km:.2} km (#{e})", tr(loc, "routes.trim_end"))}</label>
                                            <input
                                                type="range"
                                                min="1"
                                                max=(n.saturating_sub(1)).to_string()
                                                class="pc-input"
                                                prop:value=move || edit_trim_end.get().to_string()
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
                                        <div class="pc-row" style="font-size: 0.78rem;">
                                            <span class="pc-pill pc-pill-green">{format!("{:.2} km", tdist / 1000.0)}</span>
                                            <span class="pc-pill">{format!("+{tasc:.0} m")}</span>
                                            <span class="pc-pill">{format!("max {tmaxg:.1}%")}</span>
                                            <span class="pc-muted">{format!("{} pts", e - s + 1)}</span>
                                        </div>
                                        <div class="pc-row">
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click=move |_| {
                                                    edit_trim_start.set(0);
                                                    edit_trim_end.set(n.saturating_sub(1).max(1));
                                                }
                                            >{tr(loc, "routes.reset_trim")}</button>
                                            {(!is_preset).then(|| view! {
                                                <button
                                                    type="button"
                                                    class="pc-btn pc-btn-sm pc-btn-primary"
                                                    disabled=move || saving_edit.get()
                                                    on:click=move |_| on_save_route_edit(false)
                                                >{tr(loc, "routes.save_edit")}</button>
                                            })}
                                            <button
                                                type="button"
                                                class=if is_preset { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                                disabled=move || saving_edit.get()
                                                on:click=move |_| on_save_route_edit(true)
                                            >{tr(loc, "routes.save_as_copy")}</button>
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click=move |_| edit_open.set(false)
                                            >{tr(loc, "activity.cancel")}</button>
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
</file>

<file path="crates/paincave-web/src/pages/calendar.rs">
//! Interactive Drag-and-Drop Training Calendar & Workout Dock Planner.

use chrono::{Datelike, Duration, NaiveDate, Utc};
use leptos::prelude::*;
use paincave_core::physiology::js_round;
use paincave_core::workout::{AnyWorkoutSpec, flatten_run_workout, flatten_workout};
use std::collections::HashSet;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{
    create_workout, delete_calendar_session, get_calendar, get_workouts, schedule_session,
    update_calendar_session,
};
use crate::api::{
    AthleteThreshold, PlannedSessionRecord, RideRecord, ScheduleSessionPayload,
    UpdateCalendarSessionPayload, WorkoutRecord, workout_export_fit_url,
};
use crate::bridge_client::wasm::BridgeHandle;
use crate::calendar_templates::{
    build_template_spec, format_calendar_day_badge, monday_of_week, quick_templates,
    weekday_headers,
};
use crate::chart_math::build_workout_profile_polygons;
use crate::components::activity_detail_modal::ActivityDetailModal;
use crate::components::live_workout_chart::LiveWorkoutChart;
use crate::i18n::{Locale, tr, tr_sport, tr_status};
use crate::pages::shared::launch_workout_on_trainer;
use crate::state_helpers::{AppRoute, format_duration_clock};
use crate::workout_filters::{
    CATEGORY_FILTER_OPTIONS, DURATION_FILTER_OPTIONS, DurationFilter, INTENSITY_FILTER_OPTIONS,
    IntensityFilter, WorkoutFilterCriteria, WorkoutSort, estimate_workout_if,
    template_category_and_if,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum CalendarDrag {
    LibraryWorkout {
        workout_id: String,
        name: String,
        sport: String,
    },
    QuickTemplate {
        template_id: &'static str,
        name: String,
        sport: String,
    },
    PlannedSession {
        session_id: String,
        workout_id: String,
        name: String,
        from_day: String,
    },
    RepeatRide {
        workout_id: String,
        name: String,
    },
}

impl CalendarDrag {
    fn key(&self) -> String {
        match self {
            Self::LibraryWorkout { workout_id, .. } => format!("lib:{workout_id}"),
            Self::QuickTemplate { template_id, .. } => format!("tpl:{template_id}"),
            Self::PlannedSession { session_id, .. } => format!("plan:{session_id}"),
            Self::RepeatRide { workout_id, .. } => format!("rep:{workout_id}"),
        }
    }

    fn display_name(&self) -> &str {
        match self {
            Self::LibraryWorkout { name, .. }
            | Self::QuickTemplate { name, .. }
            | Self::PlannedSession { name, .. }
            | Self::RepeatRide { name, .. } => name,
        }
    }
}

fn sport_accent_class(sport: &str) -> &'static str {
    match sport {
        "running" => "pc-sport-running",
        "strength" | "mobility" => "pc-sport-strength",
        _ => "pc-sport-cycling",
    }
}

fn format_compact_mins(dur_s: u32) -> String {
    format!("{}m", dur_s.div_ceil(60).max(1))
}

#[component]
fn MiniCyclingProfile(spec: AnyWorkoutSpec) -> impl IntoView {
    let AnyWorkoutSpec::Cycling(ref bike) = spec else {
        return view! { <span></span> }.into_any();
    };
    let Ok(flat) = flatten_workout(bike, 250) else {
        return view! { <span></span> }.into_any();
    };
    if flat.is_empty() {
        return view! { <span></span> }.into_any();
    }
    let (_, polys) = build_workout_profile_polygons(&flat, 250, 22.0);
    view! {
        <svg viewBox="0 0 800 22" preserveAspectRatio="none" class="pc-mini-profile">
            {polys.into_iter().map(|p| view! {
                <polygon points=p.points_attr fill=p.fill_hex opacity="0.88" />
            }).collect_view()}
        </svg>
    }
    .into_any()
}

fn start_drag_transfer(ev: &web_sys::DragEvent, key: &str) {
    if let Some(dt) = ev.data_transfer() {
        let _ = dt.set_data("text/plain", key);
        dt.set_effect_allowed("copyMove");
    }
}

#[allow(clippy::too_many_arguments)]
fn render_dock_expanded_details(
    loc: Locale,
    ftp_sig: Signal<u16>,
    loc_sig: Signal<Locale>,
    description: Option<String>,
    category_label: &str,
    if_val: f64,
    spec_opt: Option<AnyWorkoutSpec>,
    arm_item: CalendarDrag,
    armed_drag: RwSignal<Option<CalendarDrag>>,
    launch_wid: Option<String>,
    indoor_trainer_enabled: Signal<bool>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
    error_msg: RwSignal<Option<String>>,
) -> AnyView {
    let ftp = ftp_sig.get_untracked().max(50);
    let cycling_steps = match spec_opt {
        Some(AnyWorkoutSpec::Cycling(ref c)) => flatten_workout(c, ftp).ok(),
        _ => None,
    };
    let run_steps = match spec_opt {
        Some(AnyWorkoutSpec::Running(ref r)) => flatten_run_workout(r, 270.0).ok(),
        _ => None,
    };
    let strength_blocks = match spec_opt {
        Some(AnyWorkoutSpec::Strength(ref s)) => Some(s.blocks.clone()),
        _ => None,
    };
    let key_cmp = arm_item.key();
    let key_lbl = arm_item.key();
    let cat_owned = category_label.to_owned();
    let can_load = indoor_trainer_enabled.get() && launch_wid.is_some();

    view! {
        <div
            class="pc-dock-expanded"
            on:click=move |ev| ev.stop_propagation()
        >
            {description.filter(|d| !d.trim().is_empty()).map(|d| view! {
                <div class="pc-muted" style="font-size: 0.75rem; line-height: 1.38;">{d}</div>
            })}
            <div class="pc-row" style="gap: 0.25rem; flex-wrap: wrap;">
                <span class="pc-pill" style="font-size: 0.68rem;">{cat_owned}</span>
                {(if_val > 0.0).then(|| view! {
                    <span class="pc-pill" style="font-size: 0.68rem;">{format!("IF {if_val:.2}")}</span>
                })}
            </div>
            {cycling_steps.map(|steps| {
                let total_steps = steps.len();
                let preview: Vec<_> = steps.iter().take(5).cloned().collect();
                let extra = total_steps.saturating_sub(preview.len());
                let step_sig = Signal::derive(move || steps.clone());
                view! {
                    <div class="pc-stack" style="gap: 0.3rem;">
                        <LiveWorkoutChart
                            steps=step_sig
                            ftp_watts=ftp_sig
                            height=74.0
                            interactive=true
                            compact=true
                            locale=loc_sig
                        />
                        <div class="pc-dock-step-list">
                            {preview.into_iter().map(|st| {
                                let tgt = match (st.watts_start, st.watts_end) {
                                    (Some(a), Some(b)) if a != b => format!("{a}–{b} W"),
                                    (Some(a), _) => format!("{a} W"),
                                    _ => tr(loc, "common.open").to_owned(),
                                };
                                view! {
                                    <div class="pc-dock-step-row">
                                        <span style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{st.label}</span>
                                        <span>{format!("{} · {tgt}", format_duration_clock(st.duration_s))}</span>
                                    </div>
                                }
                            }).collect_view()}
                            {(extra > 0).then(|| view! {
                                <div class="pc-muted" style="font-size: 0.69rem;">
                                    {format!("+{extra} {}", tr(loc, "calendar.steps_more"))}
                                </div>
                            })}
                        </div>
                    </div>
                }
            })}
            {run_steps.map(|rsteps| {
                let preview: Vec<_> = rsteps.iter().take(4).cloned().collect();
                let extra = rsteps.len().saturating_sub(preview.len());
                view! {
                    <div class="pc-dock-step-list">
                        {preview.into_iter().map(|st| view! {
                            <div class="pc-dock-step-row">
                                <span>{st.label}</span>
                                <span>{format_duration_clock(st.duration_s)}</span>
                            </div>
                        }).collect_view()}
                        {(extra > 0).then(|| view! {
                            <div class="pc-muted" style="font-size: 0.69rem;">
                                {format!("+{extra} {}", tr(loc, "calendar.steps_more"))}
                            </div>
                        })}
                    </div>
                }
            })}
            {strength_blocks.map(|blocks| view! {
                <div class="pc-dock-step-list">
                    {blocks.into_iter().take(4).map(|blk| view! {
                        <div class="pc-dock-step-row">
                            <span>{blk.label}</span>
                            <span>{format!("{} ex.", blk.exercises.len())}</span>
                        </div>
                    }).collect_view()}
                </div>
            })}
            <div class="pc-row" style="gap: 0.3rem; flex-wrap: wrap;">
                <button
                    type="button"
                    class=move || {
                        if armed_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp) {
                            "pc-btn pc-btn-sm pc-btn-primary"
                        } else {
                            "pc-btn pc-btn-sm"
                        }
                    }
                    on:click=move |_| {
                        let next = arm_item.clone();
                        armed_drag.update(|cur| {
                            *cur = if cur.as_ref().is_some_and(|c| c.key() == next.key()) {
                                None
                            } else {
                                Some(next)
                            };
                        });
                    }
                >
                    {move || {
                        let loc_now = loc_sig.get();
                        if armed_drag.get().as_ref().is_some_and(|a| a.key() == key_lbl) {
                            tr(loc_now, "calendar.stamp_active")
                        } else {
                            tr(loc_now, "calendar.stamp_multi")
                        }
                    }}
                </button>
                {can_load.then(|| {
                    let wid = launch_wid.unwrap_or_default();
                    view! {
                        <button
                            type="button"
                            class="pc-btn pc-btn-sm pc-btn-primary"
                            on:click=move |_| {
                                let w = wid.clone();
                                let loc_now = loc_sig.get_untracked();
                                spawn_local(async move {
                                    if let Err(e) = launch_workout_on_trainer(w, None, loc_now, bridge, on_navigate).await {
                                        let _ = error_msg.try_set(Some(e));
                                    }
                                });
                            }
                        >{tr(loc, "calendar.load_trainer")}</button>
                    }
                })}
            </div>
        </div>
    }.into_any()
}

#[component]
pub fn CalendarPage(
    locale: RwSignal<Locale>,
    indoor_trainer_enabled: Signal<bool>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    bridge: BridgeHandle,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let today = Utc::now().date_naive();
    let window_start = RwSignal::new(monday_of_week(today - Duration::days(7)));
    let planned = RwSignal::new(Vec::<PlannedSessionRecord>::new());
    let rides = RwSignal::new(Vec::<RideRecord>::new());
    let workouts = RwSignal::new(Vec::<WorkoutRecord>::new());

    let selected_ride_uuid = RwSignal::new(Option::<String>::None);
    let expanded_session_id = RwSignal::new(Option::<String>::None);

    let show_dock = RwSignal::new(true);
    let dock_tab = RwSignal::new("library");
    let dock_sport = RwSignal::new("all".to_owned());
    let dock_category = RwSignal::new("all".to_owned());
    let dock_duration = RwSignal::new(DurationFilter::All);
    let dock_intensity = RwSignal::new(IntensityFilter::All);
    let dock_search = RwSignal::new(String::new());
    let expanded_dock_key = RwSignal::new(Option::<String>::None);

    let ftp_sig = Signal::derive(move || {
        latest_thresholds
            .get()
            .and_then(|t| t.ftp_watts)
            .unwrap_or(250)
            .max(50)
    });
    let loc_sig = Signal::derive(move || locale.get());

    let active_drag = RwSignal::new(Option::<CalendarDrag>::None);
    let drag_over_day = RwSignal::new(Option::<String>::None);
    let drag_over_trash = RwSignal::new(false);
    let armed_drag = RwSignal::new(Option::<CalendarDrag>::None);

    let status_msg = RwSignal::new(Option::<String>::None);
    let warnings = RwSignal::new(Vec::<String>::new());
    let error_msg = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);
    let cal_load_seq = RwSignal::new(0_u64);
    let wkts_load_seq = RwSignal::new(0_u64);
    let pending_deleted_ids = RwSignal::new(HashSet::<String>::new());

    Effect::new(move |_| {
        let _tick = refresh_tick.get();
        let start = window_start.get();
        let end = start + Duration::days(27);
        let start_s = start.format("%Y-%m-%d").to_string();
        let end_s = end.format("%Y-%m-%d").to_string();
        let cal_seq = cal_load_seq.get_untracked().wrapping_add(1);
        cal_load_seq.set(cal_seq);
        let wkt_seq = wkts_load_seq.get_untracked().wrapping_add(1);
        wkts_load_seq.set(wkt_seq);
        spawn_local(async move {
            match get_calendar(&start_s, &end_s).await {
                Ok(res) => {
                    if cal_load_seq.try_get_untracked() != Some(cal_seq) {
                        return;
                    }
                    let blocked = pending_deleted_ids.try_get_untracked().unwrap_or_default();
                    let _ = planned.try_set(
                        res.planned_sessions
                            .into_iter()
                            .filter(|s| !blocked.contains(&s.id))
                            .collect(),
                    );
                    let _ = rides.try_set(res.completed_rides);
                }
                Err(e) => {
                    if cal_load_seq.try_get_untracked() == Some(cal_seq) {
                        let _ = error_msg.try_set(Some(e));
                    }
                }
            }
        });
        spawn_local(async move {
            if let Ok(wkts) = get_workouts().await
                && wkts_load_seq.try_get_untracked() == Some(wkt_seq)
            {
                let _ = workouts.try_set(wkts);
            }
        });
    });

    let remove_planned_session = move |session_id: String, name: String| {
        let loc_now = locale.get_untracked();
        pending_deleted_ids.update(|set| {
            set.insert(session_id.clone());
        });
        planned.update(|list| list.retain(|s| s.id != session_id));
        if expanded_session_id.get_untracked().as_deref() == Some(session_id.as_str()) {
            expanded_session_id.set(None);
        }
        spawn_local(async move {
            match delete_calendar_session(&session_id).await {
                Ok(()) => {
                    if pending_deleted_ids
                        .try_update(|set| {
                            set.remove(&session_id);
                        })
                        .is_none()
                    {
                        return;
                    }
                    let _ = status_msg.try_set(Some(format!(
                        "{} {name}",
                        tr(loc_now, "calendar.removed_msg")
                    )));
                    if pending_deleted_ids
                        .try_get_untracked()
                        .is_some_and(|s| s.is_empty())
                    {
                        let _ = refresh_tick.try_update(|v| *v += 1);
                    }
                }
                Err(e) => {
                    let _ = pending_deleted_ids.try_update(|set| {
                        set.remove(&session_id);
                    });
                    let _ = error_msg.try_set(Some(e));
                    let _ = refresh_tick.try_update(|v| *v += 1);
                }
            }
        });
    };

    let apply_item_to_day = move |drag: CalendarDrag, target_day: String, alt_copy: bool| {
        error_msg.set(None);
        warnings.set(Vec::new());
        status_msg.set(None);
        let loc_now = locale.get_untracked();
        let existing_on_target = planned
            .get_untracked()
            .into_iter()
            .find(|p| p.scheduled_date == target_day && p.status == "planned");
        let existing_workouts = workouts.get_untracked();

        spawn_local(async move {
            match drag {
                CalendarDrag::LibraryWorkout {
                    workout_id, name, ..
                }
                | CalendarDrag::RepeatRide { workout_id, name } => {
                    let payload = ScheduleSessionPayload {
                        scheduled_date: target_day.clone(),
                        workout_id,
                        coach_rationale: None,
                        replace_existing: Some(existing_on_target.is_some()),
                    };
                    match schedule_session(&payload).await {
                        Ok(res) => {
                            let _ = warnings.try_set(res.warnings);
                            let _ = status_msg.try_set(Some(format!(
                                "{} {name} ({target_day})",
                                tr(loc_now, "calendar.scheduled_msg")
                            )));
                            let _ = refresh_tick.try_update(|v| *v += 1);
                        }
                        Err(e) => {
                            let _ = error_msg.try_set(Some(e));
                        }
                    }
                }
                CalendarDrag::QuickTemplate {
                    template_id, name, ..
                } => {
                    let tpl_meta = quick_templates().iter().find(|t| t.id == template_id);
                    let workout_id = if let Some(existing_w) = existing_workouts.iter().find(|w| {
                        w.name.eq_ignore_ascii_case(&name)
                            || tpl_meta.is_some_and(|t| {
                                w.name.eq_ignore_ascii_case(t.name)
                                    || w.name.eq_ignore_ascii_case(t.name_fr)
                            })
                    }) {
                        existing_w.id.clone()
                    } else {
                        let Some(spec) = build_template_spec(template_id) else {
                            let _ =
                                error_msg.try_set(Some(format!("Unknown template: {template_id}")));
                            return;
                        };
                        match create_workout(&spec, None).await {
                            Ok(res) => res.workout.id,
                            Err(e) => {
                                let _ = error_msg.try_set(Some(e));
                                return;
                            }
                        }
                    };
                    let payload = ScheduleSessionPayload {
                        scheduled_date: target_day.clone(),
                        workout_id,
                        coach_rationale: None,
                        replace_existing: Some(existing_on_target.is_some()),
                    };
                    match schedule_session(&payload).await {
                        Ok(res) => {
                            let _ = warnings.try_set(res.warnings);
                            let _ = status_msg.try_set(Some(format!(
                                "{} {name} ({target_day})",
                                tr(loc_now, "calendar.scheduled_msg")
                            )));
                            let _ = refresh_tick.try_update(|v| *v += 1);
                        }
                        Err(e) => {
                            let _ = error_msg.try_set(Some(e));
                        }
                    }
                }
                CalendarDrag::PlannedSession {
                    session_id,
                    workout_id,
                    name,
                    from_day,
                } => {
                    if alt_copy {
                        let payload = ScheduleSessionPayload {
                            scheduled_date: target_day.clone(),
                            workout_id,
                            coach_rationale: None,
                            replace_existing: Some(existing_on_target.is_some()),
                        };
                        match schedule_session(&payload).await {
                            Ok(res) => {
                                let _ = warnings.try_set(res.warnings);
                                let _ = status_msg.try_set(Some(format!(
                                    "{} {name} ({target_day})",
                                    tr(loc_now, "calendar.copied_msg")
                                )));
                                let _ = refresh_tick.try_update(|v| *v += 1);
                            }
                            Err(e) => {
                                let _ = error_msg.try_set(Some(e));
                            }
                        }
                        return;
                    }
                    if target_day == from_day {
                        return;
                    }
                    if let Some(other) = existing_on_target.filter(|o| o.id != session_id) {
                        let res_a = update_calendar_session(
                            &session_id,
                            &UpdateCalendarSessionPayload {
                                scheduled_date: Some(target_day.clone()),
                                ..Default::default()
                            },
                        )
                        .await;
                        let res_b = update_calendar_session(
                            &other.id,
                            &UpdateCalendarSessionPayload {
                                scheduled_date: Some(from_day.clone()),
                                ..Default::default()
                            },
                        )
                        .await;
                        match (res_a, res_b) {
                            (Ok(_), Ok(_)) => {
                                let _ = status_msg.try_set(Some(format!(
                                    "{} {name} ↔ {} ({target_day} ↔ {from_day})",
                                    tr(loc_now, "calendar.swapped_msg"),
                                    other.workout_name
                                )));
                                let _ = refresh_tick.try_update(|v| *v += 1);
                            }
                            (Err(e), _) | (_, Err(e)) => {
                                let _ = error_msg.try_set(Some(e));
                            }
                        }
                    } else {
                        match update_calendar_session(
                            &session_id,
                            &UpdateCalendarSessionPayload {
                                scheduled_date: Some(target_day.clone()),
                                ..Default::default()
                            },
                        )
                        .await
                        {
                            Ok(_) => {
                                let _ = status_msg.try_set(Some(format!(
                                    "{} {name} → {target_day}",
                                    tr(loc_now, "calendar.moved_msg")
                                )));
                                let _ = refresh_tick.try_update(|v| *v += 1);
                            }
                            Err(e) => {
                                let _ = error_msg.try_set(Some(e));
                            }
                        }
                    }
                }
            }
        });
    };

    let esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            armed_drag.set(None);
            active_drag.set(None);
            drag_over_day.set(None);
            drag_over_trash.set(false);
        }
    });
    on_cleanup(move || esc.remove());

    let today_str = today.format("%Y-%m-%d").to_string();

    view! {
        <div>
            <div class="pc-page-header">
                <div>
                    <h1 class="pc-h1">{move || tr(locale.get(), "calendar.title")}</h1>
                    <p class="pc-subtitle">
                        {move || {
                            let loc = locale.get();
                            let s = window_start.get();
                            let e = s + Duration::days(27);
                            let completed_cnt = rides.get().len();
                            let total_tss: f64 = rides.get().iter().map(|r| r.tss).sum();
                            format!(
                                "{} → {} · {} {} ({} TSS)",
                                s.format("%Y-%m-%d"),
                                e.format("%Y-%m-%d"),
                                completed_cnt,
                                tr(loc, "calendar.completed_short"),
                                js_round(total_tss) as i64
                            )
                        }}
                    </p>
                </div>
                <div class="pc-row">
                    <button class="pc-btn" on:click=move |_| window_start.update(|d| *d -= Duration::days(7))>{move || tr(locale.get(), "calendar.prev_week")}</button>
                    <button class="pc-btn" on:click=move |_| window_start.set(monday_of_week(today - Duration::days(7)))>{move || tr(locale.get(), "common.today")}</button>
                    <button class="pc-btn" on:click=move |_| window_start.update(|d| *d += Duration::days(7))>{move || tr(locale.get(), "calendar.next_week")}</button>
                    <button
                        class=move || if show_dock.get() { "pc-btn pc-btn-primary" } else { "pc-btn" }
                        on:click=move |_| show_dock.update(|v| *v = !*v)
                    >
                        {move || {
                            let loc = locale.get();
                            if show_dock.get() {
                                tr(loc, "calendar.hide_dock")
                            } else {
                                tr(loc, "calendar.show_dock")
                            }
                        }}
                    </button>
                </div>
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
            {move || {
                let ws = warnings.get();
                (!ws.is_empty()).then(|| view! {
                    <div class="pc-alert pc-alert-warn pc-between">
                        <span>{ws.join(" · ")}</span>
                        <button class="pc-btn pc-btn-sm" on:click=move |_| warnings.set(Vec::new())>"×"</button>
                    </div>
                })
            }}
            {move || armed_drag.get().map(|d| view! {
                <div class="pc-alert pc-alert-ok pc-between">
                    <span>
                        <strong>{tr(locale.get(), "calendar.armed_hint")}</strong>
                        {format!(" {}", d.display_name())}
                    </span>
                    <button class="pc-btn pc-btn-sm" on:click=move |_| armed_drag.set(None)>
                        {tr(locale.get(), "calendar.done")}
                    </button>
                </div>
            })}

            <div class=move || if show_dock.get() { "pc-cal-studio" } else { "pc-cal-studio dock-hidden" }>
                // Left Workout Dock Palette
                <Show when=move || show_dock.get()>
                    <aside class="pc-card pc-cal-dock">
                        <div class="pc-between">
                            <strong style="font-size: 0.95rem;">{move || tr(locale.get(), "calendar.dock_title")}</strong>
                            <div class="pc-row" style="gap: 0.25rem;">
                                <button
                                    type="button"
                                    class=move || if dock_tab.get() == "library" { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                    on:click=move |_| dock_tab.set("library")
                                >{move || tr(locale.get(), "calendar.tab_library")}</button>
                                <button
                                    type="button"
                                    class=move || if dock_tab.get() == "templates" { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                    on:click=move |_| dock_tab.set("templates")
                                >{move || tr(locale.get(), "calendar.tab_templates")}</button>
                            </div>
                        </div>

                        <div class="pc-muted" style="font-size: 0.74rem; line-height: 1.35;">
                            {move || tr(locale.get(), "calendar.drag_hint")}
                        </div>

                        <div class="pc-stack" style="gap: 0.4rem;">
                            <input
                                type="search"
                                class="pc-input"
                                style="font-size: 0.82rem; padding: 0.35rem 0.55rem;"
                                placeholder=move || tr(locale.get(), "calendar.filter_placeholder")
                                prop:value=move || dock_search.get()
                                on:input=move |ev| dock_search.set(event_target_value(&ev))
                            />
                            <div class="pc-row" style="gap: 0.25rem; flex-wrap: wrap;">
                                {["all", "cycling", "running", "strength"].into_iter().map(|val| {
                                    let v_cmp = val.to_owned();
                                    let v_set = val.to_owned();
                                    view! {
                                        <button
                                            type="button"
                                            class=move || if dock_sport.get() == v_cmp { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                            on:click=move |_| dock_sport.set(v_set.clone())
                                        >{move || if val == "all" { tr(locale.get(), "common.all") } else { tr_sport(locale.get(), val) }}</button>
                                    }
                                }).collect_view()}
                            </div>
                            <div class="pc-dock-filters">
                                <select
                                    class="pc-select"
                                    aria-label="Dock workout type"
                                    prop:value=move || dock_category.get()
                                    on:change=move |ev| dock_category.set(event_target_value(&ev))
                                >
                                    {CATEGORY_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                                <select
                                    class="pc-select"
                                    aria-label="Dock workout length"
                                    prop:value=move || dock_duration.get().as_str()
                                    on:change=move |ev| dock_duration.set(DurationFilter::from_code(&event_target_value(&ev)))
                                >
                                    {DURATION_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                                <select
                                    class="pc-select"
                                    aria-label="Dock workout intensity"
                                    prop:value=move || dock_intensity.get().as_str()
                                    on:change=move |ev| dock_intensity.set(IntensityFilter::from_code(&event_target_value(&ev)))
                                >
                                    {INTENSITY_FILTER_OPTIONS.into_iter().map(|(val, key)| view! {
                                        <option value=val>{move || tr(locale.get(), key)}</option>
                                    }).collect_view()}
                                </select>
                            </div>
                            {move || {
                                let loc = locale.get();
                                let criteria = WorkoutFilterCriteria {
                                    query: dock_search.get(),
                                    sport: dock_sport.get(),
                                    category: dock_category.get(),
                                    duration: dock_duration.get(),
                                    intensity: dock_intensity.get(),
                                    sort: WorkoutSort::Recent,
                                };
                                criteria.is_active().then(|| view! {
                                    <div class="pc-between" style="font-size: 0.72rem;">
                                        <button
                                            type="button"
                                            class="pc-btn pc-btn-sm"
                                            on:click=move |_| {
                                                dock_sport.set("all".to_owned());
                                                dock_category.set("all".to_owned());
                                                dock_duration.set(DurationFilter::All);
                                                dock_intensity.set(IntensityFilter::All);
                                                dock_search.set(String::new());
                                            }
                                        >{tr(loc, "workouts.reset_filters")}</button>
                                    </div>
                                })
                            }}
                        </div>

                        <div class="pc-cal-dock-list">
                            {move || {
                                let loc = locale.get();
                                let criteria = WorkoutFilterCriteria {
                                    query: dock_search.get(),
                                    sport: dock_sport.get(),
                                    category: dock_category.get(),
                                    duration: dock_duration.get(),
                                    intensity: dock_intensity.get(),
                                    sort: WorkoutSort::Recent,
                                };
                                if dock_tab.get() == "library" {
                                    let items = criteria.filter_and_sort_workouts(&workouts.get());

                                    if items.is_empty() {
                                        return view! {
                                            <div class="pc-muted" style="font-size: 0.8rem; padding: 0.5rem 0;">
                                                {tr(loc, "workouts.empty")}
                                            </div>
                                        }.into_any();
                                    }

                                    items.into_iter().map(|w| {
                                        let sport = w.effective_sport().to_owned();
                                        let drag_item = CalendarDrag::LibraryWorkout {
                                            workout_id: w.id.clone(),
                                            name: w.name.clone(),
                                            sport: sport.clone(),
                                        };
                                        let drag_start_item = drag_item.clone();
                                        let arm_item = drag_item.clone();
                                        let stamp_arm_item = drag_item.clone();
                                        let drag_key = drag_item.key();
                                        let key_cmp = drag_key.clone();
                                        let key_cmp_drag = drag_key.clone();
                                        let key_expand = drag_key.clone();
                                        let is_expanded = expanded_dock_key.get().as_deref() == Some(drag_key.as_str());
                                        let spec_opt = w.parsed_spec();
                                        let dur = format_compact_mins(w.duration_s);
                                        let tss_lbl = w.predicted_tss.map(|t| format!(" · ~{} TSS", js_round(t) as i64)).unwrap_or_default();
                                        let if_val = estimate_workout_if(&w);
                                        let cat_lbl = w.category.clone();
                                        let desc_opt = (!w.description.trim().is_empty()).then(|| w.description.clone());
                                        let launch_wid = is_expanded.then(|| w.id.clone());
                                        let base_cls = format!("pc-drag-card {}", sport_accent_class(&sport));

                                        view! {
                                            <div
                                                draggable="true"
                                                title=tr(loc, "calendar.alt_click_hint")
                                                class=move || {
                                                    let is_armed = armed_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp);
                                                    let is_dragging = active_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp_drag);
                                                    match (is_armed, is_dragging) {
                                                        (true, true) => format!("{base_cls} armed dragging"),
                                                        (true, false) => format!("{base_cls} armed"),
                                                        (false, true) => format!("{base_cls} dragging"),
                                                        (false, false) => base_cls.clone(),
                                                    }
                                                }
                                                on:dragstart=move |ev: web_sys::DragEvent| {
                                                    ev.stop_propagation();
                                                    start_drag_transfer(&ev, &drag_key);
                                                    armed_drag.set(None);
                                                    active_drag.set(Some(drag_start_item.clone()));
                                                }
                                                on:dragend=move |_| {
                                                    active_drag.set(None);
                                                    drag_over_day.set(None);
                                                    drag_over_trash.set(false);
                                                }
                                                on:click=move |ev: web_sys::MouseEvent| {
                                                    if ev.alt_key() {
                                                        ev.prevent_default();
                                                        let next = arm_item.clone();
                                                        armed_drag.update(|cur| {
                                                            *cur = if cur.as_ref().is_some_and(|c| c.key() == next.key()) {
                                                                None
                                                            } else {
                                                                Some(next)
                                                            };
                                                        });
                                                    } else {
                                                        let k = key_expand.clone();
                                                        expanded_dock_key.update(|cur| {
                                                            *cur = if cur.as_deref() == Some(k.as_str()) {
                                                                None
                                                            } else {
                                                                Some(k)
                                                            };
                                                        });
                                                    }
                                                }
                                            >
                                                <div class="pc-between" style="flex-wrap: nowrap; gap: 0.35rem;">
                                                    <div class="pc-row" style="gap: 0.35rem; min-width: 0; flex: 1;">
                                                        <span class="pc-drag-grip">"⋮⋮"</span>
                                                        <strong style="font-size: 0.82rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{w.name}</strong>
                                                    </div>
                                                    <div class="pc-row" style="gap: 0.2rem; flex-shrink: 0;">
                                                        <span class="pc-pill pc-drag-pill-sport">{tr_sport(loc, &sport)}</span>
                                                        <span class="pc-muted" style="font-size: 0.72rem;">{if is_expanded { "▴" } else { "▾" }}</span>
                                                    </div>
                                                </div>
                                                <div class="pc-muted" style="font-size: 0.74rem;">
                                                    {format!("{dur}{tss_lbl}")}
                                                </div>
                                                {(!is_expanded).then(|| spec_opt.clone().map(|s| view! { <MiniCyclingProfile spec=s /> })).flatten()}
                                                {is_expanded.then(|| render_dock_expanded_details(
                                                    loc,
                                                    ftp_sig,
                                                    loc_sig,
                                                    desc_opt,
                                                    &cat_lbl,
                                                    if_val,
                                                    spec_opt,
                                                    stamp_arm_item,
                                                    armed_drag,
                                                    launch_wid,
                                                    indoor_trainer_enabled,
                                                    bridge,
                                                    on_navigate,
                                                    error_msg,
                                                ))}
                                            </div>
                                        }
                                    }).collect_view().into_any()
                                } else {
                                    let templates: Vec<_> = quick_templates()
                                        .iter()
                                        .filter(|tpl| criteria.matches_template(tpl))
                                        .collect();

                                    if templates.is_empty() {
                                        return view! {
                                            <div class="pc-muted" style="font-size: 0.8rem; padding: 0.5rem 0;">
                                                {tr(loc, "workouts.empty")}
                                            </div>
                                        }.into_any();
                                    }

                                    templates.into_iter().map(|tpl| {
                                        let tpl_name = tpl.display_name(loc);
                                        let tpl_sub = tpl.display_subtitle(loc);
                                        let drag_item = CalendarDrag::QuickTemplate {
                                            template_id: tpl.id,
                                            name: tpl_name.to_owned(),
                                            sport: tpl.sport.to_owned(),
                                        };
                                        let drag_start_item = drag_item.clone();
                                        let arm_item = drag_item.clone();
                                        let stamp_arm_item = drag_item.clone();
                                        let drag_key = drag_item.key();
                                        let key_cmp = drag_key.clone();
                                        let key_cmp_drag = drag_key.clone();
                                        let key_expand = drag_key.clone();
                                        let is_expanded = expanded_dock_key.get().as_deref() == Some(drag_key.as_str());
                                        let spec_opt = build_template_spec(tpl.id);
                                        let (cat_lbl, if_val) = template_category_and_if(tpl.id);
                                        let base_cls = format!("pc-drag-card {}", sport_accent_class(tpl.sport));

                                        view! {
                                            <div
                                                draggable="true"
                                                title=tr(loc, "calendar.alt_click_hint")
                                                class=move || {
                                                    let is_armed = armed_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp);
                                                    let is_dragging = active_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp_drag);
                                                    match (is_armed, is_dragging) {
                                                        (true, true) => format!("{base_cls} armed dragging"),
                                                        (true, false) => format!("{base_cls} armed"),
                                                        (false, true) => format!("{base_cls} dragging"),
                                                        (false, false) => base_cls.clone(),
                                                    }
                                                }
                                                on:dragstart=move |ev: web_sys::DragEvent| {
                                                    ev.stop_propagation();
                                                    start_drag_transfer(&ev, &drag_key);
                                                    armed_drag.set(None);
                                                    active_drag.set(Some(drag_start_item.clone()));
                                                }
                                                on:dragend=move |_| {
                                                    active_drag.set(None);
                                                    drag_over_day.set(None);
                                                    drag_over_trash.set(false);
                                                }
                                                on:click=move |ev: web_sys::MouseEvent| {
                                                    if ev.alt_key() {
                                                        ev.prevent_default();
                                                        let next = arm_item.clone();
                                                        armed_drag.update(|cur| {
                                                            *cur = if cur.as_ref().is_some_and(|c| c.key() == next.key()) {
                                                                None
                                                            } else {
                                                                Some(next)
                                                            };
                                                        });
                                                    } else {
                                                        let k = key_expand.clone();
                                                        expanded_dock_key.update(|cur| {
                                                            *cur = if cur.as_deref() == Some(k.as_str()) {
                                                                None
                                                            } else {
                                                                Some(k)
                                                            };
                                                        });
                                                    }
                                                }
                                            >
                                                <div class="pc-between" style="flex-wrap: nowrap; gap: 0.35rem;">
                                                    <div class="pc-row" style="gap: 0.35rem; min-width: 0; flex: 1;">
                                                        <span class="pc-drag-grip">"⋮⋮"</span>
                                                        <strong style="font-size: 0.82rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{tpl_name}</strong>
                                                    </div>
                                                    <div class="pc-row" style="gap: 0.2rem; flex-shrink: 0;">
                                                        <span class="pc-pill pc-drag-pill-sport">{tr_sport(loc, tpl.sport)}</span>
                                                        <span class="pc-muted" style="font-size: 0.72rem;">{if is_expanded { "▴" } else { "▾" }}</span>
                                                    </div>
                                                </div>
                                                <div class="pc-muted" style="font-size: 0.74rem;">
                                                    {format!("{tpl_sub} · {} · ~{} TSS", format_compact_mins(tpl.duration_s), tpl.estimated_tss)}
                                                </div>
                                                {(!is_expanded).then(|| spec_opt.clone().map(|s| view! { <MiniCyclingProfile spec=s /> })).flatten()}
                                                {is_expanded.then(|| render_dock_expanded_details(
                                                    loc,
                                                    ftp_sig,
                                                    loc_sig,
                                                    Some(tpl_sub.to_owned()),
                                                    cat_lbl,
                                                    if_val,
                                                    spec_opt,
                                                    stamp_arm_item,
                                                    armed_drag,
                                                    None,
                                                    indoor_trainer_enabled,
                                                    bridge,
                                                    on_navigate,
                                                    error_msg,
                                                ))}
                                            </div>
                                        }
                                    }).collect_view().into_any()
                                }
                            }}
                        </div>
                    </aside>
                </Show>

                // Main 4-Week Monday-Aligned Calendar Area
                <div class="pc-stack" style="gap: 0.75rem; min-width: 0;">
                    <Show when=move || matches!(active_drag.get(), Some(CalendarDrag::PlannedSession { .. }))>
                        <div
                            class=move || if drag_over_trash.get() { "pc-drop-trash over" } else { "pc-drop-trash" }
                            on:dragover=move |ev: web_sys::DragEvent| {
                                ev.prevent_default();
                                if drag_over_day.get_untracked().is_some() {
                                    drag_over_day.set(None);
                                }
                                if !drag_over_trash.get_untracked() {
                                    drag_over_trash.set(true);
                                }
                            }
                            on:dragleave=move |_| {
                                if drag_over_trash.get_untracked() {
                                    drag_over_trash.set(false);
                                }
                            }
                            on:drop=move |ev: web_sys::DragEvent| {
                                ev.prevent_default();
                                let drag_opt = active_drag.get_untracked();
                                active_drag.set(None);
                                drag_over_day.set(None);
                                drag_over_trash.set(false);
                                if let Some(CalendarDrag::PlannedSession { session_id, name, .. }) = drag_opt {
                                    remove_planned_session(session_id, name);
                                }
                            }
                        >
                            {move || tr(locale.get(), "calendar.drop_unschedule")}
                        </div>
                    </Show>

                    <div class="pc-cal-weekdays">
                        {move || weekday_headers(locale.get()).into_iter().map(|lbl| view! {
                            <div class="pc-cal-weekday-hdr">{lbl}</div>
                        }).collect_view()}
                    </div>

                    {move || {
                        let start = window_start.get();
                        let all_planned = planned.get();
                        let all_rides = rides.get();
                        let all_workouts = workouts.get();
                        let loc = locale.get();

                        (0_i64..4).map(|week_idx| {
                            let wk_start = start + Duration::days(week_idx * 7);
                            let wk_end = wk_start + Duration::days(6);
                            let wk_start_s = wk_start.format("%Y-%m-%d").to_string();
                            let wk_end_s = wk_end.format("%Y-%m-%d").to_string();

                            let wk_completed: Vec<&RideRecord> = all_rides
                                .iter()
                                .filter(|r| r.ride_day >= wk_start_s && r.ride_day <= wk_end_s)
                                .collect();
                            let wk_completed_tss: f64 = wk_completed.iter().map(|r| r.tss).sum();
                            let wk_planned: Vec<&PlannedSessionRecord> = all_planned
                                .iter()
                                .filter(|p| p.scheduled_date >= wk_start_s && p.scheduled_date <= wk_end_s && p.status == "planned")
                                .collect();
                            let wk_planned_tss: f64 = wk_planned.iter().filter_map(|p| p.predicted_tss).sum();

                            view! {
                                <div class="pc-stack" style="gap: 0.4rem;">
                                    <div class="pc-cal-week-bar">
                                        <strong>
                                            {format!(
                                                "{} – {}",
                                                format_calendar_day_badge(wk_start, true, loc),
                                                format_calendar_day_badge(wk_end, true, loc)
                                            )}
                                        </strong>
                                        <span class="pc-muted">
                                            {format!(
                                                "{} {} ({} TSS) · {} {} (~{} TSS)",
                                                wk_completed.len(),
                                                tr(loc, "calendar.done_short"),
                                                js_round(wk_completed_tss) as i64,
                                                wk_planned.len(),
                                                tr(loc, "calendar.planned_short"),
                                                js_round(wk_planned_tss) as i64
                                            )}
                                        </span>
                                    </div>

                                    <div class="pc-calendar-grid">
                                        {(0_i64..7).map(|dow| {
                                            let offset = week_idx * 7 + dow;
                                            let day: NaiveDate = start + Duration::days(offset);
                                            let day_s = day.format("%Y-%m-%d").to_string();
                                            let is_today = day_s == today_str;
                                            let badge = format_calendar_day_badge(day, offset == 0 || day.day() == 1, loc);

                                            let day_planned: Vec<PlannedSessionRecord> = all_planned
                                                .iter()
                                                .filter(|p| p.scheduled_date == day_s)
                                                .cloned()
                                                .collect();
                                            let day_rides: Vec<RideRecord> = all_rides
                                                .iter()
                                                .filter(|r| r.ride_day == day_s)
                                                .cloned()
                                                .collect();
                                            let has_planned_active = day_planned.iter().any(|p| p.status == "planned");

                                            let day_over = day_s.clone();
                                            let day_drop = day_s.clone();
                                            let day_click = day_s.clone();
                                            let day_cls = day_s.clone();
                                            let day_cue = day_s.clone();

                                            view! {
                                                <div
                                                    class=move || {
                                                        let mut cls = if is_today {
                                                            "pc-calendar-cell today".to_owned()
                                                        } else {
                                                            "pc-calendar-cell".to_owned()
                                                        };
                                                        if armed_drag.get().is_some() {
                                                            cls.push_str(" armed-ready");
                                                        }
                                                        if drag_over_day.get().as_deref() == Some(day_cls.as_str())
                                                            && let Some(ref d) = active_drag.get()
                                                        {
                                                            match d {
                                                                CalendarDrag::PlannedSession { from_day, .. } => {
                                                                    if from_day != &day_cls {
                                                                        if has_planned_active {
                                                                            cls.push_str(" drop-swap");
                                                                        } else {
                                                                            cls.push_str(" drop-target");
                                                                        }
                                                                    }
                                                                }
                                                                _ => {
                                                                    if has_planned_active {
                                                                        cls.push_str(" drop-replace");
                                                                    } else {
                                                                        cls.push_str(" drop-target");
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        cls
                                                    }
                                                    on:dragover=move |ev: web_sys::DragEvent| {
                                                        ev.prevent_default();
                                                        if drag_over_trash.get_untracked() {
                                                            drag_over_trash.set(false);
                                                        }
                                                        if drag_over_day.get_untracked().as_deref() != Some(day_over.as_str()) {
                                                            drag_over_day.set(Some(day_over.clone()));
                                                        }
                                                    }
                                                    on:drop=move |ev: web_sys::DragEvent| {
                                                        ev.prevent_default();
                                                        let alt_copy = ev.alt_key();
                                                        let drag_opt = active_drag.get_untracked();
                                                        active_drag.set(None);
                                                        drag_over_day.set(None);
                                                        drag_over_trash.set(false);
                                                        if let Some(drag) = drag_opt {
                                                            apply_item_to_day(drag, day_drop.clone(), alt_copy);
                                                        }
                                                    }
                                                    on:click=move |_| {
                                                        if let Some(armed) = armed_drag.get_untracked() {
                                                            apply_item_to_day(armed, day_click.clone(), false);
                                                        }
                                                    }
                                                >
                                                    <div class="pc-between" style="font-size: 0.76rem; gap: 0.25rem;">
                                                        <strong>{badge}</strong>
                                                        {is_today.then(|| view! {
                                                            <span class="pc-pill pc-pill-green" style="font-size: 0.65rem; padding: 0.08rem 0.35rem;">{tr(loc, "common.today")}</span>
                                                        })}
                                                    </div>

                                                    {move || {
                                                        if drag_over_day.get().as_deref() != Some(day_cue.as_str()) {
                                                            return None;
                                                        }
                                                        let d = active_drag.get()?;
                                                        let cue_key = match d {
                                                            CalendarDrag::PlannedSession { from_day, .. } => {
                                                                if from_day == day_cue {
                                                                    return None;
                                                                } else if has_planned_active {
                                                                    "calendar.drop_swap"
                                                                } else {
                                                                    "calendar.drop_move"
                                                                }
                                                            }
                                                            _ => {
                                                                if has_planned_active {
                                                                    "calendar.drop_replace"
                                                                } else {
                                                                    "calendar.drop_schedule"
                                                                }
                                                            }
                                                        };
                                                        Some(view! { <div class="pc-drop-cue">{tr(loc, cue_key)}</div> })
                                                    }}

                                                    {day_planned.into_iter().map(|s| {
                                                        let wid = s.workout_id.clone();
                                                        let sid_launch = s.id.clone();
                                                        let sid_toggle = s.id.clone();
                                                        let sid_expand = s.id.clone();
                                                        let sid_resched = s.id.clone();
                                                        let sid_del = s.id.clone();
                                                        let s_name_del = s.workout_name.clone();
                                                        let next_status = if s.status == "skipped" { "planned" } else { "skipped" };
                                                        let sport = s.workout_sport.clone().unwrap_or_else(|| "cycling".to_owned());
                                                        let is_cycling = sport == "cycling";
                                                        let is_exp = expanded_session_id.get().as_deref() == Some(&s.id);
                                                        let cur_sched_date = s.scheduled_date.clone();
                                                        let drag_planned = CalendarDrag::PlannedSession {
                                                            session_id: s.id.clone(),
                                                            workout_id: s.workout_id.clone(),
                                                            name: s.workout_name.clone(),
                                                            from_day: s.scheduled_date.clone(),
                                                        };
                                                        let drag_key = drag_planned.key();
                                                        let key_cmp = drag_key.clone();
                                                        let base_cls = format!("pc-cal-session-card {}", sport_accent_class(&sport));

                                                        view! {
                                                            <div
                                                                draggable="true"
                                                                class=move || {
                                                                    if active_drag.get().as_ref().is_some_and(|a| a.key() == key_cmp) {
                                                                        format!("{base_cls} dragging")
                                                                    } else {
                                                                        base_cls.clone()
                                                                    }
                                                                }
                                                                on:dragstart=move |ev: web_sys::DragEvent| {
                                                                    ev.stop_propagation();
                                                                    start_drag_transfer(&ev, &drag_key);
                                                                    armed_drag.set(None);
                                                                    active_drag.set(Some(drag_planned.clone()));
                                                                }
                                                                on:dragend=move |_| {
                                                                    active_drag.set(None);
                                                                    drag_over_day.set(None);
                                                                    drag_over_trash.set(false);
                                                                }
                                                            >
                                                                <div
                                                                    style="font-weight: 600; cursor: pointer; display: flex; gap: 0.25rem; align-items: center;"
                                                                    on:click=move |ev| {
                                                                        ev.stop_propagation();
                                                                        let id = sid_expand.clone();
                                                                        expanded_session_id.update(|v| {
                                                                            *v = if v.as_deref() == Some(&id) { None } else { Some(id) };
                                                                        });
                                                                    }
                                                                >
                                                                    <span class="pc-drag-grip" style="font-size: 0.7rem;">"⋮⋮"</span>
                                                                    <span style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{s.workout_name.clone()}</span>
                                                                </div>
                                                                <div class="pc-muted">
                                                                    {format!(
                                                                        "{} · {}{}",
                                                                        tr_status(loc, &s.status),
                                                                        format_compact_mins(s.planned_duration_s),
                                                                        s.predicted_tss.map(|t| format!(" · ~{} TSS", js_round(t) as i64)).unwrap_or_default()
                                                                    )}
                                                                </div>
                                                                <div class="pc-row pc-cal-actions" style="margin-top: 0.25rem; gap: 0.2rem;">
                                                                    {(indoor_trainer_enabled.get() && is_cycling).then(|| view! {
                                                                        <button
                                                                            class="pc-btn pc-btn-sm pc-btn-primary"
                                                                            on:click=move |ev| {
                                                                                ev.stop_propagation();
                                                                                let wid = wid.clone();
                                                                                let sid = sid_launch.clone();
                                                                                let loc_now = locale.get_untracked();
                                                  spawn_local(async move {
                                                      if let Err(e) = launch_workout_on_trainer(wid, Some(sid), loc_now, bridge, on_navigate).await {
                                                          let _ = error_msg.try_set(Some(e));
                                                      }
                                                  });
                                              }
                                          >{tr(loc, "calendar.go")}</button>
                                      })}
                                      <a
                                          class="pc-btn pc-btn-sm"
                                          href=workout_export_fit_url(&s.workout_id)
                                          download=""
                                          on:click=move |ev| ev.stop_propagation()
                                      >".FIT"</a>
                                      <button
                                          class="pc-btn pc-btn-sm"
                                          on:click=move |ev| {
                                              ev.stop_propagation();
                                              let sid = sid_toggle.clone();
                                              let ns = next_status.to_owned();
                                              spawn_local(async move {
                                                  let _ = update_calendar_session(&sid, &UpdateCalendarSessionPayload {
                                                      status: Some(ns),
                                                      ..Default::default()
                                                  }).await;
                                                  let _ = refresh_tick.try_update(|v| *v += 1);
                                              });
                                          }
                                      >
                                          {if s.status == "skipped" { tr(loc, "calendar.restore") } else { tr(loc, "calendar.skip") }}
                                      </button>
                                      <button
                                          class="pc-btn pc-btn-sm pc-btn-danger"
                                          on:click=move |ev| {
                                              ev.stop_propagation();
                                              remove_planned_session(sid_del.clone(), s_name_del.clone());
                                          }
                                      >"×"</button>
                                  </div>
                                  {is_exp.then(|| view! {
                                      <div style="margin-top: 0.3rem; border-top: 1px solid var(--pc-border); padding-top: 0.3rem;" on:click=move |ev| ev.stop_propagation()>
                                          <input
                                              type="date"
                                              class="pc-input"
                                              style="font-size: 0.72rem; padding: 0.2rem 0.35rem;"
                                              prop:value=cur_sched_date
                                              on:change=move |ev| {
                                                  let next_d = event_target_value(&ev);
                                                  let sid = sid_resched.clone();
                                                  spawn_local(async move {
                                                      let _ = update_calendar_session(&sid, &UpdateCalendarSessionPayload {
                                                          scheduled_date: Some(next_d),
                                                          ..Default::default()
                                                      }).await;
                                                      let _ = refresh_tick.try_update(|v| *v += 1);
                                                  });
                                              }
                                          />
                                      </div>
                                  })}
                                                            </div>
                                                        }
                                                    }).collect_view()}

                                                    // Completed Activities — clickable to inspect, draggable if backed by a library workout
                                                    {day_rides.into_iter().map(|r| {
                                                        let uuid_click = r.ride_uuid.clone();
                                                        let repeat_wid = r.workout_id.clone().or_else(|| {
                                                            all_workouts
                                                                .iter()
                                                                .find(|w| w.name.eq_ignore_ascii_case(&r.name))
                                                                .map(|w| w.id.clone())
                                                        });
                                                        let r_name = r.name.clone();
                                                        let repeat_drag = repeat_wid.map(|wid| CalendarDrag::RepeatRide {
                                                            workout_id: wid,
                                                            name: r_name.clone(),
                                                        });
                                                        let can_drag = repeat_drag.is_some();

                                                        view! {
                                                            <button
                                                                type="button"
                                                                draggable=if can_drag { "true" } else { "false" }
                                                                class="pc-pill pc-pill-green pc-clickable-row pc-cal-ride-pill"
                                                                style="justify-content: space-between; width: 100%; border-radius: 0.45rem; text-align: left;"
                                                                title=tr(loc, "activity.click_hint")
                                                                on:dragstart=move |ev: web_sys::DragEvent| {
                                                                    if let Some(ref rd) = repeat_drag {
                                                                        ev.stop_propagation();
                                                                        start_drag_transfer(&ev, &rd.key());
                                                                        armed_drag.set(None);
                                                                        active_drag.set(Some(rd.clone()));
                                                                    }
                                                                }
                                                                on:dragend=move |_| {
                                                                    active_drag.set(None);
                                                                    drag_over_day.set(None);
                                                                    drag_over_trash.set(false);
                                                                }
                                                                on:click=move |ev| {
                                                                    ev.stop_propagation();
                                                                    selected_ride_uuid.set(Some(uuid_click.clone()));
                                                                }
                                                            >
                                                                <span style="overflow-wrap: break-word; min-width: 0; overflow: hidden;">{r.name}</span>
                                                                <span style="flex-shrink: 0;">{format!("{} TSS", js_round(r.tss) as i64)}</span>
                                                            </button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            }
                        }).collect_view()
                    }}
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
                            rides.update(|list| list.retain(|r| r.ride_uuid != deleted_uuid));
                        })
                        on_changed=Callback::new(move |_| refresh_tick.update(|v| *v += 1))
                        on_navigate=on_navigate
                    />
                }
            })}
        </div>
    }
}
</file>

<file path="crates/paincave-web/src/pages/measurements.rs">
//! Live Polar H10 HR/RR/ECG measurements and resting-HRV capture.

use chrono::Utc;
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
                        aria-label=title_key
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
                        <text x="38" y="10" fill="var(--pc-muted)" font-size="10">{unit}</text>
                        <line x1="36" y1="14" x2="748" y2="14" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="102" x2="748" y2="102" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="190" x2="748" y2="190" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="14" x2="36" y2="190" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <text x="38" y="27" fill="var(--pc-muted)" font-size="9">{format!("{max_val:.0}")}</text>
                        <text x="38" y="188" fill="var(--pc-muted)" font-size="9">{format!("{min_val:.0}")}</text>
                        <text x="392" y="208" fill="var(--pc-muted)" font-size="10" text-anchor="middle">{tr(loc, "measurements.recent_samples")}</text>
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
    let polar_hrv_saved = RwSignal::new(false);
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

    Effect::new(move |_| {
        let status = bridge.snapshot.get().hrv_measurement;
        if status.phase == HrvMeasurementPhase::Complete
            && status.rmssd_ms.is_some()
            && !polar_hrv_saved.get_untracked()
        {
            polar_hrv_saved.set(true);
            polar_hrv_save_error.set(None);
            let rmssd_ms = status.rmssd_ms.unwrap_or_default();
            let average_hr_bpm = status.average_hr_bpm;
            let rr_count = status.rr_count;
            let duration_s = status.elapsed_s;
            let day = Utc::now().date_naive().format("%Y-%m-%d").to_string();
            spawn_local(async move {
                match save_polar_hrv(
                    Some(day.as_str()),
                    rmssd_ms,
                    average_hr_bpm,
                    rr_count,
                    duration_s,
                )
                .await
                {
                    Ok(()) => {
                        let _ = polar_hrv_save_error.try_set(None);
                    }
                    Err(error) => {
                        polar_hrv_saved.set(false);
                        let _ = polar_hrv_save_error.try_set(Some(error));
                    }
                }
            });
        }
    });

    view! {
        <div class="pc-page-header">
            <div>
                <h1 class="pc-h1">{move || tr(locale.get(), "measurements.title")}</h1>
                <p class="pc-subtitle">{move || tr(locale.get(), "measurements.subtitle")}</p>
            </div>
            <button class="pc-btn" on:click=move |_| on_navigate.run(AppRoute::Trends)>
                {move || tr(locale.get(), "measurements.view_trends")}
            </button>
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
                    <span class="pc-muted" style="font-size: 0.78rem;">"HR"</span>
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
                                    polar_hrv_saved.set(false);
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
                <div class="pc-alert pc-alert-error">{error}</div>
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
</file>

<file path="crates/paincave-web/src/pages/analytics.rs">
//! Health & Load Trends page: interactive charts + sport filters + full ActivityDetailPanel review.

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::api::client::{get_biometrics, get_fitness_overview, get_rides_page};
use crate::api::{AthleteThreshold, BiometricsResponse, FitnessOverviewResponse, RideRecord};
use crate::components::activity_detail_modal::ActivityDetailPanel;
use crate::components::analytics_charts::{HrvChart, MmpChart, PmcChart, WeeklyLoadBars};
use crate::i18n::{Locale, tr};
use crate::pages::shared::parse_and_upload_fit_file;
use crate::state_helpers::{AppRoute, format_duration_clock, format_pace_per_km};

#[component]
pub fn AnalyticsPage(
    locale: RwSignal<Locale>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let days = RwSignal::new(42_u32);
    let fitness = RwSignal::new(Option::<FitnessOverviewResponse>::None);
    let biometrics = RwSignal::new(Option::<BiometricsResponse>::None);
    let rides = RwSignal::new(Vec::<RideRecord>::new());
    let selected_uuid = RwSignal::new(Option::<String>::None);
    let sport_filter = RwSignal::new("all".to_owned());
    let search_q = RwSignal::new(String::new());
    let rides_page = RwSignal::new(0_u32);
    let rides_total = RwSignal::new(0_usize);
    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);
    let fitness_loading = RwSignal::new(true);
    let biometrics_loading = RwSignal::new(true);
    let rides_loading = RwSignal::new(true);
    let fitness_req_id = RwSignal::new(0_u64);
    let rides_req_id = RwSignal::new(0_u64);

    Effect::new(move |_| {
        let d = days.get();
        let _tick = refresh_tick.get();
        let req_id = fitness_req_id.get_untracked().wrapping_add(1);
        fitness_req_id.set(req_id);
        fitness_loading.set(true);
        biometrics_loading.set(true);

        spawn_local(async move {
            match get_fitness_overview(d).await {
                Ok(ov) => {
                    if fitness_req_id.try_get_untracked() == Some(req_id) {
                        let _ = fitness.try_set(Some(ov));
                        let _ = fitness_loading.try_set(false);
                    }
                }
                Err(_) => {
                    if fitness_req_id.try_get_untracked() == Some(req_id) {
                        let _ = fitness_loading.try_set(false);
                        let loc_now = locale.try_get_untracked().unwrap_or_default();
                        let _ =
                            error_msg.try_set(Some(tr(loc_now, "trends.load_error").to_owned()));
                    }
                }
            }
        });
        spawn_local(async move {
            let bio = get_biometrics(d).await;
            if fitness_req_id.try_get_untracked() == Some(req_id) {
                let _ = biometrics.try_set(bio);
                let _ = biometrics_loading.try_set(false);
            }
        });
    });

    Effect::new(move |_| {
        let _tick = refresh_tick.get();
        let page = rides_page.get();
        let sport = sport_filter.get();
        let query = search_q.get();
        let req_id = rides_req_id.get_untracked().wrapping_add(1);
        rides_req_id.set(req_id);
        rides_loading.set(true);

        spawn_local(async move {
            let offset = page as usize * 10;
            if let Ok(res) = get_rides_page(
                10,
                offset,
                (sport != "all").then_some(sport.as_str()),
                (!query.trim().is_empty()).then_some(query.as_str()),
            )
            .await
                && rides_req_id.try_get_untracked() == Some(req_id)
            {
                let _ = rides_total.try_set(res.total);
                let selected_is_visible =
                    selected_uuid
                        .try_get_untracked()
                        .flatten()
                        .is_some_and(|selected| {
                            res.rides.iter().any(|ride| ride.ride_uuid == selected)
                        });
                if !selected_is_visible {
                    let _ =
                        selected_uuid.try_set(res.rides.first().map(|ride| ride.ride_uuid.clone()));
                }
                let _ = rides.try_set(res.rides);
            }
            if rides_req_id.try_get_untracked() == Some(req_id) {
                let _ = rides_loading.try_set(false);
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
        status_msg.set(Some(tr(loc_now, "trends.uploading_fit").to_owned()));
        error_msg.set(None);
        spawn_local(async move {
            match parse_and_upload_fit_file(&file, th.as_ref()).await {
                Ok(uuid) => {
                    let _ = status_msg.try_set(Some(format!(
                        "{} ({uuid})",
                        tr(loc_now, "overview.uploaded")
                    )));
                    let _ = selected_uuid.try_set(Some(uuid));
                    let _ = refresh_tick.try_update(|v| *v += 1);
                }
                Err(e) => {
                    let _ = status_msg.try_set(None);
                    let _ = error_msg.try_set(Some(e));
                }
            }
        });
    };

    let loc_sig = Signal::derive(move || locale.get());
    let pmc_sig = Signal::derive(move || fitness.get().map(|f| f.daily_pmc).unwrap_or_default());
    let mmp42_sig = Signal::derive(move || fitness.get().map(|f| f.mmp_42d).unwrap_or_default());
    let mmp90_sig = Signal::derive(move || fitness.get().map(|f| f.mmp_90d).unwrap_or_default());
    let weeks_sig =
        Signal::derive(move || fitness.get().map(|f| f.weekly_rollups).unwrap_or_default());
    let hrv_points_sig =
        Signal::derive(move || biometrics.get().map(|b| b.biometrics).unwrap_or_default());

    view! {
        <div class="pc-page-header">
            <div>
                <h1 class="pc-h1">{move || tr(locale.get(), "trends.title")}</h1>
            </div>
            <div class="pc-row">
                {[30_u32, 42, 90, 180, 365].into_iter().map(|d| {
                    view! {
                        <button
                            class=move || if days.get() == d { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                            on:click=move |_| days.set(d)
                        >
                            {move || format!("{d}{}", tr(locale.get(), "trends.day_suffix"))}
                        </button>
                    }
                }).collect_view()}
                <label class="pc-btn pc-btn-primary">
                    {move || tr(locale.get(), "trends.upload_fit")}
                    <input
                        type="file"
                        accept=".fit,.FIT,.zip"
                        style="display: none;"
                        on:change=on_upload_fit
                    />
                </label>
            </div>
        </div>

        {move || error_msg.get().map(|e| view! { <div class="pc-alert pc-alert-error">{e}</div> })}
        {move || status_msg.get().map(|m| view! { <div class="pc-alert pc-alert-ok">{m}</div> })}

        <div class="pc-card pc-sec">
            <h2 class="pc-h2">{move || tr(locale.get(), "trends.pmc_title")}</h2>
            <Show when=move || fitness_loading.get()>
                <p class="pc-muted" style="margin: 0.5rem;">{move || tr(locale.get(), "common.loading")}</p>
            </Show>
            <PmcChart points=pmc_sig locale=loc_sig />
        </div>

        <div class="pc-grid pc-grid-2 pc-sec">
            <div class="pc-card">
                <div class="pc-between">
                    <h2 class="pc-h2">{move || tr(locale.get(), "trends.mmp_title")}</h2>
                    {move || fitness.get().and_then(|f| f.cp_estimate_42d).map(|cp| view! {
                        <span class="pc-pill pc-pill-blue">
                            {format!("CP {} W · W' {:.1} kJ", js_round(cp.cp_watts) as i64, cp.w_prime_j / 1000.0)}
                        </span>
                    })}
                </div>
                <MmpChart mmp_42d=mmp42_sig mmp_90d=mmp90_sig locale=loc_sig />
            </div>
            <div class="pc-card">
                <h2 class="pc-h2">{move || tr(locale.get(), "trends.weekly_title")}</h2>
                <WeeklyLoadBars weeks=weeks_sig locale=loc_sig />
            </div>
        </div>

        {move || {
            let loc = locale.get();
            if biometrics_loading.get() {
                return view! {
                    <div class="pc-card pc-sec">
                        <p class="pc-muted" style="margin: 0;">{tr(loc, "common.loading")}</p>
                    </div>
                }.into_any();
            }
            match biometrics.get() {
                Some(b) => view! {
                    <div class="pc-card pc-sec">
                        <div class="pc-row">
                            <span class="pc-pill">{format!("{}: {}", tr(loc, "overview.hrv_7d"), b.summary.hrv_7d_avg.map_or_else(|| "--".to_owned(), |v| format!("{v:.0} ms")))}</span>
                            <span class="pc-pill">{format!("{}: {}", tr(loc, "overview.rhr_7d"), b.summary.resting_hr_7d_avg.map_or_else(|| "--".to_owned(), |v| format!("{v:.0} bpm")))}</span>
                            <span class="pc-pill">{format!("{}: {}", tr(loc, "overview.sleep_7d"), b.summary.sleep_hours_7d_avg.map_or_else(|| "--".to_owned(), |v| format!("{v:.1} h")))}</span>
                        </div>
                        <div style="margin-top: 0.75rem;">
                            <HrvChart points=hrv_points_sig locale=loc_sig />
                        </div>
                    </div>
                }.into_any(),
                None => view! {
                    <div class="pc-card pc-sec">
                        <p class="pc-muted" style="margin: 0;">{tr(loc, "chart.no_biometrics")}</p>
                    </div>
                }.into_any(),
            }
        }}

        <div class="pc-grid" style="grid-template-columns: minmax(270px, 1fr) 2fr; align-items: start;">
            // Filterable Recent Completed Activities selector
            <div class="pc-card pc-stack">
                <h2 class="pc-h2" style="margin: 0;">{move || tr(locale.get(), "trends.recent_activities")}</h2>
                <Show when=move || rides_loading.get()>
                    <p class="pc-muted" style="margin: 0;">{move || tr(locale.get(), "common.loading")}</p>
                </Show>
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
                                on:click=move |_| {
                                    rides_page.set(0);
                                    sport_filter.set(v_str.clone());
                                }
                            >{move || tr(locale.get(), key)}</button>
                        }
                    }).collect_view()}
                </div>
                <input
                    type="search"
                    class="pc-input"
                    placeholder=move || tr(locale.get(), "trends.filter_activities")
                    prop:value=move || search_q.get()
                    on:input=move |ev| {
                        rides_page.set(0);
                        search_q.set(event_target_value(&ev));
                    }
                />
                <div class="pc-stack">
                    {move || {
                        let sel = selected_uuid.get();
                        rides
                            .get()
                            .into_iter()
                            .map(|r| {
                                let uuid = r.ride_uuid.clone();
                                let is_sel = sel.as_deref() == Some(uuid.as_str());
                                let pace = r.avg_pace_s_per_km.map(format_pace_per_km);
                                view! {
                                    <button
                                        class=if is_sel { "pc-list-btn pc-clickable-row selected" } else { "pc-list-btn pc-clickable-row" }
                                        on:click=move |_| selected_uuid.set(Some(uuid.clone()))
                                    >
                                        <div>
                                            <div style="font-weight: 600;">{r.name}</div>
                                            <div class="pc-muted" style="font-size: 0.78rem;">
                                                {format!(
                                                    "{} · {}{}",
                                                    r.ride_day,
                                                    format_duration_clock(r.duration_s),
                                                    r.np_watts
                                                        .map(|w| format!(" · {} W", js_round(w) as i64))
                                                        .or(pace.map(|p| format!(" · {p}")))
                                                        .unwrap_or_default()
                                                )}
                                            </div>
                                        </div>
                                        <span class="pc-pill">{format!("{} TSS", js_round(r.tss) as i64)}</span>
                                    </button>
                                }
                            }).collect_view()
                    }}
                </div>
                <div class="pc-between" style="font-size: 0.78rem;">
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm"
                        disabled=move || rides_page.get() == 0
                        on:click=move |_| {
                            rides_page.update(|page| *page = page.saturating_sub(1));
                        }
                    >"←"</button>
                    {move || {
                        let page = rides_page.get();
                        let pages = (rides_total.get().saturating_add(9) / 10).max(1);
                        view! { <span class="pc-muted">{format!("{} / {}", page + 1, pages)}</span> }.into_any()
                    }}
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm"
                        disabled=move || {
                            let page = rides_page.get();
                            (page as usize + 1) * 10 >= rides_total.get()
                        }
                        on:click=move |_| rides_page.update(|page| *page = page.saturating_add(1))
                    >"→"</button>
                </div>
            </div>

            // Embedded In-App Activity & Split Detail Review
            <div class="pc-card">
                {move || {
                    let loc = locale.get();
                    let Some(uuid) = selected_uuid.get() else {
                        return view! { <p class="pc-muted">{tr(loc, "trends.select_prompt")}</p> }.into_any();
                    };
                    let uuid_del = uuid.clone();
                    let uuid_sig = Signal::derive(move || uuid.clone());
                    view! {
                        <ActivityDetailPanel
                            ride_uuid=uuid_sig
                            locale=locale
                            on_changed=Callback::new(move |_| refresh_tick.update(|v| *v += 1))
                            on_deleted=Callback::new(move |_| {
                                let mut next_sel = None;
                                rides.update(|list| {
                                    list.retain(|r| r.ride_uuid != uuid_del);
                                    next_sel = list.first().map(|r| r.ride_uuid.clone());
                                });
                                selected_uuid.set(next_sel);
                                refresh_tick.update(|v| *v += 1);
                            })
                            on_navigate=on_navigate
                        />
                    }.into_any()
                }}
            </div>
        </div>
    }
}
</file>

<file path="crates/paincave-web/src/pages/settings.rs">
//! Athlete Settings, Dated Thresholds, Training Blocks, Strava/Garmin Backfill, Tokens & Sign Out.

use chrono::Utc;
use leptos::prelude::*;
use std::collections::HashSet;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::api::client::{
    archive_note, browser_origin, connect_garmin, copy_to_clipboard, create_block,
    create_device_token, create_threshold, delete_device_token, delete_threshold,
    disconnect_garmin, get_blocks, get_garmin_status, get_notes, get_strava_status, get_thresholds,
    logout, rebuild_pmc, sync_garmin_now, sync_garmin_range, update_profile,
};
use crate::api::{
    AthleteNoteRecord, AthleteThreshold, CreateThresholdPayload, DeviceTokenRecord,
    GarminStatusResponse, StravaStatusResponse, TrainingBlockRecord, UpdateProfilePayload,
    UpsertBlockPayload,
};
use crate::i18n::{Locale, tr, tr_phase};
use crate::state_helpers::{
    build_date_chunks, display_weight_to_kg, format_pace_for_units, kg_to_display_weight,
    pace_s_per_display_to_km, pace_s_per_km_to_display,
};

async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(win) = web_sys::window() {
            let cb = Closure::once(move || {
                let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
            });
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                ms,
            );
            cb.forget();
        } else {
            let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
        }
    });
    let _ = JsFuture::from(promise).await;
}

#[component]
pub fn SettingsPage(
    locale: RwSignal<Locale>,
    on_profile_refresh: Callback<()>,
    on_signed_out: Callback<()>,
) -> impl IntoView {
    let today = Utc::now().date_naive();
    let default_from = (today - chrono::Duration::days(60))
        .format("%Y-%m-%d")
        .to_string();
    let default_to = today.format("%Y-%m-%d").to_string();

    // Profile signals
    let display_name = RwSignal::new(String::new());
    let timezone = RwSignal::new("UTC".to_owned());
    let saved_display_name = RwSignal::new(String::new());
    let saved_timezone = RwSignal::new("UTC".to_owned());
    let units = RwSignal::new("metric".to_owned());
    let profile_dirty = Memo::new(move |_| {
        display_name.get().trim() != saved_display_name.get().trim()
            || timezone.get().trim() != saved_timezone.get().trim()
    });

    // Thresholds signals
    let thresholds = RwSignal::new(Vec::<AthleteThreshold>::new());
    let th_date = RwSignal::new(default_to.clone());
    let th_ftp = RwSignal::new("250".to_owned());
    let th_pace = RwSignal::new(String::new());
    let th_lthr = RwSignal::new(String::new());
    let th_hrmax = RwSignal::new(String::new());
    let th_weight = RwSignal::new(String::new());
    let th_notes = RwSignal::new(String::new());
    let confirm_delete_threshold_id = RwSignal::new(Option::<String>::None);

    // Training blocks
    let blocks = RwSignal::new(Vec::<TrainingBlockRecord>::new());
    let blk_name = RwSignal::new(String::new());
    let blk_phase = RwSignal::new("build".to_owned());
    let blk_start = RwSignal::new(default_to.clone());
    let blk_hours = RwSignal::new("8".to_owned());
    let blk_event = RwSignal::new(String::new());

    // Integrations
    let strava = RwSignal::new(StravaStatusResponse::default());
    let garmin = RwSignal::new(GarminStatusResponse::default());
    let garmin_key = RwSignal::new(String::new());
    let backfill_from = RwSignal::new(default_from);
    let backfill_to = RwSignal::new(default_to);
    let backfill_running = RwSignal::new(false);
    let backfill_cancel = RwSignal::new(false);
    let backfill_status = RwSignal::new(Option::<String>::None);

    // Tokens
    let tokens = RwSignal::new(Vec::<DeviceTokenRecord>::new());
    let tok_label = RwSignal::new("Local CLI".to_owned());
    let tok_scope = RwSignal::new("importer".to_owned());
    let newly_created_token = RwSignal::new(Option::<String>::None);

    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let confirm_disconnect_garmin = RwSignal::new(false);
    let confirm_revoke_hash = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);
    let load_seq = RwSignal::new(0_u64);
    let pending_deleted_thresholds = RwSignal::new(HashSet::<String>::new());
    let pending_revoked_tokens = RwSignal::new(HashSet::<String>::new());
    let notes = RwSignal::new(Vec::<AthleteNoteRecord>::new());
    let pending_archived_notes = RwSignal::new(HashSet::<String>::new());

    Effect::new(move |_| {
        let _t = refresh_tick.get();
        let seq = load_seq.get_untracked().wrapping_add(1);
        load_seq.set(seq);
        spawn_local(async move {
            if let Ok(p) = crate::api::client::get_profile().await
                && load_seq.try_get_untracked() == Some(seq)
            {
                let units_val = p.profile.units;
                if display_name
                    .try_set(p.profile.display_name.clone())
                    .is_some()
                {
                    return;
                }
                let _ = saved_display_name.try_set(p.profile.display_name);
                let _ = timezone.try_set(p.profile.timezone.clone());
                let _ = saved_timezone.try_set(p.profile.timezone);
                let _ = units.try_set(units_val.clone());
                if let Some(lt) = p.latest_thresholds {
                    if let Some(f) = lt.ftp_watts {
                        let _ = th_ftp.try_set(f.to_string());
                    }
                    if let Some(tp) = lt.threshold_pace_s_per_km {
                        let _ = th_pace.try_set(format!(
                            "{:.0}",
                            pace_s_per_km_to_display(tp, units_val.as_str())
                        ));
                    }
                    if let Some(l) = lt.lthr_bpm {
                        let _ = th_lthr.try_set(l.to_string());
                    }
                    if let Some(h) = lt.hrmax_bpm {
                        let _ = th_hrmax.try_set(h.to_string());
                    }
                    if let Some(w) = lt.weight_kg {
                        let _ = th_weight.try_set(format!(
                            "{:.1}",
                            kg_to_display_weight(w, units_val.as_str())
                        ));
                    }
                }
            }
        });
        spawn_local(async move {
            if let Ok(list) = get_thresholds().await
                && load_seq.try_get_untracked() == Some(seq)
            {
                let blocked = pending_deleted_thresholds
                    .try_get_untracked()
                    .unwrap_or_default();
                let _ = thresholds.try_set(
                    list.into_iter()
                        .filter(|t| !blocked.contains(&t.id))
                        .collect(),
                );
            }
        });
        spawn_local(async move {
            if let Ok(bs) = get_blocks().await
                && load_seq.try_get_untracked() == Some(seq)
            {
                let _ = blocks.try_set(bs);
            }
        });
        spawn_local(async move {
            let st = get_strava_status().await;
            let gm = get_garmin_status().await;
            if load_seq.try_get_untracked() == Some(seq) {
                let _ = strava.try_set(st);
                let _ = garmin.try_set(gm);
            }
        });
        spawn_local(async move {
            if let Ok(tks) = crate::api::client::list_device_tokens().await
                && load_seq.try_get_untracked() == Some(seq)
            {
                let blocked = pending_revoked_tokens
                    .try_get_untracked()
                    .unwrap_or_default();
                let _ = tokens.try_set(
                    tks.into_iter()
                        .filter(|t| !blocked.contains(&t.token_hash))
                        .collect(),
                );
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

    let on_save_profile = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if !profile_dirty.get_untracked() {
            return;
        }
        let loc_now = locale.get_untracked();
        error_msg.set(None);
        status_msg.set(None);
        let next_name = display_name.get_untracked().trim().to_owned();
        let next_tz = timezone.get_untracked().trim().to_owned();
        let payload = UpdateProfilePayload {
            display_name: Some(next_name.clone()),
            timezone: Some(next_tz.clone()),
            units: Some(units.get_untracked()),
            primary_sports: None,
        };
        spawn_local(async move {
            match update_profile(&payload).await {
                Ok(_) => {
                    if saved_display_name.try_set(next_name).is_none() {
                        let _ = saved_timezone.try_set(next_tz);
                        let _ = status_msg
                            .try_set(Some(tr(loc_now, "settings.profile_saved").to_owned()));
                        on_profile_refresh.run(());
                    }
                }
                Err(e) => {
                    let _ = error_msg.try_set(Some(e));
                }
            }
        });
    };

    let on_add_threshold = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let loc_now = locale.get_untracked();
        error_msg.set(None);
        let payload = CreateThresholdPayload {
            effective_from: th_date.get(),
            ftp_watts: th_ftp.get().trim().parse::<u16>().ok(),
            threshold_pace_s_per_km: th_pace
                .get()
                .trim()
                .parse::<f64>()
                .ok()
                .map(|pace| pace_s_per_display_to_km(pace, units.get().as_str())),
            lthr_bpm: th_lthr.get().trim().parse::<u16>().ok(),
            hrmax_bpm: th_hrmax.get().trim().parse::<u16>().ok(),
            weight_kg: th_weight
                .get()
                .trim()
                .parse::<f64>()
                .ok()
                .map(|weight| display_weight_to_kg(weight, units.get().as_str())),
            notes: {
                let n = th_notes.get().trim().to_owned();
                if n.is_empty() { None } else { Some(n) }
            },
        };
        spawn_local(async move {
            match create_threshold(&payload).await {
                Ok(_) => {
                    if th_notes.try_set(String::new()).is_none() {
                        let _ = status_msg.try_set(Some(tr(loc_now, "workouts.saved").to_owned()));
                        let _ = refresh_tick.try_update(|v| *v += 1);
                        on_profile_refresh.run(());
                    }
                }
                Err(e) => {
                    let _ = error_msg.try_set(Some(e));
                }
            }
        });
    };

    let on_add_block = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let loc_now = locale.get_untracked();
        let name = blk_name.get().trim().to_owned();
        if name.is_empty() {
            error_msg.set(Some(tr(loc_now, "workouts.enter_name").to_owned()));
            return;
        }
        let hours = blk_hours.get().trim().parse::<f64>().unwrap_or(8.0);
        let payload = UpsertBlockPayload {
            name,
            phase: blk_phase.get(),
            start_date: blk_start.get(),
            end_date: None,
            weekly_hours_target: hours,
            target_event: {
                let ev_s = blk_event.get().trim().to_owned();
                if ev_s.is_empty() { None } else { Some(ev_s) }
            },
            active: Some(true),
        };
        spawn_local(async move {
            match create_block(&payload).await {
                Ok(_) => {
                    if blk_name.try_set(String::new()).is_none() {
                        let _ = blk_event.try_set(String::new());
                        let _ = refresh_tick.try_update(|v| *v += 1);
                    }
                }
                Err(e) => {
                    let _ = error_msg.try_set(Some(e));
                }
            }
        });
    };

    let on_connect_garmin = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let loc_now = locale.get_untracked();
        let key = garmin_key.get().trim().to_owned();
        if key.is_empty() {
            return;
        }
        error_msg.set(None);
        spawn_local(async move {
            match connect_garmin(&key).await {
                Ok(res) => {
                    if garmin_key.try_set(String::new()).is_none() {
                        let _ = garmin.try_set(res.status);
                        let _ =
                            status_msg.try_set(Some(tr(loc_now, "settings.connected").to_owned()));
                    }
                }
                Err(e) => {
                    let _ = error_msg.try_set(Some(e));
                }
            }
        });
    };

    let on_run_backfill = move |_| {
        let loc_now = locale.get_untracked();
        let chunks = build_date_chunks(&backfill_from.get(), &backfill_to.get(), 7);
        if chunks.is_empty() {
            error_msg.set(Some(format!(
                "{} / {}",
                tr(loc_now, "settings.from"),
                tr(loc_now, "settings.to")
            )));
            return;
        }
        backfill_running.set(true);
        backfill_cancel.set(false);
        error_msg.set(None);

        spawn_local(async move {
            let total = chunks.len();
            let mut imported_total = 0_usize;
            for (idx, (start_d, end_d)) in chunks.into_iter().enumerate() {
                let Some(canceled) = backfill_cancel.try_get_untracked() else {
                    return;
                };
                if canceled {
                    let _ = backfill_status.try_set(Some(tr(loc_now, "common.cancel").to_owned()));
                    let _ = backfill_running.try_set(false);
                    return;
                }
                if backfill_status
                    .try_set(Some(format!(
                        "{}/{}: {} → {} ({imported_total})...",
                        idx + 1,
                        total,
                        start_d,
                        end_d
                    )))
                    .is_some()
                {
                    return;
                }

                let mut attempt = 0_u32;
                loop {
                    let Some(canceled) = backfill_cancel.try_get_untracked() else {
                        return;
                    };
                    if canceled {
                        let _ =
                            backfill_status.try_set(Some(tr(loc_now, "common.cancel").to_owned()));
                        let _ = backfill_running.try_set(false);
                        return;
                    }
                    match sync_garmin_range(&start_d, &end_d, true, Some(20)).await {
                        Ok(res) if res.rate_limited => {
                            let wait_s = res.retry_after_s.unwrap_or(20).clamp(5, 120);
                            attempt += 1;
                            if attempt > 4 {
                                let _ = error_msg.try_set(Some(format!("Garmin 429 ({start_d})")));
                                let _ = backfill_running.try_set(false);
                                return;
                            }
                            let _ = backfill_status
                                .try_set(Some(format!("{start_d} → {end_d} ({wait_s}s)...")));
                            sleep_ms((wait_s as i32) * 1000).await;
                        }
                        Ok(res) => {
                            imported_total += res.activities_imported;
                            break;
                        }
                        Err(e) => {
                            let _ = error_msg.try_set(Some(e));
                            let _ = backfill_running.try_set(false);
                            return;
                        }
                    }
                }
            }
            let _ = rebuild_pmc().await;
            let _ = backfill_status.try_set(Some(format!(
                "{} {imported_total}",
                tr(loc_now, "settings.backfill_complete")
            )));
            let _ = backfill_running.try_set(false);
            let _ = refresh_tick.try_update(|v| *v += 1);
        });
    };

    let on_create_token = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let lbl = tok_label.get().trim().to_owned();
        let sc = tok_scope.get();
        if lbl.is_empty() {
            return;
        }
        error_msg.set(None);
        spawn_local(async move {
            match create_device_token(&lbl, &sc).await {
                Ok(created) => {
                    if newly_created_token.try_set(Some(created.token)).is_none() {
                        let _ = refresh_tick.try_update(|v| *v += 1);
                    }
                }
                Err(e) => {
                    let _ = error_msg.try_set(Some(e));
                }
            }
        });
    };

    let mcp_url = move || format!("{}/mcp", browser_origin());

    view! {
        <div class="pc-page-header">
            <h1 class="pc-h1">{move || tr(locale.get(), "settings.title")}</h1>
            <button
                class="pc-btn pc-btn-danger"
                on:click=move |_| {
                    spawn_local(async move {
                        let _ = logout().await;
                        on_signed_out.run(());
                    });
                }
            >
                {move || tr(locale.get(), "settings.sign_out")}
            </button>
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

        <div class="pc-grid pc-grid-2 pc-sec">
            // Profile
            <form class="pc-card pc-stack" on:submit=on_save_profile>
                <h2 class="pc-h2">{move || tr(locale.get(), "settings.profile_title")}</h2>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), "settings.display_name")}</label>
                    <input
                        class="pc-input"
                        prop:value=move || display_name.get()
                        on:input=move |ev| display_name.set(event_target_value(&ev))
                    />
                </div>
                <div class="pc-grid pc-grid-2">
                    <div>
                        <label class="pc-label">{move || tr(locale.get(), "settings.timezone")}</label>
                        <input
                            class="pc-input"
                            prop:value=move || timezone.get()
                            on:input=move |ev| timezone.set(event_target_value(&ev))
                        />
                    </div>
                    <div>
                        <label class="pc-label">{move || tr(locale.get(), "settings.units")}</label>
                        <select
                            class="pc-select"
                            prop:value=move || units.get()
                            on:change=move |ev| {
                                let next = event_target_value(&ev);
                                let previous = units.get_untracked();
                                if previous != next {
                                    if let Ok(weight) = th_weight.get_untracked().trim().parse::<f64>() {
                                        th_weight.set(format!("{:.1}", if next == "imperial" {
                                            kg_to_display_weight(weight, "imperial")
                                        } else {
                                            display_weight_to_kg(weight, "imperial")
                                        }));
                                    }
                                    if let Ok(pace) = th_pace.get_untracked().trim().parse::<f64>() {
                                        th_pace.set(format!("{:.0}", if next == "imperial" {
                                            pace_s_per_km_to_display(pace, "imperial")
                                        } else {
                                            pace_s_per_display_to_km(pace, "imperial")
                                        }));
                                    }
                                    units.set(next.clone());
                                    let loc_now = locale.get_untracked();
                                    let payload = UpdateProfilePayload {
                                        display_name: None,
                                        timezone: None,
                                        units: Some(next),
                                        primary_sports: None,
                                    };
                                    spawn_local(async move {
                                        match update_profile(&payload).await {
                                            Ok(_) => {
                                                if status_msg
                                                    .try_set(Some(tr(loc_now, "settings.units_saved").to_owned()))
                                                    .is_none()
                                                {
                                                    on_profile_refresh.run(());
                                                }
                                            }
                                            Err(e) => {
                                                let _ = error_msg.try_set(Some(e));
                                            }
                                        }
                                    });
                                }
                            }
                        >
                            <option value="metric">{move || tr(locale.get(), "settings.units_metric")}</option>
                            <option value="imperial">{move || tr(locale.get(), "settings.units_imperial")}</option>
                        </select>
                    </div>
                </div>
                <button
                    type="submit"
                    class=move || if profile_dirty.get() { "pc-btn pc-btn-primary" } else { "pc-btn" }
                    disabled=move || !profile_dirty.get()
                >
                    {move || {
                        let loc = locale.get();
                        if profile_dirty.get() {
                            tr(loc, "settings.save_profile")
                        } else {
                            tr(loc, "settings.profile_synced")
                        }
                    }}
                </button>
            </form>

            // Remote MCP & Account
            <div class="pc-card pc-stack">
                <h2 class="pc-h2">{move || tr(locale.get(), "settings.mcp_title")}</h2>
                <p class="pc-muted" style="margin: 0; font-size: 0.85rem;">
                    {move || tr(locale.get(), "settings.mcp_desc")}
                </p>
                <div class="pc-code-block">{mcp_url}</div>
                <button
                    class="pc-btn"
                    on:click=move |_| {
                        let u = mcp_url();
                        let loc_now = locale.get_untracked();
                        spawn_local(async move {
                            let _ = copy_to_clipboard(&u).await;
                            let _ = status_msg.try_set(Some(tr(loc_now, "settings.mcp_copied").to_owned()));
                        });
                    }
                >
                    {move || tr(locale.get(), "overview.copy_url")}
                </button>
            </div>
        </div>

        <div class="pc-card pc-stack pc-sec">
            <h2 class="pc-h2">{move || tr(locale.get(), "settings.memory_title")}</h2>
            <p class="pc-muted" style="margin: 0; font-size: 0.84rem;">
                {move || tr(locale.get(), "settings.memory_hint")}
            </p>
            {move || {
                let loc = locale.get();
                let list = notes.get();
                if list.is_empty() {
                    return view! {
                        <p class="pc-muted">{tr(loc, "settings.memory_empty")}</p>
                    }.into_any();
                }
                view! {
                    <div class="pc-stack">
                        {list.into_iter().map(|n| {
                            let nid = n.id.clone();
                            view! {
                                <div class="pc-inset pc-between">
                                    <div>
                                        <span class="pc-pill" style="margin-right: 0.45rem;">
                                            {n.category.clone()}
                                        </span>
                                        <span>{n.content.clone()}</span>
                                    </div>
                                    <button
                                        class="pc-btn pc-btn-sm"
                                        on:click=move |_| {
                                            let nid = nid.clone();
                                            pending_archived_notes.update(|set| {
                                                set.insert(nid.clone());
                                            });
                                            notes.update(|list| {
                                                list.retain(|item| item.id != nid);
                                            });
                                            spawn_local(async move {
                                                match archive_note(&nid).await {
                                                    Ok(()) => {
                                                        let _ = pending_archived_notes.try_update(|set| {
                                                            set.remove(&nid);
                                                        });
                                                        if pending_archived_notes
                                                            .try_get_untracked()
                                                            .is_some_and(|set| set.is_empty())
                                                        {
                                                            let _ = refresh_tick.try_update(|tick| *tick += 1);
                                                        }
                                                    }
                                                    Err(e) => {
                                                        let _ = pending_archived_notes.try_update(|set| {
                                                            set.remove(&nid);
                                                        });
                                                        let _ = error_msg.try_set(Some(e));
                                                        let _ = refresh_tick.try_update(|tick| *tick += 1);
                                                    }
                                                }
                                            });
                                        }
                                    >
                                        {tr(loc, "settings.memory_archive")}
                                    </button>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                }.into_any()
            }}
        </div>

        // Thresholds Snapshot
        <div class="pc-card pc-sec pc-stack">
            <h2 class="pc-h2">{move || tr(locale.get(), "settings.thresholds_title")}</h2>
            <form class="pc-grid pc-grid-5" on:submit=on_add_threshold>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), "settings.effective_date")}</label>
                    <input type="date" class="pc-input" prop:value=move || th_date.get() on:input=move |ev| th_date.set(event_target_value(&ev)) />
                </div>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), "settings.ftp_w")}</label>
                    <input type="number" class="pc-input" prop:value=move || th_ftp.get() on:input=move |ev| th_ftp.set(event_target_value(&ev)) />
                </div>
                <div>
                    <label class="pc-label">
                        {move || tr(locale.get(), if units.get() == "imperial" { "settings.run_pace_imperial" } else { "settings.run_pace" })}
                        {move || {
                            th_pace.get().trim().parse::<f64>().ok().filter(|v| *v > 0.0).map(|p| view! {
                                <span class="pc-muted" style="margin-left: 0.35rem; font-weight: 400;">
                                    {format!("({})", format_pace_for_units(pace_s_per_display_to_km(p, units.get().as_str()), units.get().as_str()))}
                                </span>
                            })
                        }}
                    </label>
                    <input type="number" class="pc-input" prop:value=move || th_pace.get() on:input=move |ev| th_pace.set(event_target_value(&ev)) />
                </div>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), "settings.lthr_hrmax")}</label>
                    <div style="display: grid; grid-template-columns: 1fr 1fr; gap: 0.4rem;">
                        <input type="number" class="pc-input" placeholder="LTHR" prop:value=move || th_lthr.get() on:input=move |ev| th_lthr.set(event_target_value(&ev)) />
                        <input type="number" class="pc-input" placeholder="Max" prop:value=move || th_hrmax.get() on:input=move |ev| th_hrmax.set(event_target_value(&ev)) />
                    </div>
                </div>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), if units.get() == "imperial" { "settings.weight_lb" } else { "settings.weight_kg" })}</label>
                    <input type="number" step="0.1" class="pc-input" prop:value=move || th_weight.get() on:input=move |ev| th_weight.set(event_target_value(&ev)) />
                </div>
                <div style="grid-column: 1 / -1;" class="pc-between">
                    <input
                        class="pc-input"
                        style="max-width: 420px;"
                        placeholder=move || tr(locale.get(), "settings.threshold_notes_ph")
                        prop:value=move || th_notes.get()
                        on:input=move |ev| th_notes.set(event_target_value(&ev))
                    />
                    <button type="submit" class="pc-btn pc-btn-primary">
                        {move || tr(locale.get(), "settings.save_thresholds")}
                    </button>
                </div>
            </form>

            <Show when=move || !thresholds.get().is_empty()>
                <table class="pc-table">
                    <thead>
                        <tr>
                            <th>{move || tr(locale.get(), "settings.effective_col")}</th>
                            <th>"FTP"</th>
                            <th>{move || tr(locale.get(), "common.pace")}</th>
                            <th>"LTHR"</th>
                            <th>{move || tr(locale.get(), "settings.hrmax_col")}</th>
                            <th>{move || tr(locale.get(), if units.get() == "imperial" { "settings.weight_lb" } else { "settings.weight_kg" })}</th>
                            <th>{move || tr(locale.get(), "common.actions")}</th>
                        </tr>
                    </thead>
                    <tbody>
                        {move || thresholds.get().into_iter().map(|t| {
                            let tid_confirm = t.id.clone();
                            let tid_delete = t.id.clone();
                            let tid_cancel = t.id.clone();
                            let is_confirm = confirm_delete_threshold_id
                                .get()
                                .as_deref()
                                .is_some_and(|id| id == tid_confirm.as_str());
                            view! {
                                <tr>
                                    <td>{t.effective_from}</td>
                                    <td>{t.ftp_watts.map_or_else(|| "--".to_owned(), |v| format!("{v} W"))}</td>
                                    <td>{t.threshold_pace_s_per_km.map_or_else(|| "--".to_owned(), |v| format_pace_for_units(v, units.get().as_str()))}</td>
                                    <td>{t.lthr_bpm.map_or_else(|| "--".to_owned(), |v| v.to_string())}</td>
                                    <td>{t.hrmax_bpm.map_or_else(|| "--".to_owned(), |v| v.to_string())}</td>
                                    <td>{t.weight_kg.map_or_else(|| "--".to_owned(), |v| {
                                        let display = kg_to_display_weight(v, units.get().as_str());
                                        if units.get() == "imperial" {
                                            format!("{display:.1} lb")
                                        } else {
                                            format!("{display:.1} kg")
                                        }
                                    })}</td>
                                    <td>
                                        {if is_confirm {
                                            view! {
                                                <div class="pc-row">
                                                    <button
                                                        type="button"
                                                        class="pc-btn pc-btn-sm pc-btn-danger"
                                                        on:click=move |_| {
                                                            let id = tid_delete.clone();
                                                            confirm_delete_threshold_id.set(None);
                                                            error_msg.set(None);
                                                            pending_deleted_thresholds.update(|set| {
                                                                set.insert(id.clone());
                                                            });
                                                            thresholds.update(|list| list.retain(|item| item.id != id));
                                                            spawn_local(async move {
                                                                match delete_threshold(&id).await {
                                                                    Ok(_) => {
                                                                        if pending_deleted_thresholds
                                                                            .try_update(|set| {
                                                                                set.remove(&id);
                                                                            })
                                                                            .is_none()
                                                                        {
                                                                            return;
                                                                        }
                                                                        let loc_now = locale.try_get_untracked().unwrap_or_default();
                                                                        let _ = status_msg.try_set(Some(tr(loc_now, "settings.threshold_deleted").to_owned()));
                                                                        if pending_deleted_thresholds
                                                                            .try_get_untracked()
                                                                            .is_some_and(|s| s.is_empty())
                                                                        {
                                                                            let _ = refresh_tick.try_update(|v| *v += 1);
                                                                        }
                                                                        on_profile_refresh.run(());
                                                                    }
                                                                    Err(e) => {
                                                                        let _ = pending_deleted_thresholds.try_update(|set| {
                                                                            set.remove(&id);
                                                                        });
                                                                        let _ = error_msg.try_set(Some(e));
                                                                        let _ = refresh_tick.try_update(|v| *v += 1);
                                                                    }
                                                                }
                                                            });
                                                        }
                                                    >{tr(locale.get(), "activity.confirm_delete")}</button>
                                                    <button
                                                        type="button"
                                                        class="pc-btn pc-btn-sm"
                                                        on:click=move |_| confirm_delete_threshold_id.set(None)
                                                    >{tr(locale.get(), "activity.cancel")}</button>
                                                </div>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <button
                                                    type="button"
                                                    class="pc-btn pc-btn-sm pc-btn-danger"
                                                    on:click=move |_| confirm_delete_threshold_id.set(Some(tid_cancel.clone()))
                                                >{tr(locale.get(), "common.delete")}</button>
                                            }.into_any()
                                        }}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            </Show>
        </div>

        // Training Blocks & Goals
        <div class="pc-card pc-sec pc-stack">
            <h2 class="pc-h2">{move || tr(locale.get(), "settings.blocks_title")}</h2>
            <form class="pc-grid pc-grid-5" on:submit=on_add_block>
                <input class="pc-input" placeholder=move || tr(locale.get(), "settings.block_name_ph") prop:value=move || blk_name.get() on:input=move |ev| blk_name.set(event_target_value(&ev)) />
                <select class="pc-select" prop:value=move || blk_phase.get() on:change=move |ev| blk_phase.set(event_target_value(&ev))>
                    <option value="base">{move || tr_phase(locale.get(), "base")}</option>
                    <option value="build">{move || tr_phase(locale.get(), "build")}</option>
                    <option value="peak">{move || tr_phase(locale.get(), "peak")}</option>
                    <option value="taper">{move || tr_phase(locale.get(), "taper")}</option>
                    <option value="recovery">{move || tr_phase(locale.get(), "recovery")}</option>
                </select>
                <input type="date" class="pc-input" prop:value=move || blk_start.get() on:input=move |ev| blk_start.set(event_target_value(&ev)) />
                <input type="number" step="0.5" class="pc-input" placeholder=move || tr(locale.get(), "settings.hours_wk_ph") prop:value=move || blk_hours.get() on:input=move |ev| blk_hours.set(event_target_value(&ev)) />
                <button type="submit" class="pc-btn pc-btn-primary">{move || tr(locale.get(), "settings.add_block")}</button>
            </form>
            {move || {
                let loc = locale.get();
                blocks.get().into_iter().map(|b| view! {
                    <div class="pc-inset pc-between">
                        <div>
                            <strong>{b.name}</strong>
                            <span class="pc-pill" style="margin-left: 0.45rem;">{tr_phase(loc, &b.phase)}</span>
                        </div>
                        <span class="pc-muted">{format!("{} · {:.1} h/{}", b.start_date, b.weekly_hours_target, tr(loc, "chart.week_short"))}</span>
                    </div>
                }).collect_view()
            }}
        </div>

        // Strava + Garmin Connect
        <div class="pc-grid pc-grid-2 pc-sec">
            <div class="pc-card pc-stack">
                <div class="pc-between">
                    <h2 class="pc-h2" style="margin: 0;">"Strava"</h2>
                    <span class=move || if strava.get().connected { "pc-pill pc-pill-green" } else { "pc-pill" }>
                        {move || {
                            let loc = locale.get();
                            if strava.get().connected { tr(loc, "settings.connected") } else { tr(loc, "settings.not_connected") }
                        }}
                    </span>
                </div>
                <p class="pc-muted" style="margin: 0; font-size: 0.85rem;">
                    {move || tr(locale.get(), "settings.strava_desc")}
                </p>
                {move || {
                    let loc = locale.get();
                    let st = strava.get();
                    if st.configured {
                        view! {
                            <a class="pc-btn pc-btn-primary" href="/api/strava/connect">
                                {if st.connected { tr(loc, "settings.reconnect_strava") } else { tr(loc, "settings.connect_strava") }}
                            </a>
                        }.into_any()
                    } else {
                        view! { <span class="pc-muted" style="font-size: 0.82rem;">{tr(loc, "settings.strava_unconfigured")}</span> }.into_any()
                    }
                }}
            </div>

            <div class="pc-card pc-stack">
                <div class="pc-between">
                    <h2 class="pc-h2" style="margin: 0;">{move || tr(locale.get(), "settings.garmin_title")}</h2>
                    <span class=move || if garmin.get().connected { "pc-pill pc-pill-green" } else { "pc-pill" }>
                        {move || {
                            let loc = locale.get();
                            if garmin.get().connected { tr(loc, "settings.connected") } else { tr(loc, "settings.not_connected") }
                        }}
                    </span>
                </div>
                <p class="pc-muted" style="margin: 0; font-size: 0.84rem;">{move || tr(locale.get(), "settings.garmin_desc")}</p>

                <form class="pc-row" on:submit=on_connect_garmin>
                    <input
                        type="password"
                        class="pc-input"
                        style="flex: 1;"
                        placeholder=move || tr(locale.get(), "settings.garmin_key_ph")
                        prop:value=move || garmin_key.get()
                        on:input=move |ev| garmin_key.set(event_target_value(&ev))
                    />
                    <button type="submit" class="pc-btn pc-btn-primary">
                        {move || tr(locale.get(), "settings.connect")}
                    </button>
                </form>

                <Show when=move || garmin.get().connected>
                    <div class="pc-row">
                        <button
                            class="pc-btn"
                            on:click=move |_| {
                                let loc_now = locale.get_untracked();
                                spawn_local(async move {
                                    match sync_garmin_now(7).await {
                                        Ok(r) => {
                                            let _ = status_msg.try_set(Some(format!(
                                                "{} +{} / {}",
                                                tr(loc_now, "settings.garmin_synced"),
                                                r.activities_imported,
                                                r.biometrics_upserted
                                            )));
                                        }
                                        Err(e) => {
                                            let _ = error_msg.try_set(Some(e));
                                        }
                                    }
                                    let _ = refresh_tick.try_update(|v| *v += 1);
                                });
                            }
                        >
                            {move || tr(locale.get(), "settings.sync_now")}
                        </button>
                        {move || {
                            let loc = locale.get();
                            if confirm_disconnect_garmin.get() {
                                view! {
                                    <div class="pc-row">
                                        <button
                                            class="pc-btn pc-btn-danger"
                                            on:click=move |_| {
                                                confirm_disconnect_garmin.set(false);
                                                let loc_now = locale.get_untracked();
                                                spawn_local(async move {
                                                    if disconnect_garmin().await.is_ok()
                                                        && status_msg
                                                            .try_set(Some(tr(loc_now, "settings.garmin_disconnected").to_owned()))
                                                            .is_none()
                                                    {
                                                        let _ = refresh_tick.try_update(|v| *v += 1);
                                                    }
                                                });
                                            }
                                        >{tr(loc, "settings.confirm_disconnect")}</button>
                                        <button class="pc-btn" on:click=move |_| confirm_disconnect_garmin.set(false)>{tr(loc, "common.cancel")}</button>
                                    </div>
                                }.into_any()
                            } else {
                                view! {
                                    <button
                                        class="pc-btn pc-btn-danger"
                                        on:click=move |_| confirm_disconnect_garmin.set(true)
                                    >
                                        {tr(loc, "settings.disconnect")}
                                    </button>
                                }.into_any()
                            }
                        }}
                    </div>

                    <hr class="pc-divider" />
                    <strong style="font-size: 0.9rem;">{move || tr(locale.get(), "settings.garmin_backfill_title")}</strong>
                    <div class="pc-grid pc-grid-3">
                        <input type="date" class="pc-input" prop:value=move || backfill_from.get() on:input=move |ev| backfill_from.set(event_target_value(&ev)) />
                        <input type="date" class="pc-input" prop:value=move || backfill_to.get() on:input=move |ev| backfill_to.set(event_target_value(&ev)) />
                        <div class="pc-row">
                            <button
                                class="pc-btn pc-btn-primary"
                                disabled=move || backfill_running.get()
                                on:click=on_run_backfill
                            >
                                {move || tr(locale.get(), "settings.import_range")}
                            </button>
                            <Show when=move || backfill_running.get()>
                                <button class="pc-btn pc-btn-danger" on:click=move |_| backfill_cancel.set(true)>
                                    {move || tr(locale.get(), "settings.cancel_import")}
                                </button>
                            </Show>
                        </div>
                    </div>
                    {move || backfill_status.get().map(|s| view! { <div class="pc-alert">{s}</div> })}
                </Show>
            </div>
        </div>

        // Device & MCP Tokens
        <div class="pc-card pc-stack">
            <h2 class="pc-h2">{move || tr(locale.get(), "settings.tokens_title")}</h2>
            <p class="pc-muted" style="margin: 0; font-size: 0.84rem;">{move || tr(locale.get(), "settings.tokens_desc")}</p>

            {move || newly_created_token.get().map(|tok| {
                let t_copy = tok.clone();
                view! {
                    <div class="pc-alert pc-alert-ok pc-between">
                        <span class="pc-code-block" style="flex: 1;">{tok}</span>
                        <button
                            class="pc-btn pc-btn-sm"
                            on:click=move |_| {
                                let c = t_copy.clone();
                                spawn_local(async move {
                                    let _ = copy_to_clipboard(&c).await;
                                });
                            }
                        >{move || tr(locale.get(), "common.copy")}</button>
                    </div>
                }
            })}

            <form class="pc-grid pc-grid-3" on:submit=on_create_token>
                <input
                    class="pc-input"
                    placeholder=move || tr(locale.get(), "settings.token_label_ph")
                    prop:value=move || tok_label.get()
                    on:input=move |ev| tok_label.set(event_target_value(&ev))
                />
                <select
                    class="pc-select"
                    prop:value=move || tok_scope.get()
                    on:change=move |ev| tok_scope.set(event_target_value(&ev))
                >
                    <option value="importer">{move || tr(locale.get(), "settings.scope_importer")}</option>
                    <option value="mcp">{move || tr(locale.get(), "settings.scope_mcp")}</option>
                    <option value="bridge">{move || tr(locale.get(), "settings.scope_bridge")}</option>
                </select>
                <button type="submit" class="pc-btn pc-btn-primary">
                    {move || tr(locale.get(), "settings.create_token")}
                </button>
            </form>

            {move || {
                let loc = locale.get();
                tokens.get().into_iter().map(|tok| {
                    let hash = tok.token_hash.clone();
                    let hash_cmp = tok.token_hash.clone();
                    let hash_set = tok.token_hash.clone();
                    view! {
                        <div class="pc-inset pc-between">
                            <div>
                                <strong>{tok.label}</strong>
                                <span class="pc-pill" style="margin-left: 0.45rem;">{tok.scope}</span>
                                <span class="pc-muted" style="margin-left: 0.5rem; font-size: 0.78rem;">
                                    {format!("{} {}", tr(loc, "common.created"), tok.created_at)}
                                </span>
                            </div>
                            {move || {
                                if confirm_revoke_hash.get().as_deref() == Some(hash_cmp.as_str()) {
                                    let h_del = hash.clone();
                                    view! {
                                        <div class="pc-row">
                                            <button
                                                class="pc-btn pc-btn-sm pc-btn-danger"
                                                on:click=move |_| {
                                                    let h = h_del.clone();
                                                    confirm_revoke_hash.set(None);
                                                    error_msg.set(None);
                                                    pending_revoked_tokens.update(|set| {
                                                        set.insert(h.clone());
                                                    });
                                                    tokens.update(|list| list.retain(|item| item.token_hash != h));
                                                    spawn_local(async move {
                                                        match delete_device_token(&h).await {
                                                            Ok(()) => {
                                                                if pending_revoked_tokens
                                                                    .try_update(|set| {
                                                                        set.remove(&h);
                                                                    })
                                                                    .is_none()
                                                                {
                                                                    return;
                                                                }
                                                                if pending_revoked_tokens
                                                                    .try_get_untracked()
                                                                    .is_some_and(|s| s.is_empty())
                                                                {
                                                                    let _ = refresh_tick.try_update(|v| *v += 1);
                                                                }
                                                            }
                                                            Err(e) => {
                                                                let _ = pending_revoked_tokens.try_update(|set| {
                                                                    set.remove(&h);
                                                                });
                                                                let _ = error_msg.try_set(Some(e));
                                                                let _ = refresh_tick.try_update(|v| *v += 1);
                                                            }
                                                        }
                                                    });
                                                }
                                            >{tr(loc, "settings.confirm_revoke")}</button>
                                            <button class="pc-btn pc-btn-sm" on:click=move |_| confirm_revoke_hash.set(None)>{tr(loc, "common.cancel")}</button>
                                        </div>
                                    }.into_any()
                                } else {
                                    let h_set = hash_set.clone();
                                    view! {
                                        <button
                                            class="pc-btn pc-btn-sm pc-btn-danger"
                                            on:click=move |_| confirm_revoke_hash.set(Some(h_set.clone()))
                                        >
                                            {tr(loc, "settings.revoke")}
                                        </button>
                                    }.into_any()
                                }
                            }}
                        </div>
                    }
                }).collect_view()
            }}
        </div>
    }
}
</file>

</files>
