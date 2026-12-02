//! Unified Single-Page Trainer Workspace syncing deep links into Live Ride + collapsible Routes & Bridge drawers.

use leptos::prelude::*;

use crate::api::AthleteThreshold;
use crate::bridge_client::wasm::BridgeHandle;
use crate::i18n::Locale;
use crate::pages::ride::RidePage;
use crate::state_helpers::AppRoute;

#[component]
pub fn TrainerWorkspacePage(
    locale: RwSignal<Locale>,
    route: RwSignal<AppRoute>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    bridge: BridgeHandle,
    audio_enabled: RwSignal<bool>,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let show_routes_drawer =
        RwSignal::new(matches!(route.get_untracked(), AppRoute::TrainerRoutes));
    let show_bridge_drawer =
        RwSignal::new(matches!(route.get_untracked(), AppRoute::TrainerBridge));
    let routes_refresh_tick = RwSignal::new(0_u32);

    Effect::new(move |_| match route.get() {
        AppRoute::TrainerRoutes => {
            show_routes_drawer.set(true);
            show_bridge_drawer.set(false);
        }
        AppRoute::TrainerBridge => {
            show_bridge_drawer.set(true);
            show_routes_drawer.set(false);
        }
        _ => {}
    });

    view! {
        <RidePage
            locale=locale
            bridge=bridge
            audio_enabled=audio_enabled
            latest_thresholds=latest_thresholds
            on_navigate=on_navigate
            show_routes_drawer=show_routes_drawer
            show_bridge_drawer=show_bridge_drawer
            routes_refresh_tick=routes_refresh_tick
        />
    }
}
