This file is a merged representation of a subset of the codebase, containing specifically included files and files not matching ignore patterns, combined into a single document by Repomix.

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
- Only files matching these patterns are included: crates/paincave-web/public/**, crates/paincave-web/index.html, crates/paincave-web/Trunk.toml, crates/paincave-web/src/*.rs, crates/paincave-web/src/components/**
- Files matching these patterns are excluded: **/i18n.rs
- Files matching patterns in .gitignore are excluded
- Files matching default ignore patterns are excluded
- Files are sorted by Git change count (files with more changes are at the bottom)
</notes>

</file_summary>

<directory_structure>
crates/
  paincave-web/
    public/
      manifest.webmanifest
      sw.js
    src/
      components/
        activity_detail_modal.rs
        analytics_charts.rs
        auth_screen.rs
        finish_ride_modal.rs
        live_workout_chart.rs
        maplibre_map.rs
        mod.rs
        post_ride_modal.rs
        route_elevation_map.rs
        trainer_menu.rs
      api.rs
      app.rs
      audio_cues.rs
      auto_update.rs
      bridge_client.rs
      calendar_templates.rs
      chart_math.rs
      lib.rs
      main.rs
      state_helpers.rs
      workout_filters.rs
    index.html
    Trunk.toml
</directory_structure>

<files>
This section contains the contents of the repository's files.

<file path="crates/paincave-web/public/manifest.webmanifest">
{
  "name": "PainCave",
  "short_name": "PainCave",
  "description": "Plateforme personnelle de santé, d'entraînement multisports et de base d'entraînement",
  "start_url": "/",
  "display": "standalone",
  "background_color": "#f4f0e8",
  "theme_color": "#2d6a4f"
}
</file>

<file path="crates/paincave-web/src/audio_cues.rs">
//! Pure-Rust Web Audio cues for interval countdowns (3..1s) and step transitions.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;
#[cfg(target_arch = "wasm32")]
use web_sys::{AudioContext, OscillatorType};

/// Play a short 660Hz sine countdown beep (safe no-op if Web Audio is unavailable).
pub fn play_countdown_beep() {
    #[cfg(target_arch = "wasm32")]
    play_tone(660.0, 0.12, OscillatorType::Sine, 0.08);
}

/// Play a 880Hz triangle step-transition chime (safe no-op if Web Audio is unavailable).
pub fn play_transition_chime() {
    #[cfg(target_arch = "wasm32")]
    play_tone(880.0, 0.22, OscillatorType::Triangle, 0.12);
}

#[cfg(target_arch = "wasm32")]
fn play_tone(freq_hz: f32, duration_s: f64, wave: OscillatorType, peak_gain: f32) {
    let Ok(ctx) = AudioContext::new() else {
        return;
    };
    let _ = ctx.resume();
    let Ok(osc) = ctx.create_oscillator() else {
        return;
    };
    let Ok(gain) = ctx.create_gain() else {
        return;
    };

    let now = ctx.current_time();
    osc.set_type(wave);
    let _ = osc.frequency().set_value_at_time(freq_hz, now);

    let gain_param = gain.gain();
    let _ = gain_param.set_value_at_time(0.0001, now);
    let _ = gain_param.exponential_ramp_to_value_at_time(peak_gain, now + 0.015);
    let _ = gain_param.exponential_ramp_to_value_at_time(0.0001, now + duration_s);

    let dest = ctx.destination();
    let dest_node: &web_sys::AudioNode = dest.unchecked_ref();
    let gain_node: &web_sys::AudioNode = gain.unchecked_ref();
    let osc_node: &web_sys::AudioNode = osc.unchecked_ref();

    if osc_node.connect_with_audio_node(gain_node).is_err() {
        return;
    }
    if gain_node.connect_with_audio_node(dest_node).is_err() {
        return;
    }

    let _ = osc.start_with_when(now);
    let _ = osc.stop_with_when(now + duration_s + 0.03);
}
</file>

<file path="crates/paincave-web/src/auto_update.rs">
//! Safe deploy auto-reloader polling `/api/version` and deferring reloads during active rides.

use crate::state_helpers::UpdateTracker;

#[cfg(target_arch = "wasm32")]
use leptos::prelude::*;
#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
#[cfg(target_arch = "wasm32")]
use std::rc::Rc;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::closure::Closure;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_futures::spawn_local;

#[cfg(target_arch = "wasm32")]
use crate::api::client::get_version;
#[cfg(target_arch = "wasm32")]
use crate::bridge_client::BridgeClientSnapshot;

/// Check helper reusable across interval ticks and visibility changes.
pub fn should_trigger_reload(tracker: &mut UpdateTracker, build_sha: &str, is_idle: bool) -> bool {
    tracker.observe_sha(build_sha, is_idle)
}

#[cfg(target_arch = "wasm32")]
pub fn start_version_auto_reloader(bridge: ReadSignal<BridgeClientSnapshot>) {
    let tracker = Rc::new(RefCell::new(UpdateTracker::default()));

    let check_now = {
        let tracker = Rc::clone(&tracker);
        move || {
            let tracker = Rc::clone(&tracker);
            let is_idle = bridge.with_untracked(|snap| snap.is_workout_idle());
            spawn_local(async move {
                if let Ok(ver) = get_version().await {
                    let should_reload = tracker.borrow_mut().observe_sha(&ver.build_sha, is_idle);
                    if should_reload && let Some(win) = web_sys::window() {
                        let _ = win.location().reload();
                    }
                }
            });
        }
    };

    // Initial baseline check on boot
    check_now();

    // Deferred reload when an active ride transitions back to idle
    {
        let tracker = Rc::clone(&tracker);
        Effect::new(move |_| {
            let snap = bridge.get();
            if tracker.borrow().poll_idle_reload(snap.is_workout_idle())
                && let Some(win) = web_sys::window()
            {
                let _ = win.location().reload();
            }
        });
    }

    // Poll every 60 seconds
    if let Some(win) = web_sys::window() {
        let cb = Closure::<dyn FnMut()>::new(move || {
            check_now();
        });
        let _ = win.set_interval_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            60_000,
        );
        // Stored intentionally for process lifetime (single-page app root).
        std::mem::forget(cb);
    }
}
</file>

<file path="crates/paincave-web/src/main.rs">
//! Binary entrypoint compiled cleanly by Trunk to `wasm32-unknown-unknown`.

#[cfg(target_arch = "wasm32")]
fn register_service_worker() {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return;
    };
    let sw = window.navigator().service_worker();
    let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
        let _ = sw.register("/sw.js");
    });
    if let Some(fn_cb) = cb.dyn_ref::<js_sys::Function>() {
        let _ = window.add_event_listener_with_callback("load", fn_cb);
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    register_service_worker();
    leptos::mount::mount_to_body(paincave_web::app::App);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {}
</file>

<file path="crates/paincave-web/Trunk.toml">
[build]
target = "index.html"
dist = "dist"

[serve]
addresses = ["127.0.0.1"]
port = 5173

[tools]
wasm_opt = "version_133"
</file>

<file path="crates/paincave-web/public/sw.js">
const CACHE_NAME = "paincave-shell-v4";

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then((cache) => cache.addAll(["/", "/index.html", "/manifest.webmanifest"]))
  );
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys().then((keys) =>
      Promise.all(keys.filter((k) => k !== CACHE_NAME).map((k) => caches.delete(k)))
    )
  );
  self.clients.claim();
});

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (
    url.origin !== self.location.origin ||
    event.request.method !== "GET" ||
    url.pathname.startsWith("/api/") ||
    url.pathname.startsWith("/mcp") ||
    url.pathname.startsWith("/oauth/") ||
    url.pathname.startsWith("/.well-known/")
  ) {
    return;
  }

  event.respondWith(
    fetch(event.request)
      .then((response) => {
        if (response.ok) {
          const copy = response.clone();
          void caches.open(CACHE_NAME).then((cache) => cache.put(event.request, copy));
        }
        return response;
      })
      .catch(async () => {
        const cached = await caches.match(event.request);
        if (cached) return cached;
        const fallback = await caches.match("/index.html");
        return fallback ?? new Response("Offline", { status: 503 });
      })
  );
});
</file>

<file path="crates/paincave-web/src/components/maplibre_map.rs">
//! MapLibre GL JS route/activity map with Rust/Leptos state orchestration.

use js_sys::{Array, Function, Object, Reflect};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;

use crate::i18n::{Locale, tr};

static NEXT_MAP_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Default)]
struct MapInstance {
    map: Option<JsValue>,
    on_load: Option<Closure<dyn FnMut()>>,
    loaded: bool,
    last_points: Vec<(f64, f64)>,
    pending_points: Option<Vec<(f64, f64)>>,
}

fn cleanup_map(map_state: StoredValue<MapInstance, LocalStorage>) {
    let _ = map_state.try_update_value(|st| {
        st.loaded = false;
        st.last_points.clear();
        st.pending_points = None;
        if let Some(old_map) = st.map.take() {
            let _ = call_map_method(&old_map, "remove", &[]);
        }
        st.on_load = None;
    });
}

fn call_map_method(map: &JsValue, name: &str, args: &[JsValue]) -> Option<JsValue> {
    let fn_value = Reflect::get(map, &JsValue::from_str(name)).ok()?;
    let fn_value = fn_value.dyn_ref::<Function>()?;
    let js_args = Array::new();
    for arg in args {
        js_args.push(arg);
    }
    Reflect::apply(fn_value, map, &js_args).ok()
}

fn set_js_property(target: &JsValue, name: &str, value: &JsValue) {
    let _ = Reflect::set(target, &JsValue::from_str(name), value);
}

fn build_osm_style() -> JsValue {
    let style = Object::new();
    set_js_property(&style, "version", &JsValue::from_f64(8.0));

    let tiles = Array::new();
    tiles.push(&JsValue::from_str(
        "https://tile.openstreetmap.org/{z}/{x}/{y}.png",
    ));

    let osm_source = Object::new();
    set_js_property(&osm_source, "type", &JsValue::from_str("raster"));
    set_js_property(&osm_source, "tiles", &tiles);
    set_js_property(&osm_source, "tileSize", &JsValue::from_f64(256.0));
    set_js_property(
        &osm_source,
        "attribution",
        &JsValue::from_str("&copy; OpenStreetMap contributors"),
    );

    let sources = Object::new();
    set_js_property(&sources, "osm", &osm_source);
    set_js_property(&style, "sources", &sources);

    let osm_layer = Object::new();
    set_js_property(&osm_layer, "id", &JsValue::from_str("osm"));
    set_js_property(&osm_layer, "type", &JsValue::from_str("raster"));
    set_js_property(&osm_layer, "source", &JsValue::from_str("osm"));

    let layers = Array::new();
    layers.push(&osm_layer);
    set_js_property(&style, "layers", &layers);
    style.into()
}

fn build_geojson_line(points: &[(f64, f64)]) -> JsValue {
    let coordinates = Array::new();
    for (lon, lat) in points {
        coordinates.push(&Array::of2(
            &JsValue::from_f64(*lon),
            &JsValue::from_f64(*lat),
        ));
    }

    let geometry = Object::new();
    set_js_property(&geometry, "type", &JsValue::from_str("LineString"));
    set_js_property(&geometry, "coordinates", &coordinates);

    let feature = Object::new();
    set_js_property(&feature, "type", &JsValue::from_str("Feature"));
    set_js_property(&feature, "geometry", &geometry);
    set_js_property(&feature, "properties", &Object::new());

    let features = Array::new();
    features.push(&feature);

    let feature_collection = Object::new();
    set_js_property(
        &feature_collection,
        "type",
        &JsValue::from_str("FeatureCollection"),
    );
    set_js_property(&feature_collection, "features", &features);
    feature_collection.into()
}

fn build_rider_geojson(pos: Option<(f64, f64)>) -> JsValue {
    let features = Array::new();
    if let Some((lon, lat)) = pos
        && lon.is_finite()
        && lat.is_finite()
        && !(lat == 0.0 && lon == 0.0)
    {
        let coords = Array::of2(&JsValue::from_f64(lon), &JsValue::from_f64(lat));
        let geometry = Object::new();
        set_js_property(&geometry, "type", &JsValue::from_str("Point"));
        set_js_property(&geometry, "coordinates", &coords);

        let feature = Object::new();
        set_js_property(&feature, "type", &JsValue::from_str("Feature"));
        set_js_property(&feature, "geometry", &geometry);
        set_js_property(&feature, "properties", &Object::new());
        features.push(&feature);
    }

    let feature_collection = Object::new();
    set_js_property(
        &feature_collection,
        "type",
        &JsValue::from_str("FeatureCollection"),
    );
    set_js_property(&feature_collection, "features", &features);
    feature_collection.into()
}

fn fit_map_to_points(map: &JsValue, route_points: &[(f64, f64)]) {
    let Some(first) = route_points.first().copied() else {
        return;
    };
    let mut west = first.0;
    let mut east = first.0;
    let mut south = first.1;
    let mut north = first.1;
    for (lon, lat) in route_points {
        west = west.min(*lon);
        east = east.max(*lon);
        south = south.min(*lat);
        north = north.max(*lat);
    }

    if (east - west).abs() < 1e-6 && (north - south).abs() < 1e-6 {
        let center = Array::of2(&JsValue::from_f64(west), &JsValue::from_f64(south));
        let _ = call_map_method(map, "setCenter", &[center.into()]);
        let _ = call_map_method(map, "setZoom", &[JsValue::from_f64(13.0)]);
    } else {
        let sw = Array::of2(&JsValue::from_f64(west), &JsValue::from_f64(south));
        let ne = Array::of2(&JsValue::from_f64(east), &JsValue::from_f64(north));
        let bounds = Array::of2(&sw, &ne);
        let padding = Object::new();
        set_js_property(&padding, "padding", &JsValue::from_f64(40.0));
        set_js_property(&padding, "maxZoom", &JsValue::from_f64(15.0));
        set_js_property(&padding, "duration", &JsValue::from_f64(0.0));
        let _ = call_map_method(map, "fitBounds", &[bounds.into(), padding.into()]);
    }
}

fn update_point_source(map: &JsValue, source_id: &str, pos: Option<(f64, f64)>) {
    if let Some(source) = call_map_method(map, "getSource", &[JsValue::from_str(source_id)])
        && !source.is_undefined()
        && !source.is_null()
    {
        let _ = call_map_method(&source, "setData", &[build_rider_geojson(pos)]);
    }
}

#[component]
pub fn MapLibreMap(
    #[prop(into)] points: Signal<Vec<(f64, f64)>>,
    #[prop(into, default = Signal::derive(|| None))] rider_pos: Signal<Option<(f64, f64)>>,
    #[prop(into, default = Signal::derive(|| None))] hover_pos: Signal<Option<(f64, f64)>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
    #[prop(default = 300.0)] height: f64,
) -> impl IntoView {
    let map_id = format!(
        "paincave-map-{}",
        NEXT_MAP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let map_id_for_effect = map_id.clone();
    let map_state = StoredValue::new_local(MapInstance::default());

    on_cleanup(move || {
        cleanup_map(map_state);
    });

    Effect::new(move |_| {
        let route_points = points.get();
        if route_points.len() < 2 {
            cleanup_map(map_state);
            return;
        }

        let existing = map_state
            .try_with_value(|st| {
                st.map.as_ref().map(|map_ref| {
                    let unchanged = st.last_points == route_points;
                    (map_ref.clone(), st.loaded, unchanged)
                })
            })
            .flatten();

        if let Some((map_ref, is_loaded, unchanged)) = existing {
            if unchanged {
                return;
            }
            let _ = map_state.try_update_value(|st| {
                st.last_points = route_points.clone();
                if !is_loaded {
                    st.pending_points = Some(route_points.clone());
                }
            });
            if is_loaded
                && let Some(source) = call_map_method(
                    &map_ref,
                    "getSource",
                    &[JsValue::from_str("paincave-route")],
                )
                && !source.is_undefined()
                && !source.is_null()
            {
                let _ = call_map_method(&source, "setData", &[build_geojson_line(&route_points)]);
                fit_map_to_points(&map_ref, &route_points);
                let _ = call_map_method(&map_ref, "resize", &[]);
            }
            return;
        }

        let global = js_sys::global();
        let Ok(maplibre) = Reflect::get(&global, &JsValue::from_str("maplibregl")) else {
            return;
        };
        if maplibre.is_undefined() || maplibre.is_null() {
            return;
        }
        let Ok(map_constructor) = Reflect::get(&maplibre, &JsValue::from_str("Map")) else {
            return;
        };
        let Some(map_constructor) = map_constructor.dyn_ref::<Function>() else {
            return;
        };

        let first = route_points.first().copied().unwrap_or((0.0, 0.0));
        let options = Object::new();
        set_js_property(
            &options,
            "container",
            &JsValue::from_str(map_id_for_effect.as_str()),
        );
        set_js_property(&options, "style", &build_osm_style());
        set_js_property(
            &options,
            "center",
            &Array::of2(&JsValue::from_f64(first.0), &JsValue::from_f64(first.1)),
        );
        set_js_property(&options, "zoom", &JsValue::from_f64(12.0));
        set_js_property(&options, "attributionControl", &JsValue::from_bool(true));

        let map_args = Array::new();
        map_args.push(&options);
        let Ok(map) = Reflect::construct(map_constructor, &map_args) else {
            return;
        };

        let route_for_load = route_points.clone();
        let on_load = Closure::<dyn FnMut()>::new(move || {
            let (map_opt, pending_pts) = map_state
                .try_update_value(|st| (st.map.clone(), st.pending_points.take()))
                .unwrap_or((None, None));
            let Some(map_for_load) = map_opt else {
                return;
            };
            let active_points = pending_pts.unwrap_or_else(|| route_for_load.clone());

            let route_source = Object::new();
            set_js_property(&route_source, "type", &JsValue::from_str("geojson"));
            set_js_property(&route_source, "data", &build_geojson_line(&active_points));
            let _ = call_map_method(
                &map_for_load,
                "addSource",
                &[JsValue::from_str("paincave-route"), route_source.into()],
            );

            let route_paint = Object::new();
            set_js_property(&route_paint, "line-color", &JsValue::from_str("#387556"));
            set_js_property(&route_paint, "line-width", &JsValue::from_f64(4.0));
            set_js_property(&route_paint, "line-opacity", &JsValue::from_f64(0.9));

            let route_layout = Object::new();
            set_js_property(&route_layout, "line-cap", &JsValue::from_str("round"));
            set_js_property(&route_layout, "line-join", &JsValue::from_str("round"));

            let route_layer = Object::new();
            set_js_property(
                &route_layer,
                "id",
                &JsValue::from_str("paincave-route-line"),
            );
            set_js_property(&route_layer, "type", &JsValue::from_str("line"));
            set_js_property(&route_layer, "source", &JsValue::from_str("paincave-route"));
            set_js_property(&route_layer, "layout", &route_layout);
            set_js_property(&route_layer, "paint", &route_paint);
            let _ = call_map_method(&map_for_load, "addLayer", &[route_layer.into()]);

            let rider_source = Object::new();
            set_js_property(&rider_source, "type", &JsValue::from_str("geojson"));
            set_js_property(
                &rider_source,
                "data",
                &build_rider_geojson(rider_pos.try_get_untracked().flatten()),
            );
            let _ = call_map_method(
                &map_for_load,
                "addSource",
                &[JsValue::from_str("paincave-rider"), rider_source.into()],
            );

            let rider_halo_paint = Object::new();
            set_js_property(&rider_halo_paint, "circle-radius", &JsValue::from_f64(13.0));
            set_js_property(
                &rider_halo_paint,
                "circle-color",
                &JsValue::from_str("#2d6a4f"),
            );
            set_js_property(
                &rider_halo_paint,
                "circle-opacity",
                &JsValue::from_f64(0.24),
            );

            let rider_halo_layer = Object::new();
            set_js_property(
                &rider_halo_layer,
                "id",
                &JsValue::from_str("paincave-rider-halo"),
            );
            set_js_property(&rider_halo_layer, "type", &JsValue::from_str("circle"));
            set_js_property(
                &rider_halo_layer,
                "source",
                &JsValue::from_str("paincave-rider"),
            );
            set_js_property(&rider_halo_layer, "paint", &rider_halo_paint);
            let _ = call_map_method(&map_for_load, "addLayer", &[rider_halo_layer.into()]);

            let rider_paint = Object::new();
            set_js_property(&rider_paint, "circle-radius", &JsValue::from_f64(7.5));
            set_js_property(&rider_paint, "circle-color", &JsValue::from_str("#2d6a4f"));
            set_js_property(
                &rider_paint,
                "circle-stroke-color",
                &JsValue::from_str("#ffffff"),
            );
            set_js_property(&rider_paint, "circle-stroke-width", &JsValue::from_f64(2.8));

            let rider_layer = Object::new();
            set_js_property(&rider_layer, "id", &JsValue::from_str("paincave-rider-dot"));
            set_js_property(&rider_layer, "type", &JsValue::from_str("circle"));
            set_js_property(&rider_layer, "source", &JsValue::from_str("paincave-rider"));
            set_js_property(&rider_layer, "paint", &rider_paint);
            let _ = call_map_method(&map_for_load, "addLayer", &[rider_layer.into()]);

            let hover_source = Object::new();
            set_js_property(&hover_source, "type", &JsValue::from_str("geojson"));
            set_js_property(
                &hover_source,
                "data",
                &build_rider_geojson(hover_pos.try_get_untracked().flatten()),
            );
            let _ = call_map_method(
                &map_for_load,
                "addSource",
                &[JsValue::from_str("paincave-hover"), hover_source.into()],
            );

            let hover_paint = Object::new();
            set_js_property(&hover_paint, "circle-radius", &JsValue::from_f64(7.5));
            set_js_property(&hover_paint, "circle-color", &JsValue::from_str("#d4502a"));
            set_js_property(
                &hover_paint,
                "circle-stroke-color",
                &JsValue::from_str("#ffffff"),
            );
            set_js_property(&hover_paint, "circle-stroke-width", &JsValue::from_f64(2.8));

            let hover_layer = Object::new();
            set_js_property(&hover_layer, "id", &JsValue::from_str("paincave-hover-dot"));
            set_js_property(&hover_layer, "type", &JsValue::from_str("circle"));
            set_js_property(&hover_layer, "source", &JsValue::from_str("paincave-hover"));
            set_js_property(&hover_layer, "paint", &hover_paint);
            let _ = call_map_method(&map_for_load, "addLayer", &[hover_layer.into()]);

            fit_map_to_points(&map_for_load, &active_points);
            let _ = call_map_method(&map_for_load, "resize", &[]);

            let _ = map_state.try_update_value(|st| {
                st.loaded = true;
            });
        });

        let _ = call_map_method(
            &map,
            "on",
            &[
                JsValue::from_str("load"),
                on_load.as_ref().unchecked_ref::<JsValue>().clone(),
            ],
        );

        if let Ok(navigation_constructor) =
            Reflect::get(&maplibre, &JsValue::from_str("NavigationControl"))
            && let Some(constructor) = navigation_constructor.dyn_ref::<Function>()
            && let Ok(control) = Reflect::construct(constructor, &Array::new())
        {
            let _ = call_map_method(
                &map,
                "addControl",
                &[control, JsValue::from_str("top-right")],
            );
        }

        let _ = map_state.try_update_value(|st| {
            st.loaded = false;
            st.last_points = route_points;
            st.pending_points = None;
            st.map = Some(map);
            st.on_load = Some(on_load);
        });
    });

    Effect::new(move |_| {
        let pos = rider_pos.get();
        let map_opt = map_state
            .try_with_value(|st| if st.loaded { st.map.clone() } else { None })
            .flatten();
        if let Some(map) = map_opt {
            update_point_source(&map, "paincave-rider", pos);
        }
    });

    Effect::new(move |_| {
        let pos = hover_pos.get();
        let map_opt = map_state
            .try_with_value(|st| if st.loaded { st.map.clone() } else { None })
            .flatten();
        if let Some(map) = map_opt {
            update_point_source(&map, "paincave-hover", pos);
        }
    });

    let has_points = Memo::new(move |_| points.get().len() >= 2);

    view! {
        <div class="pc-map-card">
            <div
                id=map_id
                class="pc-maplibre"
                style=move || {
                    if has_points.get() {
                        format!("height: {height:.0}px;")
                    } else {
                        "display: none;".to_owned()
                    }
                }
            ></div>
            <Show when=move || !has_points.get()>
                <p class="pc-muted" style="margin: 0.5rem;">
                    {move || tr(locale.get(), "map.no_location")}
                </p>
            </Show>
        </div>
    }
}
</file>

<file path="crates/paincave-web/src/components/route_elevation_map.rs">
//! Grade-colored SVG route elevation profile & synced 2D GPS map with interactive hover scrub & drag-range stats.

use leptos::prelude::*;
use paincave_core::protocol::RoutePoint;

use crate::chart_math::{
    build_route_svg_data, compute_route_range_stats, find_nearest_x_index, grade_color_hex,
};
use crate::components::analytics_charts::svg_pointer_x;
use crate::i18n::{Locale, tr};

#[component]
pub fn RouteElevationMap(
    #[prop(into)] points: Signal<Vec<RoutePoint>>,
    #[prop(into, default = Signal::derive(|| None))] rider_distance_m: Signal<Option<f64>>,
    #[prop(into, default = Signal::derive(|| None))] trim_range: Signal<Option<(usize, usize)>>,
    #[prop(default = None)] on_range_selected: Option<Callback<(usize, usize)>>,
    #[prop(default = None)] on_hover_point: Option<Callback<Option<(f64, f64)>>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let hover_idx = RwSignal::new(Option::<usize>::None);
    let pinned_idx = RwSignal::new(Option::<usize>::None);
    let drag_start = RwSignal::new(Option::<usize>::None);
    let drag_cur = RwSignal::new(Option::<usize>::None);
    let range_sel = RwSignal::new(Option::<(usize, usize)>::None);

    let active_idx = Signal::derive(move || hover_idx.get().or_else(|| pinned_idx.get()));
    let active_range = Signal::derive(move || {
        drag_start
            .get()
            .zip(drag_cur.get())
            .map(|(a, b)| (a.min(b), a.max(b)))
            .filter(|(a, b)| a != b)
            .or_else(|| range_sel.get())
    });

    if let Some(cb) = on_hover_point {
        Effect::new(move |_| {
            let pts = points.get();
            let valid_range = active_range.get().filter(|&(a, b)| a < b && b < pts.len());
            let pos = if valid_range.is_none() {
                active_idx.get().and_then(|idx| {
                    let pt = pts.get(idx)?;
                    (pt.lon_deg.is_finite()
                        && pt.lat_deg.is_finite()
                        && !(pt.lon_deg == 0.0 && pt.lat_deg == 0.0))
                        .then_some((pt.lon_deg, pt.lat_deg))
                })
            } else {
                None
            };
            cb.run(pos);
        });
    }

    let svg_data = Memo::new(move |_| {
        build_route_svg_data(
            &points.get(),
            rider_distance_m.get(),
            640.0,
            150.0,
            210.0,
            150.0,
        )
    });

    view! {
        <div
            class="pc-chart-wrap"
            tabindex="0"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    hover_idx.set(None);
                    pinned_idx.set(None);
                    drag_start.set(None);
                    drag_cur.set(None);
                    range_sel.set(None);
                }
            }
        >
            {move || {
                let loc = locale.get();
                let d = svg_data.get();
                if d.profile_strips.is_empty() {
                    return view! {
                        <p class="pc-muted" style="margin: 0.4rem;">{tr(loc, "chart.route_unavailable")}</p>
                    }.into_any();
                }
                let n_samples = d.samples.len();
                let xs: Vec<f64> = d.samples.iter().map(|s| s.prof_x).collect();
                let xs_down = xs.clone();
                let xs_move = xs.clone();
                let xs_up = xs;

                let trim_win = trim_range
                    .get()
                    .filter(|&(lo, hi)| lo < hi && hi < n_samples);
                let valid_range = active_range
                    .get()
                    .filter(|&(a, b)| a < b && b < n_samples);
                let range_stats = valid_range
                    .and_then(|(lo, hi)| compute_route_range_stats(&d.samples, lo, hi));
                let range_rect = valid_range.and_then(|(lo, hi)| {
                    let x0 = d.samples.get(lo)?.prof_x;
                    let x1 = d.samples.get(hi)?.prof_x;
                    Some((x0.min(x1), (x1 - x0).abs().max(2.0)))
                });
                let highlight_map_poly = valid_range
                    .or(trim_win)
                    .map(|(lo, hi)| {
                        d.samples[lo..=hi]
                            .iter()
                            .map(|s| format!("{:.1},{:.1}", s.map_x, s.map_y))
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();

                let hovered = if valid_range.is_none() {
                    active_idx.get().and_then(|i| d.samples.get(i).cloned())
                } else {
                    None
                };

                view! {
                    <>
                        <div class="pc-grid" style="grid-template-columns: 3fr 1fr; align-items: center;">
                            <div>
                                <div class="pc-between" style="font-size: 0.76rem; margin-bottom: 0.25rem;">
                                    <span class="pc-muted">{format!("{:.1} km", d.total_distance_m / 1000.0)}</span>
                                    <span class="pc-muted">{format!("{:.0} m – {:.0} m", d.min_elev_m, d.max_elev_m)}</span>
                                </div>
                                <svg
                                    viewBox="0 0 640 150"
                                    class="pc-svg-responsive"
                                    role="img"
                                    aria-label="Elevation profile"
                                    style="cursor: crosshair; user-select: none; -webkit-user-select: none;"
                                    on:mousedown=move |ev| {
                                        if ev.button() == 0 && let Some(px) = svg_pointer_x(&ev, 640.0) {
                                            let idx = find_nearest_x_index(&xs_down, px);
                                            drag_start.set(idx);
                                            drag_cur.set(idx);
                                        }
                                    }
                                    on:mousemove=move |ev| {
                                        if let Some(px) = svg_pointer_x(&ev, 640.0) {
                                            let idx = find_nearest_x_index(&xs_move, px);
                                            hover_idx.set(idx);
                                            if drag_start.get_untracked().is_some() {
                                                drag_cur.set(idx);
                                            }
                                        }
                                    }
                                    on:mouseup=move |ev| {
                                        if let Some(a) = drag_start.get_untracked() {
                                            let b = svg_pointer_x(&ev, 640.0)
                                                .and_then(|px| find_nearest_x_index(&xs_up, px))
                                                .or_else(|| drag_cur.get_untracked())
                                                .unwrap_or(a);
                                            drag_start.set(None);
                                            drag_cur.set(None);
                                            if a != b {
                                                pinned_idx.set(None);
                                                let bounds = (a.min(b), a.max(b));
                                                range_sel.set(Some(bounds));
                                                if let Some(cb) = on_range_selected {
                                                    cb.run(bounds);
                                                }
                                            } else {
                                                range_sel.set(None);
                                                pinned_idx.update(|cur| {
                                                    *cur = if *cur == Some(a) { None } else { Some(a) };
                                                });
                                            }
                                        }
                                    }
                                    on:mouseleave=move |_| {
                                        hover_idx.set(None);
                                        if let (Some(a), Some(b)) = (drag_start.get_untracked(), drag_cur.get_untracked()) {
                                            drag_start.set(None);
                                            drag_cur.set(None);
                                            if a != b {
                                                pinned_idx.set(None);
                                                let bounds = (a.min(b), a.max(b));
                                                range_sel.set(Some(bounds));
                                                if let Some(cb) = on_range_selected {
                                                    cb.run(bounds);
                                                }
                                            }
                                        }
                                    }
                                >
                                    {d.profile_strips.into_iter().enumerate().map(|(seg_idx, (poly, color))| {
                                        let in_trim = trim_win.is_none_or(|(lo, hi)| seg_idx >= lo && seg_idx < hi);
                                        let op = if in_trim { "0.78" } else { "0.18" };
                                        view! {
                                            <polygon points=poly fill=color fill-opacity=op />
                                        }
                                    }).collect_view()}
                                    {range_rect.map(|(rx, rw)| view! {
                                        <>
                                            <rect
                                                x=format!("{rx:.1}")
                                                y="8"
                                                width=format!("{rw:.1}")
                                                height="132"
                                                fill="rgba(45, 106, 79, 0.16)"
                                                stroke="rgba(45, 106, 79, 0.55)"
                                                stroke-width="1"
                                            />
                                            <line x1=format!("{rx:.1}") y1="8" x2=format!("{rx:.1}") y2="140" stroke="var(--pc-accent)" stroke-width="1.6" />
                                            <line x1=format!("{:.1}", rx + rw) y1="8" x2=format!("{:.1}", rx + rw) y2="140" stroke="var(--pc-accent)" stroke-width="1.6" />
                                        </>
                                    })}
                                    {d.rider_profile_pos.map(|(rx, ry)| view! {
                                        <circle
                                            cx=format!("{rx:.1}")
                                            cy=format!("{ry:.1}")
                                            r="5.5"
                                            fill="#ffffff"
                                            stroke="var(--pc-accent)"
                                            stroke-width="2.5"
                                        />
                                    })}
                                    {hovered.as_ref().map(|smp| view! {
                                        <>
                                            <line
                                                x1=format!("{:.1}", smp.prof_x)
                                                y1="8"
                                                x2=format!("{:.1}", smp.prof_x)
                                                y2="140"
                                                stroke="var(--pc-chart-cursor)"
                                                stroke-width="1.3"
                                                stroke-dasharray="3 2"
                                            />
                                            <circle
                                                cx=format!("{:.1}", smp.prof_x)
                                                cy=format!("{:.1}", smp.prof_y)
                                                r="4.5"
                                                fill="var(--pc-ochre)"
                                                stroke="#ffffff"
                                                stroke-width="1.8"
                                            />
                                        </>
                                    })}
                                </svg>
                            </div>
                            <div>
                                <svg viewBox="0 0 210 150" class="pc-svg-responsive" role="img" aria-label="GPS Route Map">
                                    <polyline
                                        points=d.gps_polyline
                                        fill="none"
                                        stroke="var(--pc-route-track)"
                                        stroke-width="2.2"
                                        stroke-opacity="0.55"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                    />
                                    {(!highlight_map_poly.is_empty()).then(|| view! {
                                        <polyline
                                            points=highlight_map_poly
                                            fill="none"
                                            stroke="var(--pc-accent)"
                                            stroke-width="3.2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                        />
                                    })}
                                    {d.rider_map_pos.map(|(mx, my)| view! {
                                        <circle
                                            cx=format!("{mx:.1}")
                                            cy=format!("{my:.1}")
                                            r="5.5"
                                            fill="var(--pc-accent)"
                                            stroke="#ffffff"
                                            stroke-width="2"
                                        />
                                    })}
                                    {hovered.as_ref().map(|smp| view! {
                                        <circle
                                            cx=format!("{:.1}", smp.map_x)
                                            cy=format!("{:.1}", smp.map_y)
                                            r="4.8"
                                            fill="var(--pc-ochre)"
                                            stroke="#ffffff"
                                            stroke-width="1.8"
                                        />
                                    })}
                                </svg>
                            </div>
                        </div>
                        <div class="pc-hover-bar">
                            {if let Some(st) = range_stats {
                                view! {
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <span class="pc-pill pc-pill-green">
                                            {format!("{:.2} – {:.2} km ({:.2} km)", st.start_dist_m / 1000.0, st.end_dist_m / 1000.0, st.dist_m / 1000.0)}
                                        </span>
                                        <span>{format!("+{:.0} m / -{:.0} m", st.ascent_m, st.descent_m)}</span>
                                        <span class="pc-pill">{format!("{:+.1}% {} · max {:.1}%", st.avg_grade_pct, tr(loc, "chart.avg_short"), st.max_grade_pct)}</span>
                                        <span class="pc-muted">{format!("{:.0}–{:.0} m ({:+.0} m)", st.min_elev_m, st.max_elev_m, st.net_elev_m)}</span>
                                    </div>
                                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| range_sel.set(None)>{tr(loc, "common.clear")}</button>
                                }.into_any()
                            } else {
                                match hovered {
                                    Some(smp) => {
                                        let g_color = grade_color_hex(smp.grade_pct);
                                        view! {
                                            <div class="pc-row">
                                                <strong>{format!("{:.2} km", smp.dist_m / 1000.0)}</strong>
                                                <span>{format!("{} {:.0} m", tr(loc, "chart.elev"), smp.elev_m)}</span>
                                                <span
                                                    class="pc-pill"
                                                    style=format!("border-color: {g_color}; color: {g_color};")
                                                >{format!("{:+.1}% {}", smp.grade_pct, tr(loc, "chart.grade"))}</span>
                                            </div>
                                            {pinned_idx.get().map(|_| view! {
                                                <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_idx.set(None)>{tr(loc, "chart.unpin")}</button>
                                            })}
                                        }.into_any()
                                    }
                                    None => view! {
                                        <span class="pc-muted">{tr(loc, "chart.route_hover_hint")}</span>
                                    }.into_any(),
                                }
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}
</file>

<file path="crates/paincave-web/src/components/trainer_menu.rs">
//! Top-bar Trainer navigation button with live bridge status dot and active ride pill.

use leptos::prelude::*;

use paincave_core::protocol::WorkoutExecutionState;

use crate::bridge_client::BridgeClientSnapshot;
use crate::i18n::{Locale, tr};
use crate::state_helpers::{AppRoute, format_duration_clock};

#[component]
pub fn TrainerMenu(
    locale: RwSignal<Locale>,
    route: RwSignal<AppRoute>,
    bridge: ReadSignal<BridgeClientSnapshot>,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class=move || {
                if route.get().is_trainer() {
                    "pc-nav-btn active pc-row"
                } else {
                    "pc-nav-btn pc-row"
                }
            }
            title=move || {
                let loc = locale.get();
                if bridge.get().connected {
                    tr(loc, "nav.bridge_connected")
                } else {
                    tr(loc, "nav.bridge_offline")
                }
            }
            on:click=move |_| on_navigate.run(AppRoute::TrainerRide)
        >
            <span class=move || {
                if bridge.get().connected {
                    "pc-dot pc-dot-online"
                } else {
                    "pc-dot pc-dot-offline"
                }
            }></span>
            <span>{move || tr(locale.get(), "nav.trainer_short")}</span>
            {move || {
                let snap = bridge.get();
                let tel = snap.telemetry?;
                match tel.state {
                    WorkoutExecutionState::Running
                    | WorkoutExecutionState::Paused
                    | WorkoutExecutionState::AutoPaused => {
                        let txt = if let Some(w) = tel.watts_3s.or(tel.watts) {
                            format!("{w} W")
                        } else {
                            format_duration_clock(tel.elapsed_s)
                        };
                        Some(view! {
                            <span class="pc-nav-live-badge">{txt}</span>
                        })
                    }
                    _ => None,
                }
            }}
        </button>
    }
}
</file>

<file path="crates/paincave-web/src/calendar_templates.rs">
//! Quick-start workout templates, Monday-aligned calendar helpers, and RPE labels.

use chrono::{Datelike, Duration, NaiveDate};
use paincave_core::workout::{
    AnyWorkoutSpec, AtomicStep, RampStep, RunAtomicStep, RunAtomicStepType, RunPaceZone,
    RunWorkoutCategory, RunWorkoutSpec, RunWorkoutStep, SteadyStep, StrengthBlock,
    StrengthBlockType, StrengthExercise, StrengthMovementPattern, StrengthReps,
    StrengthWorkoutCategory, StrengthWorkoutSpec, WorkoutCategory, WorkoutSpec, WorkoutStep,
};

use crate::i18n::Locale;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub name_fr: &'static str,
    pub sport: &'static str,
    pub subtitle: &'static str,
    pub subtitle_fr: &'static str,
    pub duration_s: u32,
    pub estimated_tss: u16,
}

impl CalendarTemplate {
    pub fn display_name(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::FrCa => self.name_fr,
            Locale::En => self.name,
        }
    }

    pub fn display_subtitle(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::FrCa => self.subtitle_fr,
            Locale::En => self.subtitle,
        }
    }
}

const TEMPLATES: [CalendarTemplate; 7] = [
    CalendarTemplate {
        id: "recovery_spin",
        name: "Recovery Spin 30m",
        name_fr: "Récupération active 30m",
        sport: "cycling",
        subtitle: "30m easy @ 55% FTP",
        subtitle_fr: "30m facile @ 55% FTP",
        duration_s: 1800,
        estimated_tss: 15,
    },
    CalendarTemplate {
        id: "endurance_z2",
        name: "Endurance Base 60m",
        name_fr: "Base d'endurance 60m",
        sport: "cycling",
        subtitle: "Z2 aerobic 68% FTP",
        subtitle_fr: "Aérobie Z2 68% FTP",
        duration_s: 3600,
        estimated_tss: 45,
    },
    CalendarTemplate {
        id: "sweet_spot",
        name: "Sweet Spot 3x8m",
        name_fr: "Sweet Spot 3x8m",
        sport: "cycling",
        subtitle: "3 × 8m @ 90% FTP",
        subtitle_fr: "3 × 8m @ 90% FTP",
        duration_s: 3000,
        estimated_tss: 62,
    },
    CalendarTemplate {
        id: "threshold_2x12",
        name: "Threshold 2x12m",
        name_fr: "Seuil 2x12m",
        sport: "cycling",
        subtitle: "2 × 12m @ 100% FTP",
        subtitle_fr: "2 × 12m @ 100% FTP",
        duration_s: 3000,
        estimated_tss: 72,
    },
    CalendarTemplate {
        id: "vo2max_4x3",
        name: "VO2max 4x3m",
        name_fr: "VO2max 4x3m",
        sport: "cycling",
        subtitle: "4 × 3m @ 115% FTP",
        subtitle_fr: "4 × 3m @ 115% FTP",
        duration_s: 2400,
        estimated_tss: 64,
    },
    CalendarTemplate {
        id: "easy_run_35",
        name: "Easy Aerobic Run 35m",
        name_fr: "Course aérobie facile 35m",
        sport: "running",
        subtitle: "5m WU + 25m Z2 + 5m CD",
        subtitle_fr: "5m échauff. + 25m Z2 + 5m retour",
        duration_s: 2100,
        estimated_tss: 36,
    },
    CalendarTemplate {
        id: "strength_core",
        name: "Cyclist Strength & Core 30m",
        name_fr: "Force & gainage cycliste 30m",
        sport: "strength",
        subtitle: "Squat · RDL · Plank (3×)",
        subtitle_fr: "Squat · Soulevé · Planche (3×)",
        duration_s: 1800,
        estimated_tss: 28,
    },
];

pub fn quick_templates() -> &'static [CalendarTemplate] {
    &TEMPLATES
}

fn cycling_warmup(duration_s: u32, end_ftp: f64) -> WorkoutStep {
    WorkoutStep::Atomic(AtomicStep::Ramp(RampStep {
        duration_s,
        start_ftp: Some(0.50),
        end_ftp: Some(end_ftp),
        start_watts: None,
        end_watts: None,
        cadence_rpm: Some(88),
        label: Some("Warmup".to_owned()),
        text_cue: None,
    }))
}

fn cycling_cooldown(duration_s: u32, start_ftp: f64) -> WorkoutStep {
    WorkoutStep::Atomic(AtomicStep::Ramp(RampStep {
        duration_s,
        start_ftp: Some(start_ftp),
        end_ftp: Some(0.48),
        start_watts: None,
        end_watts: None,
        cadence_rpm: Some(85),
        label: Some("Cooldown".to_owned()),
        text_cue: None,
    }))
}

fn steady(duration_s: u32, ftp_frac: f64, cadence: u16, label: &str) -> AtomicStep {
    AtomicStep::Steady(SteadyStep {
        duration_s,
        target_ftp: Some(ftp_frac),
        target_watts: None,
        cadence_rpm: Some(cadence),
        label: Some(label.to_owned()),
        text_cue: None,
    })
}

pub fn build_template_spec(id: &str) -> Option<AnyWorkoutSpec> {
    match id {
        "recovery_spin" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Recovery Spin 30m".to_owned(),
            description: "Light active recovery spin".to_owned(),
            category: WorkoutCategory::Recovery,
            steps: vec![WorkoutStep::Atomic(steady(1800, 0.55, 86, "Easy Spin"))],
        })),
        "endurance_z2" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Endurance Base 60m".to_owned(),
            description: "Steady Zone 2 aerobic ride".to_owned(),
            category: WorkoutCategory::Endurance,
            steps: vec![
                cycling_warmup(480, 0.65),
                WorkoutStep::Atomic(steady(2760, 0.68, 90, "Z2 Endurance")),
                cycling_cooldown(360, 0.65),
            ],
        })),
        "sweet_spot" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Sweet Spot 3x8m".to_owned(),
            description: "3x8m Sweet Spot @ 90% FTP".to_owned(),
            category: WorkoutCategory::SweetSpot,
            steps: vec![
                cycling_warmup(480, 0.70),
                WorkoutStep::repeat(
                    Some("Sweet Spot Set".to_owned()),
                    3,
                    vec![
                        steady(480, 0.90, 92, "Sweet Spot"),
                        steady(240, 0.55, 85, "Recovery"),
                    ],
                ),
                cycling_cooldown(360, 0.60),
            ],
        })),
        "threshold_2x12" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Threshold 2x12m".to_owned(),
            description: "2x12m FTP Threshold blocks".to_owned(),
            category: WorkoutCategory::Threshold,
            steps: vec![
                cycling_warmup(600, 0.75),
                WorkoutStep::repeat(
                    Some("Threshold Set".to_owned()),
                    2,
                    vec![
                        steady(720, 1.00, 94, "Threshold"),
                        steady(300, 0.55, 85, "Recovery"),
                    ],
                ),
                cycling_cooldown(360, 0.60),
            ],
        })),
        "vo2max_4x3" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "VO2max 4x3m".to_owned(),
            description: "4x3m VO2max @ 115% FTP".to_owned(),
            category: WorkoutCategory::Vo2max,
            steps: vec![
                cycling_warmup(600, 0.75),
                WorkoutStep::repeat(
                    Some("VO2max Set".to_owned()),
                    4,
                    vec![
                        steady(180, 1.15, 98, "VO2max"),
                        steady(180, 0.50, 84, "Recovery"),
                    ],
                ),
                cycling_cooldown(360, 0.60),
            ],
        })),
        "easy_run_35" => Some(AnyWorkoutSpec::Running(RunWorkoutSpec {
            schema_version: 1,
            sport: "running".to_owned(),
            name: "Easy Aerobic Run 35m".to_owned(),
            description: "Easy aerobic run with warmup and cooldown".to_owned(),
            category: RunWorkoutCategory::Easy,
            steps: vec![
                RunWorkoutStep::Atomic(RunAtomicStep {
                    step_type: RunAtomicStepType::Warmup,
                    duration_s: Some(300),
                    distance_m: None,
                    pace_zone: Some(RunPaceZone::Recovery),
                    pace_range_s_per_km: None,
                    hr_zone: None,
                    hr_range_bpm: None,
                    rpe: None,
                    open_target: None,
                    label: Some("Easy Warmup".to_owned()),
                    text_cue: None,
                }),
                RunWorkoutStep::Atomic(RunAtomicStep {
                    step_type: RunAtomicStepType::Steady,
                    duration_s: Some(1500),
                    distance_m: None,
                    pace_zone: Some(RunPaceZone::Easy),
                    pace_range_s_per_km: None,
                    hr_zone: None,
                    hr_range_bpm: None,
                    rpe: None,
                    open_target: None,
                    label: Some("Aerobic Base".to_owned()),
                    text_cue: None,
                }),
                RunWorkoutStep::Atomic(RunAtomicStep {
                    step_type: RunAtomicStepType::Cooldown,
                    duration_s: Some(300),
                    distance_m: None,
                    pace_zone: Some(RunPaceZone::Recovery),
                    pace_range_s_per_km: None,
                    hr_zone: None,
                    hr_range_bpm: None,
                    rpe: None,
                    open_target: None,
                    label: Some("Easy Cooldown".to_owned()),
                    text_cue: None,
                }),
            ],
        })),
        "strength_core" => Some(AnyWorkoutSpec::Strength(StrengthWorkoutSpec {
            schema_version: 1,
            sport: "strength".to_owned(),
            name: "Cyclist Strength & Core 30m".to_owned(),
            description: "Functional cycling strength & trunk stability".to_owned(),
            category: StrengthWorkoutCategory::CoreStability,
            estimated_duration_min: Some(30),
            blocks: vec![
                StrengthBlock {
                    label: "Warmup & Mobility".to_owned(),
                    block_type: StrengthBlockType::Warmup,
                    exercises: vec![StrengthExercise {
                        name: "World's Greatest Stretch".to_owned(),
                        movement_pattern: StrengthMovementPattern::Mobility,
                        sets: 2,
                        reps: StrengthReps::Int(6),
                        target_rpe_or_rir: Some("RPE 5".to_owned()),
                        load_notes: Some("Bodyweight".to_owned()),
                        rest_s: 30,
                        tempo: None,
                        notes: None,
                    }],
                },
                StrengthBlock {
                    label: "Strength & Core".to_owned(),
                    block_type: StrengthBlockType::Main,
                    exercises: vec![
                        StrengthExercise {
                            name: "Goblet Squat".to_owned(),
                            movement_pattern: StrengthMovementPattern::Squat,
                            sets: 3,
                            reps: StrengthReps::Int(10),
                            target_rpe_or_rir: Some("RPE 7".to_owned()),
                            load_notes: None,
                            rest_s: 90,
                            tempo: None,
                            notes: None,
                        },
                        StrengthExercise {
                            name: "Romanian Deadlift".to_owned(),
                            movement_pattern: StrengthMovementPattern::Hinge,
                            sets: 3,
                            reps: StrengthReps::Int(10),
                            target_rpe_or_rir: Some("RPE 7".to_owned()),
                            load_notes: None,
                            rest_s: 90,
                            tempo: None,
                            notes: None,
                        },
                        StrengthExercise {
                            name: "Front Plank".to_owned(),
                            movement_pattern: StrengthMovementPattern::Core,
                            sets: 3,
                            reps: StrengthReps::Text("45s".to_owned()),
                            target_rpe_or_rir: Some("RPE 7".to_owned()),
                            load_notes: Some("Bodyweight".to_owned()),
                            rest_s: 45,
                            tempo: None,
                            notes: None,
                        },
                    ],
                },
            ],
        })),
        _ => None,
    }
}

/// Return Monday of the week containing `date`.
pub fn monday_of_week(date: NaiveDate) -> NaiveDate {
    date - Duration::days(i64::from(date.weekday().num_days_from_monday()))
}

/// Localized 7-column weekday header labels starting on Monday.
pub fn weekday_headers(locale: Locale) -> [&'static str; 7] {
    match locale {
        Locale::FrCa => ["Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim"],
        Locale::En => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    }
}

/// Compact day badge for calendar cells so labels never clip in 7-column layout.
pub fn format_calendar_day_badge(day: NaiveDate, show_month: bool, locale: Locale) -> String {
    let month_idx = day.month0() as usize;
    let fr_months = [
        "jan.", "févr.", "mars", "avr.", "mai", "juin", "juill.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    let en_months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    if show_month || day.day() == 1 {
        match locale {
            Locale::FrCa => {
                let m = fr_months.get(month_idx).copied().unwrap_or("");
                format!("{} {m}", day.day())
            }
            Locale::En => {
                let m = en_months.get(month_idx).copied().unwrap_or("");
                format!("{m} {}", day.day())
            }
        }
    } else {
        day.day().to_string()
    }
}

/// Localized qualitative effort label for RPE 1..=10.
pub fn rpe_descriptor(rpe: u8, locale: Locale) -> &'static str {
    let pair = match rpe {
        0 => return "",
        1..=2 => ("Très facile", "Very Easy"),
        3..=4 => ("Facile / Endurance", "Easy / Aerobic"),
        5..=6 => ("Modéré / Tempo", "Moderate / Tempo"),
        7..=8 => ("Soutenu / Seuil", "Hard / Threshold"),
        9..=10 => ("Maximal", "Max Effort"),
        _ => ("", ""),
    };
    match locale {
        Locale::FrCa => pair.0,
        Locale::En => pair.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paincave_core::workout::{
        MultiSportGuardrailContext, flatten_workout, validate_any_workout_guardrails,
    };

    #[test]
    fn all_quick_templates_pass_guardrails_and_flatten() {
        let ctx = MultiSportGuardrailContext {
            ftp_watts: 250,
            ..Default::default()
        };
        for tpl in quick_templates() {
            let Some(spec) = build_template_spec(tpl.id) else {
                panic!("missing template {}", tpl.id);
            };
            let guard = validate_any_workout_guardrails(&spec, &ctx);
            assert!(
                guard.valid && guard.errors.is_empty(),
                "template {} failed guardrails: {:?}",
                tpl.id,
                guard.errors
            );
            if let AnyWorkoutSpec::Cycling(ref c) = spec {
                let Ok(flat) = flatten_workout(c, 250) else {
                    panic!("cycling template {} failed flatten", tpl.id);
                };
                assert!(!flat.is_empty());
            }
        }
        assert!(build_template_spec("nonexistent").is_none());
    }

    #[test]
    fn calendar_helpers_and_rpe_descriptors_work() {
        let Some(wed) = NaiveDate::from_ymd_opt(2026, 12, 2) else {
            panic!("valid date");
        };
        let mon = monday_of_week(wed);
        let Some(expected_mon) = NaiveDate::from_ymd_opt(2026, 11, 30) else {
            panic!("valid monday");
        };
        assert_eq!(mon, expected_mon);
        assert_eq!(format_calendar_day_badge(wed, true, Locale::En), "Dec 2");
        assert_eq!(format_calendar_day_badge(wed, false, Locale::En), "2");
        let Some(dec1) = NaiveDate::from_ymd_opt(2026, 12, 1) else {
            panic!("valid dec 1");
        };
        assert_eq!(
            format_calendar_day_badge(dec1, false, Locale::FrCa),
            "1 déc."
        );
        assert_eq!(rpe_descriptor(7, Locale::En), "Hard / Threshold");
        assert_eq!(rpe_descriptor(3, Locale::FrCa), "Facile / Endurance");
    }
}
</file>

<file path="crates/paincave-web/src/lib.rs">
//! PainCave Pure-Rust Leptos CSR frontend library.

pub const APP_NAME: &str = "PainCave";

pub mod api;
pub mod audio_cues;
pub mod auto_update;
pub mod bridge_client;
pub mod calendar_templates;
pub mod chart_math;
pub mod components;
pub mod i18n;
pub mod pages;
pub mod state_helpers;
pub mod workout_filters;

#[cfg(target_arch = "wasm32")]
pub mod app;

#[cfg(not(target_arch = "wasm32"))]
pub mod app {}

#[cfg(test)]
mod tests {
    use super::APP_NAME;

    #[test]
    fn app_name_is_paincave() {
        assert_eq!(APP_NAME, "PainCave");
    }
}
</file>

<file path="crates/paincave-web/src/components/finish_ride_modal.rs">
//! Live Finish, Review & Upload modal: inspect metrics before saving, keep ride live on dismiss.

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use paincave_core::protocol::{
    BridgeCommand, RideUploadSummary, UploadStatus, WorkoutExecutionState,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::bridge_client::wasm::BridgeHandle;
use crate::calendar_templates::rpe_descriptor;
use crate::chart_math::{build_power_zone_bars, format_mmp_duration};
use crate::components::live_workout_chart::LiveWorkoutChart;
use crate::components::maplibre_map::MapLibreMap;
use crate::i18n::{Locale, tr, tr_status};
use crate::state_helpers::format_duration_clock;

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

async fn sleep_ms_local(ms: i32) {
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
                sleep_ms_local(4000).await;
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
            sleep_ms_local(15000).await;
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
        bridge.send(BridgeCommand::StopAndSave {
            name: (!clean_name.is_empty()).then_some(clean_name),
            rpe: rpe.get_untracked(),
            feel: None,
            notes: None,
            upload_strava,
        });
    };

    let on_continue = move |_| {
        let st = bridge.snapshot.get_untracked().telemetry.map(|t| t.state);
        match st {
            Some(WorkoutExecutionState::Completed) => {
                bridge.send(BridgeCommand::ExtendStep { seconds: 300 });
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
                        aria-label="Close"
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
                            UploadStatus::Queued | UploadStatus::Failed => view! {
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
                                                phase.set(FinishPhase::Saving);
                                                bridge.send(BridgeCommand::RetryUploads);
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
                            }.into_any(),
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
                                        >{move || tr(locale.get(), "finish.continue_btn")}</button>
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
</file>

<file path="crates/paincave-web/src/components/mod.rs">
//! Shared Leptos UI components for PainCave.

#[cfg(target_arch = "wasm32")]
pub mod activity_detail_modal;
#[cfg(target_arch = "wasm32")]
pub mod analytics_charts;
#[cfg(target_arch = "wasm32")]
pub mod auth_screen;
#[cfg(target_arch = "wasm32")]
pub mod finish_ride_modal;
#[cfg(target_arch = "wasm32")]
pub mod live_workout_chart;
#[cfg(target_arch = "wasm32")]
pub mod maplibre_map;
#[cfg(target_arch = "wasm32")]
pub mod post_ride_modal;
#[cfg(target_arch = "wasm32")]
pub mod route_elevation_map;
#[cfg(target_arch = "wasm32")]
pub mod trainer_menu;
</file>

<file path="crates/paincave-web/src/chart_math.rs">
//! Pure-Rust geometry, color mapping, and SVG path builders for all PainCave charts.

use paincave_core::protocol::{
    FlattenedStep, HrZoneSeconds, OPEN_ENDED_STEP_DURATION_S, PowerZoneSeconds, RoutePoint,
    WorkoutStepMode,
};
use paincave_core::routes::haversine_meters;
use serde::Deserialize;

use crate::api::RideTimeseriesPoint;
use crate::i18n::{Locale, tr};

/// Power zone color and label derived from watts / FTP ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneStyle {
    pub zone_label: &'static str,
    pub fill_hex: &'static str,
}

/// Classify an intensity ratio into Z1..Z7 colors matching PainCave's refined palette.
pub fn classify_power_zone(ftp_ratio: f64, mode: WorkoutStepMode) -> ZoneStyle {
    if mode != WorkoutStepMode::Erg {
        return ZoneStyle {
            zone_label: if mode == WorkoutStepMode::Slope {
                "Slope"
            } else {
                "Free"
            },
            fill_hex: "#6e4499",
        };
    }
    if ftp_ratio < 0.55 {
        ZoneStyle {
            zone_label: "Z1",
            fill_hex: "#8b857a",
        }
    } else if ftp_ratio <= 0.75 {
        ZoneStyle {
            zone_label: "Z2",
            fill_hex: "#2e7d9b",
        }
    } else if ftp_ratio <= 0.90 {
        ZoneStyle {
            zone_label: "Z3",
            fill_hex: "#2d8a5e",
        }
    } else if ftp_ratio <= 1.05 {
        ZoneStyle {
            zone_label: "Z4",
            fill_hex: "#c9820a",
        }
    } else if ftp_ratio <= 1.20 {
        ZoneStyle {
            zone_label: "Z5",
            fill_hex: "#d4502a",
        }
    } else if ftp_ratio <= 1.50 {
        ZoneStyle {
            zone_label: "Z6",
            fill_hex: "#b83232",
        }
    } else {
        ZoneStyle {
            zone_label: "Z7",
            fill_hex: "#6e4499",
        }
    }
}

/// Positioned `<polygon>` geometry for one flattened workout step inside an SVG viewBox.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkoutStepPolygon {
    pub step_index: usize,
    pub label: String,
    pub start_s: u32,
    pub end_s: u32,
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub points_attr: String,
    pub top_line_attr: String,
    pub fill_hex: &'static str,
    pub zone_label: &'static str,
    pub watts_start: Option<u16>,
    pub watts_end: Option<u16>,
    pub ftp_pct: Option<u32>,
    pub grade_pct: Option<f64>,
    pub cadence_rpm: Option<u16>,
    pub text_cue: Option<String>,
    pub mode_label: &'static str,
}

/// Shared max-wattage scale used by `LiveWorkoutChart` and `build_workout_profile_polygons`.
pub fn workout_profile_max_watts(steps: &[FlattenedStep], ftp_watts: u16) -> f64 {
    let ftp_f = f64::from(ftp_watts.max(50));
    steps
        .iter()
        .filter_map(|s| s.watts_start.max(s.watts_end))
        .map(f64::from)
        .fold(ftp_f * 1.15, f64::max)
        .max(100.0)
}

/// Y coordinate of the 100% FTP horizontal reference line inside `LiveWorkoutChart`.
pub fn workout_profile_ftp_y(steps: &[FlattenedStep], ftp_watts: u16, height: f64) -> f64 {
    let ftp_f = f64::from(ftp_watts.max(50));
    let max_watts = workout_profile_max_watts(steps, ftp_watts);
    height - (ftp_f / max_watts) * (height - 16.0) - 6.0
}

/// Build SVG polygons (`800 × height`) for structured workout visualization & hover inspection.
pub fn build_workout_profile_polygons(
    steps: &[FlattenedStep],
    ftp_watts: u16,
    height: f64,
) -> (f64, Vec<WorkoutStepPolygon>) {
    let finite_steps: Vec<&FlattenedStep> = steps
        .iter()
        .filter(|s| s.duration_s != OPEN_ENDED_STEP_DURATION_S && s.duration_s > 0)
        .collect();
    if finite_steps.is_empty() {
        return (0.0, Vec::new());
    }
    let width = 800.0_f64;
    let total_s: u32 = finite_steps
        .iter()
        .fold(0_u32, |acc, s| acc.saturating_add(s.duration_s))
        .max(1);
    let ftp_f = f64::from(ftp_watts.max(50));
    let max_watts = workout_profile_max_watts(steps, ftp_watts);
    let base_y = height - 6.0;

    let mut out = Vec::with_capacity(finite_steps.len());
    for step in finite_steps {
        let x0 = (f64::from(step.start_offset_s) / f64::from(total_s)) * width;
        let x1 = (f64::from(step.start_offset_s.saturating_add(step.duration_s))
            / f64::from(total_s))
            * width;
        let w0 = step.watts_start.map(f64::from).unwrap_or(ftp_f * 0.65);
        let w1 = step.watts_end.map(f64::from).unwrap_or(w0);
        let avg_ratio = ((w0 + w1) * 0.5) / ftp_f;
        let y0 = height - (w0 / max_watts) * (height - 16.0) - 6.0;
        let y1 = height - (w1 / max_watts) * (height - 16.0) - 6.0;
        let style = classify_power_zone(avg_ratio, step.mode);
        let points_attr =
            format!("{x0:.1},{base_y:.1} {x0:.1},{y0:.1} {x1:.1},{y1:.1} {x1:.1},{base_y:.1}");
        let top_line_attr = format!("M{x0:.1},{y0:.1} L{x1:.1},{y1:.1}");
        let mode_label = match step.mode {
            WorkoutStepMode::Erg => "ERG",
            WorkoutStepMode::Slope => "Slope",
            WorkoutStepMode::Resistance => "Resistance",
        };
        let ftp_pct = if step.mode == WorkoutStepMode::Erg {
            Some((avg_ratio * 100.0).round() as u32)
        } else {
            None
        };

        out.push(WorkoutStepPolygon {
            step_index: step.step_index,
            label: step.label.clone(),
            start_s: step.start_offset_s,
            end_s: step.start_offset_s.saturating_add(step.duration_s),
            x0,
            x1,
            y0,
            y1,
            points_attr,
            top_line_attr,
            fill_hex: style.fill_hex,
            zone_label: style.zone_label,
            watts_start: step.watts_start,
            watts_end: step.watts_end,
            ftp_pct,
            grade_pct: step.grade_pct,
            cadence_rpm: step.cadence_rpm,
            text_cue: step.text_cue.clone(),
            mode_label,
        });
    }

    (f64::from(total_s), out)
}

/// Input PMC data point deserialized from `/api/fitness/overview`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PmcInputPoint {
    pub day: String,
    pub total_tss: f64,
    pub ctl: f64,
    pub atl: f64,
    pub tsb: f64,
}

/// SVG polyline paths for PMC (`CTL`, `ATL`, `TSB`) + zero baseline Y.
#[derive(Debug, Clone, PartialEq)]
pub struct PmcSvgGeometry {
    pub ctl_path: String,
    pub atl_path: String,
    pub tsb_path: String,
    pub zero_y: f64,
    pub max_val: f64,
    pub span: f64,
    pub coords: Vec<(f64, String, f64, f64, f64)>,
}

/// Build SVG paths inside `760 × 210` bounds.
pub fn build_pmc_svg(points: &[PmcInputPoint]) -> PmcSvgGeometry {
    let w = 760.0_f64;
    let h = 210.0_f64;
    let pad_l = 36.0;
    let pad_r = 12.0;
    let pad_t = 14.0;
    let pad_b = 20.0;
    let plot_w = w - pad_l - pad_r;
    let plot_h = h - pad_t - pad_b;

    let mut min_v = 0.0_f64;
    let mut max_v = 20.0_f64;
    for p in points {
        min_v = min_v.min(p.tsb).min(p.ctl).min(p.atl);
        max_v = max_v.max(p.ctl).max(p.atl).max(p.tsb);
    }
    let span = (max_v - min_v).max(10.0);
    let y_of = |v: f64| -> f64 { pad_t + ((max_v - v) / span) * plot_h };
    let zero_y = y_of(0.0);

    let mut ctl_path = String::new();
    let mut atl_path = String::new();
    let mut tsb_path = String::new();
    let mut coords = Vec::with_capacity(points.len());
    let n = points.len().max(1);

    for (i, p) in points.iter().enumerate() {
        let x = if n == 1 {
            pad_l + plot_w * 0.5
        } else {
            pad_l + (i as f64 / (n - 1) as f64) * plot_w
        };
        let prefix = if i == 0 { "M" } else { "L" };
        ctl_path.push_str(&format!("{prefix}{x:.1},{:.1} ", y_of(p.ctl)));
        atl_path.push_str(&format!("{prefix}{x:.1},{:.1} ", y_of(p.atl)));
        tsb_path.push_str(&format!("{prefix}{x:.1},{:.1} ", y_of(p.tsb)));
        coords.push((x, p.day.clone(), p.ctl, p.atl, p.tsb));
    }

    PmcSvgGeometry {
        ctl_path,
        atl_path,
        tsb_path,
        zero_y,
        max_val: max_v,
        span,
        coords,
    }
}

/// MMP curve input point (`duration_s`, `watts`, `w_per_kg`).
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct MmpInputPoint {
    pub duration_s: u32,
    pub watts: u16,
    pub w_per_kg: Option<f64>,
}

/// Log-X SVG polyline path for MMP curve inside `560 × 200`.
pub fn build_mmp_svg_path(
    points: &[MmpInputPoint],
    max_watts: f64,
) -> Vec<(f64, f64, MmpInputPoint)> {
    let w = 560.0_f64;
    let h = 200.0_f64;
    let pad_l = 38.0;
    let pad_r = 16.0;
    let pad_t = 14.0;
    let pad_b = 22.0;
    let min_log = 5.0_f64.ln();
    let max_log = 3600.0_f64.ln();
    let y_max = max_watts.max(100.0);

    points
        .iter()
        .map(|p| {
            let lx = (f64::from(p.duration_s.max(5)).ln() - min_log) / (max_log - min_log);
            let x = pad_l + lx.clamp(0.0, 1.0) * (w - pad_l - pad_r);
            let y =
                pad_t + (1.0 - (f64::from(p.watts) / y_max).clamp(0.0, 1.0)) * (h - pad_t - pad_b);
            (x, y, p.clone())
        })
        .collect()
}

/// Color tier for road grade % in Route Elevation SVG.
pub fn grade_color_hex(grade_pct: f64) -> &'static str {
    if grade_pct < -2.0 {
        "#2c6478"
    } else if grade_pct < 2.0 {
        "#387556"
    } else if grade_pct < 5.0 {
        "#8f5f14"
    } else if grade_pct < 8.0 {
        "#b3542d"
    } else {
        "#a63d3d"
    }
}

/// Sample along a route connecting cumulative distance, elevation, grade, profile SVG, and 2D GPS coords.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteProfileSample {
    pub dist_m: f64,
    pub elev_m: f64,
    pub grade_pct: f64,
    pub prof_x: f64,
    pub prof_y: f64,
    pub map_x: f64,
    pub map_y: f64,
}

/// Precomputed route elevation & GPS map SVG primitives (`640×150` profile + `210×150` GPS).
#[derive(Debug, Clone, PartialEq)]
pub struct RouteSvgData {
    pub profile_strips: Vec<(String, &'static str)>,
    pub gps_polyline: String,
    pub total_distance_m: f64,
    pub min_elev_m: f64,
    pub max_elev_m: f64,
    pub rider_profile_pos: Option<(f64, f64)>,
    pub rider_map_pos: Option<(f64, f64)>,
    pub samples: Vec<RouteProfileSample>,
}

/// Project `RoutePoint` slices into elevation polygon strips and equirectangular GPS trace.
pub fn build_route_svg_data(
    points: &[RoutePoint],
    rider_distance_m: Option<f64>,
    prof_w: f64,
    prof_h: f64,
    map_w: f64,
    map_h: f64,
) -> RouteSvgData {
    if points.len() < 2 {
        return RouteSvgData {
            profile_strips: Vec::new(),
            gps_polyline: String::new(),
            total_distance_m: 0.0,
            min_elev_m: 0.0,
            max_elev_m: 0.0,
            rider_profile_pos: None,
            rider_map_pos: None,
            samples: Vec::new(),
        };
    }

    let mut cum_dist = vec![0.0_f64; points.len()];
    for i in 1..points.len() {
        cum_dist[i] = cum_dist[i - 1] + haversine_meters(&points[i - 1], &points[i]);
    }
    let total_dist = cum_dist[points.len() - 1].max(1.0);
    let min_e = points
        .iter()
        .map(|p| p.elevation_m)
        .fold(f64::INFINITY, f64::min);
    let max_e = points
        .iter()
        .map(|p| p.elevation_m)
        .fold(f64::NEG_INFINITY, f64::max);
    let e_span = (max_e - min_e).max(20.0);

    let px_x = |d: f64| -> f64 { (d / total_dist) * (prof_w - 20.0) + 10.0 };
    let px_y = |e: f64| -> f64 { prof_h - 14.0 - ((e - min_e) / e_span) * (prof_h - 28.0) };

    // Equirectangular GPS trace projection
    let mean_lat = points.iter().map(|p| p.lat_deg).sum::<f64>() / (points.len() as f64);
    let cos_lat = mean_lat.to_radians().cos().abs().max(0.1);
    let min_lon = points
        .iter()
        .map(|p| p.lon_deg)
        .fold(f64::INFINITY, f64::min);
    let max_lon = points
        .iter()
        .map(|p| p.lon_deg)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_lat = points
        .iter()
        .map(|p| p.lat_deg)
        .fold(f64::INFINITY, f64::min);
    let max_lat = points
        .iter()
        .map(|p| p.lat_deg)
        .fold(f64::NEG_INFINITY, f64::max);
    let span_x = ((max_lon - min_lon) * cos_lat).max(1e-5);
    let span_y = (max_lat - min_lat).max(1e-5);
    let scale = ((map_w - 20.0) / span_x).min((map_h - 20.0) / span_y);
    let off_x = (map_w - span_x * scale) * 0.5;
    let off_y = (map_h - span_y * scale) * 0.5;

    let map_xy = |lat: f64, lon: f64| -> (f64, f64) {
        let x = off_x + (lon - min_lon) * cos_lat * scale;
        let y = map_h - (off_y + (lat - min_lat) * scale);
        (x, y)
    };

    let mut strips = Vec::with_capacity(points.len() - 1);
    let mut samples = Vec::with_capacity(points.len());
    for i in 0..points.len() {
        let grade = if i == 0 {
            let seg_d = (cum_dist[1] - cum_dist[0]).max(1.0);
            ((points[1].elevation_m - points[0].elevation_m) / seg_d) * 100.0
        } else {
            let seg_d = (cum_dist[i] - cum_dist[i - 1]).max(1.0);
            ((points[i].elevation_m - points[i - 1].elevation_m) / seg_d) * 100.0
        };
        let (mx, my) = map_xy(points[i].lat_deg, points[i].lon_deg);
        samples.push(RouteProfileSample {
            dist_m: cum_dist[i],
            elev_m: points[i].elevation_m,
            grade_pct: grade,
            prof_x: px_x(cum_dist[i]),
            prof_y: px_y(points[i].elevation_m),
            map_x: mx,
            map_y: my,
        });
        if i > 0 {
            let x0 = px_x(cum_dist[i - 1]);
            let x1 = px_x(cum_dist[i]);
            let y0 = px_y(points[i - 1].elevation_m);
            let y1 = px_y(points[i].elevation_m);
            let base = prof_h - 10.0;
            let poly =
                format!("{x0:.1},{base:.1} {x0:.1},{y0:.1} {x1:.1},{y1:.1} {x1:.1},{base:.1}");
            strips.push((poly, grade_color_hex(grade)));
        }
    }

    let gps_polyline = points
        .iter()
        .map(|p| {
            let (x, y) = map_xy(p.lat_deg, p.lon_deg);
            format!("{x:.1},{y:.1}")
        })
        .collect::<Vec<String>>()
        .join(" ");

    let (rider_profile_pos, rider_map_pos) = if let Some(rd) = rider_distance_m {
        let target = rd.rem_euclid(total_dist);
        let idx = cum_dist
            .partition_point(|&d| d < target)
            .min(points.len() - 1)
            .max(1);
        let seg_start = cum_dist[idx - 1];
        let seg_len = (cum_dist[idx] - seg_start).max(1e-6);
        let t = ((target - seg_start) / seg_len).clamp(0.0, 1.0);
        let elev = points[idx - 1].elevation_m
            + (points[idx].elevation_m - points[idx - 1].elevation_m) * t;
        let lat = points[idx - 1].lat_deg + (points[idx].lat_deg - points[idx - 1].lat_deg) * t;
        let lon = points[idx - 1].lon_deg + (points[idx].lon_deg - points[idx - 1].lon_deg) * t;
        (Some((px_x(target), px_y(elev))), Some(map_xy(lat, lon)))
    } else {
        (None, None)
    };

    RouteSvgData {
        profile_strips: strips,
        gps_polyline,
        total_distance_m: total_dist,
        min_elev_m: min_e,
        max_elev_m: max_e,
        rider_profile_pos,
        rider_map_pos,
        samples,
    }
}

/// Format an MMP duration bucket like `5s`, `1m`, `20m`, or `60m`.
pub fn format_mmp_duration(secs: u32) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else {
        let mins = secs / 60;
        let rem = secs % 60;
        if rem == 0 {
            format!("{mins}m")
        } else {
            format!("{mins}m{rem}s")
        }
    }
}

/// Find the index in an arbitrary slice of SVG X coordinates closest to `target_x`.
pub fn find_nearest_x_index(xs: &[f64], target_x: f64) -> Option<usize> {
    if xs.is_empty() || !target_x.is_finite() {
        return None;
    }
    let mut best_idx = 0_usize;
    let mut best_dist = f64::INFINITY;
    for (idx, &x) in xs.iter().enumerate() {
        let dist = (x - target_x).abs();
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx;
        }
    }
    Some(best_idx)
}

/// Horizontal training zone breakdown item for visual zone bars.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneBarItem {
    pub label: &'static str,
    pub seconds: u32,
    pub pct: f64,
    pub color_hex: &'static str,
}

fn build_zone_bars_from_counts(items: &[(&'static str, u32, &'static str)]) -> Vec<ZoneBarItem> {
    let total: u32 = items.iter().map(|(_, s, _)| *s).sum();
    items
        .iter()
        .map(|&(label, seconds, color_hex)| ZoneBarItem {
            label,
            seconds,
            pct: if total > 0 {
                (f64::from(seconds) / f64::from(total)) * 100.0
            } else {
                0.0
            },
            color_hex,
        })
        .collect()
}

/// Build Z1–Z7 power distribution bars for UI inspection.
pub fn build_power_zone_bars(zones: &PowerZoneSeconds, locale: Locale) -> Vec<ZoneBarItem> {
    build_zone_bars_from_counts(&[
        (tr(locale, "chart.zone_p1"), zones.z1, "#8b857a"),
        (tr(locale, "chart.zone_p2"), zones.z2, "#2e7d9b"),
        (tr(locale, "chart.zone_p3"), zones.z3, "#2d8a5e"),
        (tr(locale, "chart.zone_p4"), zones.z4, "#c9820a"),
        (tr(locale, "chart.zone_p5"), zones.z5, "#d4502a"),
        (tr(locale, "chart.zone_p6"), zones.z6, "#b83232"),
        (tr(locale, "chart.zone_p7"), zones.z7, "#6e4499"),
    ])
}

/// Summary statistics over a selected range `[start_idx..=end_idx]` of an activity timeseries.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeseriesRangeStats {
    pub start_s: u32,
    pub end_s: u32,
    pub duration_s: u32,
    pub avg_watts: Option<f64>,
    pub np_watts: Option<f64>,
    pub max_watts: Option<f64>,
    pub work_kj: Option<f64>,
    pub avg_hr: Option<f64>,
    pub max_hr: Option<f64>,
    pub avg_cadence: Option<f64>,
    pub avg_speed_kph: Option<f64>,
    pub distance_m: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub ef: Option<f64>,
}

/// Compute aggregate telemetry stats across `[start_idx..=end_idx]` on an activity timeseries.
pub fn compute_timeseries_range_stats(
    points: &[RideTimeseriesPoint],
    start_idx: usize,
    end_idx: usize,
) -> Option<TimeseriesRangeStats> {
    if points.len() < 2 {
        return None;
    }
    let lo = start_idx.min(end_idx).min(points.len() - 1);
    let hi = start_idx.max(end_idx).min(points.len() - 1);
    if hi <= lo {
        return None;
    }
    let slice = &points[lo..=hi];
    let start_s = slice.first()?.t_s;
    let end_s = slice.last()?.t_s;

    let mut w_time_sum = 0.0_f64;
    let mut w_dur = 0.0_f64;
    let mut w_fourth_sum = 0.0_f64;
    let mut work_kj = 0.0_f64;
    let mut max_watts: Option<f64> = None;

    let mut hr_time_sum = 0.0_f64;
    let mut hr_dur = 0.0_f64;
    let mut max_hr: Option<f64> = None;

    let mut cad_time_sum = 0.0_f64;
    let mut cad_dur = 0.0_f64;

    let mut spd_time_sum = 0.0_f64;
    let mut spd_dur = 0.0_f64;
    let mut dist_m = 0.0_f64;

    let mut elev_gain_m = 0.0_f64;
    let mut has_elev = false;
    let mut prev_elev: Option<f64> = None;

    let median_dt = if slice.len() >= 2 {
        let total = end_s.saturating_sub(start_s).max(1);
        f64::from(total) / ((slice.len() - 1) as f64)
    } else {
        1.0
    };

    // Expand to an approximate 30s rolling average over uniform intervals when buckets are small
    let mut win_vals: Vec<(f64, f64)> = Vec::with_capacity(slice.len());

    for (idx, pt) in slice.iter().enumerate() {
        let dt = if idx + 1 < slice.len() {
            f64::from(slice[idx + 1].t_s.saturating_sub(pt.t_s)).max(1.0)
        } else {
            median_dt.max(1.0)
        };
        if let Some(w) = pt.watts.filter(|v| v.is_finite() && *v >= 0.0) {
            w_time_sum += w * dt;
            w_dur += dt;
            work_kj += (w * dt) / 1000.0;
            max_watts = Some(max_watts.map_or(w, |cur| cur.max(w)));
            win_vals.push((f64::from(pt.t_s), w));
        }
        if let Some(hr) = pt.hr_bpm.filter(|v| v.is_finite() && *v > 0.0) {
            hr_time_sum += hr * dt;
            hr_dur += dt;
            max_hr = Some(max_hr.map_or(hr, |cur| cur.max(hr)));
        }
        if let Some(cad) = pt.cadence_rpm.filter(|v| v.is_finite() && *v > 0.0) {
            cad_time_sum += cad * dt;
            cad_dur += dt;
        }
        if let Some(spd) = pt.speed_kph.filter(|v| v.is_finite() && *v >= 0.0) {
            spd_time_sum += spd * dt;
            spd_dur += dt;
            dist_m += (spd / 3.6) * dt;
        }
        if let Some(elev) = pt.elevation_m.filter(|v| v.is_finite()) {
            has_elev = true;
            if let Some(pe) = prev_elev {
                let d = elev - pe;
                if d > 0.0 {
                    elev_gain_m += d;
                }
            }
            prev_elev = Some(elev);
        }
    }

    let avg_watts = (w_dur > 0.0).then(|| w_time_sum / w_dur);
    let np_watts = if !win_vals.is_empty() {
        let mut rolling_cnt = 0_usize;
        let mut head = 0_usize;
        let mut rolling_sum = 0.0_f64;
        for (i, &(t_cur, w_cur)) in win_vals.iter().enumerate() {
            rolling_sum += w_cur;
            while head < i && (t_cur - win_vals[head].0) > 29.0 {
                rolling_sum -= win_vals[head].1;
                head += 1;
            }
            let n_in_win = (i - head + 1) as f64;
            let mean_w = rolling_sum / n_in_win;
            w_fourth_sum += mean_w.powi(4);
            rolling_cnt += 1;
        }
        if rolling_cnt > 0 {
            Some((w_fourth_sum / (rolling_cnt as f64)).powf(0.25))
        } else {
            avg_watts
        }
    } else {
        None
    };

    let avg_hr = (hr_dur > 0.0).then(|| hr_time_sum / hr_dur);
    let avg_cadence = (cad_dur > 0.0).then(|| cad_time_sum / cad_dur);
    let avg_speed_kph = (spd_dur > 0.0).then(|| spd_time_sum / spd_dur);
    let ef = match (np_watts.or(avg_watts), avg_hr) {
        (Some(p), Some(h)) if h > 1.0 => Some(p / h),
        _ => None,
    };

    Some(TimeseriesRangeStats {
        start_s,
        end_s,
        duration_s: end_s.saturating_sub(start_s).max(1),
        avg_watts,
        np_watts,
        max_watts,
        work_kj: (w_dur > 0.0).then_some(work_kj),
        avg_hr,
        max_hr,
        avg_cadence,
        avg_speed_kph,
        distance_m: (spd_dur > 0.0).then_some(dist_m),
        elevation_gain_m: has_elev.then_some(elev_gain_m),
        ef,
    })
}

/// Summary statistics over a selected date range `[start_idx..=end_idx]` of a PMC chart.
#[derive(Debug, Clone, PartialEq)]
pub struct PmcRangeStats {
    pub start_day: String,
    pub end_day: String,
    pub days: usize,
    pub total_tss: f64,
    pub avg_tss: f64,
    pub start_ctl: f64,
    pub end_ctl: f64,
    pub delta_ctl: f64,
    pub ramp_per_wk: f64,
    pub avg_atl: f64,
    pub max_atl: f64,
    pub min_tsb: f64,
    pub avg_tsb: f64,
    pub max_tsb: f64,
}

/// Compute CTL/ATL/TSB & TSS deltas over a selected PMC date slice `[start_idx..=end_idx]`.
pub fn compute_pmc_range_stats(
    points: &[PmcInputPoint],
    start_idx: usize,
    end_idx: usize,
) -> Option<PmcRangeStats> {
    if points.len() < 2 {
        return None;
    }
    let lo = start_idx.min(end_idx).min(points.len() - 1);
    let hi = start_idx.max(end_idx).min(points.len() - 1);
    if hi <= lo {
        return None;
    }
    let slice = &points[lo..=hi];
    let first = slice.first()?;
    let last = slice.last()?;
    let days = slice.len();
    let total_tss: f64 = slice.iter().map(|p| p.total_tss).sum();
    let avg_tss = total_tss / (days as f64);
    let delta_ctl = last.ctl - first.ctl;
    let span_days = (days.saturating_sub(1)).max(1) as f64;
    let ramp_per_wk = (delta_ctl / span_days) * 7.0;
    let avg_atl = slice.iter().map(|p| p.atl).sum::<f64>() / (days as f64);
    let max_atl = slice
        .iter()
        .map(|p| p.atl)
        .fold(f64::NEG_INFINITY, f64::max);
    let avg_tsb = slice.iter().map(|p| p.tsb).sum::<f64>() / (days as f64);
    let min_tsb = slice.iter().map(|p| p.tsb).fold(f64::INFINITY, f64::min);
    let max_tsb = slice
        .iter()
        .map(|p| p.tsb)
        .fold(f64::NEG_INFINITY, f64::max);

    Some(PmcRangeStats {
        start_day: first.day.clone(),
        end_day: last.day.clone(),
        days,
        total_tss,
        avg_tss,
        start_ctl: first.ctl,
        end_ctl: last.ctl,
        delta_ctl,
        ramp_per_wk,
        avg_atl,
        max_atl,
        min_tsb,
        avg_tsb,
        max_tsb,
    })
}

/// Summary statistics over a selected duration band `[start_dur_s..=end_dur_s]` on the MMP chart.
#[derive(Debug, Clone, PartialEq)]
pub struct MmpRangeStats {
    pub start_dur_s: u32,
    pub end_dur_s: u32,
    pub peak_42_w: Option<u16>,
    pub min_42_w: Option<u16>,
    pub peak_90_w: Option<u16>,
    pub best_delta_w: Option<i32>,
}

/// Compute 42d/90d power curve stats inside `[dur_a..=dur_b]`.
pub fn compute_mmp_range_stats(
    p42: &[MmpInputPoint],
    p90: &[MmpInputPoint],
    dur_a: u32,
    dur_b: u32,
) -> Option<MmpRangeStats> {
    let lo = dur_a.min(dur_b);
    let hi = dur_a.max(dur_b);
    if lo == hi {
        return None;
    }
    let in_42: Vec<&MmpInputPoint> = p42
        .iter()
        .filter(|p| p.watts > 0 && p.duration_s >= lo && p.duration_s <= hi)
        .collect();
    let in_90: Vec<&MmpInputPoint> = p90
        .iter()
        .filter(|p| p.watts > 0 && p.duration_s >= lo && p.duration_s <= hi)
        .collect();
    if in_42.is_empty() && in_90.is_empty() {
        return None;
    }
    let peak_42_w = in_42.iter().map(|p| p.watts).max();
    let min_42_w = in_42.iter().map(|p| p.watts).min();
    let peak_90_w = in_90.iter().map(|p| p.watts).max();
    let best_delta_w = match (peak_42_w, peak_90_w) {
        (Some(a), Some(b)) => Some(i32::from(a) - i32::from(b)),
        _ => None,
    };
    Some(MmpRangeStats {
        start_dur_s: lo,
        end_dur_s: hi,
        peak_42_w,
        min_42_w,
        peak_90_w,
        best_delta_w,
    })
}

/// Summary statistics over a selected distance segment `[start_idx..=end_idx]` of a route profile.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteRangeStats {
    pub start_dist_m: f64,
    pub end_dist_m: f64,
    pub dist_m: f64,
    pub ascent_m: f64,
    pub descent_m: f64,
    pub net_elev_m: f64,
    pub avg_grade_pct: f64,
    pub max_grade_pct: f64,
    pub min_elev_m: f64,
    pub max_elev_m: f64,
}

/// Compute segment distance, climb/descent, and grade stats across `[start_idx..=end_idx]`.
pub fn compute_route_range_stats(
    samples: &[RouteProfileSample],
    start_idx: usize,
    end_idx: usize,
) -> Option<RouteRangeStats> {
    if samples.len() < 2 {
        return None;
    }
    let lo = start_idx.min(end_idx).min(samples.len() - 1);
    let hi = start_idx.max(end_idx).min(samples.len() - 1);
    if hi <= lo {
        return None;
    }
    let slice = &samples[lo..=hi];
    let first = slice.first()?;
    let last = slice.last()?;
    let dist_m = (last.dist_m - first.dist_m).max(0.0);
    let mut ascent_m = 0.0_f64;
    let mut descent_m = 0.0_f64;
    let mut max_grade_pct = f64::NEG_INFINITY;
    let mut min_elev_m = first.elev_m;
    let mut max_elev_m = first.elev_m;

    for pair in slice.windows(2) {
        let d_elev = pair[1].elev_m - pair[0].elev_m;
        if d_elev > 0.0 {
            ascent_m += d_elev;
        } else if d_elev < 0.0 {
            descent_m += -d_elev;
        }
        min_elev_m = min_elev_m.min(pair[1].elev_m);
        max_elev_m = max_elev_m.max(pair[1].elev_m);
        max_grade_pct = max_grade_pct.max(pair[1].grade_pct);
    }
    let net_elev_m = last.elev_m - first.elev_m;
    let avg_grade_pct = if dist_m > 1.0 {
        (net_elev_m / dist_m) * 100.0
    } else {
        0.0
    };
    if !max_grade_pct.is_finite() {
        max_grade_pct = avg_grade_pct;
    }

    Some(RouteRangeStats {
        start_dist_m: first.dist_m,
        end_dist_m: last.dist_m,
        dist_m,
        ascent_m,
        descent_m,
        net_elev_m,
        avg_grade_pct,
        max_grade_pct,
        min_elev_m,
        max_elev_m,
    })
}

/// Build Z1–Z5 heart-rate distribution bars for UI inspection.
pub fn build_hr_zone_bars(zones: &HrZoneSeconds, locale: Locale) -> Vec<ZoneBarItem> {
    build_zone_bars_from_counts(&[
        (tr(locale, "chart.zone_h1"), zones.z1, "#7c7366"),
        (tr(locale, "chart.zone_h2"), zones.z2, "#3b7a8c"),
        (tr(locale, "chart.zone_h3"), zones.z3, "#387556"),
        (tr(locale, "chart.zone_h4"), zones.z4, "#8f5f14"),
        (tr(locale, "chart.zone_h5"), zones.z5, "#a63d3d"),
    ])
}

/// Classify Training Stress Balance (`TSB`) into form label and pill CSS class.
pub fn tsb_form_label(tsb: f64, locale: Locale) -> (&'static str, &'static str) {
    if tsb >= 10.0 {
        (tr(locale, "chart.form_fresh"), "pc-pill pc-pill-green")
    } else if tsb >= -10.0 {
        (tr(locale, "chart.form_optimal"), "pc-pill pc-pill-blue")
    } else if tsb >= -25.0 {
        (tr(locale, "chart.form_productive"), "pc-pill pc-pill-amber")
    } else {
        (tr(locale, "chart.form_overreaching"), "pc-pill pc-pill-red")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_colors_and_workout_polygons_match_ftp_boundaries() {
        assert_eq!(
            classify_power_zone(0.55, WorkoutStepMode::Erg).fill_hex,
            "#2e7d9b"
        );
        let steps = vec![FlattenedStep {
            step_index: 0,
            label: "Threshold".to_owned(),
            start_offset_s: 0,
            duration_s: 480,
            mode: WorkoutStepMode::Erg,
            watts_start: Some(260),
            watts_end: Some(260),
            grade_pct: None,
            resistance_pct: None,
            cadence_rpm: Some(90),
            text_cue: Some("Stay smooth".to_owned()),
            is_work_interval: true,
        }];
        let (tot, polys) = build_workout_profile_polygons(&steps, 260, 120.0);
        assert_eq!(tot, 480.0);
        assert_eq!(polys.len(), 1);
        assert_eq!(polys[0].zone_label, "Z4");
        assert_eq!(polys[0].ftp_pct, Some(100));
    }

    #[test]
    fn route_profile_computes_strips_and_rider_marker() {
        let pts = vec![
            RoutePoint {
                lat_deg: 45.0,
                lon_deg: 6.0,
                elevation_m: 500.0,
            },
            RoutePoint {
                lat_deg: 45.005,
                lon_deg: 6.0,
                elevation_m: 540.0,
            },
            RoutePoint {
                lat_deg: 45.01,
                lon_deg: 6.0,
                elevation_m: 585.0,
            },
        ];
        let g = build_route_svg_data(&pts, Some(500.0), 640.0, 150.0, 210.0, 150.0);
        assert_eq!(g.profile_strips.len(), 2);
        assert_eq!(g.samples.len(), 3);
        assert!(g.rider_profile_pos.is_some());
        assert!(g.rider_map_pos.is_some());
    }

    #[test]
    fn hover_snapping_zones_and_mmp_format_work() {
        assert_eq!(find_nearest_x_index(&[], 10.0), None);
        assert_eq!(find_nearest_x_index(&[10.0, 50.0, 120.0], 62.0), Some(1));
        assert_eq!(find_nearest_x_index(&[10.0, 50.0, 120.0], f64::NAN), None);
        assert_eq!(format_mmp_duration(5), "5s");
        assert_eq!(format_mmp_duration(300), "5m");
        assert_eq!(format_mmp_duration(90), "1m30s");

        let pz = PowerZoneSeconds {
            z1: 600,
            z2: 1200,
            z3: 600,
            z4: 600,
            z5: 0,
            z6: 0,
            z7: 0,
        };
        let bars = build_power_zone_bars(&pz, Locale::FrCa);
        assert_eq!(bars.len(), 7);
        assert_eq!(bars[0].label, "Z1 Récupération");
        let pct_sum: f64 = bars.iter().map(|b| b.pct).sum();
        assert!((pct_sum - 100.0).abs() < 0.01);

        assert_eq!(tsb_form_label(14.0, Locale::En).0, "Fresh");
        assert_eq!(tsb_form_label(14.0, Locale::FrCa).0, "Frais");
        assert_eq!(tsb_form_label(-18.0, Locale::En).0, "Productive");
        assert_eq!(tsb_form_label(-18.0, Locale::FrCa).0, "Productif");
    }

    #[test]
    fn range_statistics_compute_accurately_for_all_chart_types() {
        let ts = vec![
            RideTimeseriesPoint {
                t_s: 0,
                watts: Some(200.0),
                hr_bpm: Some(140.0),
                cadence_rpm: Some(88.0),
                speed_kph: Some(32.0),
                lat_deg: None,
                lon_deg: None,
                elevation_m: Some(100.0),
            },
            RideTimeseriesPoint {
                t_s: 15,
                watts: Some(300.0),
                hr_bpm: Some(160.0),
                cadence_rpm: Some(96.0),
                speed_kph: Some(38.0),
                lat_deg: None,
                lon_deg: None,
                elevation_m: Some(115.0),
            },
            RideTimeseriesPoint {
                t_s: 30,
                watts: Some(250.0),
                hr_bpm: Some(150.0),
                cadence_rpm: Some(92.0),
                speed_kph: Some(35.0),
                lat_deg: None,
                lon_deg: None,
                elevation_m: Some(110.0),
            },
        ];
        let Some(ts_stats) = compute_timeseries_range_stats(&ts, 0, 2) else {
            panic!("ts range");
        };
        assert_eq!(ts_stats.duration_s, 30);
        assert!((ts_stats.avg_watts.unwrap_or(0.0) - 250.0).abs() < 1.0);
        assert_eq!(ts_stats.max_watts, Some(300.0));
        assert!((ts_stats.elevation_gain_m.unwrap_or(0.0) - 15.0).abs() < 0.01);

        let pmc = vec![
            PmcInputPoint {
                day: "2026-11-01".to_owned(),
                total_tss: 60.0,
                ctl: 40.0,
                atl: 45.0,
                tsb: -5.0,
            },
            PmcInputPoint {
                day: "2026-11-08".to_owned(),
                total_tss: 100.0,
                ctl: 47.0,
                atl: 58.0,
                tsb: -11.0,
            },
        ];
        let Some(pmc_stats) = compute_pmc_range_stats(&pmc, 0, 1) else {
            panic!("pmc range");
        };
        assert!((pmc_stats.total_tss - 160.0).abs() < 0.01);
        assert!((pmc_stats.delta_ctl - 7.0).abs() < 0.01);

        let m42 = vec![
            MmpInputPoint {
                duration_s: 5,
                watts: 800,
                w_per_kg: None,
            },
            MmpInputPoint {
                duration_s: 60,
                watts: 420,
                w_per_kg: None,
            },
            MmpInputPoint {
                duration_s: 300,
                watts: 340,
                w_per_kg: None,
            },
        ];
        let m90 = vec![MmpInputPoint {
            duration_s: 60,
            watts: 400,
            w_per_kg: None,
        }];
        let Some(mmp_stats) = compute_mmp_range_stats(&m42, &m90, 30, 320) else {
            panic!("mmp range");
        };
        assert_eq!(mmp_stats.peak_42_w, Some(420));
        assert_eq!(mmp_stats.min_42_w, Some(340));
        assert_eq!(mmp_stats.best_delta_w, Some(20));

        let pts = vec![
            RoutePoint {
                lat_deg: 45.0,
                lon_deg: 6.0,
                elevation_m: 100.0,
            },
            RoutePoint {
                lat_deg: 45.005,
                lon_deg: 6.0,
                elevation_m: 150.0,
            },
        ];
        let rg = build_route_svg_data(&pts, None, 640.0, 150.0, 210.0, 150.0);
        let Some(rs) = compute_route_range_stats(&rg.samples, 0, 1) else {
            panic!("route range");
        };
        assert!((rs.ascent_m - 50.0).abs() < 0.01);
        assert!(rs.avg_grade_pct > 5.0);

        let open_steps = vec![FlattenedStep {
            step_index: 0,
            label: "SIM: Mont-Royal".to_owned(),
            start_offset_s: 0,
            duration_s: OPEN_ENDED_STEP_DURATION_S,
            mode: WorkoutStepMode::Slope,
            watts_start: None,
            watts_end: None,
            grade_pct: Some(0.0),
            resistance_pct: None,
            cadence_rpm: None,
            text_cue: None,
            is_work_interval: false,
        }];
        let (tot, polys) = build_workout_profile_polygons(&open_steps, 250, 210.0);
        assert_eq!(tot, 0.0);
        assert!(polys.is_empty());
    }
}
</file>

<file path="crates/paincave-web/src/workout_filters.rs">
//! Multi-facet workout filtering and sorting shared by Workouts Library and Calendar Dock.

use std::cmp::Ordering;

use paincave_core::workout::{AnyWorkoutSpec, WorkoutStep, flatten_workout};

use crate::api::WorkoutRecord;
use crate::calendar_templates::CalendarTemplate;

/// Derive the quick cycling builder controls from an existing cycling workout.
pub fn derive_cycling_builder_params(workout: &WorkoutRecord, ftp_watts: u16) -> (u32, u32, u32) {
    let minutes = (workout.duration_s / 60).clamp(15, 240);
    let mut target_pct = 90_u32;

    if let Some(AnyWorkoutSpec::Cycling(spec)) = workout.parsed_spec()
        && ftp_watts > 0
        && let Ok(steps) = flatten_workout(&spec, ftp_watts)
    {
        let mut highest_work_pct = 0_u32;
        for step in steps {
            if !step.is_work_interval {
                continue;
            }
            let start = step.watts_start.unwrap_or(0);
            let end = step.watts_end.unwrap_or(start);
            let avg_watts = u32::from(start.max(end));
            let pct = ((avg_watts as f64 / f64::from(ftp_watts)) * 100.0).round() as u32;
            highest_work_pct = highest_work_pct.max(pct);
        }
        if highest_work_pct > 0 {
            target_pct = highest_work_pct.clamp(40, 150);
        }

        let repeat_count = spec
            .steps
            .iter()
            .filter_map(|step| match step {
                WorkoutStep::Repeat(rep) => Some(u32::from(rep.count)),
                WorkoutStep::Atomic(_) => None,
            })
            .sum::<u32>();
        if repeat_count > 0 {
            return (minutes, target_pct, repeat_count.clamp(1, 12));
        }
    }

    (minutes, target_pct, 1)
}

/// Add a locale-specific copy suffix to an existing workout name.
pub fn copy_workout_name(name: &str, suffix: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        suffix.trim().to_owned()
    } else {
        format!("{trimmed}{suffix}")
    }
}

/// Duration bucket filter options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DurationFilter {
    #[default]
    All,
    Short,
    Medium,
    Long,
    ExtraLong,
}

impl DurationFilter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Short => "short",
            Self::Medium => "medium",
            Self::Long => "long",
            Self::ExtraLong => "extralong",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "short" => Self::Short,
            "medium" => Self::Medium,
            "long" => Self::Long,
            "extralong" => Self::ExtraLong,
            _ => Self::All,
        }
    }

    pub fn matches(self, duration_s: u32) -> bool {
        match self {
            Self::All => true,
            Self::Short => duration_s <= 1800,
            Self::Medium => duration_s > 1800 && duration_s <= 3600,
            Self::Long => duration_s > 3600 && duration_s <= 5400,
            Self::ExtraLong => duration_s > 5400,
        }
    }
}

/// Intensity Factor (IF) bucket filter options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IntensityFilter {
    #[default]
    All,
    Easy,
    Moderate,
    Hard,
    VeryHard,
}

impl IntensityFilter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Easy => "easy",
            Self::Moderate => "moderate",
            Self::Hard => "hard",
            Self::VeryHard => "very_hard",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "easy" => Self::Easy,
            "moderate" => Self::Moderate,
            "hard" => Self::Hard,
            "very_hard" => Self::VeryHard,
            _ => Self::All,
        }
    }

    pub fn matches(self, intensity_factor: f64) -> bool {
        match self {
            Self::All => true,
            Self::Easy => intensity_factor < 0.72,
            Self::Moderate => (0.72..0.85).contains(&intensity_factor),
            Self::Hard => (0.85..0.96).contains(&intensity_factor),
            Self::VeryHard => intensity_factor >= 0.96,
        }
    }
}

/// Sort order for filtered workout library results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkoutSort {
    #[default]
    Recent,
    DurationAsc,
    DurationDesc,
    TssDesc,
    IntensityDesc,
    NameAsc,
}

impl WorkoutSort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::DurationAsc => "duration_asc",
            Self::DurationDesc => "duration_desc",
            Self::TssDesc => "tss_desc",
            Self::IntensityDesc => "intensity_desc",
            Self::NameAsc => "name_asc",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "duration_asc" => Self::DurationAsc,
            "duration_desc" => Self::DurationDesc,
            "tss_desc" => Self::TssDesc,
            "intensity_desc" => Self::IntensityDesc,
            "name_asc" => Self::NameAsc,
            _ => Self::Recent,
        }
    }
}

/// Normalize multi-sport categories into consistent filter buckets.
pub fn canonical_category_group(raw_category: &str, sport: &str) -> &'static str {
    let cat = raw_category.trim().to_ascii_lowercase().replace('-', "_");
    match cat.as_str() {
        "recovery" | "active_recovery" => "recovery",
        "endurance" | "easy" | "aerobic" | "long_run" => "endurance",
        "tempo" => "tempo",
        "sweet_spot" | "sweetspot" => "sweet_spot",
        "threshold" | "ftp" | "ftp_test" => "threshold",
        "vo2max" | "vo2" | "intervals" => "vo2max",
        "anaerobic" | "race_prep" | "hills" | "strides" => "anaerobic",
        "sprint" => "sprint",
        "strength" | "mobility" | "core_stability" | "heavy_lower" | "upper_body" | "full_body"
        | "injury_prevention" | "explosive" => "strength",
        _ if sport.eq_ignore_ascii_case("strength") || sport.eq_ignore_ascii_case("mobility") => {
            "strength"
        }
        _ => "custom",
    }
}

/// Category group and estimated IF for quick-start calendar templates.
pub fn template_category_and_if(template_id: &str) -> (&'static str, f64) {
    match template_id {
        "recovery_spin" => ("recovery", 0.55),
        "endurance_z2" => ("endurance", 0.68),
        "sweet_spot" => ("sweet_spot", 0.88),
        "threshold_2x12" => ("threshold", 0.95),
        "vo2max_4x3" => ("vo2max", 1.02),
        "easy_run_35" => ("endurance", 0.70),
        "strength_core" => ("strength", 0.65),
        _ => ("custom", 0.75),
    }
}

/// Resolve or estimate Intensity Factor (IF) for any workout record.
pub fn estimate_workout_if(workout: &WorkoutRecord) -> f64 {
    if let Some(val) = workout.predicted_if
        && val.is_finite()
        && val > 0.0
    {
        return val;
    }

    if let Some(AnyWorkoutSpec::Cycling(ref spec)) = workout.parsed_spec()
        && let Ok(steps) = flatten_workout(spec, 250)
    {
        let mut weighted_sum = 0.0_f64;
        let mut dur_sum = 0.0_f64;
        for step in steps {
            if let Some(w0) = step.watts_start {
                let w1 = step.watts_end.unwrap_or(w0);
                let avg_w = (f64::from(w0) + f64::from(w1)) * 0.5;
                let dur = f64::from(step.duration_s);
                weighted_sum += (avg_w / 250.0) * dur;
                dur_sum += dur;
            }
        }
        if dur_sum > 0.0 {
            return (weighted_sum / dur_sum).clamp(0.35, 1.50);
        }
    }

    match canonical_category_group(&workout.category, workout.effective_sport()) {
        "recovery" => 0.55,
        "endurance" => 0.68,
        "tempo" => 0.80,
        "sweet_spot" => 0.88,
        "threshold" => 0.95,
        "vo2max" => 1.04,
        "anaerobic" => 1.10,
        "sprint" => 1.15,
        "strength" => 0.65,
        _ => 0.75,
    }
}

/// Complete filter and sort state shared between Workout Library and Calendar Dock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkoutFilterCriteria {
    pub query: String,
    pub sport: String,
    pub category: String,
    pub duration: DurationFilter,
    pub intensity: IntensityFilter,
    pub sort: WorkoutSort,
}

impl Default for WorkoutFilterCriteria {
    fn default() -> Self {
        Self {
            query: String::new(),
            sport: "all".to_owned(),
            category: "all".to_owned(),
            duration: DurationFilter::All,
            intensity: IntensityFilter::All,
            sort: WorkoutSort::Recent,
        }
    }
}

impl WorkoutFilterCriteria {
    pub fn is_active(&self) -> bool {
        !self.query.trim().is_empty()
            || self.sport != "all"
            || self.category != "all"
            || self.duration != DurationFilter::All
            || self.intensity != IntensityFilter::All
            || self.sort != WorkoutSort::Recent
    }

    pub fn matches_fields(
        &self,
        name: &str,
        description: &str,
        raw_category: &str,
        sport: &str,
        duration_s: u32,
        intensity_factor: f64,
    ) -> bool {
        if self.sport != "all" && !sport.eq_ignore_ascii_case(&self.sport) {
            return false;
        }
        let canon = canonical_category_group(raw_category, sport);
        if self.category != "all" && canon != self.category {
            return false;
        }
        if !self.duration.matches(duration_s) {
            return false;
        }
        if !self.intensity.matches(intensity_factor) {
            return false;
        }
        let q = self.query.trim().to_ascii_lowercase();
        if !q.is_empty() {
            let hay_match = name.to_ascii_lowercase().contains(&q)
                || description.to_ascii_lowercase().contains(&q)
                || raw_category.to_ascii_lowercase().contains(&q)
                || canon.contains(&q);
            if !hay_match {
                return false;
            }
        }
        true
    }

    pub fn matches_workout(&self, workout: &WorkoutRecord) -> bool {
        self.matches_fields(
            &workout.name,
            &workout.description,
            &workout.category,
            workout.effective_sport(),
            workout.duration_s,
            estimate_workout_if(workout),
        )
    }

    pub fn matches_template(&self, template: &CalendarTemplate) -> bool {
        let (cat, if_val) = template_category_and_if(template.id);
        let combined_name = format!("{} {}", template.name, template.name_fr);
        let combined_desc = format!("{} {}", template.subtitle, template.subtitle_fr);
        self.matches_fields(
            &combined_name,
            &combined_desc,
            cat,
            template.sport,
            template.duration_s,
            if_val,
        )
    }

    pub fn filter_and_sort_workouts(&self, list: &[WorkoutRecord]) -> Vec<WorkoutRecord> {
        let mut out: Vec<WorkoutRecord> = list
            .iter()
            .filter(|w| self.matches_workout(w))
            .cloned()
            .collect();
        match self.sort {
            WorkoutSort::Recent => {}
            WorkoutSort::DurationAsc => out.sort_by_key(|w| w.duration_s),
            WorkoutSort::DurationDesc => out.sort_by_key(|w| std::cmp::Reverse(w.duration_s)),
            WorkoutSort::TssDesc => out.sort_by(|a, b| {
                b.predicted_tss
                    .unwrap_or(0.0)
                    .partial_cmp(&a.predicted_tss.unwrap_or(0.0))
                    .unwrap_or(Ordering::Equal)
            }),
            WorkoutSort::IntensityDesc => out.sort_by(|a, b| {
                estimate_workout_if(b)
                    .partial_cmp(&estimate_workout_if(a))
                    .unwrap_or(Ordering::Equal)
            }),
            WorkoutSort::NameAsc => out.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            }),
        }
        out
    }
}

/// Option list for workout category/type dropdown filters.
pub const CATEGORY_FILTER_OPTIONS: [(&str, &str); 11] = [
    ("all", "filters.type_all"),
    ("recovery", "filters.cat_recovery"),
    ("endurance", "filters.cat_endurance"),
    ("tempo", "filters.cat_tempo"),
    ("sweet_spot", "filters.cat_sweet_spot"),
    ("threshold", "filters.cat_threshold"),
    ("vo2max", "filters.cat_vo2max"),
    ("anaerobic", "filters.cat_anaerobic"),
    ("sprint", "filters.cat_sprint"),
    ("strength", "filters.cat_strength"),
    ("custom", "filters.cat_custom"),
];

/// Option list for workout duration bucket filters.
pub const DURATION_FILTER_OPTIONS: [(&str, &str); 5] = [
    ("all", "filters.len_all"),
    ("short", "filters.len_short"),
    ("medium", "filters.len_medium"),
    ("long", "filters.len_long"),
    ("extralong", "filters.len_extralong"),
];

/// Option list for workout intensity bucket filters.
pub const INTENSITY_FILTER_OPTIONS: [(&str, &str); 5] = [
    ("all", "filters.int_all"),
    ("easy", "filters.int_easy"),
    ("moderate", "filters.int_moderate"),
    ("hard", "filters.int_hard"),
    ("very_hard", "filters.int_very_hard"),
];

/// Option list for workout sort selector.
pub const SORT_FILTER_OPTIONS: [(&str, &str); 6] = [
    ("recent", "filters.sort_recent"),
    ("duration_asc", "filters.sort_duration_asc"),
    ("duration_desc", "filters.sort_duration_desc"),
    ("tss_desc", "filters.sort_tss_desc"),
    ("intensity_desc", "filters.sort_intensity_desc"),
    ("name_asc", "filters.sort_name_asc"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar_templates::quick_templates;
    use paincave_core::workout::{AtomicStep, SteadyStep, WorkoutCategory, WorkoutSpec};

    fn sample_workout(
        id: &str,
        name: &str,
        sport: &str,
        category: &str,
        duration_s: u32,
        predicted_if: Option<f64>,
        predicted_tss: Option<f64>,
    ) -> WorkoutRecord {
        WorkoutRecord {
            id: id.to_owned(),
            sport: Some(sport.to_owned()),
            name: name.to_owned(),
            description: format!("{name} session"),
            category: category.to_owned(),
            spec: None,
            spec_json: None,
            duration_s,
            predicted_np: None,
            predicted_if,
            predicted_tss,
            created_by: "user".to_owned(),
            updated_at: "2026-12-01".to_owned(),
        }
    }

    #[test]
    fn filters_by_sport_category_duration_intensity_and_sorts() {
        let items = vec![
            sample_workout(
                "w1",
                "Recovery Spin",
                "cycling",
                "recovery",
                1800,
                Some(0.55),
                Some(15.0),
            ),
            sample_workout(
                "w2",
                "Threshold 4x5",
                "cycling",
                "threshold",
                2700,
                Some(0.92),
                Some(64.0),
            ),
            sample_workout(
                "w3",
                "VO2max 5x3",
                "cycling",
                "vo2max",
                3600,
                Some(1.01),
                Some(95.0),
            ),
            sample_workout(
                "w4",
                "Long Base",
                "cycling",
                "endurance",
                7200,
                Some(0.69),
                Some(98.0),
            ),
            sample_workout(
                "w5",
                "Core Routine",
                "strength",
                "core_stability",
                1800,
                None,
                Some(28.0),
            ),
        ];

        let mut criteria = WorkoutFilterCriteria::default();
        assert!(!criteria.is_active());
        assert_eq!(criteria.filter_and_sort_workouts(&items).len(), 5);

        criteria.duration = DurationFilter::Short;
        let short = criteria.filter_and_sort_workouts(&items);
        assert_eq!(short.len(), 2);
        assert_eq!(short[0].id, "w1");
        assert_eq!(short[1].id, "w5");

        criteria.duration = DurationFilter::All;
        criteria.intensity = IntensityFilter::VeryHard;
        let very_hard = criteria.filter_and_sort_workouts(&items);
        assert_eq!(very_hard.len(), 1);
        assert_eq!(very_hard[0].id, "w3");

        criteria.intensity = IntensityFilter::All;
        criteria.category = "strength".to_owned();
        let strength = criteria.filter_and_sort_workouts(&items);
        assert_eq!(strength.len(), 1);
        assert_eq!(strength[0].id, "w5");

        criteria.category = "all".to_owned();
        criteria.sort = WorkoutSort::TssDesc;
        let sorted = criteria.filter_and_sort_workouts(&items);
        assert_eq!(sorted[0].id, "w4");
        assert_eq!(sorted[1].id, "w3");
    }

    #[test]
    fn filters_quick_templates_cleanly() {
        let mut criteria = WorkoutFilterCriteria {
            category: "vo2max".to_owned(),
            ..Default::default()
        };
        let matched: Vec<_> = quick_templates()
            .iter()
            .filter(|t| criteria.matches_template(t))
            .collect();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "vo2max_4x3");

        criteria = WorkoutFilterCriteria {
            duration: DurationFilter::Long,
            ..Default::default()
        };
        let long: Vec<_> = quick_templates()
            .iter()
            .filter(|t| criteria.matches_template(t))
            .collect();
        assert!(long.is_empty());
    }

    #[test]
    fn cycling_builder_params_are_derived_from_existing_workout() {
        let spec = WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Seuil 3x8".to_owned(),
            description: String::new(),
            category: WorkoutCategory::Threshold,
            steps: vec![WorkoutStep::repeat(
                None,
                3,
                vec![AtomicStep::Steady(SteadyStep {
                    duration_s: 480,
                    target_ftp: Some(0.90),
                    target_watts: None,
                    label: Some("Effort".to_owned()),
                    cadence_rpm: Some(92),
                    text_cue: None,
                })],
            )],
        };
        let workout = WorkoutRecord {
            id: "workout-1".to_owned(),
            sport: Some("cycling".to_owned()),
            name: spec.name.clone(),
            duration_s: 2700,
            spec: match serde_json::to_value(AnyWorkoutSpec::Cycling(spec)) {
                Ok(spec) => Some(spec),
                Err(error) => panic!("failed to serialize workout spec: {error}"),
            },
            ..WorkoutRecord::default()
        };

        assert_eq!(derive_cycling_builder_params(&workout, 250), (45, 90, 3));
    }

    #[test]
    fn copy_name_appends_suffix_without_mutating_original() {
        let original = "Seuil 2x15";
        assert_eq!(
            copy_workout_name(original, " — copie"),
            "Seuil 2x15 — copie"
        );
        assert_eq!(original, "Seuil 2x15");
    }
}
</file>

<file path="crates/paincave-web/index.html">
<!doctype html>
<html lang="fr-CA">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <meta name="theme-color" content="#f4f0e8" />
    <link rel="manifest" href="/manifest.webmanifest" />
    <link
      rel="stylesheet"
      href="https://cdn.jsdelivr.net/npm/maplibre-gl@5.24.1/dist/maplibre-gl.css"
    />
    <script src="https://cdn.jsdelivr.net/npm/maplibre-gl@5.24.1/dist/maplibre-gl.js"></script>
    <link data-trunk rel="copy-file" href="public/manifest.webmanifest" />
    <link data-trunk rel="copy-file" href="public/sw.js" />
    <link data-trunk rel="css" href="styles.css" />
    <link data-trunk rel="rust" data-wasm-opt="z" />
    <title>PainCave</title>
  </head>
  <body>
    <div id="root"></div>
  </body>
</html>
</file>

<file path="crates/paincave-web/src/components/activity_detail_modal.rs">
//! Comprehensive in-app Completed Activity Detail view & dismissible modal (zero PNG export needed).

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{
    delete_ride, extract_route_from_ride, get_ride_detail, get_ride_timeseries, patch_ride,
    retry_strava_upload,
};
use crate::api::{
    PatchRidePayload, RideDetailResponse, RideTimeseriesPoint, ride_fit_download_url,
};
use crate::calendar_templates::rpe_descriptor;
use crate::chart_math::{
    ZoneBarItem, build_hr_zone_bars, build_power_zone_bars, format_mmp_duration,
};
use crate::components::analytics_charts::RideTimeseriesChart;
use crate::components::maplibre_map::MapLibreMap;
use crate::i18n::{Locale, tr, tr_source, tr_sport, tr_status};
use crate::state_helpers::{AppRoute, format_duration_clock, format_pace_per_km};

#[component]
fn ZoneBarsCard(title: &'static str, bars: Vec<ZoneBarItem>) -> impl IntoView {
    let has_data = bars.iter().any(|b| b.seconds > 0);
    if !has_data {
        return view! { <div></div> }.into_any();
    }
    view! {
        <div class="pc-card pc-stack">
            <h3 class="pc-h2" style="margin: 0;">{title}</h3>
            {bars.into_iter().map(|b| view! {
                <div class="pc-zone-row" title=format!("{}: {} ({:.1}%)", b.label, format_duration_clock(b.seconds), b.pct)>
                    <span>{b.label}</span>
                    <div class="pc-zone-track">
                        <div
                            class="pc-zone-fill"
                            style=format!("width: {:.1}%; background: {};", b.pct.clamp(0.0, 100.0), b.color_hex)
                        ></div>
                    </div>
                    <span class="pc-muted" style="text-align: right;">
                        {format!("{} ({:.0}%)", format_duration_clock(b.seconds), b.pct)}
                    </span>
                </div>
            }).collect_view()}
        </div>
    }.into_any()
}

/// Reusable completed activity review panel embedded on Trends or shown inside `ActivityDetailModal`.
#[component]
pub fn ActivityDetailPanel(
    #[prop(into)] ride_uuid: Signal<String>,
    locale: RwSignal<Locale>,
    #[prop(optional)] on_changed: Option<Callback<()>>,
    #[prop(optional)] on_deleted: Option<Callback<()>>,
    #[prop(optional)] on_navigate: Option<Callback<AppRoute>>,
) -> impl IntoView {
    let detail = RwSignal::new(Option::<RideDetailResponse>::None);
    let ts_points = RwSignal::new(Vec::<RideTimeseriesPoint>::new());
    let bucket_s = RwSignal::new(15_u32);
    let loading = RwSignal::new(true);

    let rpe_edit = RwSignal::new(Option::<u8>::None);
    let rpe_saved = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let confirm_delete = RwSignal::new(false);
    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let hover_map_pos = RwSignal::new(Option::<(f64, f64)>::None);

    // Fetch ride detail whenever ride_uuid changes
    Effect::new(move |_| {
        let uuid = ride_uuid.get();
        if uuid.is_empty() {
            detail.set(None);
            ts_points.set(Vec::new());
            hover_map_pos.set(None);
            return;
        }
        loading.set(true);
        detail.set(None);
        ts_points.set(Vec::new());
        hover_map_pos.set(None);
        rpe_saved.set(false);
        confirm_delete.set(false);
        status_msg.set(None);
        error_msg.set(None);
        spawn_local(async move {
            match get_ride_detail(&uuid).await {
                Ok(det) => {
                    if ride_uuid.try_get_untracked().as_deref() != Some(uuid.as_str()) {
                        return;
                    }
                    let _ = rpe_edit.try_set(det.ride.rpe);
                    if det.ride.duration_s < 30 {
                        let _ = bucket_s.try_set(1);
                    } else if bucket_s.try_get_untracked().is_some_and(|b| b < 5) {
                        let _ = bucket_s.try_set(15);
                    }
                    let _ = detail.try_set(Some(det));
                }
                Err(e) => {
                    if ride_uuid.try_get_untracked().as_deref() == Some(uuid.as_str()) {
                        let _ = error_msg.try_set(Some(e));
                    }
                }
            }
            if ride_uuid.try_get_untracked().as_deref() == Some(uuid.as_str()) {
                let _ = loading.try_set(false);
            }
        });
    });

    // Fetch timeseries whenever loaded ride detail (with FIT data) or bucket_s changes
    Effect::new(move |_| {
        let Some(det) = detail.get() else {
            ts_points.set(Vec::new());
            return;
        };
        let b = bucket_s.get();
        if !det.ride.has_fit_file() {
            ts_points.set(Vec::new());
            return;
        }
        let uuid = det.ride.ride_uuid;
        spawn_local(async move {
            if let Ok(ts) = get_ride_timeseries(&uuid, b).await {
                if detail
                    .try_get_untracked()
                    .flatten()
                    .is_some_and(|cur| cur.ride.ride_uuid == uuid)
                {
                    let _ = ts_points.try_set(ts.points);
                }
            } else if detail
                .try_get_untracked()
                .flatten()
                .is_some_and(|cur| cur.ride.ride_uuid == uuid)
            {
                let _ = ts_points.try_set(Vec::new());
            }
        });
    });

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
    let loc_sig = Signal::derive(move || locale.get());

    view! {
        <div class="pc-stack">
            {move || loading.get().then(|| view! { <div class="pc-alert">{tr(locale.get(), "activity.loading")}</div> })}
            {move || error_msg.get().map(|e| view! { <div class="pc-alert pc-alert-error">{e}</div> })}
            {move || status_msg.get().map(|m| view! { <div class="pc-alert pc-alert-ok">{m}</div> })}

            {move || {
                let Some(det) = detail.get() else {
                    return view! { <div></div> }.into_any();
                };
                let loc = locale.get();
                let ride = det.ride.clone();
                let uuid = ride.ride_uuid.clone();
                let uuid_strava = uuid.clone();
                let uuid_route = uuid.clone();
                let uuid_patch = uuid.clone();
                let uuid_del = uuid.clone();
                let sport = ride.sport.clone().unwrap_or_else(|| "cycling".to_owned());

                let power_bars = ride
                    .power_zones
                    .as_ref()
                    .map(|z| build_power_zone_bars(z, loc))
                    .unwrap_or_default();
                let hr_bars = ride
                    .hr_zones
                    .as_ref()
                    .map(|z| build_hr_zone_bars(z, loc))
                    .unwrap_or_default();

                let qf_warnings: Vec<String> = ride
                    .quality_flags
                    .as_ref()
                    .map(|q| {
                        let mut w = Vec::new();
                        if q.power_dropouts_s > 0 {
                            w.push(format!("{}s {}", q.power_dropouts_s, tr(loc, "activity.power_dropouts")));
                        }
                        if q.hr_dropouts_s > 0 {
                            w.push(format!("{}s {}", q.hr_dropouts_s, tr(loc, "activity.hr_dropouts")));
                        }
                        if q.erg_smoothing_detected {
                            w.push(tr(loc, "activity.erg_smoothing").to_owned());
                        }
                        w
                    })
                    .unwrap_or_default();

                view! {
                    <>
                        // Header + Action Bar
                        <div class="pc-between">
                            <div>
                                <div class="pc-row">
                                    <span class="pc-pill">{tr_sport(loc, &sport)}</span>
                                    <span class="pc-pill">{tr_source(loc, &ride.source)}</span>
                                    {ride.ftp_snapshot.map(|f| view! {
                                        <span class="pc-muted" style="font-size: 0.78rem;">{format!("FTP {f} W")}</span>
                                    })}
                                </div>
                                <h2 class="pc-h1" style="margin-top: 0.25rem;">{ride.name.clone()}</h2>
                                <div class="pc-muted" style="font-size: 0.84rem;">
                                    {format!(
                                        "{} · {} · Strava: {}",
                                        ride.ride_day,
                                        format_duration_clock(ride.duration_s),
                                        tr_status(loc, &ride.strava_upload_status)
                                    )}
                                </div>
                                {ride.strava_error.as_ref().filter(|e| !e.trim().is_empty()).map(|err| view! {
                                    <div class="pc-alert pc-alert-warn" style="margin-top: 0.35rem; margin-bottom: 0; font-size: 0.78rem;">
                                        {format!("Strava: {err}")}
                                    </div>
                                })}
                            </div>

                            <div class="pc-row">
                                {ride.has_fit_file().then(|| view! {
                                    <a class="pc-btn pc-btn-sm" href=ride_fit_download_url(&uuid) download="">".FIT"</a>
                                })}
                                {(sport == "cycling" && ride.has_fit_file()).then(|| view! {
                                    <button
                                        type="button"
                                        class="pc-btn pc-btn-sm"
                                        on:click=move |_| {
                                            let u = uuid_route.clone();
                                            let loc_now = locale.get_untracked();
                                            spawn_local(async move {
                                                match extract_route_from_ride(&u).await {
                                                    Ok(r) => {
                                                        if status_msg
                                                            .try_set(Some(format!(
                                                                "{} {}",
                                                                tr(loc_now, "activity.route_extracted"),
                                                                r.route.name
                                                            )))
                                                            .is_none()
                                                            && let Some(nav) = on_navigate
                                                        {
                                                            nav.run(AppRoute::TrainerRoutes);
                                                        }
                                                    }
                                                    Err(e) => {
                                                        let _ = error_msg.try_set(Some(e));
                                                    }
                                                }
                                            });
                                        }
                                    >{tr(loc, "activity.extract_route")}</button>
                                })}
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm"
                                    on:click=move |_| {
                                        let u = uuid_strava.clone();
                                        let loc_now = locale.get_untracked();
                                        spawn_local(async move {
                                            match retry_strava_upload(&u).await {
                                                Ok(r) => {
                                                    let _ = status_msg.try_set(Some(format!(
                                                        "Strava: {}",
                                                        tr_status(loc_now, &r.status)
                                                    )));
                                                }
                                                Err(e) => {
                                                    let _ = error_msg.try_set(Some(e));
                                                }
                                            }
                                        });
                                    }
                                >{tr(loc, "trends.retry_strava")}</button>

                                {move || if confirm_delete.get() {
                                    let u = uuid_del.clone();
                                    view! {
                                        <div class="pc-row">
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm pc-btn-danger"
                                                on:click=move |_| {
                                                    let u = u.clone();
                                                    spawn_local(async move {
                                                        match delete_ride(&u).await {
                                                            Ok(()) => {
                                                                if error_msg.try_get_untracked().is_some()
                                                                    && let Some(cb) = on_deleted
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
                                            >{tr(loc, "activity.confirm_delete")}</button>
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click=move |_| confirm_delete.set(false)
                                            >{tr(loc, "activity.cancel")}</button>
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <button
                                            type="button"
                                            class="pc-btn pc-btn-sm pc-btn-danger"
                                            on:click=move |_| confirm_delete.set(true)
                                        >{tr(loc, "calendar.delete")}</button>
                                    }.into_any()
                                }}
                            </div>
                        </div>

                        {(!qf_warnings.is_empty()).then(|| view! {
                            <div class="pc-alert pc-alert-warn" style="margin-bottom: 0;">
                                {qf_warnings.join(" · ")}
                            </div>
                        })}

                        // Complete In-App KPI Grid
                        <div class="pc-grid pc-grid-6">
                            {ride.np_watts.map(|w| view! {
                                <div class="pc-inset">
                                    <div class="pc-kpi-label">{tr(loc, "activity.kpi_np_avg")}</div>
                                    <div style="font-size: 1.15rem; font-weight: 700;">
                                        {format!(
                                            "{} W / {}",
                                            js_round(w) as i64,
                                            ride.avg_power.map_or_else(|| "--".to_owned(), |a| format!("{} W", js_round(a) as i64))
                                        )}
                                    </div>
                                </div>
                            })}
                            {ride.avg_pace_s_per_km.map(|p| view! {
                                <div class="pc-inset">
                                    <div class="pc-kpi-label">{tr(loc, "activity.kpi_pace_gap")}</div>
                                    <div style="font-size: 1.15rem; font-weight: 700;">
                                        {format!(
                                            "{}{}",
                                            format_pace_per_km(p),
                                            ride.gap_s_per_km.map_or_else(String::new, |g| format!(" ({})", format_pace_per_km(g)))
                                        )}
                                    </div>
                                </div>
                            })}
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_tss_if")}</div>
                                <div style="font-size: 1.15rem; font-weight: 700;">
                                    {format!(
                                        "{}{}",
                                        js_round(ride.tss) as i64,
                                        ride.intensity_factor.map_or_else(String::new, |v| format!(" · IF {v:.2}"))
                                    )}
                                </div>
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_hr")}</div>
                                <div style="font-size: 1.15rem; font-weight: 700;">
                                    {format!(
                                        "{} / {}",
                                        ride.avg_hr.map_or_else(|| "--".to_owned(), |h| format!("{} bpm", js_round(h) as i64)),
                                        ride.max_hr.map_or_else(|| "--".to_owned(), |m| format!("{}", js_round(m) as i64))
                                    )}
                                </div>
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_work_dist")}</div>
                                <div style="font-size: 1.15rem; font-weight: 700;">
                                    {ride.distance_m
                                        .filter(|d| *d > 0.0)
                                        .map(|d| format!("{:.2} km", d / 1000.0))
                                        .unwrap_or_else(|| format!("{} kJ", js_round(ride.work_kj) as i64))}
                                </div>
                                {ride.elevation_gain_m.map(|e| view! {
                                    <div class="pc-muted" style="font-size: 0.74rem;">{format!("+{e:.0} m {}", tr(loc, "chart.elev"))}</div>
                                })}
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_eff_comp")}</div>
                                <div style="font-size: 1.15rem; font-weight: 700;">
                                    {ride.compliance_pct
                                        .map(|c| format!("{}% {}", js_round(c) as i64, tr(loc, "activity.target_pct")))
                                        .or_else(|| ride.efficiency_factor.map(|ef| format!("EF {ef:.2}")))
                                        .unwrap_or_else(|| "--".to_owned())}
                                </div>
                                {ride.pw_hr_decoupling.or(ride.pa_hr_decoupling).map(|dec| view! {
                                    <div class="pc-muted" style="font-size: 0.74rem;">{format!("{} {dec:.1}%", tr(loc, "activity.drift"))}</div>
                                })}
                            </div>
                        </div>

                        // Interactive Timeseries Chart with Resolution Switcher (only when raw FIT exists)
                        {ride.has_fit_file().then(|| {
                            let bucket_opts = if ride.duration_s < 30 {
                                [1_u32, 5, 15, 30]
                            } else {
                                [5_u32, 15, 30, 60]
                            };
                            view! {
                                <div>
                                    <div class="pc-between" style="margin-bottom: 0.35rem;">
                                        <strong style="font-size: 0.88rem;">{tr(loc, "activity.telemetry_scrub")}</strong>
                                        <div class="pc-row">
                                            {bucket_opts.into_iter().map(|b| view! {
                                                <button
                                                    type="button"
                                                    class=move || if bucket_s.get() == b { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                                    on:click=move |_| bucket_s.set(b)
                                                >{format!("{b}s")}</button>
                                            }).collect_view()}
                                        </div>
                                    </div>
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
                            }
                        })}

                        // Power Zones & HR Zones Breakdown
                        <div class="pc-grid pc-grid-2">
                            <ZoneBarsCard title=tr(loc, "activity.power_zones") bars=power_bars />
                            <ZoneBarsCard title=tr(loc, "activity.hr_zones") bars=hr_bars />
                        </div>

                        // Peak Power Matrix
                        {(!det.peaks.is_empty()).then(|| view! {
                            <div class="pc-card pc-stack">
                                <h3 class="pc-h2" style="margin: 0;">{tr(loc, "activity.peak_power")}</h3>
                                <div class="pc-grid pc-grid-6">
                                    {det.peaks.into_iter().map(|pk| view! {
                                        <div class="pc-inset">
                                            <div class="pc-kpi-label">{format_mmp_duration(pk.duration_s)}</div>
                                            <div style="font-weight: 700; font-size: 1.05rem;">{format!("{} W", js_round(pk.watts) as i64)}</div>
                                            {pk.w_per_kg.map(|wk| view! {
                                                <div class="pc-muted" style="font-size: 0.75rem;">{format!("{wk:.2} W/kg")}</div>
                                            })}
                                        </div>
                                    }).collect_view()}
                                </div>
                            </div>
                        })}

                        // Structured Cycling Intervals Table
                        {(!det.intervals.is_empty()).then(|| view! {
                            <div class="pc-card pc-stack">
                                <h3 class="pc-h2" style="margin: 0;">{tr(loc, "activity.intervals")}</h3>
                                <table class="pc-table">
                                    <thead>
                                        <tr>
                                            <th>{tr(loc, "activity.interval_col")}</th>
                                            <th>{tr(loc, "common.duration")}</th>
                                            <th>{tr(loc, "common.target")}</th>
                                            <th>{tr(loc, "common.actual")}</th>
                                            <th>{tr(loc, "activity.hr_drift_col")}</th>
                                            <th>{tr(loc, "common.status")}</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {det.intervals.into_iter().map(|iv| {
                                            let dur = iv.actual_duration_s.or(iv.planned_duration_s).unwrap_or(0);
                                            let compliance_cls = match iv.pct_of_target {
                                                Some(p) if (90.0..=110.0).contains(&p) => "pc-pill pc-pill-green",
                                                Some(p) if p < 90.0 => "pc-pill pc-pill-amber",
                                                _ => "pc-pill",
                                            };
                                            let st_txt = tr_status(loc, &iv.status).to_owned();
                                            view! {
                                                <tr>
                                                    <td><strong>{iv.label}</strong></td>
                                                    <td>{format_duration_clock(dur)}</td>
                                                    <td>{iv.target_watts.map_or_else(|| "--".to_owned(), |w| format!("{w:.0} W"))}</td>
                                                    <td>{iv.actual_avg_watts.map_or_else(|| "--".to_owned(), |w| format!("{w:.0} W"))}</td>
                                                    <td>{format!(
                                                        "{}{}",
                                                        iv.avg_hr.map_or_else(|| "--".to_owned(), |h| format!("{h:.0} bpm")),
                                                        iv.hr_drift_bpm.map_or_else(String::new, |d| format!(" ({d:+.0})"))
                                                    )}</td>
                                                    <td>
                                                        <span class=compliance_cls>
                                                            {iv.pct_of_target.map_or(st_txt.clone(), |p| format!("{p:.0}% ({st_txt})"))}
                                                        </span>
                                                    </td>
                                                </tr>
                                            }
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            </div>
                        })}

                        // Laps / Splits Table
                        {(!det.laps.is_empty()).then(|| view! {
                            <div class="pc-card pc-stack">
                                <h3 class="pc-h2" style="margin: 0;">{tr(loc, "activity.laps")}</h3>
                                <table class="pc-table">
                                    <thead>
                                        <tr>
                                            <th>"#"</th>
                                            <th>{tr(loc, "common.duration")}</th>
                                            <th>{tr(loc, "common.distance")}</th>
                                            <th>{tr(loc, "activity.pace_power_col")}</th>
                                            <th>"GAP"</th>
                                            <th>{tr(loc, "activity.avg_max_hr_col")}</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {det.laps.into_iter().map(|lap| view! {
                                            <tr>
                                                <td>{lap.lap_index + 1}</td>
                                                <td>{format_duration_clock(lap.duration_s)}</td>
                                                <td>{lap.distance_m.map_or_else(|| "--".to_owned(), |d| format!("{:.2} km", d / 1000.0))}</td>
                                                <td>{lap.avg_power
                                                    .map(|w| format!("{w:.0} W"))
                                                    .or_else(|| lap.avg_pace_s_per_km.map(format_pace_per_km))
                                                    .unwrap_or_else(|| "--".to_owned())}</td>
                                                <td>{lap.gap_s_per_km.map_or_else(|| "--".to_owned(), format_pace_per_km)}</td>
                                                <td>{format!(
                                                    "{} / {}",
                                                    lap.avg_hr.map_or_else(|| "--".to_owned(), |h| format!("{h:.0}")),
                                                    lap.max_hr.map_or_else(|| "--".to_owned(), |m| format!("{m:.0}"))
                                                )}</td>
                                            </tr>
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            </div>
                        })}

                        // Perceived Effort (RPE) — instant 1-click save
                        <div class="pc-card pc-stack">
                            <div class="pc-between">
                                <strong style="font-size: 0.92rem;">{tr(loc, "activity.rpe_title")}</strong>
                                <div class="pc-row">
                                    {move || rpe_edit.get().map(|n| view! {
                                        <span class="pc-pill">
                                            {format!("{n}/10 · {}", rpe_descriptor(n, locale.get()))}
                                        </span>
                                    })}
                                    {move || rpe_saved.get().then(|| view! {
                                        <span class="pc-pill pc-pill-green">{tr(locale.get(), "activity.done")}</span>
                                    })}
                                </div>
                            </div>
                            <div class="pc-row">
                                {(1_u8..=10).map(|n| {
                                    let u = uuid_patch.clone();
                                    view! {
                                        <button
                                            type="button"
                                            class=move || if rpe_edit.get() == Some(n) { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                            disabled=move || saving.get()
                                            on:click=move |_| {
                                                let u = u.clone();
                                                rpe_edit.set(Some(n));
                                                rpe_saved.set(false);
                                                saving.set(true);
                                                error_msg.set(None);
                                                spawn_local(async move {
                                                    let payload = PatchRidePayload {
                                                        rpe: Some(n),
                                                        feel: None,
                                                        notes: None,
                                                        upload_strava: false,
                                                    };
                                                    match patch_ride(&u, &payload).await {
                                                        Ok(updated) => {
                                                            if saving.try_set(false).is_some() {
                                                                return;
                                                            }
                                                            let _ = rpe_saved.try_set(true);
                                                            let _ = detail.try_update(|d| {
                                                                if let Some(det) = d {
                                                                    det.ride = updated;
                                                                }
                                                            });
                                                            if let Some(cb) = on_changed {
                                                                cb.run(());
                                                            }
                                                        }
                                                        Err(e) => {
                                                            let _ = saving.try_set(false);
                                                            let _ = error_msg.try_set(Some(e));
                                                        }
                                                    }
                                                });
                                            }
                                        >{n}</button>
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

/// Dismissible modal displaying a completed activity's full review in-app.
#[component]
pub fn ActivityDetailModal(
    #[prop(into)] ride_uuid: Signal<String>,
    locale: RwSignal<Locale>,
    on_close: Callback<()>,
    #[prop(optional)] on_changed: Option<Callback<()>>,
    #[prop(optional)] on_deleted: Option<Callback<String>>,
    #[prop(optional)] on_navigate: Option<Callback<AppRoute>>,
) -> impl IntoView {
    let esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            on_close.run(());
        }
    });
    on_cleanup(move || esc.remove());

    view! {
        <div
            class="pc-modal-backdrop"
            on:click=move |_| on_close.run(())
        >
            <div class="pc-modal pc-modal-lg" on:click=move |ev| ev.stop_propagation()>
                <div class="pc-between pc-sec">
                    <span class="pc-kpi-label">{move || tr(locale.get(), "activity.review_title")}</span>
                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| on_close.run(())>"×"</button>
                </div>
                <ActivityDetailPanel
                    ride_uuid=ride_uuid
                    locale=locale
                    on_changed=on_changed.unwrap_or_else(|| Callback::new(|_| {}))
                    on_deleted=Callback::new(move |_| {
                        if let Some(cb) = on_deleted {
                            cb.run(ride_uuid.get_untracked());
                        }
                        if let Some(cb) = on_changed {
                            cb.run(());
                        }
                        on_close.run(());
                    })
                    on_navigate=Callback::new(move |r| {
                        on_close.run(());
                        if let Some(nav) = on_navigate {
                            nav.run(r);
                        }
                    })
                />
            </div>
        </div>
    }
}
</file>

<file path="crates/paincave-web/src/components/auth_screen.rs">
//! Google-only sign-in screen in the warm-oat light palette.

use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::api::AuthState;
use crate::api::client::{navigate_to, start_google_sign_in, start_local_preview_sign_in};
use crate::i18n::{Locale, persist_locale, tr};
use crate::state_helpers::sanitize_return_to;

#[component]
pub fn AuthScreen(
    auth_state: ReadSignal<Option<AuthState>>,
    locale: RwSignal<Locale>,
) -> impl IntoView {
    let busy = RwSignal::new(false);
    let error_msg = RwSignal::new(Option::<String>::None);

    let on_google_signin = move |_| {
        busy.set(true);
        error_msg.set(None);
        spawn_local(async move {
            let cb = if let Some(win) = web_sys::window()
                && let Ok(href) = win.location().href()
                && let Ok(url) = web_sys::Url::new(&href)
            {
                let return_to = url.search_params().get("returnTo");
                if let Some(raw) = return_to {
                    sanitize_return_to(Some(raw.as_str()))
                } else {
                    let hash = win.location().hash().unwrap_or_default();
                    if hash.starts_with('#') && hash.len() > 1 {
                        format!("/{hash}")
                    } else {
                        "/".to_owned()
                    }
                }
            } else {
                "/".to_owned()
            };
            match start_google_sign_in(&cb).await {
                Ok(url) => navigate_to(&url),
                Err(err) => {
                    let _ = error_msg.try_set(Some(err));
                    let _ = busy.try_set(false);
                }
            }
        });
    };

    let on_local_preview_signin = move |_| {
        busy.set(true);
        error_msg.set(None);
        spawn_local(async move {
            match start_local_preview_sign_in().await {
                Ok(()) => navigate_to("/#workouts"),
                Err(err) => {
                    let _ = error_msg.try_set(Some(err));
                    let _ = busy.try_set(false);
                }
            }
        });
    };

    view! {
        <div class="pc-auth-center">
            <div class="pc-card pc-auth-card">
                <div class="pc-between pc-sec">
                    <div class="pc-row">
                        <span class="pc-logo-dot"></span>
                        <strong>"PainCave"</strong>
                    </div>
                    <div class="pc-row">
                        <button
                            class=move || if locale.get() == Locale::FrCa { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                            on:click=move |_| {
                                locale.set(Locale::FrCa);
                                persist_locale(Locale::FrCa);
                            }
                        >
                            "FR"
                        </button>
                        <button
                            class=move || if locale.get() == Locale::En { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                            on:click=move |_| {
                                locale.set(Locale::En);
                                persist_locale(Locale::En);
                            }
                        >
                            "EN"
                        </button>
                    </div>
                </div>

                <h1 class="pc-h1">
                    {move || {
                        let st = auth_state.get();
                        let has_owner = st.as_ref().and_then(|s| s.has_owner).unwrap_or(true);
                        if !has_owner {
                            tr(locale.get(), "auth.owner_setup")
                        } else {
                            tr(locale.get(), "auth.sign_in")
                        }
                    }}
                </h1>

                <p class="pc-subtitle" style="margin-bottom: 1rem;">
                    {move || {
                        let loc = locale.get();
                        let st = auth_state.get();
                        let has_owner = st.as_ref().and_then(|s| s.has_owner).unwrap_or(true);
                        if !has_owner {
                            tr(loc, "auth.subtitle_owner")
                        } else {
                            tr(loc, "auth.subtitle_signin")
                        }
                    }}
                </p>

                {move || {
                    error_msg.get().map(|err| {
                        view! { <div class="pc-alert pc-alert-error">{err}</div> }
                    })
                }}

                {move || {
                    let st = auth_state.get();
                    let configured = st.as_ref().is_none_or(|s| s.configured);
                    let google_enabled = st
                        .as_ref()
                        .and_then(|s| s.providers.as_ref().map(|p| p.google))
                        .unwrap_or(true);
                    let local_preview = st
                        .as_ref()
                        .and_then(|s| s.local_preview)
                        .unwrap_or(false);
                    let loc = locale.get();
                    if local_preview {
                        view! {
                            <>
                                <div class="pc-alert pc-alert-ok">
                                    {tr(loc, "auth.local_preview_hint")}
                                </div>
                                <button
                                    class="pc-btn pc-btn-primary"
                                    style="width: 100%; padding: 0.7rem 1rem;"
                                    disabled=move || busy.get()
                                    on:click=on_local_preview_signin
                                >
                                    {move || {
                                        let loc = locale.get();
                                        if busy.get() {
                                            tr(loc, "auth.please_wait")
                                        } else {
                                            tr(loc, "auth.continue_local")
                                        }
                                    }}
                                </button>
                            </>
                        }.into_any()
                    } else if !configured {
                        view! {
                            <div class="pc-alert pc-alert-warn">
                                {tr(loc, "auth.not_configured")}
                            </div>
                        }.into_any()
                    } else if !google_enabled {
                        view! {
                            <div class="pc-alert pc-alert-warn">
                                {tr(loc, "auth.google_unavailable")}
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <button
                                class="pc-btn pc-btn-primary"
                                style="width: 100%; padding: 0.7rem 1rem;"
                                disabled=move || busy.get()
                                on:click=on_google_signin
                            >
                                {move || {
                                    let loc = locale.get();
                                    if busy.get() {
                                        tr(loc, "auth.redirecting_google")
                                    } else {
                                        tr(loc, "auth.continue_google")
                                    }
                                }}
                            </button>
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}
</file>

<file path="crates/paincave-web/src/components/post_ride_modal.rs">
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
</file>

<file path="crates/paincave-web/src/components/live_workout_chart.rs">
//! Interactive SVG workout profile & live 1Hz telemetry chart with layered zone gradients & scrub crosshair.

use leptos::prelude::*;
use paincave_core::protocol::{FlattenedStep, LiveHistoryPoint};

use crate::chart_math::{
    build_workout_profile_polygons, workout_profile_ftp_y, workout_profile_max_watts,
};
use crate::components::analytics_charts::svg_pointer_x;
use crate::i18n::{Locale, tr};
use crate::state_helpers::format_duration_clock;

fn zone_grad_id(fill_hex: &str, hovered: bool) -> &'static str {
    match (fill_hex, hovered) {
        ("#8b857a", false) => "url(#pc-z1)",
        ("#8b857a", true) => "url(#pc-z1-hi)",
        ("#2e7d9b", false) => "url(#pc-z2)",
        ("#2e7d9b", true) => "url(#pc-z2-hi)",
        ("#2d8a5e", false) => "url(#pc-z3)",
        ("#2d8a5e", true) => "url(#pc-z3-hi)",
        ("#c9820a", false) => "url(#pc-z4)",
        ("#c9820a", true) => "url(#pc-z4-hi)",
        ("#d4502a", false) => "url(#pc-z5)",
        ("#d4502a", true) => "url(#pc-z5-hi)",
        ("#b83232", false) => "url(#pc-z6)",
        ("#b83232", true) => "url(#pc-z6-hi)",
        (_, false) => "url(#pc-z7)",
        (_, true) => "url(#pc-z7-hi)",
    }
}

#[component]
pub fn LiveWorkoutChart(
    #[prop(into)] steps: Signal<Vec<FlattenedStep>>,
    #[prop(into)] ftp_watts: Signal<u16>,
    #[prop(into, default = Signal::derive(|| 0_u32))] elapsed_s: Signal<u32>,
    #[prop(into, default = Signal::derive(|| 0_usize))] step_index: Signal<usize>,
    #[prop(into, default = Signal::derive(|| 0_u32))] step_elapsed_s: Signal<u32>,
    #[prop(into, default = Signal::derive(Vec::new))] history: Signal<Vec<LiveHistoryPoint>>,
    #[prop(default = 180.0)] height: f64,
    #[prop(default = true)] interactive: bool,
    #[prop(default = false)] compact: bool,
    #[prop(default = None)] on_step_click: Option<Callback<usize>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let hover_s = RwSignal::new(Option::<f64>::None);
    let pinned_s = RwSignal::new(Option::<f64>::None);
    let active_s = Signal::derive(move || hover_s.get().or_else(|| pinned_s.get()));
    let workout_cursor_s = Memo::new(move |_| {
        let steps = steps.get();
        if let Some(step) = steps.get(step_index.get()) {
            step.start_offset_s.saturating_add(step_elapsed_s.get())
        } else {
            elapsed_s.get()
        }
    });

    let profile = Memo::new(move |_| {
        build_workout_profile_polygons(&steps.get(), ftp_watts.get().max(50), height)
    });

    let live_paths = Memo::new(move |_| {
        let hist = history.get();
        let st = steps.get();
        let (total_s, _) = profile.get();
        let cur_el = f64::from(workout_cursor_s.get());
        let hist_last = hist.last().map_or(0.0, |p| f64::from(p.t_s));
        let x_max = if total_s > 0.0 {
            total_s.max(cur_el).max(hist_last)
        } else {
            cur_el.max(hist_last).max(60.0)
        };
        let step_max = workout_profile_max_watts(&st, ftp_watts.get().max(50));
        let hist_max = hist
            .iter()
            .filter_map(|p| p.watts.max(p.target_watts))
            .map(f64::from)
            .fold(step_max, f64::max)
            .max(100.0);

        let base_y = height - 6.0;
        let mut watts_path = String::new();
        let mut watts_area = String::new();
        let mut target_path = String::new();
        let mut hr_path = String::new();
        let mut first_w = true;
        let mut first_t = true;
        let mut first_hr = true;
        let mut first_wx = 0.0_f64;
        let mut last_wx = 0.0_f64;

        for p in &hist {
            let x = (f64::from(p.t_s) / x_max) * 800.0;
            if let Some(w) = p.watts {
                let y = height - (f64::from(w) / hist_max) * (height - 16.0) - 6.0;
                watts_path.push_str(&format!(
                    "{}{x:.1},{y:.1} ",
                    if first_w { "M" } else { "L" }
                ));
                if first_w {
                    first_wx = x;
                }
                last_wx = x;
                first_w = false;
            }
            if let Some(tw) = p.target_watts {
                let y = height - (f64::from(tw) / hist_max) * (height - 16.0) - 6.0;
                target_path.push_str(&format!(
                    "{}{x:.1},{y:.1} ",
                    if first_t { "M" } else { "L" }
                ));
                first_t = false;
            }
            if let Some(hr) = p.hr_bpm {
                let hr_norm = ((f64::from(hr) - 60.0) / 145.0).clamp(0.0, 1.0);
                let y = height - hr_norm * (height - 18.0) - 7.0;
                hr_path.push_str(&format!(
                    "{}{x:.1},{y:.1} ",
                    if first_hr { "M" } else { "L" }
                ));
                first_hr = false;
            }
        }
        if !watts_path.is_empty() && last_wx > first_wx {
            watts_area =
                format!("{watts_path} L{last_wx:.1},{base_y:.1} L{first_wx:.1},{base_y:.1} Z");
        }
        (watts_path, watts_area, target_path, hr_path, x_max)
    });

    let viewbox = format!("0 0 800 {height:.0}");
    let wrap_class = if compact {
        "pc-chart-wrap pc-chart-compact"
    } else {
        "pc-chart-wrap"
    };

    view! {
        <div
            class=wrap_class
            tabindex="0"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    hover_s.set(None);
                    pinned_s.set(None);
                }
            }
        >
            <svg
                viewBox=viewbox
                class="pc-svg-responsive"
                role="img"
                aria-label="Workout profile and telemetry"
                style=if interactive { "cursor: crosshair;" } else { "" }
                on:mousemove=move |ev| {
                    if interactive && let Some(px) = svg_pointer_x(&ev, 800.0) {
                        let (_, _, _, _, x_max) = live_paths.get_untracked();
                        hover_s.set(Some((px / 800.0) * x_max));
                    }
                }
                on:mouseleave=move |_| hover_s.set(None)
                on:click=move |ev| {
                    if interactive && let Some(px) = svg_pointer_x(&ev, 800.0) {
                        let (_, _, _, _, x_max) = live_paths.get_untracked();
                        let t = (px / 800.0) * x_max;
                        pinned_s.update(|cur| {
                            *cur = if cur.is_some_and(|v| (v - t).abs() < 3.0) {
                                None
                            } else {
                                Some(t)
                            };
                        });
                        if let Some(cb) = on_step_click
                            && let Some(step) = steps.get_untracked().into_iter().find(|step| {
                                let start = f64::from(step.start_offset_s);
                                let end = start + f64::from(step.duration_s);
                                t >= start && t < end
                            })
                        {
                            cb.run(step.step_index);
                        }
                    }
                }
            >
                <defs>
                    <linearGradient id="pc-z1" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#8b857a" stop-opacity="0.58" /><stop offset="100%" stop-color="#8b857a" stop-opacity="0.16" /></linearGradient>
                    <linearGradient id="pc-z1-hi" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#8b857a" stop-opacity="0.88" /><stop offset="100%" stop-color="#8b857a" stop-opacity="0.34" /></linearGradient>
                    <linearGradient id="pc-z2" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2e7d9b" stop-opacity="0.62" /><stop offset="100%" stop-color="#2e7d9b" stop-opacity="0.18" /></linearGradient>
                    <linearGradient id="pc-z2-hi" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2e7d9b" stop-opacity="0.90" /><stop offset="100%" stop-color="#2e7d9b" stop-opacity="0.38" /></linearGradient>
                    <linearGradient id="pc-z3" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2d8a5e" stop-opacity="0.64" /><stop offset="100%" stop-color="#2d8a5e" stop-opacity="0.18" /></linearGradient>
                    <linearGradient id="pc-z3-hi" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2d8a5e" stop-opacity="0.90" /><stop offset="100%" stop-color="#2d8a5e" stop-opacity="0.38" /></linearGradient>
                    <linearGradient id="pc-z4" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#c9820a" stop-opacity="0.66" /><stop offset="100%" stop-color="#c9820a" stop-opacity="0.20" /></linearGradient>
                    <linearGradient id="pc-z4-hi" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#c9820a" stop-opacity="0.92" /><stop offset="100%" stop-color="#c9820a" stop-opacity="0.40" /></linearGradient>
                    <linearGradient id="pc-z5" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#d4502a" stop-opacity="0.68" /><stop offset="100%" stop-color="#d4502a" stop-opacity="0.22" /></linearGradient>
                    <linearGradient id="pc-z5-hi" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#d4502a" stop-opacity="0.92" /><stop offset="100%" stop-color="#d4502a" stop-opacity="0.42" /></linearGradient>
                    <linearGradient id="pc-z6" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#b83232" stop-opacity="0.72" /><stop offset="100%" stop-color="#b83232" stop-opacity="0.24" /></linearGradient>
                    <linearGradient id="pc-z6-hi" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#b83232" stop-opacity="0.94" /><stop offset="100%" stop-color="#b83232" stop-opacity="0.44" /></linearGradient>
                    <linearGradient id="pc-z7" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#6e4499" stop-opacity="0.72" /><stop offset="100%" stop-color="#6e4499" stop-opacity="0.24" /></linearGradient>
                    <linearGradient id="pc-z7-hi" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#6e4499" stop-opacity="0.94" /><stop offset="100%" stop-color="#6e4499" stop-opacity="0.44" /></linearGradient>
                    <linearGradient id="pc-live-area" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stop-color="#2d6a4f" stop-opacity="0.32" />
                        <stop offset="100%" stop-color="#2d6a4f" stop-opacity="0.03" />
                    </linearGradient>
                </defs>

                // Subtle gridlines + 100% FTP reference line
                {move || {
                    let ftp_y = workout_profile_ftp_y(&steps.get(), ftp_watts.get().max(50), height);
                    let mid_y = (height - 6.0) * 0.52;
                    view! {
                        <>
                            <line
                                x1="0"
                                y1=format!("{mid_y:.1}")
                                x2="800"
                                y2=format!("{mid_y:.1}")
                                stroke="var(--pc-chart-grid)"
                                stroke-width="0.8"
                            />
                            <line
                                x1="0"
                                y1=format!("{ftp_y:.1}")
                                x2="800"
                                y2=format!("{ftp_y:.1}")
                                stroke="var(--pc-ochre)"
                                stroke-width="1"
                                stroke-opacity="0.55"
                                stroke-dasharray="4 4"
                            />
                            {(!compact).then(|| view! {
                                <text
                                    x="764"
                                    y=format!("{:.1}", (ftp_y - 3.5).max(11.0))
                                    font-size="9.5"
                                    font-weight="600"
                                    fill="var(--pc-ochre)"
                                >"FTP"</text>
                            })}
                        </>
                    }
                }}

                <line
                    x1="0"
                    y1=format!("{:.1}", height - 6.0)
                    x2="800"
                    y2=format!("{:.1}", height - 6.0)
                    stroke="var(--pc-chart-zero)"
                    stroke-width="1.2"
                />

                {move || {
                    let cur_sec = active_s.get().map(|s| s.round() as u32);
                    let (total_s, polys) = profile.get();
                    let has_polys = !polys.is_empty();
                    let total_u32 = total_s.round() as u32;
                    view! {
                        <>
                            {polys.into_iter().map(|poly| {
                                let is_hovered = cur_sec.is_some_and(|t| t >= poly.start_s && t <= poly.end_s);
                                let fill_url = zone_grad_id(poly.fill_hex, is_hovered);
                                view! {
                                    <>
                                        <polygon
                                            points=poly.points_attr
                                            fill=fill_url
                                            stroke="rgba(255,255,255,0.42)"
                                            stroke-width="0.6"
                                        />
                                        <path
                                            d=poly.top_line_attr
                                            fill="none"
                                            stroke=poly.fill_hex
                                            stroke-width=if is_hovered { "2.8" } else { "2.0" }
                                            stroke-linecap="round"
                                        />
                                    </>
                                }
                            }).collect_view()}
                            {(!compact && has_polys && total_u32 >= 60).then(|| view! {
                                <>
                                    <text x="6" y=format!("{:.1}", height - 9.0) font-size="9" fill="var(--pc-chart-axis)">"0:00"</text>
                                    <text x="386" y=format!("{:.1}", height - 9.0) font-size="9" fill="var(--pc-chart-axis)">{format_duration_clock(total_u32 / 2)}</text>
                                    <text x="760" y=format!("{:.1}", height - 9.0) font-size="9" fill="var(--pc-chart-axis)">{format_duration_clock(total_u32)}</text>
                                </>
                            })}
                        </>
                    }
                }}

                {move || {
                    let (watts_path, watts_area, target_path, hr_path, x_max) = live_paths.get();
                    let cur_s = workout_cursor_s.get();
                    let cursor_x = if cur_s > 0 {
                        Some(((f64::from(cur_s) / x_max) * 800.0).clamp(0.0, 800.0))
                    } else {
                        None
                    };
                    let hover_x = active_s.get().map(|s| ((s / x_max) * 800.0).clamp(0.0, 800.0));
                    let has_polys = profile.with(|(_, polys)| !polys.is_empty());
                    let no_steps_no_hist = !has_polys && watts_path.is_empty();
                    let loc = locale.get();
                    view! {
                        <>
                            {no_steps_no_hist.then(|| view! {
                                <text
                                    x="400"
                                    y=format!("{:.1}", height * 0.52)
                                    text-anchor="middle"
                                    font-size="12"
                                    fill="var(--pc-text-muted)"
                                >{tr(loc, "ride.chart_empty_prompt")}</text>
                            })}
                            {(!watts_area.is_empty()).then(|| view! {
                                <path d=watts_area fill="url(#pc-live-area)" stroke="none" />
                            })}
                            {(!target_path.is_empty()).then(|| view! {
                                <path
                                    d=target_path
                                    fill="none"
                                    stroke="var(--pc-ochre)"
                                    stroke-width="1.8"
                                    stroke-dasharray="4 3"
                                />
                            })}
                            {(!watts_path.is_empty()).then(|| view! {
                                <path
                                    d=watts_path
                                    fill="none"
                                    stroke="var(--pc-accent)"
                                    stroke-width="2.4"
                                    stroke-linejoin="round"
                                />
                            })}
                            {(!hr_path.is_empty()).then(|| view! {
                                <path
                                    d=hr_path
                                    fill="none"
                                    stroke="var(--pc-rust)"
                                    stroke-width="1.8"
                                    stroke-opacity="0.88"
                                />
                            })}
                            {cursor_x.map(|cx| view! {
                                <line
                                    x1=format!("{cx:.1}")
                                    y1="4"
                                    x2=format!("{cx:.1}")
                                    y2=format!("{:.1}", height - 6.0)
                                    stroke="var(--pc-accent)"
                                    stroke-width="2"
                                />
                            })}
                            {hover_x.map(|hx| view! {
                                <line
                                    x1=format!("{hx:.1}")
                                    y1="4"
                                    x2=format!("{hx:.1}")
                                    y2=format!("{:.1}", height - 6.0)
                                    stroke="var(--pc-chart-cursor)"
                                    stroke-width="1.4"
                                    stroke-dasharray="3 2"
                                />
                            })}
                        </>
                    }
                }}
            </svg>

            {move || {
                if !interactive {
                    return None;
                }
                let loc = locale.get();
                let s_opt = active_s.get();
                if compact && s_opt.is_none() {
                    return None;
                }
                let (_, polys) = profile.get();
                let hist = history.get();
                Some(match s_opt {
                    Some(sec_f) => {
                        let sec = sec_f.round() as u32;
                        let step = polys.into_iter().find(|p| sec >= p.start_s && sec <= p.end_s);
                        let sample = hist.iter().min_by_key(|h| h.t_s.abs_diff(sec)).filter(|h| h.t_s.abs_diff(sec) <= 10).cloned();
                        view! {
                            <div class="pc-hover-bar">
                                <div class="pc-row">
                                    <strong>{format_duration_clock(sec)}</strong>
                                    {step.map(|st| {
                                        let dur = st.end_s.saturating_sub(st.start_s);
                                        let target_desc = match (st.watts_start, st.watts_end, st.grade_pct) {
                                            (Some(a), Some(b), _) if a != b => format!("{a} → {b} W"),
                                            (Some(a), _, _) => format!("{a} W"),
                                            (_, _, Some(g)) => format!("{g:.1}%"),
                                            _ => st.mode_label.to_owned(),
                                        };
                                        view! {
                                            <>
                                                <span class="pc-pill" style=format!("border-color: {}; color: {};", st.fill_hex, st.fill_hex)>{st.zone_label}</span>
                                                <strong>{st.label}</strong>
                                                <span class="pc-muted">{format!("({})", format_duration_clock(dur))}</span>
                                                <span>{target_desc}</span>
                                                {st.ftp_pct.map(|p| view! { <span class="pc-muted">{format!("{p}% FTP")}</span> })}
                                                {st.cadence_rpm.map(|rpm| view! { <span class="pc-muted">{format!("{rpm} rpm")}</span> })}
                                            </>
                                        }
                                    })}
                                    {sample.map(|smp| view! {
                                        <>
                                            {smp.watts.map(|w| view! { <span class="pc-pill pc-pill-green">{format!("{} {w} W", tr(loc, "common.actual"))}</span> })}
                                            {smp.hr_bpm.map(|hr| view! { <span class="pc-pill pc-pill-red">{format!("{hr} bpm")}</span> })}
                                        </>
                                    })}
                                </div>
                                {pinned_s.get().map(|_| view! {
                                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_s.set(None)>{tr(loc, "chart.unpin")}</button>
                                })}
                            </div>
                        }.into_any()
                    }
                    None => view! {
                        <div class="pc-hover-bar">
                            <span class="pc-muted">{tr(loc, "chart.hover_hint")}</span>
                        </div>
                    }.into_any(),
                })
            }}
        </div>
    }
}
</file>

<file path="crates/paincave-web/src/state_helpers.rs">
//! Pure-Rust frontend routing, formatting, Garmin backfill chunking, and cadence helpers.

use chrono::{Duration, NaiveDate};

/// Top-level application route state mapped to `window.location.hash`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppRoute {
    #[default]
    Overview,
    Workouts,
    Calendar,
    Trends,
    Measurements,
    Settings,
    TrainerRide,
    TrainerRoutes,
    TrainerBridge,
}

impl AppRoute {
    /// Parse a hash fragment like `#workouts` or `#trainer/routes`.
    pub fn from_hash(raw: &str) -> Self {
        let clean = raw.trim().trim_start_matches('#').trim_start_matches('/');
        match clean {
            "" | "overview" => Self::Overview,
            "workouts" => Self::Workouts,
            "calendar" => Self::Calendar,
            "trends" => Self::Trends,
            "measurements" => Self::Measurements,
            "settings" => Self::Settings,
            "trainer" | "trainer/ride" => Self::TrainerRide,
            "trainer/routes" => Self::TrainerRoutes,
            "trainer/bridge" => Self::TrainerBridge,
            _ => Self::Overview,
        }
    }

    /// Serialize route into URL hash string.
    pub fn to_hash(&self) -> &'static str {
        match self {
            Self::Overview => "#overview",
            Self::Calendar => "#calendar",
            Self::Workouts => "#workouts",
            Self::Trends => "#trends",
            Self::Measurements => "#measurements",
            Self::Settings => "#settings",
            Self::TrainerRide => "#trainer/ride",
            Self::TrainerRoutes => "#trainer/routes",
            Self::TrainerBridge => "#trainer/bridge",
        }
    }

    /// True if currently inside the dedicated `#trainer/*` workspace.
    pub fn is_trainer(&self) -> bool {
        matches!(
            self,
            Self::TrainerRide | Self::TrainerRoutes | Self::TrainerBridge
        )
    }
}

/// Sanitize `returnTo` query parameter so open-redirects (`//evil`) are blocked.
pub fn sanitize_return_to(raw: Option<&str>) -> String {
    match raw {
        Some(s) if s.starts_with('/') && !s.starts_with("//") => s.to_owned(),
        _ => "/".to_owned(),
    }
}

/// Suppress redundant SIM mode text banners (`"SIM Mode (N% difficulty)"`).
pub fn is_synthetic_sim_cue(cue: &str) -> bool {
    let trimmed = cue.trim();
    trimmed.starts_with("SIM Mode (") && trimmed.ends_with(" difficulty)")
}

/// Live cadence guidance badge text + state relative to step target RPM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CadenceFeedback {
    OnTarget,
    SpinUp(u16),
    Ease(u16),
}

/// Evaluate live cadence against `[target - 5 .. target + 5]`.
pub fn evaluate_cadence_feedback(actual_rpm: u16, target_rpm: u16) -> CadenceFeedback {
    let diff = i32::from(actual_rpm) - i32::from(target_rpm);
    if diff.abs() <= 5 {
        CadenceFeedback::OnTarget
    } else if diff < 0 {
        CadenceFeedback::SpinUp((-diff) as u16)
    } else {
        CadenceFeedback::Ease(diff as u16)
    }
}

/// Format seconds as `MM:SS` or `H:MM:SS`.
pub fn format_duration_clock(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub const KG_TO_LB: f64 = 2.2046226218;
pub const KM_TO_MI: f64 = 0.6213711922;

pub fn is_imperial(units: &str) -> bool {
    units.trim().eq_ignore_ascii_case("imperial")
}

pub fn kg_to_display_weight(weight_kg: f64, units: &str) -> f64 {
    if is_imperial(units) {
        weight_kg * KG_TO_LB
    } else {
        weight_kg
    }
}

pub fn display_weight_to_kg(weight: f64, units: &str) -> f64 {
    if is_imperial(units) {
        weight / KG_TO_LB
    } else {
        weight
    }
}

pub fn pace_s_per_km_to_display(pace_s_per_km: f64, units: &str) -> f64 {
    if is_imperial(units) {
        pace_s_per_km / KM_TO_MI
    } else {
        pace_s_per_km
    }
}

pub fn pace_s_per_display_to_km(pace: f64, units: &str) -> f64 {
    if is_imperial(units) {
        pace * KM_TO_MI
    } else {
        pace
    }
}

pub fn format_pace_for_units(sec_per_km: f64, units: &str) -> String {
    let sec = if is_imperial(units) {
        sec_per_km / KM_TO_MI
    } else {
        sec_per_km
    };
    if !sec.is_finite() || sec <= 0.0 {
        return "--".to_owned();
    }
    let rounded = sec.round() as u32;
    if is_imperial(units) {
        format!("{}:{:02}/mi", rounded / 60, rounded % 60)
    } else {
        format!("{}:{:02}/km", rounded / 60, rounded % 60)
    }
}

/// Format pace in seconds/km as `M:SS/km`.
pub fn format_pace_per_km(sec_per_km: f64) -> String {
    if !sec_per_km.is_finite() || sec_per_km <= 0.0 {
        return "--".to_owned();
    }
    let rounded = sec_per_km.round() as u32;
    format!("{}:{:02}/km", rounded / 60, rounded % 60)
}

/// Split `[start .. end]` into 7-day chunks for rate-limit-safe Garmin history imports.
pub fn build_date_chunks(start_day: &str, end_day: &str, chunk_days: i64) -> Vec<(String, String)> {
    let Ok(start) = NaiveDate::parse_from_str(start_day, "%Y-%m-%d") else {
        return Vec::new();
    };
    let Ok(end) = NaiveDate::parse_from_str(end_day, "%Y-%m-%d") else {
        return Vec::new();
    };
    if start > end {
        return Vec::new();
    }
    let span = chunk_days.max(1);
    let mut chunks = Vec::new();
    let mut cur = start;
    while cur <= end {
        let next_end = (cur + Duration::days(span - 1)).min(end);
        chunks.push((
            cur.format("%Y-%m-%d").to_string(),
            next_end.format("%Y-%m-%d").to_string(),
        ));
        cur = next_end + Duration::days(1);
    }
    chunks
}

/// Compute exponential backoff delay matching legacy `BridgeClient`.
pub fn bridge_reconnect_delay_ms(attempt: u32) -> u32 {
    let shift = attempt.min(4);
    (500u32.saturating_mul(1u32 << shift)).min(10_000)
}

/// Version update tracker: only triggers reload once the workout clock is `"idle"`.
#[derive(Debug, Clone, Default)]
pub struct UpdateTracker {
    pub initial_sha: Option<String>,
    pub pending_reload_sha: Option<String>,
}

impl UpdateTracker {
    /// Observe a `/api/version` SHA and return `true` when safe to reload immediately.
    pub fn observe_sha(&mut self, build_sha: &str, is_idle: bool) -> bool {
        if build_sha.is_empty() {
            return false;
        }
        match &self.initial_sha {
            None => {
                self.initial_sha = Some(build_sha.to_owned());
                false
            }
            Some(init) if init != build_sha => {
                self.pending_reload_sha = Some(build_sha.to_owned());
                is_idle
            }
            Some(_) => false,
        }
    }

    /// Check whether a pending reload can execute now that workout became idle.
    pub fn poll_idle_reload(&self, is_idle: bool) -> bool {
        is_idle && self.pending_reload_sha.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imperial_weight_and_pace_convert_both_ways() {
        let weight_lb = kg_to_display_weight(72.0, "imperial");
        assert!((weight_lb - 158.7).abs() < 0.1);
        assert!((display_weight_to_kg(weight_lb, "imperial") - 72.0).abs() < 0.01);

        let pace_per_mile = pace_s_per_km_to_display(300.0, "imperial");
        assert!((pace_per_mile - 482.803).abs() < 0.01);
        assert!((pace_s_per_display_to_km(pace_per_mile, "imperial") - 300.0).abs() < 0.01);
        assert_eq!(format_pace_for_units(300.0, "imperial"), "8:03/mi");
        assert_eq!(format_pace_for_units(300.0, "metric"), "5:00/km");
    }

    #[test]
    fn routes_and_chunks_and_update_tracker_work() {
        assert_eq!(AppRoute::from_hash(""), AppRoute::Overview);
        assert_eq!(AppRoute::from_hash("#overview"), AppRoute::Overview);
        assert_eq!(AppRoute::from_hash("#measurements"), AppRoute::Measurements);
        assert_eq!(
            AppRoute::from_hash("#trainer/routes"),
            AppRoute::TrainerRoutes
        );
        assert!(AppRoute::TrainerRide.is_trainer());
        assert!(!AppRoute::Trends.is_trainer());

        assert_eq!(
            sanitize_return_to(Some("/oauth/authorize?a=1")),
            "/oauth/authorize?a=1"
        );
        assert_eq!(sanitize_return_to(Some("//evil.test")), "/");

        assert!(is_synthetic_sim_cue("SIM Mode (75% difficulty)"));
        assert!(!is_synthetic_sim_cue("Hold 95 rpm"));

        assert_eq!(evaluate_cadence_feedback(90, 90), CadenceFeedback::OnTarget);
        assert_eq!(
            evaluate_cadence_feedback(78, 90),
            CadenceFeedback::SpinUp(12)
        );
        assert_eq!(
            evaluate_cadence_feedback(102, 90),
            CadenceFeedback::Ease(12)
        );

        let chunks = build_date_chunks("2026-01-01", "2026-01-15", 7);
        assert_eq!(chunks.len(), 3);
        assert_eq!(
            chunks[0],
            ("2026-01-01".to_owned(), "2026-01-07".to_owned())
        );
        assert_eq!(
            chunks[2],
            ("2026-01-15".to_owned(), "2026-01-15".to_owned())
        );

        let mut tr = UpdateTracker::default();
        assert!(!tr.observe_sha("sha1", true));
        assert!(!tr.observe_sha("sha2", false));
        assert!(tr.poll_idle_reload(true));
    }
}
</file>

<file path="crates/paincave-web/src/components/analytics_charts.rs">
//! Interactive pure-Rust SVG charts (PMC, MMP, Weekly Bars, Ride Timeseries) with hover crosshairs & drag-range stats.

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use wasm_bindgen::JsCast;

use crate::api::{BiometricsDayRow, DailyPmcRow, MmpRow, RideTimeseriesPoint, WeeklyRollupRow};
use crate::chart_math::{
    MmpInputPoint, PmcInputPoint, build_mmp_svg_path, build_pmc_svg, compute_mmp_range_stats,
    compute_pmc_range_stats, compute_timeseries_range_stats, find_nearest_x_index,
    format_mmp_duration, tsb_form_label,
};
use crate::i18n::{Locale, tr};
use crate::state_helpers::format_duration_clock;

/// Convert a browser mouse event on an `<svg>` into horizontal `viewBox` coordinates (`0..=viewbox_w`).
pub fn svg_pointer_x(ev: &web_sys::MouseEvent, viewbox_w: f64) -> Option<f64> {
    let target = ev.current_target()?;
    let el = target.dyn_ref::<web_sys::Element>()?;
    let rect = el.get_bounding_client_rect();
    let w = rect.width();
    if w <= 0.0 {
        return None;
    }
    let rel = ((f64::from(ev.client_x()) - rect.left()) / w).clamp(0.0, 1.0);
    Some(rel * viewbox_w)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WeeklyMetric {
    Tss,
    Hours,
    WorkKj,
}

#[component]
pub fn HrvChart(
    #[prop(into)] points: Signal<Vec<BiometricsDayRow>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let hover_idx = RwSignal::new(Option::<usize>::None);
    view! {
        {move || {
            let loc = locale.get();
            let mut hrv: Vec<(String, f64, Option<String>)> = points
                .get()
                .into_iter()
                .filter_map(|row| {
                    row.hrv_rmssd_ms
                        .map(|value| (row.day, value, row.source))
                })
                .collect();
            hrv.sort_by(|a, b| a.0.cmp(&b.0));
            if hrv.is_empty() {
                return view! {
                    <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_hrv")}</p>
                }.into_any();
            }

            let values: Vec<f64> = hrv.iter().map(|(_, value, _)| *value).collect();
            let raw_min = values.iter().copied().fold(f64::INFINITY, f64::min);
            let raw_max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let min_val = (((raw_min - 5.0) / 5.0).floor() * 5.0).max(0.0);
            let max_val = (((raw_max + 5.0) / 5.0).ceil() * 5.0).max(min_val + 10.0);
            let span = max_val - min_val;
            let count = hrv.len();
            let coords: Vec<(String, f64, f64, f64, Option<String>)> = hrv
                .iter()
                .enumerate()
                .map(|(index, (day, value, source))| {
                    let x = if count == 1 {
                        392.0
                    } else {
                        36.0 + (index as f64 / (count - 1) as f64) * 712.0
                    };
                    let y = 14.0 + ((max_val - value) / span) * 176.0;
                    (day.clone(), x, y, *value, source.clone())
                })
                .collect();
            let path = coords
                .iter()
                .enumerate()
                .map(|(index, (_, x, y, _, _))| {
                    format!("{} {:.1} {:.1}", if index == 0 { "M" } else { "L" }, x, y)
                })
                .collect::<Vec<_>>()
                .join(" ");
            let first_day = coords.first().map(|point| point.0.clone()).unwrap_or_default();
            let mid_day = coords
                .get(coords.len() / 2)
                .map(|point| point.0.clone())
                .unwrap_or_default();
            let last_day = coords.last().map(|point| point.0.clone()).unwrap_or_default();
            let latest = coords.last().map(|point| point.3).unwrap_or_default();
            let xs: Vec<f64> = coords.iter().map(|point| point.1).collect();
            let xs_move = xs.clone();
            let active_hover = hover_idx
                .get()
                .and_then(|index| coords.get(index).cloned());

            view! {
                <>
                    <div class="pc-between" style="margin-bottom: 0.35rem; font-size: 0.78rem;">
                        <div class="pc-row">
                            <span class="pc-pill pc-pill-green">{tr(loc, "chart.hrv_source_polar")}</span>
                            <span class="pc-pill pc-pill-blue">{tr(loc, "chart.hrv_source_other")}</span>
                        </div>
                        <strong>{format!("{latest:.0} ms")}</strong>
                    </div>
                    <svg
                        viewBox="0 0 760 210"
                        class="pc-svg-responsive"
                        role="img"
                        aria-label="RMSSD HRV Trend"
                        on:mousemove=move |ev| {
                            if let Some(px) = svg_pointer_x(&ev, 760.0) {
                                hover_idx.set(find_nearest_x_index(&xs_move, px));
                            }
                        }
                        on:mouseleave=move |_| hover_idx.set(None)
                    >
                        <text x="38" y="10" fill="var(--pc-muted)" font-size="10">{tr(loc, "chart.hrv_axis")}</text>
                        <line x1="36" y1="14" x2="748" y2="14" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="102" x2="748" y2="102" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="190" x2="748" y2="190" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="14" x2="36" y2="190" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <text x="38" y="27" fill="var(--pc-muted)" font-size="9">{format!("{max_val:.0}")}</text>
                        <text x="38" y="188" fill="var(--pc-muted)" font-size="9">{format!("{min_val:.0}")}</text>
                        <text x="38" y="208" fill="var(--pc-muted)" font-size="11">{first_day}</text>
                        <text x="392" y="208" fill="var(--pc-muted)" font-size="11" text-anchor="middle">{mid_day}</text>
                        <text x="748" y="208" fill="var(--pc-muted)" font-size="11" text-anchor="end">{last_day}</text>
                        <path d=path fill="none" stroke="var(--pc-accent)" stroke-width="2.4" />
                        {coords.into_iter().map(|(day, x, y, value, source)| {
                            let fill = if source.as_deref() == Some("polar_h10") {
                                "#387556"
                            } else {
                                "#2c6478"
                            };
                            view! {
                                <circle
                                    cx=x
                                    cy=y
                                    r="4"
                                    fill=fill
                                    stroke="var(--pc-bg)"
                                    stroke-width="1.5"
                                >
                                    <title>{format!("{day}: {value:.0} ms")}</title>
                                </circle>
                            }
                        }).collect_view()}
                    </svg>
                    <div class="pc-hover-bar">
                        {match active_hover {
                            Some((day, _x, _y, value, source)) => view! {
                                <div class="pc-row">
                                    <strong>{day}</strong>
                                    <span class="pc-pill pc-pill-green">{format!("{value:.0} ms")}</span>
                                    <span class="pc-muted">{if source.as_deref() == Some("polar_h10") { "Polar H10" } else { "Garmin / Other" }}</span>
                                </div>
                            }.into_any(),
                            None => view! {
                                <span class="pc-muted">{tr(loc, "chart.hrv_hover_hint")}</span>
                            }.into_any(),
                        }}
                    </div>
                </>
            }.into_any()
        }}
    }
}

#[component]
pub fn PmcChart(
    #[prop(into)] points: Signal<Vec<DailyPmcRow>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let show_ctl = RwSignal::new(true);
    let show_atl = RwSignal::new(true);
    let show_tsb = RwSignal::new(true);
    let hover_idx = RwSignal::new(Option::<usize>::None);
    let pinned_idx = RwSignal::new(Option::<usize>::None);
    let drag_start = RwSignal::new(Option::<usize>::None);
    let drag_cur = RwSignal::new(Option::<usize>::None);
    let range_sel = RwSignal::new(Option::<(usize, usize)>::None);

    let inputs_memo = Memo::new(move |_| {
        points
            .get()
            .into_iter()
            .map(|r| PmcInputPoint {
                day: r.day,
                total_tss: r.total_tss,
                ctl: r.ctl,
                atl: r.atl,
                tsb: r.tsb,
            })
            .collect::<Vec<_>>()
    });
    let geom = Memo::new(move |_| build_pmc_svg(&inputs_memo.get()));

    let active_idx = Signal::derive(move || hover_idx.get().or_else(|| pinned_idx.get()));
    let active_range = Signal::derive(move || {
        drag_start
            .get()
            .zip(drag_cur.get())
            .map(|(a, b)| (a.min(b), a.max(b)))
            .filter(|(a, b)| a != b)
            .or_else(|| range_sel.get())
    });

    view! {
        <div
            class="pc-chart-wrap"
            tabindex="0"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    hover_idx.set(None);
                    pinned_idx.set(None);
                    drag_start.set(None);
                    drag_cur.set(None);
                    range_sel.set(None);
                }
            }
        >
            {move || {
                let pts = points.get();
                let inputs = inputs_memo.get();
                let loc = locale.get();
                if pts.is_empty() {
                    return view! {
                        <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_pmc")}</p>
                    }.into_any();
                }
                let g = geom.get();
                let xs: Vec<f64> = g.coords.iter().map(|c| c.0).collect();
                let xs_down = xs.clone();
                let xs_move = xs.clone();
                let xs_up = xs;

                let y_of = |v: f64| -> f64 { 14.0 + ((g.max_val - v) / g.span) * 176.0 };
                let mid_val = g.max_val - g.span * 0.5;
                let first_day = pts.first().map(|p| p.day.clone()).unwrap_or_default();
                let mid_day = pts.get(pts.len() / 2).map(|p| p.day.clone()).unwrap_or_default();
                let last_day = pts.last().map(|p| p.day.clone()).unwrap_or_default();

                let valid_range = active_range
                    .get()
                    .filter(|&(a, b)| a < b && b < pts.len() && b < g.coords.len());
                let range_stats = valid_range
                    .and_then(|(lo, hi)| compute_pmc_range_stats(&inputs, lo, hi));
                let range_rect = valid_range.and_then(|(lo, hi)| {
                    let x0 = g.coords.get(lo)?.0;
                    let x1 = g.coords.get(hi)?.0;
                    Some((x0.min(x1), (x1 - x0).abs().max(2.0)))
                });

                let sel_idx = if valid_range.is_none() {
                    active_idx.get().filter(|&i| i < pts.len() && i < g.coords.len())
                } else {
                    None
                };
                let sel_pt = sel_idx.and_then(|i| pts.get(i).cloned());
                let sel_x = sel_idx.and_then(|i| g.coords.get(i).map(|c| c.0));

                view! {
                    <>
                        <div class="pc-between" style="margin-bottom: 0.35rem; font-size: 0.78rem; flex-wrap: wrap; gap: 0.35rem;">
                            <div class="pc-row">
                                <button
                                    type="button"
                                    class=move || if show_ctl.get() { "pc-pill pc-pill-blue" } else { "pc-pill" }
                                    style="cursor: pointer;"
                                    on:click=move |_| show_ctl.update(|v| *v = !*v)
                                >{tr(loc, "chart.ctl_legend")}</button>
                                <button
                                    type="button"
                                    class=move || if show_atl.get() { "pc-pill pc-pill-amber" } else { "pc-pill" }
                                    style="cursor: pointer;"
                                    on:click=move |_| show_atl.update(|v| *v = !*v)
                                >{tr(loc, "chart.atl_legend")}</button>
                                <button
                                    type="button"
                                    class=move || if show_tsb.get() { "pc-pill pc-pill-green" } else { "pc-pill" }
                                    style="cursor: pointer;"
                                    on:click=move |_| show_tsb.update(|v| *v = !*v)
                                >{tr(loc, "chart.tsb_legend")}</button>
                            </div>
                            <span class="pc-muted" style="font-size: 0.74rem;">
                                {tr(loc, "chart.range_hint")}
                            </span>
                        </div>

                        <svg
                            viewBox="0 0 760 210"
                            class="pc-svg-responsive"
                            role="img"
                            aria-label="PMC Chart"
                            style="cursor: crosshair; user-select: none; -webkit-user-select: none;"
                            on:mousedown=move |ev| {
                                if ev.button() == 0 && let Some(px) = svg_pointer_x(&ev, 760.0) {
                                    let idx = find_nearest_x_index(&xs_down, px);
                                    drag_start.set(idx);
                                    drag_cur.set(idx);
                                }
                            }
                            on:mousemove=move |ev| {
                                if let Some(px) = svg_pointer_x(&ev, 760.0) {
                                    let idx = find_nearest_x_index(&xs_move, px);
                                    hover_idx.set(idx);
                                    if drag_start.get_untracked().is_some() {
                                        drag_cur.set(idx);
                                    }
                                }
                            }
                            on:mouseup=move |ev| {
                                if let Some(a) = drag_start.get_untracked() {
                                    let b = svg_pointer_x(&ev, 760.0)
                                        .and_then(|px| find_nearest_x_index(&xs_up, px))
                                        .or_else(|| drag_cur.get_untracked())
                                        .unwrap_or(a);
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    } else {
                                        range_sel.set(None);
                                        pinned_idx.update(|cur| {
                                            *cur = if *cur == Some(a) { None } else { Some(a) };
                                        });
                                    }
                                }
                            }
                            on:mouseleave=move |_| {
                                hover_idx.set(None);
                                if let (Some(a), Some(b)) = (drag_start.get_untracked(), drag_cur.get_untracked()) {
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    }
                                }
                            }
                        >
                            // Gridlines & axis labels
                            <line x1="36" y1="14" x2="748" y2="14" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="36" y1="102" x2="748" y2="102" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line
                                x1="36"
                                y1=format!("{:.1}", g.zero_y)
                                x2="748"
                                y2=format!("{:.1}", g.zero_y)
                                stroke="var(--pc-chart-zero)"
                                stroke-width="1"
                                stroke-dasharray="3 3"
                            />
                            <text x="4" y="18" font-size="10" fill="var(--pc-chart-axis)">{format!("{:.0}", g.max_val)}</text>
                            <text x="4" y="106" font-size="10" fill="var(--pc-chart-axis)">{format!("{mid_val:.0}")}</text>
                            <text x="36" y="205" font-size="10" fill="var(--pc-chart-axis)">{first_day}</text>
                            <text x="372" y="205" font-size="10" fill="var(--pc-chart-axis)">{mid_day}</text>
                            <text x="688" y="205" font-size="10" fill="var(--pc-chart-axis)">{last_day}</text>

                            {range_rect.map(|(rx, rw)| view! {
                                <>
                                    <rect
                                        x=format!("{rx:.1}")
                                        y="14"
                                        width=format!("{rw:.1}")
                                        height="176"
                                        fill="rgba(45, 106, 79, 0.14)"
                                        stroke="rgba(45, 106, 79, 0.45)"
                                        stroke-width="1"
                                    />
                                    <line x1=format!("{rx:.1}") y1="14" x2=format!("{rx:.1}") y2="190" stroke="var(--pc-accent)" stroke-width="1.5" />
                                    <line x1=format!("{:.1}", rx + rw) y1="14" x2=format!("{:.1}", rx + rw) y2="190" stroke="var(--pc-accent)" stroke-width="1.5" />
                                </>
                            })}

                            {show_tsb.get().then(|| view! {
                                <path d=g.tsb_path fill="none" stroke="#387556" stroke-width="1.8" />
                            })}
                            {show_atl.get().then(|| view! {
                                <path d=g.atl_path fill="none" stroke="#8f5f14" stroke-width="2" />
                            })}
                            {show_ctl.get().then(|| view! {
                                <path d=g.ctl_path fill="none" stroke="#2c6478" stroke-width="2.6" />
                            })}

                            {sel_x.zip(sel_pt.clone()).map(|(cx, p)| view! {
                                <>
                                    <line
                                        x1=format!("{cx:.1}")
                                        y1="14"
                                        x2=format!("{cx:.1}")
                                        y2="190"
                                        stroke="var(--pc-chart-cursor)"
                                        stroke-width="1.4"
                                        stroke-dasharray="3 2"
                                    />
                                    {show_ctl.get().then(|| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_of(p.ctl)) r="4.5" fill="#2c6478" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.8" />
                                    })}
                                    {show_atl.get().then(|| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_of(p.atl)) r="4.5" fill="#8f5f14" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.8" />
                                    })}
                                    {show_tsb.get().then(|| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_of(p.tsb)) r="4.5" fill="#387556" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.8" />
                                    })}
                                </>
                            })}
                        </svg>

                        <div class="pc-hover-bar">
                            {if let Some(st) = range_stats {
                                view! {
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <span class="pc-pill pc-pill-green">
                                            {format!("{} → {} ({} {})", st.start_day, st.end_day, st.days, tr(loc, "trends.day_suffix"))}
                                        </span>
                                        <span class="pc-pill">{format!("Total {:.0} TSS ({:.1}/{})", st.total_tss, st.avg_tss, tr(loc, "trends.day_suffix"))}</span>
                                        <span>{format!("CTL {:.1} → {:.1} ({:+.1})", st.start_ctl, st.end_ctl, st.delta_ctl)}</span>
                                        <span class="pc-muted">{format!("{} {:+.1}/{}", tr(loc, "chart.ramp"), st.ramp_per_wk, tr(loc, "chart.week_short"))}</span>
                                        <span class="pc-muted">{format!("ATL {:.1} (max {:.1})", st.avg_atl, st.max_atl)}</span>
                                        <span class="pc-muted">{format!("TSB {:.1}..{:.1}", st.min_tsb, st.max_tsb)}</span>
                                    </div>
                                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| range_sel.set(None)>{tr(loc, "common.clear")}</button>
                                }.into_any()
                            } else {
                                match sel_pt {
                                    Some(p) => {
                                        let (form_lbl, form_cls) = tsb_form_label(p.tsb, loc);
                                        view! {
                                            <div class="pc-row">
                                                <strong>{p.day}</strong>
                                                <span class="pc-pill">{format!("TSS {:.0}", p.total_tss)}</span>
                                                <span>{format!("CTL {:.1}", p.ctl)}</span>
                                                <span>{format!("ATL {:.1}", p.atl)}</span>
                                                <span>{format!("TSB {:+.1}", p.tsb)}</span>
                                                <span class=form_cls>{form_lbl}</span>
                                                <span class="pc-muted">{format!("{} {:+.1}", tr(loc, "chart.ramp"), p.ramp_rate_7d)}</span>
                                            </div>
                                            {pinned_idx.get().map(|_| view! {
                                                <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_idx.set(None)>{tr(loc, "chart.unpin")}</button>
                                            })}
                                        }.into_any()
                                    }
                                    None => {
                                        let latest = pts.last().cloned();
                                        view! {
                                            <span class="pc-muted">
                                                {latest.map_or_else(
                                                    || tr(loc, "chart.range_hint").to_owned(),
                                                    |l| format!("{} ({}) · CTL {:.1} · ATL {:.1} · TSB {:+.1}", tr(loc, "chart.latest"), l.day, l.ctl, l.atl, l.tsb)
                                                )}
                                            </span>
                                        }.into_any()
                                    }
                                }
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

#[component]
pub fn MmpChart(
    #[prop(into)] mmp_42d: Signal<Vec<MmpRow>>,
    #[prop(into)] mmp_90d: Signal<Vec<MmpRow>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let hover_idx = RwSignal::new(Option::<usize>::None);
    let pinned_idx = RwSignal::new(Option::<usize>::None);
    let drag_start = RwSignal::new(Option::<usize>::None);
    let drag_cur = RwSignal::new(Option::<usize>::None);
    let range_sel = RwSignal::new(Option::<(usize, usize)>::None);

    let active_idx = Signal::derive(move || hover_idx.get().or_else(|| pinned_idx.get()));
    let active_range = Signal::derive(move || {
        drag_start
            .get()
            .zip(drag_cur.get())
            .map(|(a, b)| (a.min(b), a.max(b)))
            .filter(|(a, b)| a != b)
            .or_else(|| range_sel.get())
    });

    view! {
        <div
            class="pc-chart-wrap"
            tabindex="0"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    hover_idx.set(None);
                    pinned_idx.set(None);
                    drag_start.set(None);
                    drag_cur.set(None);
                    range_sel.set(None);
                }
            }
        >
            {move || {
                let p42: Vec<MmpRow> = mmp_42d.get().into_iter().filter(|m| m.watts > 0.0).collect();
                let p90: Vec<MmpRow> = mmp_90d.get().into_iter().filter(|m| m.watts > 0.0).collect();
                let loc = locale.get();
                if p42.is_empty() && p90.is_empty() {
                    return view! {
                        <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_mmp")}</p>
                    }.into_any();
                }
                let max_w = p42
                    .iter()
                    .chain(p90.iter())
                    .map(|m| m.watts)
                    .fold(250.0_f64, f64::max);

                let to_inputs = |rows: &[MmpRow]| -> Vec<MmpInputPoint> {
                    rows.iter()
                        .map(|r| MmpInputPoint {
                            duration_s: r.duration_s,
                            watts: js_round(r.watts) as u16,
                            w_per_kg: r.w_per_kg,
                        })
                        .collect()
                };
                let in_42 = to_inputs(&p42);
                let in_90 = to_inputs(&p90);
                let c42 = build_mmp_svg_path(&in_42, max_w);
                let c90 = build_mmp_svg_path(&in_90, max_w);
                let ref_coords = if !c42.is_empty() { c42.clone() } else { c90.clone() };
                let xs: Vec<f64> = ref_coords.iter().map(|c| c.0).collect();
                let xs_down = xs.clone();
                let xs_move = xs.clone();
                let xs_up = xs;

                let to_path = |coords: &[(f64, f64, MmpInputPoint)]| -> String {
                    coords
                        .iter()
                        .enumerate()
                        .map(|(i, (x, y, _))| format!("{}{x:.1},{y:.1}", if i == 0 { "M" } else { "L" }))
                        .collect::<Vec<String>>()
                        .join(" ")
                };

                let path_42 = to_path(&c42);
                let path_90 = to_path(&c90);

                let valid_range = active_range.get().filter(|&(a, b)| a < b && b < ref_coords.len());
                let range_stats = valid_range.and_then(|(lo, hi)| {
                    let d0 = ref_coords.get(lo)?.2.duration_s;
                    let d1 = ref_coords.get(hi)?.2.duration_s;
                    compute_mmp_range_stats(&in_42, &in_90, d0, d1)
                });
                let range_rect = valid_range.and_then(|(lo, hi)| {
                    let x0 = ref_coords.get(lo)?.0;
                    let x1 = ref_coords.get(hi)?.0;
                    Some((x0.min(x1), (x1 - x0).abs().max(2.0)))
                });

                let sel_idx = if valid_range.is_none() {
                    active_idx.get().filter(|&i| i < ref_coords.len())
                } else {
                    None
                };
                let sel_x = sel_idx.and_then(|i| ref_coords.get(i).map(|c| c.0));
                let sel_dur = sel_idx.and_then(|i| ref_coords.get(i).map(|c| c.2.duration_s));
                let pt42 = sel_dur.and_then(|d| c42.iter().find(|c| c.2.duration_s == d).cloned());
                let pt90 = sel_dur.and_then(|d| c90.iter().find(|c| c.2.duration_s == d).cloned());

                view! {
                    <>
                        <div class="pc-between" style="margin-bottom: 0.35rem; font-size: 0.78rem;">
                            <div class="pc-row">
                                <span class="pc-pill pc-pill-green">{tr(loc, "chart.mmp_42d")}</span>
                                <span class="pc-pill">{tr(loc, "chart.mmp_90d")}</span>
                            </div>
                            <span class="pc-muted">{format!("{} {} W", tr(loc, "chart.peak"), js_round(max_w) as u32)}</span>
                        </div>
                        <svg
                            viewBox="0 0 560 200"
                            class="pc-svg-responsive"
                            role="img"
                            aria-label="MMP Curve"
                            style="cursor: crosshair; user-select: none; -webkit-user-select: none;"
                            on:mousedown=move |ev| {
                                if ev.button() == 0 && let Some(px) = svg_pointer_x(&ev, 560.0) {
                                    let idx = find_nearest_x_index(&xs_down, px);
                                    drag_start.set(idx);
                                    drag_cur.set(idx);
                                }
                            }
                            on:mousemove=move |ev| {
                                if let Some(px) = svg_pointer_x(&ev, 560.0) {
                                    let idx = find_nearest_x_index(&xs_move, px);
                                    hover_idx.set(idx);
                                    if drag_start.get_untracked().is_some() {
                                        drag_cur.set(idx);
                                    }
                                }
                            }
                            on:mouseup=move |ev| {
                                if let Some(a) = drag_start.get_untracked() {
                                    let b = svg_pointer_x(&ev, 560.0)
                                        .and_then(|px| find_nearest_x_index(&xs_up, px))
                                        .or_else(|| drag_cur.get_untracked())
                                        .unwrap_or(a);
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    } else {
                                        range_sel.set(None);
                                        pinned_idx.update(|cur| {
                                            *cur = if *cur == Some(a) { None } else { Some(a) };
                                        });
                                    }
                                }
                            }
                            on:mouseleave=move |_| {
                                hover_idx.set(None);
                                if let (Some(a), Some(b)) = (drag_start.get_untracked(), drag_cur.get_untracked()) {
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    }
                                }
                            }
                        >
                            <line x1="38" y1="14" x2="544" y2="14" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="38" y1="96" x2="544" y2="96" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="38" y1="178" x2="544" y2="178" stroke="var(--pc-chart-zero)" stroke-width="1" />
                            <text x="4" y="18" font-size="10" fill="var(--pc-chart-axis)">{format!("{}W", js_round(max_w) as u32)}</text>
                            <text x="4" y="100" font-size="10" fill="var(--pc-chart-axis)">{format!("{}W", js_round(max_w * 0.5) as u32)}</text>

                            {range_rect.map(|(rx, rw)| view! {
                                <>
                                    <rect
                                        x=format!("{rx:.1}")
                                        y="14"
                                        width=format!("{rw:.1}")
                                        height="164"
                                        fill="rgba(45, 106, 79, 0.14)"
                                        stroke="rgba(45, 106, 79, 0.45)"
                                        stroke-width="1"
                                    />
                                    <line x1=format!("{rx:.1}") y1="14" x2=format!("{rx:.1}") y2="178" stroke="var(--pc-accent)" stroke-width="1.5" />
                                    <line x1=format!("{:.1}", rx + rw) y1="14" x2=format!("{:.1}", rx + rw) y2="178" stroke="var(--pc-accent)" stroke-width="1.5" />
                                </>
                            })}

                            {(!path_90.is_empty()).then(|| view! {
                                <path d=path_90 fill="none" stroke="#8c8273" stroke-width="1.8" stroke-dasharray="4 3" />
                            })}
                            {(!path_42.is_empty()).then(|| view! {
                                <path d=path_42 fill="none" stroke="var(--pc-accent)" stroke-width="2.6" />
                            })}
                            {c42.iter().map(|(x, y, pt)| {
                                let is_sel = sel_dur == Some(pt.duration_s);
                                view! {
                                    <>
                                        <circle
                                            cx=format!("{x:.1}")
                                            cy=format!("{y:.1}")
                                            r=if is_sel { "5" } else { "2.8" }
                                            fill="var(--pc-accent)"
                                        />
                                        <text x=format!("{:.1}", x - 8.0) y="194" font-size="9.5" fill="var(--pc-chart-axis)">
                                            {format_mmp_duration(pt.duration_s)}
                                        </text>
                                    </>
                                }
                            }).collect_view()}
                            {sel_x.map(|cx| view! {
                                <line
                                    x1=format!("{cx:.1}")
                                    y1="14"
                                    x2=format!("{cx:.1}")
                                    y2="178"
                                    stroke="var(--pc-chart-cursor)"
                                    stroke-width="1.3"
                                    stroke-dasharray="3 2"
                                />
                            })}
                            {pt90.clone().map(|(x, y, _)| view! {
                                <circle cx=format!("{x:.1}") cy=format!("{y:.1}") r="4.5" fill="#8c8273" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.5" />
                            })}
                        </svg>

                        <div class="pc-hover-bar">
                            {if let Some(st) = range_stats {
                                view! {
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <span class="pc-pill pc-pill-green">
                                            {format!("{} – {}", format_mmp_duration(st.start_dur_s), format_mmp_duration(st.end_dur_s))}
                                        </span>
                                        {st.peak_42_w.zip(st.min_42_w).map(|(hi, lo)| view! {
                                            <span>{format!("{} {}–{} W", tr(loc, "chart.mmp_42_short"), lo, hi)}</span>
                                        })}
                                        {st.peak_90_w.map(|w| view! {
                                            <span class="pc-muted">{format!("{} max {w} W", tr(loc, "chart.mmp_90_short"))}</span>
                                        })}
                                        {st.best_delta_w.map(|d| {
                                            let cls = if d >= 0 { "pc-pill pc-pill-green" } else { "pc-pill pc-pill-amber" };
                                            view! {
                                                <span class=cls>
                                                    {format!("Δ {d:+} W")}
                                                </span>
                                            }
                                        })}
                                    </div>
                                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| range_sel.set(None)>{tr(loc, "common.clear")}</button>
                                }.into_any()
                            } else {
                                match sel_dur {
                                    Some(d) => {
                                        let p42_txt = pt42.as_ref().map_or_else(|| "--".to_owned(), |(_, _, p)| {
                                            p.w_per_kg.map_or_else(|| format!("{} W", p.watts), |wk| format!("{} W ({wk:.2} W/kg)", p.watts))
                                        });
                                        let p90_txt = pt90.as_ref().map_or_else(|| "--".to_owned(), |(_, _, p)| {
                                            p.w_per_kg.map_or_else(|| format!("{} W", p.watts), |wk| format!("{} W ({wk:.2} W/kg)", p.watts))
                                        });
                                        view! {
                                            <div class="pc-row">
                                                <strong>{format_mmp_duration(d)}</strong>
                                                <span class="pc-pill pc-pill-green">{format!("{}: {p42_txt}", tr(loc, "chart.mmp_42_short"))}</span>
                                                <span class="pc-pill">{format!("{}: {p90_txt}", tr(loc, "chart.mmp_90_short"))}</span>
                                            </div>
                                            {pinned_idx.get().map(|_| view! {
                                                <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_idx.set(None)>{tr(loc, "chart.unpin")}</button>
                                            })}
                                        }.into_any()
                                    }
                                    None => view! { <span class="pc-muted">{tr(loc, "chart.range_hint")}</span> }.into_any(),
                                }
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

#[component]
pub fn WeeklyLoadBars(
    #[prop(into)] weeks: Signal<Vec<WeeklyRollupRow>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let metric = RwSignal::new(WeeklyMetric::Tss);
    let hover_week = RwSignal::new(Option::<WeeklyRollupRow>::None);
    let pinned_week = RwSignal::new(Option::<WeeklyRollupRow>::None);
    let active_week = Signal::derive(move || hover_week.get().or_else(|| pinned_week.get()));

    view! {
        <div class="pc-chart-wrap">
            <Show when=move || !weeks.get().is_empty()>
                <div class="pc-row" style="margin-bottom: 0.35rem;">
                    {[WeeklyMetric::Tss, WeeklyMetric::Hours, WeeklyMetric::WorkKj]
                        .into_iter()
                        .map(|kind| {
                            view! {
                                <button
                                    type="button"
                                    class=move || if metric.get() == kind { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                    on:click=move |_| metric.set(kind)
                                >
                                    {move || match kind {
                                        WeeklyMetric::Tss => "TSS",
                                        WeeklyMetric::Hours => tr(locale.get(), "chart.hours"),
                                        WeeklyMetric::WorkKj => "kJ",
                                    }}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </Show>
            {move || {
                let mut rows = weeks.get();
                let loc = locale.get();
                if rows.is_empty() {
                    return view! {
                        <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_weekly")}</p>
                    }.into_any();
                }
                rows.sort_by(|a, b| a.week_start.cmp(&b.week_start));
                let slice: Vec<WeeklyRollupRow> = rows.into_iter().rev().take(12).rev().collect();
                let m = metric.get();
                let val_of = |w: &WeeklyRollupRow| -> f64 {
                    match m {
                        WeeklyMetric::Tss => w.tss,
                        WeeklyMetric::Hours => w.hours,
                        WeeklyMetric::WorkKj => w.work_kj,
                    }
                };
                let max_val = slice.iter().map(val_of).fold(1.0_f64, f64::max);
                let sel_start = active_week.get().map(|w| w.week_start);

                view! {
                    <>
                        <div class="pc-weekly-bars" on:mouseleave=move |_| hover_week.set(None)>
                            {slice.into_iter().map(|w| {
                                let v = val_of(&w);
                                let pct = ((v / max_val) * 100.0).clamp(4.0, 100.0);
                                let short_lbl: String = w.week_start.chars().skip(5).collect();
                                let label_val = match m {
                                    WeeklyMetric::Tss => format!("{}", js_round(v) as i64),
                                    WeeklyMetric::Hours => format!("{v:.1}h"),
                                    WeeklyMetric::WorkKj => format!("{:.0}", v),
                                };
                                let is_sel = sel_start.as_deref() == Some(&w.week_start);
                                let w_hover = w.clone();
                                let w_click = w.clone();
                                view! {
                                    <div
                                        class="pc-weekly-col"
                                        style="cursor: pointer;"
                                        on:mouseenter=move |_| hover_week.set(Some(w_hover.clone()))
                                        on:click=move |_| {
                                            let next = w_click.clone();
                                            pinned_week.update(|cur| {
                                                *cur = if cur.as_ref().is_some_and(|c| c.week_start == next.week_start) {
                                                    None
                                                } else {
                                                    Some(next)
                                                };
                                            });
                                        }
                                    >
                                        <span class="pc-muted" style="font-size: 0.68rem;">{label_val}</span>
                                        <div
                                            class=if is_sel { "pc-weekly-bar active" } else { "pc-weekly-bar" }
                                            style=format!("height: {pct:.1}%;")
                                        ></div>
                                        <span class="pc-muted" style="font-size: 0.68rem;">{short_lbl}</span>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                        <div class="pc-hover-bar">
                            {match active_week.get() {
                                Some(w) => view! {
                                    <div class="pc-row">
                                        <strong>{format!("{} {}", tr(loc, "chart.week"), w.week_start)}</strong>
                                        <span class="pc-pill">{format!("{} {}", w.rides, tr(loc, "chart.activities"))}</span>
                                        <span class="pc-pill pc-pill-green">{format!("{} TSS", js_round(w.tss) as i64)}</span>
                                        <span>{format!("{:.1} h", w.hours)}</span>
                                        <span class="pc-muted">{format!("{:.0} kJ", w.work_kj)}</span>
                                    </div>
                                    {pinned_week.get().map(|_| view! {
                                        <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_week.set(None)>{tr(loc, "chart.unpin")}</button>
                                    })}
                                }.into_any(),
                                None => view! { <span class="pc-muted">{tr(loc, "chart.hover_hint")}</span> }.into_any(),
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

#[component]
pub fn RideTimeseriesChart(
    #[prop(into)] points: Signal<Vec<RideTimeseriesPoint>>,
    #[prop(default = None)] on_hover_point: Option<Callback<Option<(f64, f64)>>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let show_power = RwSignal::new(true);
    let show_hr = RwSignal::new(true);
    let show_cadence = RwSignal::new(true);
    let show_speed = RwSignal::new(true);
    let hover_idx = RwSignal::new(Option::<usize>::None);
    let pinned_idx = RwSignal::new(Option::<usize>::None);
    let drag_start = RwSignal::new(Option::<usize>::None);
    let drag_cur = RwSignal::new(Option::<usize>::None);
    let range_sel = RwSignal::new(Option::<(usize, usize)>::None);

    let active_idx = Signal::derive(move || hover_idx.get().or_else(|| pinned_idx.get()));
    let active_range = Signal::derive(move || {
        drag_start
            .get()
            .zip(drag_cur.get())
            .map(|(a, b)| (a.min(b), a.max(b)))
            .filter(|(a, b)| a != b)
            .or_else(|| range_sel.get())
    });

    if let Some(cb) = on_hover_point {
        Effect::new(move |_| {
            let pts = points.get();
            let valid_range = active_range.get().filter(|&(a, b)| a < b && b < pts.len());
            let pos = if valid_range.is_none() {
                active_idx.get().and_then(|idx| {
                    let pt = pts.get(idx)?;
                    match (pt.lon_deg, pt.lat_deg) {
                        (Some(lon), Some(lat))
                            if lon.is_finite()
                                && lat.is_finite()
                                && !(lon == 0.0 && lat == 0.0) =>
                        {
                            Some((lon, lat))
                        }
                        _ => None,
                    }
                })
            } else {
                None
            };
            cb.run(pos);
        });
    }

    view! {
        <div
            class="pc-chart-wrap"
            tabindex="0"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    hover_idx.set(None);
                    pinned_idx.set(None);
                    drag_start.set(None);
                    drag_cur.set(None);
                    range_sel.set(None);
                }
            }
        >
            {move || {
                let pts = points.get();
                let loc = locale.get();
                if pts.len() < 2 {
                    return view! {
                        <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_timeseries")}</p>
                    }.into_any();
                }
                let max_t = f64::from(pts.last().map_or(1, |p| p.t_s)).max(1.0);
                let max_w = pts.iter().filter_map(|p| p.watts).fold(200.0_f64, f64::max);
                let min_hr = 60.0_f64;
                let max_hr = pts.iter().filter_map(|p| p.hr_bpm).fold(190.0_f64, f64::max);
                let hr_span = (max_hr - min_hr).max(20.0);
                let max_cad = pts.iter().filter_map(|p| p.cadence_rpm).fold(120.0_f64, f64::max).max(90.0);
                let max_spd = pts.iter().filter_map(|p| p.speed_kph).fold(45.0_f64, f64::max).max(20.0);

                let has_w = pts.iter().any(|p| p.watts.is_some());
                let has_hr = pts.iter().any(|p| p.hr_bpm.is_some());
                let has_cad = pts.iter().any(|p| p.cadence_rpm.is_some());
                let has_spd = pts.iter().any(|p| p.speed_kph.is_some());

                let x_of = |t: u32| -> f64 { 26.0 + (f64::from(t) / max_t) * 714.0 };
                let y_w = |w: f64| -> f64 { 165.0 - (w / max_w) * 145.0 };
                let y_hr = |hr: f64| -> f64 { 165.0 - ((hr - min_hr) / hr_span) * 145.0 };
                let y_cad = |c: f64| -> f64 { 165.0 - (c / max_cad) * 145.0 };
                let y_spd = |s: f64| -> f64 { 165.0 - (s / max_spd) * 145.0 };

                let mut w_path = String::new();
                let mut hr_path = String::new();
                let mut cad_path = String::new();
                let mut spd_path = String::new();
                let mut first_w = true;
                let mut first_hr = true;
                let mut first_cad = true;
                let mut first_spd = true;
                let mut xs = Vec::with_capacity(pts.len());

                for p in &pts {
                    let x = x_of(p.t_s);
                    xs.push(x);
                    if let Some(w) = p.watts {
                        w_path.push_str(&format!("{}{x:.1},{:.1} ", if first_w { "M" } else { "L" }, y_w(w)));
                        first_w = false;
                    }
                    if let Some(hr) = p.hr_bpm {
                        hr_path.push_str(&format!("{}{x:.1},{:.1} ", if first_hr { "M" } else { "L" }, y_hr(hr)));
                        first_hr = false;
                    }
                    if let Some(cad) = p.cadence_rpm {
                        cad_path.push_str(&format!("{}{x:.1},{:.1} ", if first_cad { "M" } else { "L" }, y_cad(cad)));
                        first_cad = false;
                    }
                    if let Some(spd) = p.speed_kph {
                        spd_path.push_str(&format!("{}{x:.1},{:.1} ", if first_spd { "M" } else { "L" }, y_spd(spd)));
                        first_spd = false;
                    }
                }

                let xs_down = xs.clone();
                let xs_move = xs.clone();
                let xs_up = xs;

                let valid_range = active_range.get().filter(|&(a, b)| a < b && b < pts.len());
                let range_stats = valid_range
                    .and_then(|(lo, hi)| compute_timeseries_range_stats(&pts, lo, hi));
                let range_rect = valid_range.and_then(|(lo, hi)| {
                    let x0 = x_of(pts.get(lo)?.t_s);
                    let x1 = x_of(pts.get(hi)?.t_s);
                    Some((x0.min(x1), (x1 - x0).abs().max(2.0)))
                });

                let sel_idx = if valid_range.is_none() {
                    active_idx.get().filter(|&i| i < pts.len())
                } else {
                    None
                };
                let sel_pt = sel_idx.and_then(|i| pts.get(i).cloned());
                let sel_x = sel_pt.as_ref().map(|p| x_of(p.t_s));
                let mid_t = (max_t * 0.5).round() as u32;
                let end_t = max_t.round() as u32;

                view! {
                    <>
                        <div class="pc-between" style="margin-bottom: 0.35rem; font-size: 0.78rem; flex-wrap: wrap; gap: 0.35rem;">
                            <div class="pc-row">
                                {has_w.then(|| view! {
                                    <button
                                        type="button"
                                        class=move || if show_power.get() { "pc-pill pc-pill-green" } else { "pc-pill" }
                                        style="cursor: pointer;"
                                        on:click=move |_| show_power.update(|v| *v = !*v)
                                    >{tr(loc, "chart.power_w")}</button>
                                })}
                                {has_hr.then(|| view! {
                                    <button
                                        type="button"
                                        class=move || if show_hr.get() { "pc-pill pc-pill-red" } else { "pc-pill" }
                                        style="cursor: pointer;"
                                        on:click=move |_| show_hr.update(|v| *v = !*v)
                                    >{tr(loc, "chart.hr_bpm")}</button>
                                })}
                                {has_cad.then(|| view! {
                                    <button
                                        type="button"
                                        class=move || if show_cadence.get() { "pc-pill pc-pill-amber" } else { "pc-pill" }
                                        style="cursor: pointer;"
                                        on:click=move |_| show_cadence.update(|v| *v = !*v)
                                    >{tr(loc, "common.cadence")}</button>
                                })}
                                {has_spd.then(|| view! {
                                    <button
                                        type="button"
                                        class=move || if show_speed.get() { "pc-pill pc-pill-blue" } else { "pc-pill" }
                                        style="cursor: pointer;"
                                        on:click=move |_| show_speed.update(|v| *v = !*v)
                                    >{tr(loc, "common.speed")}</button>
                                })}
                            </div>
                            <span class="pc-muted" style="font-size: 0.74rem;">{tr(loc, "chart.range_hint")}</span>
                        </div>
                        <svg
                            viewBox="0 0 760 190"
                            class="pc-svg-responsive"
                            role="img"
                            aria-label="Activity Timeseries"
                            style="cursor: crosshair; user-select: none; -webkit-user-select: none;"
                            on:mousedown=move |ev| {
                                if ev.button() == 0 && let Some(px) = svg_pointer_x(&ev, 760.0) {
                                    let idx = find_nearest_x_index(&xs_down, px);
                                    drag_start.set(idx);
                                    drag_cur.set(idx);
                                }
                            }
                            on:mousemove=move |ev| {
                                if let Some(px) = svg_pointer_x(&ev, 760.0) {
                                    let idx = find_nearest_x_index(&xs_move, px);
                                    hover_idx.set(idx);
                                    if drag_start.get_untracked().is_some() {
                                        drag_cur.set(idx);
                                    }
                                }
                            }
                            on:mouseup=move |ev| {
                                if let Some(a) = drag_start.get_untracked() {
                                    let b = svg_pointer_x(&ev, 760.0)
                                        .and_then(|px| find_nearest_x_index(&xs_up, px))
                                        .or_else(|| drag_cur.get_untracked())
                                        .unwrap_or(a);
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    } else {
                                        range_sel.set(None);
                                        pinned_idx.update(|cur| {
                                            *cur = if *cur == Some(a) { None } else { Some(a) };
                                        });
                                    }
                                }
                            }
                            on:mouseleave=move |_| {
                                hover_idx.set(None);
                                if let (Some(a), Some(b)) = (drag_start.get_untracked(), drag_cur.get_untracked()) {
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    }
                                }
                            }
                        >
                            <line x1="26" y1="20" x2="740" y2="20" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="26" y1="92" x2="740" y2="92" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="26" y1="165" x2="740" y2="165" stroke="var(--pc-chart-zero)" stroke-width="1" />
                            <text x="2" y="24" font-size="9.5" fill="var(--pc-chart-axis)">{format!("{:.0}W", max_w)}</text>
                            <text x="2" y="96" font-size="9.5" fill="var(--pc-chart-axis)">{format!("{:.0}W", max_w * 0.5)}</text>
                            <text x="26" y="182" font-size="9.5" fill="var(--pc-chart-axis)">"0:00"</text>
                            <text x="368" y="182" font-size="9.5" fill="var(--pc-chart-axis)">{format_duration_clock(mid_t)}</text>
                            <text x="708" y="182" font-size="9.5" fill="var(--pc-chart-axis)">{format_duration_clock(end_t)}</text>

                            {range_rect.map(|(rx, rw)| view! {
                                <>
                                    <rect
                                        x=format!("{rx:.1}")
                                        y="18"
                                        width=format!("{rw:.1}")
                                        height="147"
                                        fill="rgba(45, 106, 79, 0.14)"
                                        stroke="rgba(45, 106, 79, 0.45)"
                                        stroke-width="1"
                                    />
                                    <line x1=format!("{rx:.1}") y1="18" x2=format!("{rx:.1}") y2="165" stroke="var(--pc-accent)" stroke-width="1.5" />
                                    <line x1=format!("{:.1}", rx + rw) y1="18" x2=format!("{:.1}", rx + rw) y2="165" stroke="var(--pc-accent)" stroke-width="1.5" />
                                </>
                            })}

                            {(show_speed.get() && !spd_path.is_empty()).then(|| view! {
                                <path d=spd_path fill="none" stroke="var(--pc-river)" stroke-width="1.6" stroke-opacity="0.8" />
                            })}
                            {(show_cadence.get() && !cad_path.is_empty()).then(|| view! {
                                <path d=cad_path fill="none" stroke="var(--pc-ochre)" stroke-width="1.6" stroke-opacity="0.85" />
                            })}
                            {(show_power.get() && !w_path.is_empty()).then(|| view! {
                                <path d=w_path fill="none" stroke="var(--pc-accent)" stroke-width="2" />
                            })}
                            {(show_hr.get() && !hr_path.is_empty()).then(|| view! {
                                <path d=hr_path fill="none" stroke="var(--pc-rust)" stroke-width="1.8" />
                            })}

                            {sel_x.zip(sel_pt.clone()).map(|(cx, p)| view! {
                                <>
                                    <line
                                        x1=format!("{cx:.1}")
                                        y1="16"
                                        x2=format!("{cx:.1}")
                                        y2="165"
                                        stroke="var(--pc-chart-cursor)"
                                        stroke-width="1.4"
                                        stroke-dasharray="3 2"
                                    />
                                    {show_power.get().then(|| p.watts.map(|w| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_w(w)) r="4.5" fill="var(--pc-accent)" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.6" />
                                    })).flatten()}
                                    {show_hr.get().then(|| p.hr_bpm.map(|hr| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_hr(hr)) r="4.5" fill="var(--pc-rust)" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.6" />
                                    })).flatten()}
                                    {show_cadence.get().then(|| p.cadence_rpm.map(|c| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_cad(c)) r="4" fill="var(--pc-ochre)" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.5" />
                                    })).flatten()}
                                    {show_speed.get().then(|| p.speed_kph.map(|s| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_spd(s)) r="4" fill="var(--pc-river)" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.5" />
                                    })).flatten()}
                                </>
                            })}
                        </svg>
                        <div class="pc-hover-bar">
                            {if let Some(st) = range_stats {
                                view! {
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <span class="pc-pill pc-pill-green">
                                            {format!("{} – {} ({})", format_duration_clock(st.start_s), format_duration_clock(st.end_s), format_duration_clock(st.duration_s))}
                                        </span>
                                        {st.avg_watts.map(|aw| view! {
                                            <span class="pc-pill">
                                                {format!(
                                                    "{} {:.0} W{}{}",
                                                    tr(loc, "chart.avg_short"),
                                                    aw,
                                                    st.np_watts.map_or_else(String::new, |np| format!(" · NP {np:.0} W")),
                                                    st.max_watts.map_or_else(String::new, |mx| format!(" · max {mx:.0} W")),
                                                )}
                                            </span>
                                        })}
                                        {st.work_kj.map(|kj| view! { <span class="pc-muted">{format!("{kj:.0} kJ")}</span> })}
                                        {st.avg_hr.map(|hr| view! {
                                            <span class="pc-pill pc-pill-red">
                                                {format!("{hr:.0}{} bpm", st.max_hr.map_or_else(String::new, |mx| format!(" / {mx:.0}")))}
                                            </span>
                                        })}
                                        {st.avg_cadence.map(|c| view! { <span class="pc-pill pc-pill-amber">{format!("{c:.0} rpm")}</span> })}
                                        {st.avg_speed_kph.map(|s| view! { <span class="pc-pill pc-pill-blue">{format!("{s:.1} km/h")}</span> })}
                                        {st.distance_m.filter(|d| *d > 10.0).map(|d| view! { <span class="pc-muted">{format!("{:.2} km", d / 1000.0)}</span> })}
                                        {st.elevation_gain_m.filter(|e| *e >= 1.0).map(|e| view! { <span class="pc-muted">{format!("+{e:.0} m")}</span> })}
                                        {st.ef.map(|ef| view! { <span class="pc-muted">{format!("EF {ef:.2}")}</span> })}
                                    </div>
                                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| range_sel.set(None)>{tr(loc, "common.clear")}</button>
                                }.into_any()
                            } else {
                                match sel_pt {
                                    Some(p) => view! {
                                        <div class="pc-row">
                                            <strong>{format_duration_clock(p.t_s)}</strong>
                                            {p.watts.map(|w| view! { <span class="pc-pill pc-pill-green">{format!("{:.0} W", w)}</span> })}
                                            {p.hr_bpm.map(|hr| view! { <span class="pc-pill pc-pill-red">{format!("{:.0} bpm", hr)}</span> })}
                                            {p.cadence_rpm.map(|c| view! { <span class="pc-pill pc-pill-amber">{format!("{:.0} rpm", c)}</span> })}
                                            {p.speed_kph.map(|s| view! { <span class="pc-pill pc-pill-blue">{format!("{s:.1} km/h")}</span> })}
                                        </div>
                                        {pinned_idx.get().map(|_| view! {
                                            <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_idx.set(None)>{tr(loc, "chart.unpin")}</button>
                                        })}
                                    }.into_any(),
                                    None => view! { <span class="pc-muted">{tr(loc, "chart.range_hint")}</span> }.into_any(),
                                }
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}
</file>

<file path="crates/paincave-web/src/app.rs">
//! Root Leptos application: auth bootstrap, persistent bridge, auto-reload, hash routing, top nav.

use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{clear_api_get_cache, get_me, get_profile, logout};
use crate::api::{AthleteThreshold, AuthState, ProfileResponse};
use crate::auto_update::start_version_auto_reloader;
use crate::bridge_client::wasm::BridgeHandle;
use crate::components::auth_screen::AuthScreen;
use crate::i18n::{Locale, load_initial_locale, persist_locale, tr};
use crate::pages::analytics::AnalyticsPage;
use crate::pages::calendar::CalendarPage;
use crate::pages::measurements::MeasurementsPage;
use crate::pages::overview::OverviewPage;
use crate::pages::settings::SettingsPage;
use crate::pages::trainer_workspace::TrainerWorkspacePage;
use crate::pages::workouts::WorkoutsPage;
use crate::state_helpers::AppRoute;

fn read_current_hash() -> String {
    web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .unwrap_or_default()
}

fn write_current_hash(route: AppRoute) {
    if let Some(win) = web_sys::window()
        && let Ok(hist) = win.history()
    {
        let _ =
            hist.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(route.to_hash()));
    }
}

#[component]
pub fn App() -> impl IntoView {
    let locale = RwSignal::new(load_initial_locale());
    let route = RwSignal::new(AppRoute::from_hash(&read_current_hash()));
    let auth_state = RwSignal::new(Option::<AuthState>::None);
    let auth_loaded = RwSignal::new(false);
    let profile_data = RwSignal::new(Option::<ProfileResponse>::None);
    let audio_enabled = RwSignal::new(true);
    let profile_menu_open = RwSignal::new(false);

    // Persistent bridge WebSocket & safe auto-update checker live at app root
    let bridge = BridgeHandle::connect_persistent();
    start_version_auto_reloader(bridge.snapshot);

    // Sync hashchange events into route signal
    if let Some(win) = web_sys::window() {
        let on_hash = Closure::<dyn FnMut()>::new(move || {
            route.set(AppRoute::from_hash(&read_current_hash()));
            profile_menu_open.set(false);
        });
        let _ =
            win.add_event_listener_with_callback("hashchange", on_hash.as_ref().unchecked_ref());
        std::mem::forget(on_hash);
    }

    let load_session = move || {
        spawn_local(async move {
            clear_api_get_cache();
            match get_me().await {
                Ok(st) => {
                    let authed = st.authenticated;
                    auth_state.set(Some(st));
                    auth_loaded.set(true);
                    if authed && let Ok(prof) = get_profile().await {
                        profile_data.set(Some(prof));
                    }
                }
                Err(_) => {
                    auth_state.set(Some(AuthState::default()));
                    auth_loaded.set(true);
                }
            }
        });
    };

    Effect::new(move |_| {
        load_session();
    });

    let navigate = Callback::new(move |next: AppRoute| {
        route.set(next);
        profile_menu_open.set(false);
        write_current_hash(next);
    });

    let refresh_profile = Callback::new(move |_| {
        spawn_local(async move {
            if let Ok(prof) = get_profile().await {
                profile_data.set(Some(prof));
            }
        });
    });

    let handle_signed_out = Callback::new(move |_| {
        clear_api_get_cache();
        auth_state.set(Some(AuthState::default()));
        profile_data.set(None);
    });

    let indoor_trainer_enabled = Signal::derive(move || {
        profile_data
            .get()
            .and_then(|p| p.profile.features)
            .is_some_and(|f| f.indoor_trainer)
    });

    let latest_thresholds: Signal<Option<AthleteThreshold>> =
        Signal::derive(move || profile_data.get().and_then(|p| p.latest_thresholds));

    let auth_gate = Memo::new(move |_| {
        (
            auth_loaded.get(),
            auth_state.get().is_some_and(|s| s.authenticated),
        )
    });

    view! {
        {move || {
            let (loaded, is_authed) = auth_gate.get();
            if !loaded {
                return view! {
                    <div class="pc-auth-center">
                        <div class="pc-card">{move || tr(locale.get(), "common.loading")}</div>
                    </div>
                }.into_any();
            }

            if !is_authed {
                return view! {
                    <AuthScreen auth_state=auth_state.read_only() locale=locale />
                }.into_any();
            }

            view! {
                <div class="pc-shell">
                    <header class="pc-topbar">
                        <div class="pc-topbar-inner">
                            <div class="pc-row">
                                <button
                                    class=move || if route.get() == AppRoute::Overview { "pc-logo-btn active" } else { "pc-logo-btn" }
                                    on:click=move |_| navigate.run(AppRoute::Overview)
                                >
                                    <span class="pc-logo-dot"></span>
                                    <span>"PainCave"</span>
                                </button>
                            </div>

                            <div class="pc-row">
                                <button
                                    class=move || if locale.get() == Locale::FrCa { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                    on:click=move |_| {
                                        locale.set(Locale::FrCa);
                                        persist_locale(Locale::FrCa);
                                    }
                                >"FR"</button>
                                <button
                                    class=move || if locale.get() == Locale::En { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                    on:click=move |_| {
                                        locale.set(Locale::En);
                                        persist_locale(Locale::En);
                                    }
                                >"EN"</button>
                                <div class="pc-profile-menu">
                                    <button
                                        class="pc-profile-button"
                                        aria-expanded=move || profile_menu_open.get()
                                        on:click=move |_| profile_menu_open.update(|open| *open = !*open)
                                    >
                                        <span class="pc-profile-name">
                                            {move || {
                                                let loc = locale.get();
                                                profile_data
                                                    .get()
                                                    .map(|p| p.profile.display_name)
                                                    .filter(|s| !s.is_empty())
                                                    .or_else(|| auth_state.get().and_then(|s| s.user).map(|u| u.name))
                                                    .unwrap_or_else(|| tr(loc, "common.athlete").to_owned())
                                            }}
                                        </span>
                                        <span class="pc-profile-chevron">"⌄"</span>
                                    </button>
                                    <Show when=move || profile_menu_open.get()>
                                        <div class="pc-profile-dropdown" role="menu">
                                            <button
                                                type="button"
                                                role="menuitem"
                                                on:click=move |_| navigate.run(AppRoute::Settings)
                                            >
                                                {move || tr(locale.get(), "nav.settings")}
                                            </button>
                                            <button
                                                type="button"
                                                role="menuitem"
                                                on:click=move |_| {
                                                    profile_menu_open.set(false);
                                                    spawn_local(async move {
                                                        let _ = logout().await;
                                                        handle_signed_out.run(());
                                                    });
                                                }
                                            >
                                                {move || tr(locale.get(), "settings.sign_out")}
                                            </button>
                                        </div>
                                    </Show>
                                </div>
                            </div>
                        </div>
                    </header>

                    <main class="pc-main">
                        {move || match route.get() {
                            AppRoute::Overview => view! {
                                <OverviewPage
                                    locale=locale
                                    indoor_trainer_enabled=indoor_trainer_enabled
                                    latest_thresholds=latest_thresholds
                                    bridge=bridge
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            AppRoute::Calendar => view! {
                                <CalendarPage
                                    locale=locale
                                    indoor_trainer_enabled=indoor_trainer_enabled
                                    latest_thresholds=latest_thresholds
                                    bridge=bridge
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            AppRoute::Workouts => view! {
                                <WorkoutsPage
                                    locale=locale
                                    indoor_trainer_enabled=indoor_trainer_enabled
                                    latest_thresholds=latest_thresholds
                                    bridge=bridge
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            AppRoute::Trends => view! {
                                <AnalyticsPage
                                    locale=locale
                                    latest_thresholds=latest_thresholds
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            AppRoute::Measurements => view! {
                                <MeasurementsPage
                                    locale=locale
                                    bridge=bridge
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            AppRoute::Settings => view! {
                                <SettingsPage
                                    locale=locale
                                    on_profile_refresh=refresh_profile
                                    on_signed_out=handle_signed_out
                                />
                            }.into_any(),
                            AppRoute::TrainerRide | AppRoute::TrainerRoutes | AppRoute::TrainerBridge => view! {
                                <TrainerWorkspacePage
                                    locale=locale
                                    route=route
                                    latest_thresholds=latest_thresholds
                                    bridge=bridge
                                    audio_enabled=audio_enabled
                                    on_navigate=navigate
                                />
                            }.into_any(),
                        }}
                    </main>
                </div>
            }.into_any()
        }}
    }
}
</file>

<file path="crates/paincave-web/src/api.rs">
//! Same-origin REST client and shared DTOs for PainCave Cloudflare Worker endpoints.

#[cfg(target_arch = "wasm32")]
use paincave_core::protocol::RideUploadSummary;
use paincave_core::protocol::{
    FlattenedStep, HrZoneSeconds, PowerZoneSeconds, QualityFlags, RoutePayload, RoutePoint,
};
use paincave_core::workout::AnyWorkoutSpec;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// URL path to initiate Strava OAuth connection.
pub fn strava_connect_url() -> &'static str {
    "/api/strava/connect"
}

/// URL path to download a cycling workout in Zwift `.zwo` format.
pub fn workout_export_zwo_url(id: &str) -> String {
    format!("/api/workouts/{}/export.zwo", url_encode_component(id))
}

/// URL path to download a cycling workout in `.erg` format.
pub fn workout_export_erg_url(id: &str) -> String {
    format!("/api/workouts/{}/export.erg", url_encode_component(id))
}

/// URL path to download any workout (cycling/running/strength) in Garmin `.FIT` format.
pub fn workout_export_fit_url(id: &str) -> String {
    format!("/api/workouts/{}/export.fit", url_encode_component(id))
}

/// URL path to download a raw recorded `.FIT` file from R2.
pub fn ride_fit_download_url(ride_uuid: &str) -> String {
    format!("/api/rides/{}/fit", url_encode_component(ride_uuid))
}

/// URL path for `/api/calendar` query window.
pub fn calendar_query_url(start: &str, end: &str) -> String {
    format!(
        "/api/calendar?start={}&end={}",
        url_encode_component(start),
        url_encode_component(end)
    )
}

/// Minimal RFC-3986 percent encoder for URL path segments and query parameters.
pub fn url_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(char::from(*byte));
        } else {
            out.push('%');
            let hi = (byte >> 4) & 0x0f;
            let lo = byte & 0x0f;
            out.push(
                char::from_digit(u32::from(hi), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
            out.push(
                char::from_digit(u32::from(lo), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
        }
    }
    out
}

/// Extract a human-readable error message from a JSON or plain-text API error response.
pub fn extract_api_error(body: &str, status_text: &str, status: u16) -> String {
    let trimmed = body.trim();
    if !trimmed.is_empty()
        && let Ok(val) = serde_json::from_str::<Value>(trimmed)
    {
        if let Some(msg) = val
            .get("error")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            return msg.to_owned();
        }
        if let Some(msg) = val
            .get("message")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            return msg.to_owned();
        }
    }
    if !trimmed.is_empty() && trimmed.len() <= 240 {
        return trimmed.to_owned();
    }
    if !status_text.trim().is_empty() {
        return format!("{status_text} ({status})");
    }
    format!("Request failed ({status})")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AuthProvidersInfo {
    pub google: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AuthUserSummary {
    pub id: String,
    pub name: String,
    pub email: String,
    pub image: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AuthState {
    pub authenticated: bool,
    pub configured: bool,
    pub auth_mode: Option<String>,
    pub user: Option<AuthUserSummary>,
    pub has_owner: Option<bool>,
    pub owner_email_restricted: Option<bool>,
    pub allow_registration: Option<bool>,
    pub local_preview: Option<bool>,
    pub providers: Option<AuthProvidersInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AthleteFeatures {
    pub indoor_trainer: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AthleteProfile {
    pub user_id: Option<String>,
    pub id: Option<i64>,
    pub display_name: String,
    pub timezone: String,
    pub units: String,
    pub primary_sports: Vec<String>,
    pub features: Option<AthleteFeatures>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UpdateProfilePayload {
    pub display_name: Option<String>,
    pub timezone: Option<String>,
    pub units: Option<String>,
    pub primary_sports: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AthleteThreshold {
    pub id: String,
    pub effective_from: String,
    pub ftp_watts: Option<u16>,
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub weight_kg: Option<f64>,
    pub cp_watts: Option<u16>,
    pub w_prime_j: Option<u32>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateThresholdPayload {
    pub effective_from: String,
    pub ftp_watts: Option<u16>,
    pub threshold_pace_s_per_km: Option<f64>,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub weight_kg: Option<f64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProfileResponse {
    pub profile: AthleteProfile,
    pub latest_thresholds: Option<AthleteThreshold>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThresholdsResponse {
    pub thresholds: Vec<AthleteThreshold>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeviceTokenRecord {
    pub token_hash: String,
    pub label: String,
    pub scope: String,
    pub last_used_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeviceTokensResponse {
    pub tokens: Vec<DeviceTokenRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CreatedDeviceToken {
    pub token: String,
    pub token_hash: String,
    pub label: String,
    pub scope: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrainingBlockRecord {
    pub id: String,
    pub name: String,
    pub phase: String,
    pub start_date: String,
    pub end_date: Option<String>,
    pub weekly_hours_target: f64,
    pub target_event: Option<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrainingBlocksResponse {
    pub blocks: Vec<TrainingBlockRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpsertBlockPayload {
    pub name: String,
    pub phase: String,
    pub start_date: String,
    pub end_date: Option<String>,
    pub weekly_hours_target: f64,
    pub target_event: Option<String>,
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AthleteNoteRecord {
    pub id: String,
    pub category: String,
    pub sport: Option<String>,
    pub content: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NotesResponse {
    pub notes: Vec<AthleteNoteRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkoutRecord {
    pub id: String,
    pub sport: Option<String>,
    pub name: String,
    pub description: String,
    pub category: String,
    pub spec: Option<Value>,
    pub spec_json: Option<String>,
    pub duration_s: u32,
    pub predicted_np: Option<f64>,
    pub predicted_if: Option<f64>,
    pub predicted_tss: Option<f64>,
    pub created_by: String,
    pub updated_at: String,
}

impl WorkoutRecord {
    /// Parse the workout into `AnyWorkoutSpec` regardless of whether `spec` or `spec_json` is populated.
    pub fn parsed_spec(&self) -> Option<AnyWorkoutSpec> {
        if let Some(ref val) = self.spec
            && let Ok(spec) = serde_json::from_value::<AnyWorkoutSpec>(val.clone())
        {
            return Some(spec);
        }
        if let Some(ref raw) = self.spec_json
            && let Ok(spec) = serde_json::from_str::<AnyWorkoutSpec>(raw)
        {
            return Some(spec);
        }
        None
    }

    pub fn effective_sport(&self) -> &str {
        self.sport.as_deref().unwrap_or("cycling")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkoutsResponse {
    pub workouts: Vec<WorkoutRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkoutResponse {
    pub workout: WorkoutRecord,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CreateWorkoutResponse {
    pub workout: WorkoutRecord,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FlattenedWorkoutResponse {
    pub workout_id: String,
    pub name: String,
    pub ftp_watts: u16,
    pub lthr_bpm: Option<u16>,
    pub hrmax_bpm: Option<u16>,
    pub weight_kg: Option<f64>,
    pub steps: Vec<FlattenedStep>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PlannedSessionRecord {
    pub id: String,
    pub scheduled_date: String,
    pub workout_id: String,
    pub status: String,
    pub coach_rationale: String,
    pub completed_ride_uuid: Option<String>,
    pub workout_name: String,
    pub workout_sport: Option<String>,
    pub workout_category: String,
    #[serde(alias = "workout_duration_s")]
    pub planned_duration_s: u32,
    pub predicted_if: Option<f64>,
    #[serde(alias = "workout_predicted_tss")]
    pub predicted_tss: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CalendarResponse {
    pub planned_sessions: Vec<PlannedSessionRecord>,
    pub completed_rides: Vec<RideRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScheduleSessionPayload {
    pub scheduled_date: String,
    pub workout_id: String,
    pub coach_rationale: Option<String>,
    pub replace_existing: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ScheduleSessionResponse {
    pub session: PlannedSessionRecord,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateCalendarSessionPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coach_rationale: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideRecord {
    pub ride_uuid: String,
    pub sport: Option<String>,
    pub name: String,
    pub source: String,
    pub workout_id: Option<String>,
    pub started_at: String,
    pub ride_day: String,
    pub r2_fit_key: String,
    pub fit_bytes: u64,
    pub duration_s: u32,
    pub distance_m: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub gap_s_per_km: Option<f64>,
    pub pa_hr_decoupling: Option<f64>,
    pub work_kj: f64,
    pub avg_power: Option<f64>,
    pub np_watts: Option<f64>,
    pub intensity_factor: Option<f64>,
    pub tss: f64,
    pub variability_index: Option<f64>,
    pub avg_hr: Option<f64>,
    pub max_hr: Option<f64>,
    pub efficiency_factor: Option<f64>,
    pub pw_hr_decoupling: Option<f64>,
    pub hrr_60s: Option<f64>,
    pub time_gt_90_hrmax_s: f64,
    pub avg_cadence: Option<f64>,
    pub compliance_pct: Option<f64>,
    pub power_zones: Option<PowerZoneSeconds>,
    pub hr_zones: Option<HrZoneSeconds>,
    pub quality_flags: Option<QualityFlags>,
    pub ftp_snapshot: Option<u16>,
    pub lthr_snapshot: Option<u16>,
    pub weight_kg_snapshot: Option<f64>,
    pub rpe: Option<u8>,
    pub feel: Option<u8>,
    pub notes: String,
    pub strava_upload_status: String,
    pub strava_error: Option<String>,
}

impl RideRecord {
    /// Returns true when a non-empty raw FIT object exists in R2 for download/timeseries/route extraction.
    pub fn has_fit_file(&self) -> bool {
        self.fit_bytes > 0 && !self.r2_fit_key.trim().is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RidesResponse {
    pub rides: Vec<RideRecord>,
    pub total: usize,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideIntervalDetail {
    pub step_index: usize,
    pub label: String,
    pub mode: Option<String>,
    pub is_work_interval: Option<bool>,
    pub planned_duration_s: Option<u32>,
    pub actual_duration_s: Option<u32>,
    pub target_watts: Option<f64>,
    pub actual_avg_watts: Option<f64>,
    pub pct_of_target: Option<f64>,
    pub avg_hr: Option<f64>,
    pub max_hr: Option<f64>,
    pub hr_drift_bpm: Option<f64>,
    pub avg_cadence: Option<f64>,
    pub erg_bias_pct: Option<f64>,
    pub status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ActivityLapDetail {
    pub lap_index: usize,
    pub duration_s: u32,
    pub distance_m: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub gap_s_per_km: Option<f64>,
    pub avg_power: Option<f64>,
    pub avg_hr: Option<f64>,
    pub max_hr: Option<f64>,
    pub avg_cadence: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RidePeakDetail {
    pub duration_s: u32,
    pub watts: f64,
    pub w_per_kg: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideDetailResponse {
    pub ride: RideRecord,
    pub intervals: Vec<RideIntervalDetail>,
    pub peaks: Vec<RidePeakDetail>,
    pub laps: Vec<ActivityLapDetail>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideTimeseriesPoint {
    pub t_s: u32,
    pub watts: Option<f64>,
    pub hr_bpm: Option<f64>,
    pub cadence_rpm: Option<f64>,
    pub speed_kph: Option<f64>,
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    pub elevation_m: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RideTimeseriesResponse {
    pub ride_uuid: String,
    pub name: String,
    pub bucket_seconds: u32,
    pub raw_samples: usize,
    pub points: Vec<RideTimeseriesPoint>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PatchRidePayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rpe: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feel: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default)]
    pub upload_strava: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UploadRideResponse {
    pub ride_uuid: String,
    pub idempotent: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CurrentPmcSummary {
    pub day: Option<String>,
    pub ctl: f64,
    pub atl: f64,
    pub tsb: f64,
    pub ramp_rate_7d: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DailyPmcRow {
    pub day: String,
    pub total_tss: f64,
    pub ctl: f64,
    pub atl: f64,
    pub tsb: f64,
    pub ramp_rate_7d: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WeeklyRollupRow {
    pub week_start: String,
    pub rides: usize,
    pub duration_s: i64,
    pub hours: f64,
    pub tss: f64,
    pub work_kj: f64,
    pub distance_m: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MmpRow {
    pub duration_s: u32,
    pub watts: f64,
    pub w_per_kg: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CpEstimateSummary {
    pub cp_watts: f64,
    pub w_prime_j: f64,
    pub r_squared: f64,
    pub eftp_watts: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FitnessOverviewResponse {
    pub current_pmc: CurrentPmcSummary,
    pub daily_pmc: Vec<DailyPmcRow>,
    pub weekly_rollups: Vec<WeeklyRollupRow>,
    pub mmp_42d: Vec<MmpRow>,
    pub mmp_90d: Vec<MmpRow>,
    pub cp_estimate_42d: Option<CpEstimateSummary>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RouteRecord {
    pub id: String,
    pub name: String,
    pub source: String,
    pub description: String,
    pub distance_m: f64,
    pub total_ascent_m: f64,
    pub max_grade_pct: f64,
    pub point_count: usize,
    pub loop_route: bool,
    pub is_preset: bool,
    pub is_default: bool,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateRoutePayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_route: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_start_idx: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_end_idx: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_as_copy: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set_default: Option<bool>,
}

impl RouteRecord {
    /// Build a `RoutePayload` suitable for sending to `trainer-bridge`.
    pub fn to_route_payload(
        &self,
        points: Vec<RoutePoint>,
        sim_mode: bool,
        trainer_difficulty_pct: u8,
    ) -> RoutePayload {
        RoutePayload {
            name: self.name.clone(),
            points,
            loop_route: self.loop_route,
            sim_mode,
            trainer_difficulty_pct,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RoutesResponse {
    pub routes: Vec<RouteRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RouteDetailResponse {
    pub route: RouteRecord,
    pub points: Vec<RoutePoint>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StravaStatusResponse {
    pub configured: bool,
    pub connected: bool,
    pub athlete_external_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StravaRetryResponse {
    pub ride_uuid: String,
    pub status: String,
    pub upload_id: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GarminStatusResponse {
    pub connected: bool,
    pub last_sync_at: Option<String>,
    pub last_error: Option<String>,
    pub token_expires_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GarminConnectResponse {
    pub ok: bool,
    pub status: GarminStatusResponse,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GarminSyncResponse {
    pub ok: bool,
    pub rate_limited: bool,
    pub retry_after_s: Option<u32>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub activities_imported: usize,
    pub activities_skipped: usize,
    pub biometrics_upserted: usize,
    pub has_more: Option<bool>,
    pub remaining_activities: Option<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BiometricsLatestRow {
    pub day: String,
    pub hrv_rmssd_ms: Option<f64>,
    pub hrv_status: Option<String>,
    pub resting_hr_bpm: Option<f64>,
    pub sleep_duration_s: Option<f64>,
    pub sleep_score: Option<f64>,
    pub body_battery_high: Option<f64>,
    pub weight_kg: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BiometricsSummary {
    pub latest: Option<BiometricsLatestRow>,
    pub hrv_7d_avg: Option<f64>,
    pub hrv_baseline_avg: Option<f64>,
    pub hrv_delta_pct: Option<f64>,
    pub resting_hr_7d_avg: Option<f64>,
    pub sleep_hours_7d_avg: Option<f64>,
    pub sleep_score_7d_avg: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BiometricsDayRow {
    pub day: String,
    pub hrv_rmssd_ms: Option<f64>,
    pub hrv_status: Option<String>,
    pub resting_hr_bpm: Option<f64>,
    pub sleep_duration_s: Option<f64>,
    pub sleep_score: Option<f64>,
    pub body_battery_high: Option<f64>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BiometricsResponse {
    pub days: u32,
    pub summary: BiometricsSummary,
    pub biometrics: Vec<BiometricsDayRow>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VersionResponse {
    pub build_sha: String,
    pub app_env: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OkResponse {
    pub ok: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RebuildPmcResponse {
    pub ok: bool,
    pub days_computed: Option<usize>,
}

#[cfg(target_arch = "wasm32")]
pub mod client {
    use super::*;
    use js_sys::{Array, Uint8Array};
    use serde::de::DeserializeOwned;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::JsValue;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        Blob, BlobPropertyBag, FormData, Headers, HtmlAnchorElement, Request, RequestCache,
        RequestCredentials, RequestInit, Response, Url,
    };

    const API_GET_CACHE_TTL_MS: f64 = 15_000.0;

    thread_local! {
        static API_GET_CACHE: RefCell<HashMap<String, (f64, String)>> =
            RefCell::new(HashMap::new());
        static API_CACHE_EPOCH: Cell<u64> = const { Cell::new(0) };
    }

    fn cacheable_api_get(url: &str) -> bool {
        url.starts_with("/api/fitness/")
            || url.starts_with("/api/rides")
            || url.starts_with("/api/workouts")
            || url.starts_with("/api/athlete/")
            || url.starts_with("/api/routes")
    }

    fn api_cache_epoch() -> u64 {
        API_CACHE_EPOCH.with(Cell::get)
    }

    fn get_cached_api_text(url: &str) -> Option<String> {
        API_GET_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let now = js_sys::Date::now();
            let (expires_at, text) = cache.get(url).cloned()?;
            if expires_at <= now {
                cache.remove(url);
                return None;
            }
            Some(text)
        })
    }

    fn set_cached_api_text(url: &str, text: &str) {
        API_GET_CACHE.with(|cache| {
            cache.borrow_mut().insert(
                url.to_owned(),
                (js_sys::Date::now() + API_GET_CACHE_TTL_MS, text.to_owned()),
            );
        });
    }

    pub fn clear_api_get_cache() {
        API_CACHE_EPOCH.with(|epoch| epoch.set(epoch.get().wrapping_add(1)));
        API_GET_CACHE.with(|cache| cache.borrow_mut().clear());
    }

    /// Return `window.location.origin` if available.
    pub fn browser_origin() -> String {
        web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default()
    }

    /// Navigate browser to the given URL path or external OAuth location.
    pub fn navigate_to(url: &str) {
        if let Some(win) = web_sys::window() {
            let _ = win.location().assign(url);
        }
    }

    /// Copy UTF-8 text to clipboard cleanly without panicking if unsupported.
    pub async fn copy_to_clipboard(text: &str) -> Result<(), String> {
        let win = web_sys::window().ok_or_else(|| "Missing window".to_owned())?;
        let clipboard = win.navigator().clipboard();
        JsFuture::from(clipboard.write_text(text))
            .await
            .map_err(|_| "Clipboard write failed".to_owned())?;
        Ok(())
    }

    /// Trigger a browser file download from raw bytes.
    pub fn download_bytes(filename: &str, mime: &str, bytes: &[u8]) {
        let Some(win) = web_sys::window() else { return };
        let Some(doc) = win.document() else { return };
        let array = Array::new();
        let view = Uint8Array::from(bytes);
        array.push(&view);
        let opts = BlobPropertyBag::new();
        opts.set_type(mime);
        let Ok(blob) = Blob::new_with_u8_array_sequence_and_options(&array, &opts) else {
            return;
        };
        let Ok(obj_url) = Url::create_object_url_with_blob(&blob) else {
            return;
        };
        if let Ok(el) = doc.create_element("a")
            && let Ok(anchor) = el.dyn_into::<HtmlAnchorElement>()
        {
            anchor.set_href(&obj_url);
            anchor.set_download(filename);
            anchor.click();
        }
        let _ = Url::revoke_object_url(&obj_url);
    }

    async fn fetch_raw(
        url: &str,
        method: &str,
        json_body: Option<&str>,
        form_body: Option<&FormData>,
    ) -> Result<(u16, String, String), String> {
        if method != "GET" {
            clear_api_get_cache();
        }

        let win = web_sys::window().ok_or_else(|| "Browser window unavailable".to_owned())?;
        let init = RequestInit::new();
        init.set_method(method);
        init.set_credentials(RequestCredentials::SameOrigin);
        init.set_cache(RequestCache::NoStore);

        if let Some(body) = json_body {
            let headers = Headers::new().map_err(|_| "Headers error".to_owned())?;
            headers
                .set("Content-Type", "application/json")
                .map_err(|_| "Header set error".to_owned())?;
            init.set_headers(&headers);
            init.set_body(&JsValue::from_str(body));
        } else if let Some(form) = form_body {
            init.set_body(form.as_ref());
        }

        let mut fetch_error = None;
        let mut resp_val = None;
        let attempts = if method == "GET" { 2 } else { 1 };
        for attempt in 0..attempts {
            let request = Request::new_with_str_and_init(url, &init)
                .map_err(|e| format!("Failed to construct request: {e:?}"))?;
            match JsFuture::from(win.fetch_with_request(&request)).await {
                Ok(value) => {
                    resp_val = Some(value);
                    break;
                }
                Err(err) => {
                    fetch_error = Some(format!("Network error: {err:?}"));
                    if attempt + 1 < attempts {
                        continue;
                    }
                }
            }
        }
        let resp_val =
            resp_val.ok_or_else(|| fetch_error.unwrap_or_else(|| "Network error".to_owned()))?;
        let resp: Response = resp_val
            .dyn_into()
            .map_err(|_| "Invalid fetch response".to_owned())?;
        let status = resp.status();
        let status_text = resp.status_text();
        if method != "GET" && (200..300).contains(&status) {
            clear_api_get_cache();
        }
        let text_promise = resp
            .text()
            .map_err(|_| "Failed to read response text".to_owned())?;
        let text_val = JsFuture::from(text_promise)
            .await
            .map_err(|_| "Failed to decode response text".to_owned())?;
        let text = text_val.as_string().unwrap_or_default();
        Ok((status, status_text, text))
    }

    async fn request_json<T: DeserializeOwned>(
        url: &str,
        method: &str,
        json_body: Option<String>,
    ) -> Result<T, String> {
        if method == "GET"
            && cacheable_api_get(url)
            && let Some(text) = get_cached_api_text(url)
            && let Ok(parsed) = serde_json::from_str::<T>(&text)
        {
            return Ok(parsed);
        }

        let start_epoch = api_cache_epoch();
        let (status, status_text, text) =
            fetch_raw(url, method, json_body.as_deref(), None).await?;
        if !(200..300).contains(&status) {
            return Err(extract_api_error(&text, &status_text, status));
        }
        if method == "GET" && cacheable_api_get(url) && api_cache_epoch() == start_epoch {
            set_cached_api_text(url, &text);
        }
        serde_json::from_str::<T>(&text).map_err(|e| format!("Invalid JSON from {url}: {e}"))
    }

    pub async fn get_version() -> Result<VersionResponse, String> {
        request_json("/api/version", "GET", None).await
    }

    pub async fn get_me() -> Result<AuthState, String> {
        request_json("/api/auth/me", "GET", None).await
    }

    pub async fn start_google_sign_in(callback_url: &str) -> Result<String, String> {
        #[derive(Serialize)]
        struct Body<'a> {
            provider: &'a str,
            #[serde(rename = "callbackURL")]
            callback_url: &'a str,
            #[serde(rename = "errorCallbackURL")]
            error_callback_url: &'a str,
        }
        #[derive(Deserialize)]
        struct Resp {
            url: String,
        }
        let payload = serde_json::to_string(&Body {
            provider: "google",
            callback_url,
            error_callback_url: callback_url,
        })
        .map_err(|e| e.to_string())?;
        let res: Resp = request_json("/api/auth/sign-in/social", "POST", Some(payload)).await?;
        Ok(res.url)
    }

    pub async fn start_local_preview_sign_in() -> Result<(), String> {
        let _: OkResponse = request_json("/api/auth/local-preview", "POST", None).await?;
        Ok(())
    }

    pub async fn logout() -> Result<(), String> {
        let _: OkResponse = request_json("/api/auth/logout", "POST", None).await?;
        Ok(())
    }

    pub async fn get_profile() -> Result<ProfileResponse, String> {
        request_json("/api/athlete/profile", "GET", None).await
    }

    pub async fn update_profile(payload: &UpdateProfilePayload) -> Result<AthleteProfile, String> {
        #[derive(Deserialize)]
        struct Resp {
            profile: AthleteProfile,
        }
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json("/api/athlete/profile", "PUT", Some(body)).await?;
        Ok(res.profile)
    }

    pub async fn get_thresholds() -> Result<Vec<AthleteThreshold>, String> {
        let res: ThresholdsResponse = request_json("/api/athlete/thresholds", "GET", None).await?;
        Ok(res.thresholds)
    }

    pub async fn create_threshold(
        payload: &CreateThresholdPayload,
    ) -> Result<AthleteThreshold, String> {
        #[derive(Deserialize)]
        struct Resp {
            threshold: AthleteThreshold,
        }
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json("/api/athlete/thresholds", "POST", Some(body)).await?;
        Ok(res.threshold)
    }

    pub async fn delete_threshold(id: &str) -> Result<(), String> {
        let url = format!("/api/athlete/thresholds/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn list_device_tokens() -> Result<Vec<DeviceTokenRecord>, String> {
        let res: DeviceTokensResponse = request_json("/api/auth/tokens", "GET", None).await?;
        Ok(res.tokens)
    }

    pub async fn create_device_token(
        label: &str,
        scope: &str,
    ) -> Result<CreatedDeviceToken, String> {
        let payload = serde_json::json!({ "label": label, "scope": scope }).to_string();
        request_json("/api/auth/tokens", "POST", Some(payload)).await
    }

    pub async fn delete_device_token(token_hash: &str) -> Result<(), String> {
        let url = format!("/api/auth/tokens/{}", url_encode_component(token_hash));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_blocks() -> Result<Vec<TrainingBlockRecord>, String> {
        let res: TrainingBlocksResponse = request_json("/api/athlete/blocks", "GET", None).await?;
        Ok(res.blocks)
    }

    pub async fn create_block(payload: &UpsertBlockPayload) -> Result<TrainingBlockRecord, String> {
        #[derive(Deserialize)]
        struct Resp {
            block: TrainingBlockRecord,
        }
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json("/api/athlete/blocks", "POST", Some(body)).await?;
        Ok(res.block)
    }

    pub async fn get_notes() -> Result<Vec<AthleteNoteRecord>, String> {
        let res: NotesResponse = request_json("/api/athlete/notes", "GET", None).await?;
        Ok(res.notes)
    }

    pub async fn archive_note(id: &str) -> Result<(), String> {
        let url = format!("/api/athlete/notes/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_workouts() -> Result<Vec<WorkoutRecord>, String> {
        let res: WorkoutsResponse = request_json("/api/workouts", "GET", None).await?;
        Ok(res.workouts)
    }

    pub async fn get_workout(id: &str) -> Result<WorkoutRecord, String> {
        let url = format!("/api/workouts/{}", url_encode_component(id));
        let res: WorkoutResponse = request_json(&url, "GET", None).await?;
        Ok(res.workout)
    }

    pub async fn create_workout(
        spec: &AnyWorkoutSpec,
        source: Option<&str>,
    ) -> Result<CreateWorkoutResponse, String> {
        let url = if source == Some("import") {
            "/api/workouts?source=import"
        } else {
            "/api/workouts"
        };
        let body = serde_json::to_string(spec).map_err(|e| e.to_string())?;
        request_json(url, "POST", Some(body)).await
    }

    pub async fn update_workout(
        id: &str,
        spec: &AnyWorkoutSpec,
    ) -> Result<CreateWorkoutResponse, String> {
        let url = format!("/api/workouts/{}", url_encode_component(id));
        let body = serde_json::to_string(spec).map_err(|e| e.to_string())?;
        request_json(&url, "PUT", Some(body)).await
    }

    pub async fn delete_workout(id: &str) -> Result<(), String> {
        let url = format!("/api/workouts/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_flattened_workout(id: &str) -> Result<FlattenedWorkoutResponse, String> {
        let url = format!("/api/workouts/{}/flattened", url_encode_component(id));
        request_json(&url, "GET", None).await
    }

    pub async fn get_calendar(start: &str, end: &str) -> Result<CalendarResponse, String> {
        request_json(&calendar_query_url(start, end), "GET", None).await
    }

    pub async fn schedule_session(
        payload: &ScheduleSessionPayload,
    ) -> Result<ScheduleSessionResponse, String> {
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        request_json("/api/calendar/sessions", "POST", Some(body)).await
    }

    pub async fn update_calendar_session(
        id: &str,
        payload: &UpdateCalendarSessionPayload,
    ) -> Result<PlannedSessionRecord, String> {
        #[derive(Deserialize)]
        struct Resp {
            session: PlannedSessionRecord,
        }
        let url = format!("/api/calendar/sessions/{}", url_encode_component(id));
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json(&url, "PATCH", Some(body)).await?;
        Ok(res.session)
    }

    pub async fn delete_calendar_session(id: &str) -> Result<(), String> {
        let url = format!("/api/calendar/sessions/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_rides(limit: usize) -> Result<Vec<RideRecord>, String> {
        let res: RidesResponse =
            request_json(&format!("/api/rides?limit={limit}"), "GET", None).await?;
        Ok(res.rides)
    }

    pub async fn get_rides_page(
        limit: usize,
        offset: usize,
        sport: Option<&str>,
        query: Option<&str>,
    ) -> Result<RidesResponse, String> {
        let mut url = format!("/api/rides?limit={limit}&offset={offset}");
        if let Some(sport) = sport.filter(|s| !s.is_empty() && *s != "all") {
            url.push_str("&sport=");
            url.push_str(&url_encode_component(sport));
        }
        if let Some(query) = query.map(str::trim).filter(|s| !s.is_empty()) {
            url.push_str("&q=");
            url.push_str(&url_encode_component(query));
        }
        request_json(&url, "GET", None).await
    }

    pub async fn delete_ride(uuid: &str) -> Result<(), String> {
        let url = format!("/api/rides/{}", url_encode_component(uuid));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_ride_detail(uuid: &str) -> Result<RideDetailResponse, String> {
        let url = format!("/api/rides/{}", url_encode_component(uuid));
        request_json(&url, "GET", None).await
    }

    pub async fn get_ride_timeseries(
        uuid: &str,
        bucket_seconds: u32,
    ) -> Result<RideTimeseriesResponse, String> {
        let url = format!(
            "/api/rides/{}/timeseries?bucket_seconds={bucket_seconds}",
            url_encode_component(uuid)
        );
        request_json(&url, "GET", None).await
    }

    pub async fn retry_strava_upload(uuid: &str) -> Result<StravaRetryResponse, String> {
        let url = format!("/api/strava/retry/{}", url_encode_component(uuid));
        request_json(&url, "POST", None).await
    }

    pub async fn patch_ride(uuid: &str, payload: &PatchRidePayload) -> Result<RideRecord, String> {
        #[derive(Deserialize)]
        struct Resp {
            ride: RideRecord,
        }
        let url = format!("/api/rides/{}", url_encode_component(uuid));
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let res: Resp = request_json(&url, "PATCH", Some(body)).await?;
        Ok(res.ride)
    }

    pub async fn upload_ride_multipart(
        summary: &RideUploadSummary,
        fit_bytes: &[u8],
    ) -> Result<UploadRideResponse, String> {
        let form = FormData::new().map_err(|_| "FormData unavailable".to_owned())?;
        let summary_json = serde_json::to_string(summary).map_err(|e| e.to_string())?;
        form.append_with_str("summary", &summary_json)
            .map_err(|_| "Failed to append summary".to_owned())?;

        let arr = Array::new();
        let u8arr = Uint8Array::from(fit_bytes);
        arr.push(&u8arr);
        let opts = BlobPropertyBag::new();
        opts.set_type("application/vnd.ant.fit");
        let blob = Blob::new_with_u8_array_sequence_and_options(&arr, &opts)
            .map_err(|_| "Failed to create FIT blob".to_owned())?;
        form.append_with_blob_and_filename("fit", &blob, &format!("{}.fit", summary.ride_uuid))
            .map_err(|_| "Failed to append fit blob".to_owned())?;

        let (status, status_text, text) =
            fetch_raw("/api/rides", "POST", None, Some(&form)).await?;
        if !(200..300).contains(&status) {
            return Err(extract_api_error(&text, &status_text, status));
        }
        serde_json::from_str::<UploadRideResponse>(&text).map_err(|e| e.to_string())
    }

    pub async fn get_fitness_overview(days: u32) -> Result<FitnessOverviewResponse, String> {
        request_json(&format!("/api/fitness/overview?days={days}"), "GET", None).await
    }

    pub async fn get_biometrics(days: u32) -> Option<BiometricsResponse> {
        request_json(&format!("/api/fitness/biometrics?days={days}"), "GET", None)
            .await
            .ok()
    }

    pub async fn save_polar_hrv(
        day: Option<&str>,
        hrv_rmssd_ms: u32,
        average_hr_bpm: Option<u8>,
        rr_count: u32,
        duration_s: u32,
    ) -> Result<(), String> {
        let mut payload = serde_json::Map::new();
        if let Some(day) = day {
            payload.insert("day".into(), Value::String(day.to_owned()));
        }
        payload.insert("hrv_rmssd_ms".into(), Value::from(hrv_rmssd_ms as f64));
        payload.insert(
            "average_hr_bpm".into(),
            average_hr_bpm.map_or(Value::Null, Value::from),
        );
        payload.insert("rr_count".into(), Value::from(rr_count));
        payload.insert("duration_s".into(), Value::from(duration_s));
        let body = Value::Object(payload).to_string();
        let _: OkResponse =
            request_json("/api/fitness/biometrics/polar", "POST", Some(body)).await?;
        Ok(())
    }

    pub async fn get_routes() -> Result<Vec<RouteRecord>, String> {
        let res: RoutesResponse = request_json("/api/routes", "GET", None).await?;
        Ok(res.routes)
    }

    pub async fn get_default_route() -> Result<RouteDetailResponse, String> {
        request_json("/api/routes/default", "GET", None).await
    }

    pub async fn get_route(id: &str) -> Result<RouteDetailResponse, String> {
        let url = format!("/api/routes/{}", url_encode_component(id));
        request_json(&url, "GET", None).await
    }

    pub async fn update_route(
        id: &str,
        payload: &UpdateRoutePayload,
    ) -> Result<RouteDetailResponse, String> {
        let url = format!("/api/routes/{}", url_encode_component(id));
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        request_json(&url, "PATCH", Some(body)).await
    }

    pub async fn set_default_route(id: &str) -> Result<(), String> {
        let url = format!("/api/routes/{}/default", url_encode_component(id));
        let _: OkResponse = request_json(&url, "POST", None).await?;
        Ok(())
    }

    pub async fn upload_gpx_route(
        gpx_xml: &str,
        name: Option<&str>,
    ) -> Result<RouteDetailResponse, String> {
        let payload = serde_json::json!({ "gpx_xml": gpx_xml, "name": name }).to_string();
        request_json("/api/routes/gpx", "POST", Some(payload)).await
    }

    pub async fn extract_route_from_ride(ride_uuid: &str) -> Result<RouteDetailResponse, String> {
        let url = format!("/api/routes/from-ride/{}", url_encode_component(ride_uuid));
        request_json(&url, "POST", None).await
    }

    pub async fn delete_route(id: &str) -> Result<(), String> {
        let url = format!("/api/routes/{}", url_encode_component(id));
        let _: OkResponse = request_json(&url, "DELETE", None).await?;
        Ok(())
    }

    pub async fn get_strava_status() -> StravaStatusResponse {
        request_json("/api/strava/status", "GET", None)
            .await
            .unwrap_or_default()
    }

    pub async fn get_garmin_status() -> GarminStatusResponse {
        request_json("/api/garmin/status", "GET", None)
            .await
            .unwrap_or_default()
    }

    pub async fn connect_garmin(api_key: &str) -> Result<GarminConnectResponse, String> {
        let body = serde_json::json!({ "api_key": api_key }).to_string();
        request_json("/api/garmin/connect", "POST", Some(body)).await
    }

    pub async fn sync_garmin_now(days: u32) -> Result<GarminSyncResponse, String> {
        let body = serde_json::json!({ "days": days }).to_string();
        request_json("/api/garmin/sync", "POST", Some(body)).await
    }

    pub async fn sync_garmin_range(
        start_date: &str,
        end_date: &str,
        skip_pmc_recompute: bool,
        max_activities: Option<u32>,
    ) -> Result<GarminSyncResponse, String> {
        let mut payload = serde_json::Map::new();
        payload.insert("start_date".into(), Value::String(start_date.to_owned()));
        payload.insert("end_date".into(), Value::String(end_date.to_owned()));
        payload.insert("skip_pmc_recompute".into(), Value::Bool(skip_pmc_recompute));
        if let Some(max_act) = max_activities {
            payload.insert("max_activities".into(), Value::from(max_act));
        }
        let body = Value::Object(payload).to_string();
        let (status, status_text, text) =
            fetch_raw("/api/garmin/sync", "POST", Some(&body), None).await?;
        let parsed = serde_json::from_str::<GarminSyncResponse>(&text).ok();
        if status == 429
            && let Some(ref resp) = parsed
            && resp.rate_limited
        {
            return Ok(resp.clone());
        }
        if !(200..300).contains(&status) {
            return Err(parsed
                .and_then(|p| p.error)
                .unwrap_or_else(|| extract_api_error(&text, &status_text, status)));
        }
        parsed.ok_or_else(|| "Invalid JSON from /api/garmin/sync".to_owned())
    }

    pub async fn rebuild_pmc() -> Result<RebuildPmcResponse, String> {
        request_json("/api/import/rebuild-pmc", "POST", None).await
    }

    pub async fn disconnect_garmin() -> Result<(), String> {
        let _: OkResponse = request_json("/api/garmin/disconnect", "DELETE", None).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_url_and_error_helpers_handle_special_characters_and_json() {
        assert_eq!(
            calendar_query_url("2026-04-01", "2026-04-30"),
            "/api/calendar?start=2026-04-01&end=2026-04-30"
        );
        assert_eq!(
            workout_export_fit_url("wk 1/a"),
            "/api/workouts/wk%201%2Fa/export.fit"
        );
        assert_eq!(
            extract_api_error(r#"{"error":"Unauthorized session"}"#, "Unauthorized", 401),
            "Unauthorized session"
        );
        assert_eq!(
            extract_api_error("", "Service Unavailable", 503),
            "Service Unavailable (503)"
        );
    }

    #[test]
    fn calendar_response_deserializes_worker_aliases() {
        let raw = r#"{
          "planned_sessions": [{
            "id": "ps1",
            "scheduled_date": "2026-04-12",
            "workout_id": "w1",
            "status": "planned",
            "coach_rationale": "Threshold check",
            "workout_name": "2x15 Tempo",
            "workout_sport": "cycling",
            "workout_category": "tempo",
            "workout_duration_s": 3600,
            "workout_predicted_tss": 74.5
          }],
          "completed_rides": []
        }"#;
        let parsed: CalendarResponse = serde_json::from_str(raw).unwrap_or_else(|_| unreachable!());
        assert_eq!(parsed.planned_sessions.len(), 1);
        assert_eq!(parsed.planned_sessions[0].planned_duration_s, 3600);
        assert_eq!(parsed.planned_sessions[0].predicted_tss, Some(74.5));
    }
}
</file>

<file path="crates/paincave-web/src/bridge_client.rs">
//! Persistent WebSocket client for local `trainer-bridge` daemon (`ws://127.0.0.1:8765/ws`).

use paincave_core::protocol::{
    BridgeCommand, BridgeEvent, FlattenedStep, HrvMeasurementPhase, HrvMeasurementStatus,
    LiveHistoryPoint, LiveStreamKind, LiveStreamStatus, OPEN_ENDED_STEP_DURATION_S,
    RideUploadSummary, RoutePayload, SensorStatus, UploadStatus, WorkoutExecutionState,
    WorkoutStepMode,
};
use serde::{Deserialize, Serialize};

pub const DEFAULT_BRIDGE_WS_URL: &str = "ws://127.0.0.1:8765/ws";
pub const SESSION_STORAGE_PREFIX: &str = "paincave_bridge_session_v1:";
pub const MAX_HISTORY_POINTS: usize = 7200;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn normalize_saved_bridge_url(saved: Option<&str>) -> String {
    match saved
        .map(str::trim)
        .filter(|url| url.starts_with("ws://") || url.starts_with("wss://"))
    {
        Some(url) if url != "ws://127.0.0.1:18765/ws" => url.to_owned(),
        _ => DEFAULT_BRIDGE_WS_URL.to_owned(),
    }
}

/// Extracted telemetry frame stored inside reactive frontend state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryView {
    pub ts_ms: i64,
    pub ride_uuid: Option<String>,
    pub workout_name: Option<String>,
    pub state: WorkoutExecutionState,
    pub elapsed_s: u32,
    pub step_index: usize,
    pub total_steps: usize,
    pub step_label: Option<String>,
    pub step_elapsed_s: u32,
    pub step_remaining_s: u32,
    pub mode: WorkoutStepMode,
    pub target_watts: Option<u16>,
    pub target_grade_pct: Option<f64>,
    pub erg_bias_pct: u16,
    pub target_cadence_rpm: Option<u16>,
    pub watts: Option<u16>,
    pub watts_3s: Option<u16>,
    pub cadence_rpm: Option<u8>,
    pub hr_bpm: Option<u8>,
    pub speed_kph: Option<f64>,
    pub synthetic_route: bool,
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    pub elevation_m: Option<f64>,
    pub distance_m: Option<f64>,
    pub grade_pct: Option<f64>,
    pub text_cue: Option<String>,
    pub sensors: SensorStatus,
    pub pending_uploads: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideSavedView {
    pub ride_uuid: String,
    pub upload_status: UploadStatus,
    pub fit_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideSummaryPreviewView {
    pub summary: RideUploadSummary,
    pub sample_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UploadStatusUpdateView {
    pub ride_uuid: String,
    pub upload_status: UploadStatus,
    pub error: Option<String>,
    pub strava_upload_status: Option<String>,
    pub pending_uploads: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PersistedBridgeSession {
    pub loaded_workout_name: Option<String>,
    pub loaded_steps: Vec<FlattenedStep>,
    pub loaded_route: Option<RoutePayload>,
    pub live_history: Vec<LiveHistoryPoint>,
}

/// Complete reactive snapshot exposed to Leptos views.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BridgeClientSnapshot {
    pub connected: bool,
    pub telemetry: Option<TelemetryView>,
    pub hrv_measurement: HrvMeasurementStatus,
    pub live_stream: LiveStreamStatus,
    pub summary_preview: Option<RideSummaryPreviewView>,
    pub last_saved: Option<RideSavedView>,
    pub last_upload_update: Option<UploadStatusUpdateView>,
    pub last_error: Option<String>,
    pub loaded_workout_name: Option<String>,
    pub loaded_steps: Vec<FlattenedStep>,
    pub loaded_route: Option<RoutePayload>,
    pub live_history: Vec<LiveHistoryPoint>,
}

impl BridgeClientSnapshot {
    pub fn is_workout_idle(&self) -> bool {
        matches!(
            self.telemetry.as_ref().map(|t| t.state),
            None | Some(WorkoutExecutionState::Idle)
        )
    }

    pub fn has_active_ride(&self) -> bool {
        matches!(
            self.telemetry.as_ref().map(|t| t.state),
            Some(
                WorkoutExecutionState::Running
                    | WorkoutExecutionState::Paused
                    | WorkoutExecutionState::AutoPaused
                    | WorkoutExecutionState::Completed
            )
        )
    }

    pub fn to_persisted(&self) -> Option<PersistedBridgeSession> {
        let has_session = self.loaded_workout_name.is_some()
            || !self.loaded_steps.is_empty()
            || self.loaded_route.is_some()
            || !self.live_history.is_empty();
        if !has_session {
            return None;
        }
        let start = self.live_history.len().saturating_sub(MAX_HISTORY_POINTS);
        Some(PersistedBridgeSession {
            loaded_workout_name: self.loaded_workout_name.clone(),
            loaded_steps: self.loaded_steps.clone(),
            loaded_route: self.loaded_route.clone(),
            live_history: self.live_history[start..].to_vec(),
        })
    }

    pub fn from_persisted(persisted: Option<PersistedBridgeSession>) -> Self {
        match persisted {
            Some(p) => {
                let start = p.live_history.len().saturating_sub(MAX_HISTORY_POINTS);
                Self {
                    loaded_workout_name: p.loaded_workout_name,
                    loaded_steps: p.loaded_steps,
                    loaded_route: p.loaded_route,
                    live_history: p.live_history[start..].to_vec(),
                    ..Self::default()
                }
            }
            None => Self::default(),
        }
    }
}

/// Pure, runtime-agnostic bridge client state machine (testable natively).
#[derive(Debug, Clone, Default)]
pub struct BridgeStateMachine {
    pub snapshot: BridgeClientSnapshot,
    pub pending_commands: Vec<BridgeCommand>,
    pub saw_non_idle_state: bool,
    pub local_load_at_ms: f64,
    pub reconnect_attempt: u32,
}

impl BridgeStateMachine {
    pub fn new(persisted: Option<PersistedBridgeSession>) -> Self {
        Self {
            snapshot: BridgeClientSnapshot::from_persisted(persisted),
            ..Self::default()
        }
    }

    pub fn clear_saved_ride(&mut self) -> bool {
        if self.snapshot.last_saved.is_some() {
            self.snapshot.last_saved = None;
            true
        } else {
            false
        }
    }

    pub fn clear_summary_preview(&mut self) -> bool {
        if self.snapshot.summary_preview.is_some() {
            self.snapshot.summary_preview = None;
            true
        } else {
            false
        }
    }

    pub fn clear_error(&mut self) -> bool {
        if self.snapshot.last_error.is_some() {
            self.snapshot.last_error = None;
            true
        } else {
            false
        }
    }

    pub fn apply_event(&mut self, event: BridgeEvent, now_ms: f64) -> bool {
        let mut persist_dirty = false;
        match event {
            BridgeEvent::SessionState {
                workout_name,
                steps,
                route,
                history,
            } => {
                let is_remote_idle = workout_name.is_none() && steps.is_empty() && route.is_none();
                if !is_remote_idle || self.pending_commands.is_empty() {
                    self.snapshot.loaded_workout_name = workout_name;
                    self.snapshot.loaded_steps = steps;
                    self.snapshot.loaded_route = route;
                    let start = history.len().saturating_sub(MAX_HISTORY_POINTS);
                    self.snapshot.live_history = history[start..].to_vec();
                    persist_dirty = true;
                }
            }
            BridgeEvent::Telemetry {
                ts_ms,
                ride_uuid,
                workout_name,
                state,
                elapsed_s,
                step_index,
                total_steps,
                step_label,
                step_elapsed_s,
                step_remaining_s,
                mode,
                target_watts,
                target_grade_pct,
                erg_bias_pct,
                target_cadence_rpm,
                watts,
                watts_3s,
                cadence_rpm,
                hr_bpm,
                speed_kph,
                synthetic_route,
                lat_deg,
                lon_deg,
                elevation_m,
                distance_m,
                grade_pct,
                text_cue,
                sensors,
                pending_uploads,
            } => {
                self.snapshot.hrv_measurement = sensors.hrv.clone();
                self.snapshot.live_stream = sensors.live_stream.clone();
                if state != WorkoutExecutionState::Idle {
                    self.saw_non_idle_state = true;
                    self.local_load_at_ms = 0.0;
                }

                let tv = TelemetryView {
                    ts_ms,
                    ride_uuid,
                    workout_name: workout_name.clone(),
                    state,
                    elapsed_s,
                    step_index,
                    total_steps,
                    step_label,
                    step_elapsed_s,
                    step_remaining_s,
                    mode,
                    target_watts,
                    target_grade_pct,
                    erg_bias_pct,
                    target_cadence_rpm,
                    watts,
                    watts_3s,
                    cadence_rpm,
                    hr_bpm,
                    speed_kph,
                    synthetic_route,
                    lat_deg,
                    lon_deg,
                    elevation_m,
                    distance_m,
                    grade_pct,
                    text_cue,
                    sensors,
                    pending_uploads,
                };

                if state == WorkoutExecutionState::Idle {
                    let should_clear = self.pending_commands.is_empty()
                        && (self.saw_non_idle_state
                            || (self.local_load_at_ms > 0.0
                                && now_ms - self.local_load_at_ms > 2500.0)
                            || self.local_load_at_ms == 0.0);
                    self.snapshot.telemetry = Some(tv);
                    if should_clear {
                        self.saw_non_idle_state = false;
                        self.snapshot.loaded_workout_name = None;
                        self.snapshot.loaded_steps.clear();
                        self.snapshot.loaded_route = None;
                        self.snapshot.live_history.clear();
                        persist_dirty = true;
                    }
                } else if matches!(
                    state,
                    WorkoutExecutionState::Running | WorkoutExecutionState::AutoPaused
                ) {
                    if let Some(name) = workout_name {
                        self.snapshot.loaded_workout_name = Some(name);
                    }
                    let same_t = self
                        .snapshot
                        .live_history
                        .last()
                        .is_some_and(|p| p.t_s == elapsed_s);
                    if !same_t {
                        self.snapshot.live_history.push(LiveHistoryPoint {
                            t_s: elapsed_s,
                            watts,
                            target_watts,
                            hr_bpm,
                        });
                        if self.snapshot.live_history.len() > MAX_HISTORY_POINTS {
                            let excess = self.snapshot.live_history.len() - MAX_HISTORY_POINTS;
                            self.snapshot.live_history.drain(0..excess);
                        }
                    }
                    self.snapshot.telemetry = Some(tv);
                    persist_dirty = true;
                } else {
                    if let Some(name) = workout_name {
                        self.snapshot.loaded_workout_name = Some(name);
                    }
                    self.snapshot.telemetry = Some(tv);
                }
            }
            BridgeEvent::RideSummaryPreview {
                summary,
                sample_count,
            } => {
                self.snapshot.summary_preview = Some(RideSummaryPreviewView {
                    summary: *summary,
                    sample_count,
                });
            }
            BridgeEvent::RideSaved {
                ride_uuid,
                upload_status,
                fit_bytes,
            } => {
                self.saw_non_idle_state = false;
                self.snapshot.summary_preview = None;
                self.snapshot.last_saved = Some(RideSavedView {
                    ride_uuid,
                    upload_status,
                    fit_bytes,
                });
                self.snapshot.loaded_workout_name = None;
                self.snapshot.loaded_steps.clear();
                self.snapshot.loaded_route = None;
                self.snapshot.live_history.clear();
                persist_dirty = true;
            }
            BridgeEvent::UploadStatusUpdate {
                ride_uuid,
                upload_status,
                error,
                strava_upload_status,
                pending_uploads,
            } => {
                if let Some(ref mut tel) = self.snapshot.telemetry {
                    tel.pending_uploads = pending_uploads;
                }
                if let Some(ref mut saved) = self.snapshot.last_saved
                    && saved.ride_uuid == ride_uuid
                {
                    saved.upload_status = upload_status;
                }
                self.snapshot.last_upload_update = Some(UploadStatusUpdateView {
                    ride_uuid,
                    upload_status,
                    error,
                    strava_upload_status,
                    pending_uploads,
                });
            }
            BridgeEvent::Error { code, message } => {
                let legacy_optional_command_error = code == "INVALID_COMMAND"
                    && message.contains("unknown variant")
                    && [
                        "request_ride_summary",
                        "set_route_mode",
                        "clear_manual_target",
                        "retry_uploads",
                    ]
                    .iter()
                    .any(|command| message.contains(command));
                if legacy_optional_command_error {
                    self.snapshot.last_error = None;
                } else {
                    self.snapshot.last_error = Some(format!("{code}: {message}"));
                }
            }
        }
        persist_dirty
    }

    pub fn prepare_send(&mut self, cmd: &BridgeCommand, is_open: bool, now_ms: f64) -> bool {
        let mut persist_dirty = false;
        let is_active = self.snapshot.has_active_ride();
        match cmd {
            BridgeCommand::LoadWorkout {
                name, steps, route, ..
            } => {
                if !is_active {
                    self.local_load_at_ms = now_ms;
                    self.saw_non_idle_state = false;
                    self.snapshot.loaded_workout_name = Some(name.clone());
                    self.snapshot.loaded_steps = steps.clone();
                    self.snapshot.loaded_route = route.clone();
                    self.snapshot.live_history.clear();
                    self.snapshot.last_saved = None;
                    self.snapshot.summary_preview = None;
                    persist_dirty = true;
                }
            }
            BridgeCommand::LoadRoute { name, route, .. } => {
                if !is_active {
                    self.local_load_at_ms = now_ms;
                    self.saw_non_idle_state = false;
                    self.snapshot.loaded_workout_name = Some(name.clone());
                    self.snapshot.loaded_steps.clear();
                    self.snapshot.loaded_route = Some(route.clone());
                    self.snapshot.live_history.clear();
                    self.snapshot.last_saved = None;
                    self.snapshot.summary_preview = None;
                    persist_dirty = true;
                }
            }
            BridgeCommand::Discard => {
                self.saw_non_idle_state = false;
                self.pending_commands.clear();
                self.snapshot.loaded_workout_name = None;
                self.snapshot.loaded_steps.clear();
                self.snapshot.loaded_route = None;
                self.snapshot.live_history.clear();
                self.snapshot.summary_preview = None;
                persist_dirty = true;
            }
            BridgeCommand::StartHrvMeasurement { duration_s } => {
                self.snapshot.hrv_measurement = HrvMeasurementStatus {
                    phase: HrvMeasurementPhase::Measuring,
                    elapsed_s: 0,
                    remaining_s: *duration_s,
                    rr_count: 0,
                    rmssd_ms: None,
                    average_hr_bpm: None,
                    ..HrvMeasurementStatus::default()
                };
                persist_dirty = true;
            }
            BridgeCommand::CancelHrvMeasurement => {
                self.snapshot.hrv_measurement = HrvMeasurementStatus {
                    phase: HrvMeasurementPhase::Cancelled,
                    ..HrvMeasurementStatus::default()
                };
                persist_dirty = true;
            }
            BridgeCommand::StartLiveStreams { streams } => {
                for stream in streams {
                    match stream {
                        LiveStreamKind::HeartRate => {
                            self.snapshot.live_stream.hr_running = true;
                        }
                        LiveStreamKind::RrIntervals => {
                            self.snapshot.live_stream.rr_running = true;
                        }
                        LiveStreamKind::Ecg => {
                            self.snapshot.live_stream.ecg_running = true;
                        }
                        LiveStreamKind::Accelerometer => {
                            self.snapshot.live_stream.acc_running = true;
                        }
                    }
                }
                persist_dirty = true;
            }
            BridgeCommand::StopLiveStreams { streams } => {
                for stream in streams {
                    match stream {
                        LiveStreamKind::HeartRate => {
                            self.snapshot.live_stream.hr_running = false;
                        }
                        LiveStreamKind::RrIntervals => {
                            self.snapshot.live_stream.rr_running = false;
                        }
                        LiveStreamKind::Ecg => {
                            self.snapshot.live_stream.ecg_running = false;
                        }
                        LiveStreamKind::Accelerometer => {
                            self.snapshot.live_stream.acc_running = false;
                        }
                    }
                }
                persist_dirty = true;
            }
            BridgeCommand::Pause => {
                // Mirror the engine: only Running/AutoPaused sessions can be paused.
                if let Some(ref mut telemetry) = self.snapshot.telemetry
                    && matches!(
                        telemetry.state,
                        WorkoutExecutionState::Running | WorkoutExecutionState::AutoPaused
                    )
                {
                    telemetry.state = WorkoutExecutionState::Paused;
                    persist_dirty = true;
                }
            }
            BridgeCommand::Resume => {
                // Mirror the engine: only Paused/AutoPaused sessions can be resumed.
                if let Some(ref mut telemetry) = self.snapshot.telemetry
                    && matches!(
                        telemetry.state,
                        WorkoutExecutionState::Paused | WorkoutExecutionState::AutoPaused
                    )
                {
                    telemetry.state = WorkoutExecutionState::Running;
                    persist_dirty = true;
                }
            }
            BridgeCommand::SkipStep => {
                if let Some(ref mut telemetry) = self.snapshot.telemetry
                    && telemetry.step_index + 1 < self.snapshot.loaded_steps.len()
                {
                    telemetry.step_index += 1;
                    telemetry.step_elapsed_s = 0;
                    if let Some(step) = self.snapshot.loaded_steps.get(telemetry.step_index) {
                        telemetry.step_label = Some(step.label.clone());
                        telemetry.step_remaining_s =
                            if step.duration_s == OPEN_ENDED_STEP_DURATION_S {
                                0
                            } else {
                                step.duration_s
                            };
                    }
                    telemetry.total_steps = self.snapshot.loaded_steps.len();
                    persist_dirty = true;
                }
            }
            BridgeCommand::PrevStep => {
                if let Some(ref mut telemetry) = self.snapshot.telemetry {
                    if telemetry.step_elapsed_s <= 5 && telemetry.step_index > 0 {
                        telemetry.step_index -= 1;
                    }
                    telemetry.step_elapsed_s = 0;
                    if let Some(step) = self.snapshot.loaded_steps.get(telemetry.step_index) {
                        telemetry.step_label = Some(step.label.clone());
                        telemetry.step_remaining_s =
                            if step.duration_s == OPEN_ENDED_STEP_DURATION_S {
                                0
                            } else {
                                step.duration_s
                            };
                    }
                    telemetry.total_steps = self.snapshot.loaded_steps.len();
                    persist_dirty = true;
                }
            }
            _ => {}
        }

        if !is_open
            && !is_active
            && matches!(
                cmd,
                BridgeCommand::LoadWorkout { .. } | BridgeCommand::LoadRoute { .. }
            )
        {
            self.pending_commands.retain(|c| {
                !matches!(
                    c,
                    BridgeCommand::LoadWorkout { .. } | BridgeCommand::LoadRoute { .. }
                )
            });
            self.pending_commands.push(cmd.clone());
        }
        persist_dirty
    }
}

#[cfg(target_arch = "wasm32")]
pub mod wasm {
    use super::*;
    use crate::state_helpers::bridge_reconnect_delay_ms;
    use leptos::prelude::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{MessageEvent, WebSocket};

    const BRIDGE_URL_STORAGE_KEY: &str = "paincave_bridge_ws_url_v1";

    pub fn load_saved_bridge_url() -> String {
        let saved = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item(BRIDGE_URL_STORAGE_KEY).ok().flatten());
        let normalized = normalize_saved_bridge_url(saved.as_deref());
        if saved.as_deref().is_some_and(|url| url.trim() != normalized)
            && let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
        {
            let _ = storage.set_item(BRIDGE_URL_STORAGE_KEY, &normalized);
        }
        normalized
    }

    pub fn save_bridge_url(url: &str) {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.set_item(BRIDGE_URL_STORAGE_KEY, url.trim());
        }
    }

    fn read_persisted_session(url: &str) -> Option<PersistedBridgeSession> {
        let storage = web_sys::window()?.session_storage().ok().flatten()?;
        let raw = storage
            .get_item(&format!("{SESSION_STORAGE_PREFIX}{url}"))
            .ok()
            .flatten()?;
        serde_json::from_str::<PersistedBridgeSession>(&raw).ok()
    }

    fn write_persisted_session(url: &str, snapshot: &BridgeClientSnapshot) {
        let Some(storage) = web_sys::window().and_then(|w| w.session_storage().ok().flatten())
        else {
            return;
        };
        let key = format!("{SESSION_STORAGE_PREFIX}{url}");
        match snapshot.to_persisted() {
            None => {
                let _ = storage.remove_item(&key);
            }
            Some(payload) => {
                if let Ok(json) = serde_json::to_string(&payload) {
                    let _ = storage.set_item(&key, &json);
                }
            }
        }
    }

    struct Inner {
        url: String,
        machine: BridgeStateMachine,
        ws: Option<WebSocket>,
        stopped: bool,
        reconnect_timer: Option<i32>,
        signal: RwSignal<BridgeClientSnapshot>,
        _closures: Vec<Closure<dyn FnMut()>>,
        _msg_closure: Option<Closure<dyn FnMut(MessageEvent)>>,
    }

    /// Clonable, Send+Sync handle for communicating with the persistent WebSocket bridge connection.
    #[derive(Clone, Copy)]
    pub struct BridgeHandle {
        inner: StoredValue<Rc<RefCell<Inner>>, LocalStorage>,
        pub snapshot: ReadSignal<BridgeClientSnapshot>,
    }

    fn detach_ws(ws: &WebSocket) {
        ws.set_onopen(None);
        ws.set_onmessage(None);
        ws.set_onclose(None);
        ws.set_onerror(None);
    }

    fn connect_rc(rc: &Rc<RefCell<Inner>>) {
        {
            let mut inner = rc.borrow_mut();
            inner.stopped = false;
            if let Some(ref ws) = inner.ws {
                let st = ws.ready_state();
                if st == WebSocket::OPEN || st == WebSocket::CONNECTING {
                    return;
                }
            }
        }

        let url = rc.borrow().url.clone();
        let Ok(ws) = WebSocket::new(&url) else {
            let (sig, snap) = {
                let mut inner = rc.borrow_mut();
                inner.machine.snapshot.last_error = Some("WebSocket unavailable".to_owned());
                (inner.signal, inner.machine.snapshot.clone())
            };
            sig.set(snap);
            return;
        };

        let weak_open = Rc::downgrade(rc);
        let ws_open = ws.clone();
        let on_open = Closure::<dyn FnMut()>::new(move || {
            let Some(rc_open) = weak_open.upgrade() else {
                return;
            };
            let (cmds, sig, snap) = {
                let mut inner = rc_open.borrow_mut();
                inner.machine.reconnect_attempt = 0;
                inner.machine.snapshot.connected = true;
                inner.machine.snapshot.last_error = None;
                let cmds = std::mem::take(&mut inner.machine.pending_commands);
                let snap = inner.machine.snapshot.clone();
                (cmds, inner.signal, snap)
            };
            sig.set(snap);

            if ws_open.ready_state() == WebSocket::OPEN {
                for cmd in cmds {
                    if let Ok(json) = serde_json::to_string(&cmd) {
                        let _ = ws_open.send_with_str(&json);
                    }
                }
            }
        });

        let weak_msg = Rc::downgrade(rc);
        let on_msg = Closure::<dyn FnMut(MessageEvent)>::new(move |evt: MessageEvent| {
            let Some(raw) = evt.data().as_string() else {
                return;
            };
            let Ok(event) = serde_json::from_str::<BridgeEvent>(&raw) else {
                return;
            };
            let Some(rc_msg) = weak_msg.upgrade() else {
                return;
            };
            if matches!(
                &event,
                BridgeEvent::RideSaved { .. }
                    | BridgeEvent::UploadStatusUpdate {
                        upload_status: UploadStatus::Uploaded,
                        ..
                    }
            ) {
                crate::api::client::clear_api_get_cache();
            }
            let (sig, snap) = {
                let mut inner = rc_msg.borrow_mut();
                let now_ms = js_sys::Date::now();
                let persist_dirty = inner.machine.apply_event(event, now_ms);
                let url_copy = inner.url.clone();
                let snap = inner.machine.snapshot.clone();
                if persist_dirty {
                    write_persisted_session(&url_copy, &snap);
                }
                (inner.signal, snap)
            };
            sig.set(snap);
        });

        let weak_close = Rc::downgrade(rc);
        let on_close = Closure::<dyn FnMut()>::new(move || {
            let Some(rc_close) = weak_close.upgrade() else {
                return;
            };
            let (should_reconnect, delay_ms, sig, snap) = {
                let mut inner = rc_close.borrow_mut();
                if let Some(old_ws) = inner.ws.take() {
                    detach_ws(&old_ws);
                }
                inner.machine.snapshot.connected = false;
                let delay = bridge_reconnect_delay_ms(inner.machine.reconnect_attempt);
                inner.machine.reconnect_attempt = inner.machine.reconnect_attempt.saturating_add(1);
                let snap = inner.machine.snapshot.clone();
                (!inner.stopped, delay, inner.signal, snap)
            };
            sig.set(snap);

            if should_reconnect && let Some(win) = web_sys::window() {
                let rc_retry = Rc::clone(&rc_close);
                let cb = Closure::<dyn FnMut()>::once(move || {
                    connect_rc(&rc_retry);
                });
                if let Ok(tid) = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                    cb.as_ref().unchecked_ref(),
                    delay_ms as i32,
                ) {
                    rc_close.borrow_mut().reconnect_timer = Some(tid);
                }
                cb.forget();
            }
        });

        let weak_err = Rc::downgrade(rc);
        let on_err = Closure::<dyn FnMut()>::new(move || {
            let Some(rc_err) = weak_err.upgrade() else {
                return;
            };
            let (sig, snap) = {
                let mut inner = rc_err.borrow_mut();
                inner.machine.snapshot.last_error = Some("Bridge connection error".to_owned());
                (inner.signal, inner.machine.snapshot.clone())
            };
            sig.set(snap);
        });

        ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        ws.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));
        ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        ws.set_onerror(Some(on_err.as_ref().unchecked_ref()));

        let mut inner = rc.borrow_mut();
        if let Some(old_ws) = inner.ws.take() {
            detach_ws(&old_ws);
            let _ = old_ws.close();
        }
        inner.ws = Some(ws);
        inner._closures = vec![on_open, on_close, on_err];
        inner._msg_closure = Some(on_msg);
    }

    impl BridgeHandle {
        pub fn connect_persistent() -> Self {
            let url = load_saved_bridge_url();
            let persisted = read_persisted_session(&url);
            let machine = BridgeStateMachine::new(persisted);
            let signal = RwSignal::new(machine.snapshot.clone());
            let snapshot = signal.read_only();

            let rc = Rc::new(RefCell::new(Inner {
                url,
                machine,
                ws: None,
                stopped: false,
                reconnect_timer: None,
                signal,
                _closures: Vec::new(),
                _msg_closure: None,
            }));

            connect_rc(&rc);
            Self {
                inner: StoredValue::new_local(rc),
                snapshot,
            }
        }

        pub fn url(&self) -> String {
            self.inner.with_value(|rc| rc.borrow().url.clone())
        }

        pub fn set_url(&self, next_url: &str) {
            let trimmed = next_url.trim().to_owned();
            if !(trimmed.starts_with("ws://") || trimmed.starts_with("wss://")) {
                return;
            }
            save_bridge_url(&trimmed);
            if self.url() == trimmed {
                return;
            }
            self.disconnect();
            self.inner.with_value(|rc| {
                {
                    let mut inner = rc.borrow_mut();
                    inner.url = trimmed;
                    inner.stopped = false;
                }
                connect_rc(rc);
            });
        }

        pub fn disconnect(&self) {
            self.inner.with_value(|rc| {
                let mut inner = rc.borrow_mut();
                inner.stopped = true;
                if let Some(tid) = inner.reconnect_timer.take()
                    && let Some(win) = web_sys::window()
                {
                    win.clear_timeout_with_handle(tid);
                }
                if let Some(ws) = inner.ws.take() {
                    detach_ws(&ws);
                    let _ = ws.close();
                }
                inner._closures.clear();
                inner._msg_closure = None;
            });
        }

        pub fn connect(&self) {
            self.inner.with_value(connect_rc);
        }

        pub fn reconnect(&self) {
            self.disconnect();
            self.inner.with_value(|rc| {
                let (sig, snap) = {
                    let mut inner = rc.borrow_mut();
                    inner.machine.snapshot.connected = false;
                    inner.machine.snapshot.last_error = None;
                    (inner.signal, inner.machine.snapshot.clone())
                };
                sig.set(snap);
                connect_rc(rc);
            });
        }

        pub fn clear_saved_ride(&self) {
            self.inner.with_value(|rc| {
                let update = {
                    let mut inner = rc.borrow_mut();
                    if inner.machine.clear_saved_ride() {
                        Some((inner.signal, inner.machine.snapshot.clone()))
                    } else {
                        None
                    }
                };
                if let Some((sig, snap)) = update {
                    sig.set(snap);
                }
            });
        }

        pub fn clear_summary_preview(&self) {
            self.inner.with_value(|rc| {
                let update = {
                    let mut inner = rc.borrow_mut();
                    if inner.machine.clear_summary_preview() {
                        Some((inner.signal, inner.machine.snapshot.clone()))
                    } else {
                        None
                    }
                };
                if let Some((sig, snap)) = update {
                    sig.set(snap);
                }
            });
        }

        pub fn clear_error(&self) {
            self.inner.with_value(|rc| {
                let update = {
                    let mut inner = rc.borrow_mut();
                    if inner.machine.clear_error() {
                        Some((inner.signal, inner.machine.snapshot.clone()))
                    } else {
                        None
                    }
                };
                if let Some((sig, snap)) = update {
                    sig.set(snap);
                }
            });
        }

        pub fn send(&self, cmd: BridgeCommand) -> bool {
            let now_ms = js_sys::Date::now();
            let (is_open, ws_opt, snap, sig) = self.inner.with_value(|rc| {
                let mut inner = rc.borrow_mut();
                let is_open = inner
                    .ws
                    .as_ref()
                    .is_some_and(|ws| ws.ready_state() == WebSocket::OPEN);
                let persist_dirty = inner.machine.prepare_send(&cmd, is_open, now_ms);
                let url_copy = inner.url.clone();
                let snap = inner.machine.snapshot.clone();
                if persist_dirty {
                    write_persisted_session(&url_copy, &snap);
                }
                (is_open, inner.ws.clone(), snap, inner.signal)
            });
            sig.set(snap);

            if is_open
                && let Some(ws) = ws_opt
                && let Ok(json) = serde_json::to_string(&cmd)
            {
                return ws.send_with_str(&json).is_ok();
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paincave_core::protocol::SensorConnectionState;

    #[test]
    fn independent_live_stream_commands_remain_valid_with_hrv() {
        let mut machine = BridgeStateMachine::new(None);
        assert!(machine.prepare_send(
            &BridgeCommand::StartLiveStreams {
                streams: vec![
                    paincave_core::protocol::LiveStreamKind::HeartRate,
                    paincave_core::protocol::LiveStreamKind::RrIntervals,
                    paincave_core::protocol::LiveStreamKind::Ecg,
                    paincave_core::protocol::LiveStreamKind::Accelerometer,
                ],
            },
            true,
            1000.0,
        ));
        assert!(machine.prepare_send(
            &BridgeCommand::StartHrvMeasurement { duration_s: 300 },
            true,
            1001.0,
        ));
        assert!(machine.prepare_send(
            &BridgeCommand::StopLiveStreams {
                streams: vec![paincave_core::protocol::LiveStreamKind::Ecg],
            },
            true,
            1002.0,
        ));
    }

    #[test]
    fn polar_hrv_start_and_cancel_update_snapshot_immediately() {
        let mut machine = BridgeStateMachine::new(None);
        assert!(machine.prepare_send(
            &BridgeCommand::StartHrvMeasurement { duration_s: 300 },
            true,
            1000.0,
        ));
        assert_eq!(
            machine.snapshot.hrv_measurement.phase,
            HrvMeasurementPhase::Measuring
        );
        assert_eq!(machine.snapshot.hrv_measurement.remaining_s, 300);

        assert!(machine.prepare_send(&BridgeCommand::CancelHrvMeasurement, true, 1001.0,));
        assert_eq!(
            machine.snapshot.hrv_measurement.phase,
            HrvMeasurementPhase::Cancelled
        );
    }

    #[test]
    fn prev_step_updates_live_step_snapshot_immediately() {
        let mut machine = BridgeStateMachine::new(None);
        machine.snapshot.loaded_steps = vec![
            FlattenedStep {
                step_index: 0,
                label: "Warmup".to_string(),
                start_offset_s: 0,
                duration_s: 20,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(150),
                watts_end: Some(150),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: Some(90),
                text_cue: None,
                is_work_interval: false,
            },
            FlattenedStep {
                step_index: 1,
                label: "Threshold".to_string(),
                start_offset_s: 20,
                duration_s: 15,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(260),
                watts_end: Some(260),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: Some(90),
                text_cue: None,
                is_work_interval: true,
            },
        ];
        machine.snapshot.telemetry = Some(TelemetryView {
            ts_ms: 21000,
            ride_uuid: Some("ride-prev".to_string()),
            workout_name: Some("Prev Regression".to_string()),
            state: WorkoutExecutionState::Paused,
            elapsed_s: 21,
            step_index: 1,
            total_steps: 2,
            step_label: Some("Threshold".to_string()),
            step_elapsed_s: 1,
            step_remaining_s: 14,
            mode: WorkoutStepMode::Erg,
            target_watts: Some(260),
            target_grade_pct: None,
            erg_bias_pct: 100,
            target_cadence_rpm: Some(90),
            watts: Some(250),
            watts_3s: Some(250),
            cadence_rpm: Some(90),
            hr_bpm: Some(150),
            speed_kph: Some(35.0),
            synthetic_route: false,
            lat_deg: None,
            lon_deg: None,
            elevation_m: None,
            distance_m: None,
            grade_pct: None,
            text_cue: None,
            sensors: SensorStatus {
                trainer: SensorConnectionState::Connected,
                hr: SensorConnectionState::Connected,
                transport: "mock".to_string(),
                hrv: Default::default(),
                live_stream: Default::default(),
            },
            pending_uploads: 0,
        });

        assert!(machine.prepare_send(&BridgeCommand::PrevStep, true, 22000.0));
        let Some(telemetry) = machine.snapshot.telemetry.as_ref() else {
            panic!("telemetry snapshot");
        };
        assert_eq!(telemetry.step_index, 0);
        assert_eq!(telemetry.step_elapsed_s, 0);
        assert_eq!(telemetry.step_remaining_s, 20);
        assert_eq!(telemetry.step_label.as_deref(), Some("Warmup"));

        assert!(machine.prepare_send(&BridgeCommand::Resume, true, 22001.0));
        assert_eq!(
            machine
                .snapshot
                .telemetry
                .as_ref()
                .map(|telemetry| telemetry.state),
            Some(WorkoutExecutionState::Running)
        );

        // Pause/Resume must not optimistically flip states the engine would ignore.
        if let Some(telemetry) = machine.snapshot.telemetry.as_mut() {
            telemetry.state = WorkoutExecutionState::Completed;
        }
        assert!(!machine.prepare_send(&BridgeCommand::Pause, true, 22002.0));
        assert!(!machine.prepare_send(&BridgeCommand::Resume, true, 22003.0));
        assert_eq!(
            machine
                .snapshot
                .telemetry
                .as_ref()
                .map(|telemetry| telemetry.state),
            Some(WorkoutExecutionState::Completed)
        );
    }

    #[test]
    fn saved_mock_bridge_url_falls_back_to_real_ble_bridge() {
        assert_eq!(
            normalize_saved_bridge_url(Some("ws://127.0.0.1:18765/ws")),
            "ws://127.0.0.1:8765/ws"
        );
        assert_eq!(
            normalize_saved_bridge_url(Some("ws://127.0.0.1:8765/ws")),
            "ws://127.0.0.1:8765/ws"
        );
        assert_eq!(normalize_saved_bridge_url(None), "ws://127.0.0.1:8765/ws");
    }

    #[test]
    fn ignores_legacy_optional_command_errors() {
        let mut machine = BridgeStateMachine::new(None);
        machine.apply_event(
            BridgeEvent::Error {
                code: "INVALID_COMMAND".to_owned(),
                message: "unknown variant `set_route_mode`, expected one of `stop_and_save`"
                    .to_owned(),
            },
            1000.0,
        );
        assert!(machine.snapshot.last_error.is_none());

        machine.apply_event(
            BridgeEvent::Error {
                code: "SAVE_FAILED".to_owned(),
                message: "D1 write failed".to_owned(),
            },
            1001.0,
        );
        assert_eq!(
            machine.snapshot.last_error.as_deref(),
            Some("SAVE_FAILED: D1 write failed")
        );
    }

    #[test]
    fn clearing_saved_ride_prevents_modal_from_reopening() {
        let mut machine = BridgeStateMachine::new(None);
        let applied = machine.apply_event(
            BridgeEvent::RideSaved {
                ride_uuid: "ride-123".into(),
                upload_status: UploadStatus::Queued,
                fit_bytes: 2048,
            },
            1000.0,
        );
        assert!(applied);
        assert_eq!(
            machine
                .snapshot
                .last_saved
                .as_ref()
                .map(|s| s.ride_uuid.as_str()),
            Some("ride-123")
        );

        assert!(machine.clear_saved_ride());
        assert!(machine.snapshot.last_saved.is_none());
        assert!(!machine.clear_saved_ride());
    }

    #[test]
    fn offline_load_queues_command_and_resists_stale_idle_for_2500ms() {
        let mut machine = BridgeStateMachine::new(None);
        let cmd = BridgeCommand::LoadWorkout {
            workout_id: Some("w1".into()),
            planned_session_id: None,
            name: "Threshold 2x15".into(),
            ftp_watts: 260,
            lthr_bpm: Some(170),
            hrmax_bpm: Some(190),
            weight_kg: Some(72.0),
            steps: vec![],
            route: None,
        };
        assert!(machine.prepare_send(&cmd, false, 1000.0));
        assert_eq!(machine.pending_commands.len(), 1);
        assert_eq!(
            machine.snapshot.loaded_workout_name.as_deref(),
            Some("Threshold 2x15")
        );

        // Stale remote idle telemetry arrives before 2500ms and while command queued -> preserved
        let dirty = machine.apply_event(
            BridgeEvent::SessionState {
                workout_name: None,
                steps: vec![],
                route: None,
                history: vec![],
            },
            1500.0,
        );
        assert!(!dirty);
        assert_eq!(
            machine.snapshot.loaded_workout_name.as_deref(),
            Some("Threshold 2x15")
        );

        // Simulate flushed onopen + running telemetry
        machine.pending_commands.clear();
        machine.apply_event(
            BridgeEvent::Telemetry {
                ts_ms: 2000,
                ride_uuid: Some("r1".into()),
                workout_name: Some("Threshold 2x15".into()),
                state: WorkoutExecutionState::Running,
                elapsed_s: 10,
                step_index: 0,
                total_steps: 3,
                step_label: Some("Warmup".into()),
                step_elapsed_s: 10,
                step_remaining_s: 170,
                mode: WorkoutStepMode::Erg,
                target_watts: Some(150),
                target_grade_pct: None,
                erg_bias_pct: 100,
                target_cadence_rpm: Some(90),
                watts: Some(152),
                watts_3s: Some(151),
                cadence_rpm: Some(91),
                hr_bpm: Some(122),
                speed_kph: Some(30.0),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: Some(100.0),
                grade_pct: None,
                text_cue: None,
                sensors: SensorStatus {
                    trainer: SensorConnectionState::Connected,
                    hr: SensorConnectionState::Connected,
                    transport: "mock".into(),
                    hrv: Default::default(),
                    live_stream: Default::default(),
                },
                pending_uploads: 0,
            },
            2000.0,
        );
        assert_eq!(machine.snapshot.live_history.len(), 1);
        assert!(!machine.snapshot.is_workout_idle());
        assert!(machine.snapshot.has_active_ride());
    }

    #[test]
    fn active_load_is_not_clobbered_and_upload_status_updates_snapshot() {
        let mut machine = BridgeStateMachine::new(None);
        machine.apply_event(
            BridgeEvent::Telemetry {
                ts_ms: 2000,
                ride_uuid: Some("r-active".into()),
                workout_name: Some("Ongoing Ride".into()),
                state: WorkoutExecutionState::Running,
                elapsed_s: 15,
                step_index: 0,
                total_steps: 1,
                step_label: Some("Main".into()),
                step_elapsed_s: 15,
                step_remaining_s: 45,
                mode: WorkoutStepMode::Erg,
                target_watts: Some(200),
                target_grade_pct: None,
                erg_bias_pct: 100,
                target_cadence_rpm: None,
                watts: Some(200),
                watts_3s: Some(200),
                cadence_rpm: Some(90),
                hr_bpm: Some(150),
                speed_kph: Some(32.0),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: None,
                grade_pct: None,
                text_cue: None,
                sensors: SensorStatus {
                    trainer: SensorConnectionState::Connected,
                    hr: SensorConnectionState::Connected,
                    transport: "mock".into(),
                    hrv: Default::default(),
                    live_stream: Default::default(),
                },
                pending_uploads: 1,
            },
            2000.0,
        );

        let load_other = BridgeCommand::LoadWorkout {
            workout_id: Some("w-other".into()),
            planned_session_id: None,
            name: "Other Workout".into(),
            ftp_watts: 250,
            lthr_bpm: None,
            hrmax_bpm: None,
            weight_kg: None,
            steps: vec![],
            route: None,
        };
        assert!(!machine.prepare_send(&load_other, false, 2100.0));
        assert!(machine.pending_commands.is_empty());
        assert_eq!(
            machine.snapshot.loaded_workout_name.as_deref(),
            Some("Ongoing Ride")
        );
        assert_eq!(machine.snapshot.live_history.len(), 1);

        machine.apply_event(
            BridgeEvent::UploadStatusUpdate {
                ride_uuid: "r-active".into(),
                upload_status: UploadStatus::Uploaded,
                error: None,
                strava_upload_status: Some("uploaded".into()),
                pending_uploads: 0,
            },
            2200.0,
        );
        assert_eq!(
            machine
                .snapshot
                .telemetry
                .as_ref()
                .map(|t| t.pending_uploads),
            Some(0)
        );
        assert_eq!(
            machine
                .snapshot
                .last_upload_update
                .as_ref()
                .map(|u| u.upload_status),
            Some(UploadStatus::Uploaded)
        );
    }
}
</file>

</files>
