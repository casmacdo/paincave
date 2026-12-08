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
            spawn_local(async move {
                if let Ok(ver) = get_version().await {
                    let is_idle = bridge
                        .try_with_untracked(|snap| snap.is_workout_idle())
                        .unwrap_or(false);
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
            let is_idle = bridge.with(|snap| snap.is_workout_idle());
            if tracker.borrow().poll_idle_reload(is_idle)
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
