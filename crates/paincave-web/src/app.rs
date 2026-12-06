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
