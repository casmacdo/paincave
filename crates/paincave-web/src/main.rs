//! Binary entrypoint compiled cleanly by Trunk to `wasm32-unknown-unknown`.

#[cfg(target_arch = "wasm32")]
fn register_service_worker() {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return;
    };
    let sw = window.navigator().service_worker();
    if window
        .document()
        .is_some_and(|doc| doc.ready_state() == "complete")
    {
        let _ = sw.register("/sw.js");
        return;
    }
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
