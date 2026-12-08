//! Root Leptos application: auth bootstrap, persistent bridge, auto-reload, hash routing, compact utilities.

use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{clear_api_get_cache, get_me, get_profile};
use crate::api::{AthleteThreshold, AuthState, ProfileResponse};
use crate::auto_update::start_version_auto_reloader;
use crate::bridge_client::wasm::BridgeHandle;
use crate::components::auth_screen::AuthScreen;
use crate::i18n::{load_initial_locale, tr};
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
    let target = route.to_hash();
    if read_current_hash() == target {
        return;
    }
    if let Some(win) = web_sys::window()
        && let Ok(hist) = win.history()
    {
        let _ = hist.push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(target));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageGroup {
    Overview,
    Calendar,
    Workouts,
    Trends,
    Measurements,
    Settings,
    Trainer,
}

impl From<AppRoute> for PageGroup {
    fn from(route: AppRoute) -> Self {
        match route {
            AppRoute::Overview => Self::Overview,
            AppRoute::Calendar => Self::Calendar,
            AppRoute::Workouts => Self::Workouts,
            AppRoute::Trends => Self::Trends,
            AppRoute::Measurements => Self::Measurements,
            AppRoute::Settings => Self::Settings,
            AppRoute::TrainerRide | AppRoute::TrainerRoutes | AppRoute::TrainerBridge => {
                Self::Trainer
            }
        }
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

    // Persistent bridge WebSocket (connected after auth) & safe auto-update checker live at app root
    let bridge = BridgeHandle::new_deferred();
    start_version_auto_reloader(bridge.snapshot);

    // Sync hashchange and popstate events into route signal
    if let Some(win) = web_sys::window() {
        let on_hash = Closure::<dyn FnMut()>::new(move || {
            route.set(AppRoute::from_hash(&read_current_hash()));
        });
        let _ =
            win.add_event_listener_with_callback("hashchange", on_hash.as_ref().unchecked_ref());
        let _ = win.add_event_listener_with_callback("popstate", on_hash.as_ref().unchecked_ref());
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
        bridge.disconnect();
        clear_api_get_cache();
        auth_state.set(Some(AuthState::default()));
        profile_data.set(None);
    });

    let handle_authenticated = Callback::new(move |_| {
        route.set(AppRoute::Workouts);
        write_current_hash(AppRoute::Workouts);
        load_session();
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

    Effect::new(move |_| {
        let (loaded, is_authed) = auth_gate.get();
        if loaded && is_authed {
            bridge.connect();
        }
    });

    let page_group = Memo::new(move |_| PageGroup::from(route.get()));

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
                    <AuthScreen
                        auth_state=auth_state.read_only()
                        locale=locale
                        on_authenticated=handle_authenticated
                    />
                }.into_any();
            }

            view! {
                <div class="pc-shell">
                    <main class="pc-main">
                        {move || match page_group.get() {
                            PageGroup::Overview => view! {
                                <OverviewPage
                                    locale=locale
                                    indoor_trainer_enabled=indoor_trainer_enabled
                                    latest_thresholds=latest_thresholds
                                    bridge=bridge
                                    on_navigate=navigate
                                    on_signed_out=handle_signed_out
                                />
                            }.into_any(),
                            PageGroup::Calendar => view! {
                                <CalendarPage
                                    locale=locale
                                    indoor_trainer_enabled=indoor_trainer_enabled
                                    latest_thresholds=latest_thresholds
                                    bridge=bridge
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            PageGroup::Workouts => view! {
                                <WorkoutsPage
                                    locale=locale
                                    indoor_trainer_enabled=indoor_trainer_enabled
                                    latest_thresholds=latest_thresholds
                                    bridge=bridge
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            PageGroup::Trends => view! {
                                <AnalyticsPage
                                    locale=locale
                                    latest_thresholds=latest_thresholds
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            PageGroup::Measurements => view! {
                                <MeasurementsPage
                                    locale=locale
                                    bridge=bridge
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            PageGroup::Settings => view! {
                                <SettingsPage
                                    locale=locale
                                    on_profile_refresh=refresh_profile
                                    on_navigate=navigate
                                />
                            }.into_any(),
                            PageGroup::Trainer => view! {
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
