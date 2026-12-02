//! MapLibre GL JS route/activity map with Rust/Leptos state orchestration.

use js_sys::{Array, Function, Object, Reflect};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;

use crate::i18n::{Locale, tr};

static NEXT_MAP_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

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

#[component]
pub fn MapLibreMap(
    #[prop(into)] points: Signal<Vec<(f64, f64)>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
    #[prop(default = 300.0)] height: f64,
) -> impl IntoView {
    let map_id = format!(
        "paincave-map-{}",
        NEXT_MAP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let map_id_for_effect = map_id.clone();
    let map_handle = RwSignal::new(Option::<JsValue>::None);

    Effect::new(move |_| {
        let route_points = points.get();
        if route_points.len() < 2 {
            return;
        }

        if let Some(old_map) = map_handle.get_untracked()
            && let Some(remove) = Reflect::get(&old_map, &JsValue::from_str("remove"))
                .ok()
                .and_then(|v| v.dyn_ref::<Function>().cloned())
        {
            let _ = Reflect::apply(&remove, &old_map, &Array::new());
        }
        map_handle.set(None);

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

        let mut west = first.0;
        let mut east = first.0;
        let mut south = first.1;
        let mut north = first.1;
        for (lon, lat) in &route_points {
            west = west.min(*lon);
            east = east.max(*lon);
            south = south.min(*lat);
            north = north.max(*lat);
        }

        let map_for_load = map.clone();
        let route_for_load = route_points.clone();
        let on_load = Closure::<dyn FnMut()>::new(move || {
            let source = Object::new();
            set_js_property(&source, "type", &JsValue::from_str("geojson"));
            set_js_property(&source, "data", &build_geojson_line(&route_for_load));

            let _ = call_map_method(
                &map_for_load,
                "addSource",
                &[JsValue::from_str("paincave-route"), source.into()],
            );

            let paint = Object::new();
            set_js_property(&paint, "line-color", &JsValue::from_str("#387556"));
            set_js_property(&paint, "line-width", &JsValue::from_f64(4.0));
            set_js_property(&paint, "line-opacity", &JsValue::from_f64(0.9));

            let layout = Object::new();
            set_js_property(&layout, "line-cap", &JsValue::from_str("round"));
            set_js_property(&layout, "line-join", &JsValue::from_str("round"));

            let layer = Object::new();
            set_js_property(&layer, "id", &JsValue::from_str("paincave-route-line"));
            set_js_property(&layer, "type", &JsValue::from_str("line"));
            set_js_property(&layer, "source", &JsValue::from_str("paincave-route"));
            set_js_property(&layer, "layout", &layout);
            set_js_property(&layer, "paint", &paint);
            let _ = call_map_method(&map_for_load, "addLayer", &[layer.into()]);

            let sw = Array::of2(&JsValue::from_f64(west), &JsValue::from_f64(south));
            let ne = Array::of2(&JsValue::from_f64(east), &JsValue::from_f64(north));
            let bounds = Array::of2(&sw, &ne);
            let padding = Object::new();
            set_js_property(&padding, "padding", &JsValue::from_f64(40.0));
            let _ = call_map_method(&map_for_load, "fitBounds", &[bounds.into(), padding.into()]);
        });
        let on_load = on_load.into_js_value();
        let _ = call_map_method(&map, "on", &[JsValue::from_str("load"), on_load]);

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

        map_handle.set(Some(map));
    });

    view! {
        <div class="pc-map-card">
            <div
                id=map_id.clone()
                class="pc-maplibre"
                style=format!("height: {:.0}px;", height)
            ></div>
            <Show when=move || points.get().len() < 2>
                <p class="pc-muted" style="margin: 0.5rem;">
                    {move || tr(locale.get(), "map.no_location")}
                </p>
            </Show>
        </div>
    }
}
