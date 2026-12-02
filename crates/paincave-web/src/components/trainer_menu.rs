//! Top-bar Trainer dropdown menu with live bridge indicator, active workout summary, and Escape dismiss.

use leptos::prelude::*;

use crate::bridge_client::BridgeClientSnapshot;
use crate::i18n::{Locale, tr};
use crate::state_helpers::AppRoute;

#[component]
pub fn TrainerMenu(
    locale: RwSignal<Locale>,
    route: RwSignal<AppRoute>,
    bridge: ReadSignal<BridgeClientSnapshot>,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let open = RwSignal::new(false);

    let go = move |target: AppRoute| {
        open.set(false);
        on_navigate.run(target);
    };

    view! {
        <div
            class="pc-dropdown-wrap"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    open.set(false);
                }
            }
        >
            <button
                class=move || {
                    if route.get().is_trainer() {
                        "pc-nav-btn active pc-row"
                    } else {
                        "pc-nav-btn pc-row"
                    }
                }
                aria-expanded=move || if open.get() { "true" } else { "false" }
                on:click=move |_| open.update(|v| *v = !*v)
            >
                <span class=move || {
                    if bridge.get().connected {
                        "pc-dot pc-dot-online"
                    } else {
                        "pc-dot pc-dot-offline"
                    }
                }></span>
                <span>{move || tr(locale.get(), "nav.trainer_short")}</span>
                <span style="font-size: 0.7rem;">"▾"</span>
            </button>

            <Show when=move || open.get()>
                <div
                    style="position: fixed; inset: 0; z-index: 55;"
                    on:click=move |_| open.set(false)
                ></div>
                <div class="pc-dropdown-menu" role="menu">
                    <div class="pc-between" style="padding: 0.35rem 0.55rem; font-size: 0.76rem;">
                        <span class="pc-muted">{move || tr(locale.get(), "nav.trainer_app")}</span>
                        <span class=move || {
                            if bridge.get().connected {
                                "pc-pill pc-pill-green"
                            } else {
                                "pc-pill"
                            }
                        }>
                            {move || {
                                let loc = locale.get();
                                if bridge.get().connected {
                                    tr(loc, "nav.bridge_connected")
                                } else {
                                    tr(loc, "nav.bridge_offline")
                                }
                            }}
                        </span>
                    </div>

                    {move || {
                        let snap = bridge.get();
                        let loaded_name = snap.loaded_workout_name;
                        let watts = snap.telemetry.and_then(|t| t.watts_3s.or(t.watts));
                        loaded_name.map(|name| view! {
                            <div class="pc-inset pc-between" style="margin: 0.2rem 0.3rem 0.35rem; padding: 0.35rem 0.55rem; font-size: 0.76rem;">
                                <span>{name}</span>
                                {watts.map(|w| view! { <span class="pc-pill pc-pill-green">{format!("{w} W")}</span> })}
                            </div>
                        })
                    }}

                    <hr class="pc-divider" style="margin: 0.35rem 0;" />

                    <button class="pc-dropdown-item" role="menuitem" on:click=move |_| go(AppRoute::TrainerRide)>
                        <div style="font-weight: 600;">{move || tr(locale.get(), "nav.live_ride")}</div>
                        <div class="pc-muted" style="font-size: 0.76rem;">{move || tr(locale.get(), "nav.live_ride_desc")}</div>
                    </button>

                    <button class="pc-dropdown-item" role="menuitem" on:click=move |_| go(AppRoute::TrainerRoutes)>
                        <div style="font-weight: 600;">{move || tr(locale.get(), "nav.routes")}</div>
                        <div class="pc-muted" style="font-size: 0.76rem;">{move || tr(locale.get(), "nav.routes_desc")}</div>
                    </button>

                    <button class="pc-dropdown-item" role="menuitem" on:click=move |_| go(AppRoute::TrainerBridge)>
                        <div style="font-weight: 600;">{move || tr(locale.get(), "nav.bridge")}</div>
                        <div class="pc-muted" style="font-size: 0.76rem;">{move || tr(locale.get(), "nav.bridge_desc")}</div>
                    </button>
                </div>
            </Show>
        </div>
    }
}
