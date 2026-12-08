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
        let old_on_load = st.on_load.take();
        if let Some(old_map) = st.map.take() {
            if let Some(ref cb) = old_on_load {
                let _ = call_map_method(
                    &old_map,
                    "off",
                    &[
                        JsValue::from_str("load"),
                        cb.as_ref().unchecked_ref::<JsValue>().clone(),
                    ],
                );
            }
            let _ = call_map_method(&old_map, "remove", &[]);
        }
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
    let map_unavailable = RwSignal::new(false);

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
            let _ = map_unavailable.try_set(true);
            return;
        };
        if maplibre.is_undefined() || maplibre.is_null() {
            let _ = map_unavailable.try_set(true);
            return;
        }
        let Ok(map_constructor) = Reflect::get(&maplibre, &JsValue::from_str("Map")) else {
            let _ = map_unavailable.try_set(true);
            return;
        };
        let Some(map_constructor) = map_constructor.dyn_ref::<Function>() else {
            let _ = map_unavailable.try_set(true);
            return;
        };
        let _ = map_unavailable.try_set(false);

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
                    if has_points.get() && !map_unavailable.get() {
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
            <Show when=move || has_points.get() && map_unavailable.get()>
                <p class="pc-muted" style="margin: 0.5rem;">
                    {move || tr(locale.get(), "map.unavailable")}
                </p>
            </Show>
        </div>
    }
}
