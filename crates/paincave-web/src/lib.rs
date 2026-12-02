//! PainCave Pure-Rust Leptos CSR frontend library.

pub const APP_NAME: &str = "PainCave";

pub mod api;
pub mod audio_cues;
pub mod auto_update;
pub mod bridge_client;
pub mod calendar_templates;
pub mod chart_math;
pub mod components;
pub mod i18n;
pub mod pages;
pub mod state_helpers;
pub mod workout_filters;

#[cfg(target_arch = "wasm32")]
pub mod app;

#[cfg(not(target_arch = "wasm32"))]
pub mod app {}

#[cfg(test)]
mod tests {
    use super::APP_NAME;

    #[test]
    fn app_name_is_paincave() {
        assert_eq!(APP_NAME, "PainCave");
    }
}
