//! Trainer Workspace shell: Live Ride, Routes, and Bridge Setup views.

use leptos::prelude::*;
use paincave_core::protocol::BridgeCommand;

use crate::api::AthleteThreshold;
use crate::bridge_client::wasm::BridgeHandle;
use crate::i18n::{Locale, tr};
use crate::pages::ride::RidePage;
use crate::pages::routes::RoutesPage;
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
    let ws_input = RwSignal::new(bridge.url());

    view! {
        <div class="pc-stack">
            <div class="pc-card pc-between">
                <div class="pc-row">
                    <button
                        class=move || if route.get() == AppRoute::TrainerRide { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                        on:click=move |_| on_navigate.run(AppRoute::TrainerRide)
                    >
                        {move || tr(locale.get(), "nav.live_ride")}
                    </button>
                    <button
                        class=move || if route.get() == AppRoute::TrainerRoutes { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                        on:click=move |_| on_navigate.run(AppRoute::TrainerRoutes)
                    >
                        {move || tr(locale.get(), "nav.routes")}
                    </button>
                    <button
                        class=move || if route.get() == AppRoute::TrainerBridge { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                        on:click=move |_| on_navigate.run(AppRoute::TrainerBridge)
                    >
                        {move || tr(locale.get(), "nav.bridge")}
                    </button>
                </div>

                <div class="pc-row">
                    <span class=move || if bridge.snapshot.get().connected { "pc-pill pc-pill-green" } else { "pc-pill" }>
                        {move || {
                            let loc = locale.get();
                            if bridge.snapshot.get().connected {
                                tr(loc, "nav.bridge_connected")
                            } else {
                                tr(loc, "nav.bridge_offline")
                            }
                        }}
                    </span>
                    <button class="pc-btn pc-btn-sm" on:click=move |_| on_navigate.run(AppRoute::Overview)>
                        {move || tr(locale.get(), "nav.back_to_overview")}
                    </button>
                </div>
            </div>

            {move || match route.get() {
                AppRoute::TrainerRide => view! {
                    <RidePage
                        locale=locale
                        bridge=bridge
                        audio_enabled=audio_enabled
                        latest_thresholds=latest_thresholds
                    />
                }.into_any(),
                AppRoute::TrainerRoutes => view! {
                    <RoutesPage
                        locale=locale
                        latest_thresholds=latest_thresholds
                        bridge=bridge
                        on_navigate=on_navigate
                    />
                }.into_any(),
                AppRoute::TrainerBridge => view! {
                    <div class="pc-card pc-stack">
                        <h2 class="pc-h2">{move || tr(locale.get(), "nav.bridge")}</h2>
                        <p class="pc-muted" style="margin: 0;">
                            {move || tr(locale.get(), "bridge.desc")}
                        </p>
                        <div class="pc-row">
                            <span class="pc-muted" style="font-size: 0.82rem;">{move || tr(locale.get(), "bridge.presets")}</span>
                            <button
                                class="pc-btn pc-btn-sm"
                                on:click=move |_| {
                                    let url = "ws://127.0.0.1:8765/ws".to_owned();
                                    ws_input.set(url.clone());
                                    bridge.set_url(&url);
                                }
                            >{move || tr(locale.get(), "bridge.preset_ble")}</button>
                            <button
                                class="pc-btn pc-btn-sm"
                                on:click=move |_| {
                                    let url = "ws://127.0.0.1:18765/ws".to_owned();
                                    ws_input.set(url.clone());
                                    bridge.set_url(&url);
                                }
                            >{move || tr(locale.get(), "bridge.preset_mock")}</button>
                        </div>
                        <div class="pc-row">
                            <input
                                class="pc-input"
                                style="max-width: 360px;"
                                prop:value=move || ws_input.get()
                                on:input=move |ev| ws_input.set(event_target_value(&ev))
                            />
                            <button
                                class="pc-btn pc-btn-primary"
                                on:click=move |_| bridge.set_url(&ws_input.get())
                            >{move || tr(locale.get(), "bridge.connect")}</button>
                            <button
                                class="pc-btn"
                                on:click=move |_| bridge.reconnect()
                            >{move || tr(locale.get(), "bridge.reconnect")}</button>
                            <button
                                class="pc-btn"
                                on:click=move |_| { bridge.send(BridgeCommand::ScanSensors); }
                            >{move || tr(locale.get(), "ride.scan_sensors")}</button>
                        </div>
                        <div class="pc-inset">
                            <div style="font-weight: 600;">{move || tr(locale.get(), "bridge.diagnostics")}</div>
                            <div class="pc-muted" style="font-size: 0.85rem;">
                                {move || {
                                    let loc = locale.get();
                                    let snap = bridge.snapshot.get();
                                    let url = bridge.url();
                                    let pending = snap.telemetry.as_ref().map_or(0, |t| t.pending_uploads);
                                    let transport = snap.telemetry.map(|t| t.sensors.transport).unwrap_or_else(|| "--".to_owned());
                                    let st_lbl = if snap.connected { tr(loc, "bridge.connected") } else { tr(loc, "bridge.disconnected") };
                                    format!(
                                        "{} {st_lbl} · URL: {url} · {} {transport} · {} {pending}",
                                        tr(loc, "bridge.status_label"),
                                        tr(loc, "bridge.transport_label"),
                                        tr(loc, "bridge.pending_uploads"),
                                    )
                                }}
                            </div>
                        </div>
                    </div>
                }.into_any(),
                _ => view! { <div></div> }.into_any(),
            }}
        </div>
    }
}
