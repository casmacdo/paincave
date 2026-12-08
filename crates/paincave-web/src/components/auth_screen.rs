//! Google-only sign-in screen in the warm-oat light palette.

use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::api::AuthState;
use crate::api::client::{navigate_to, start_google_sign_in, start_local_preview_sign_in};
use crate::i18n::{Locale, persist_locale, tr};
use crate::state_helpers::sanitize_return_to;

#[component]
pub fn AuthScreen(
    auth_state: ReadSignal<Option<AuthState>>,
    locale: RwSignal<Locale>,
    on_authenticated: Callback<()>,
) -> impl IntoView {
    let busy = RwSignal::new(false);
    let error_msg = RwSignal::new(Option::<String>::None);

    let on_google_signin = move |_| {
        busy.set(true);
        error_msg.set(None);
        spawn_local(async move {
            let cb = if let Some(win) = web_sys::window()
                && let Ok(href) = win.location().href()
                && let Ok(url) = web_sys::Url::new(&href)
            {
                let return_to = url.search_params().get("returnTo");
                if let Some(raw) = return_to {
                    sanitize_return_to(Some(raw.as_str()))
                } else {
                    let hash = win.location().hash().unwrap_or_default();
                    if hash.starts_with('#') && hash.len() > 1 {
                        format!("/{hash}")
                    } else {
                        "/".to_owned()
                    }
                }
            } else {
                "/".to_owned()
            };
            match start_google_sign_in(&cb).await {
                Ok(url) => navigate_to(&url),
                Err(err) => {
                    let _ = error_msg.try_set(Some(err));
                    let _ = busy.try_set(false);
                }
            }
        });
    };

    let on_local_preview_signin = move |_| {
        busy.set(true);
        error_msg.set(None);
        spawn_local(async move {
            match start_local_preview_sign_in().await {
                Ok(()) => on_authenticated.run(()),
                Err(err) => {
                    let _ = error_msg.try_set(Some(err));
                    let _ = busy.try_set(false);
                }
            }
        });
    };

    view! {
        <div class="pc-auth-center">
            <div class="pc-card pc-auth-card">
                <div class="pc-between pc-sec">
                    <div class="pc-row">
                        <span class="pc-logo-dot"></span>
                        <strong>"PainCave"</strong>
                    </div>
                    <div class="pc-row">
                        <button
                            class=move || if locale.get() == Locale::FrCa { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                            on:click=move |_| {
                                locale.set(Locale::FrCa);
                                persist_locale(Locale::FrCa);
                            }
                        >
                            "FR"
                        </button>
                        <button
                            class=move || if locale.get() == Locale::En { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                            on:click=move |_| {
                                locale.set(Locale::En);
                                persist_locale(Locale::En);
                            }
                        >
                            "EN"
                        </button>
                    </div>
                </div>

                <h1 class="pc-h1">
                    {move || {
                        let st = auth_state.get();
                        let has_owner = st.as_ref().and_then(|s| s.has_owner).unwrap_or(true);
                        if !has_owner {
                            tr(locale.get(), "auth.owner_setup")
                        } else {
                            tr(locale.get(), "auth.sign_in")
                        }
                    }}
                </h1>

                <p class="pc-subtitle" style="margin-bottom: 1rem;">
                    {move || {
                        let loc = locale.get();
                        let st = auth_state.get();
                        let has_owner = st.as_ref().and_then(|s| s.has_owner).unwrap_or(true);
                        if !has_owner {
                            tr(loc, "auth.subtitle_owner")
                        } else {
                            tr(loc, "auth.subtitle_signin")
                        }
                    }}
                </p>

                {move || {
                    error_msg.get().map(|err| {
                        view! { <div class="pc-alert pc-alert-error">{err}</div> }
                    })
                }}

                {move || {
                    let st = auth_state.get();
                    let configured = st.as_ref().is_none_or(|s| s.configured);
                    let google_enabled = st
                        .as_ref()
                        .and_then(|s| s.providers.as_ref().map(|p| p.google))
                        .unwrap_or(true);
                    let local_preview = st
                        .as_ref()
                        .and_then(|s| s.local_preview)
                        .unwrap_or(false);
                    let loc = locale.get();
                    if local_preview {
                        view! {
                            <>
                                <div class="pc-alert pc-alert-ok">
                                    {tr(loc, "auth.local_preview_hint")}
                                </div>
                                <button
                                    class="pc-btn pc-btn-primary"
                                    style="width: 100%; padding: 0.7rem 1rem;"
                                    disabled=move || busy.get()
                                    on:click=on_local_preview_signin
                                >
                                    {move || {
                                        let loc = locale.get();
                                        if busy.get() {
                                            tr(loc, "auth.please_wait")
                                        } else {
                                            tr(loc, "auth.continue_local")
                                        }
                                    }}
                                </button>
                            </>
                        }.into_any()
                    } else if !configured {
                        view! {
                            <div class="pc-alert pc-alert-warn">
                                {tr(loc, "auth.not_configured")}
                            </div>
                        }.into_any()
                    } else if !google_enabled {
                        view! {
                            <div class="pc-alert pc-alert-warn">
                                {tr(loc, "auth.google_unavailable")}
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <button
                                class="pc-btn pc-btn-primary"
                                style="width: 100%; padding: 0.7rem 1rem;"
                                disabled=move || busy.get()
                                on:click=on_google_signin
                            >
                                {move || {
                                    let loc = locale.get();
                                    if busy.get() {
                                        tr(loc, "auth.redirecting_google")
                                    } else {
                                        tr(loc, "auth.continue_google")
                                    }
                                }}
                            </button>
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}
