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
