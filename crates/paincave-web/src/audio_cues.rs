//! Pure-Rust Web Audio cues for interval countdowns (3..1s) and step transitions.

#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;
#[cfg(target_arch = "wasm32")]
use web_sys::{AudioContext, OscillatorType};

#[cfg(target_arch = "wasm32")]
thread_local! {
    static SHARED_AUDIO_CTX: RefCell<Option<AudioContext>> = const { RefCell::new(None) };
}

/// Play a short 660Hz sine countdown beep (safe no-op if Web Audio is unavailable).
pub fn play_countdown_beep() {
    #[cfg(target_arch = "wasm32")]
    play_tone(660.0, 0.12, OscillatorType::Sine, 0.08);
}

/// Play a 880Hz triangle step-transition chime (safe no-op if Web Audio is unavailable).
pub fn play_transition_chime() {
    #[cfg(target_arch = "wasm32")]
    play_tone(880.0, 0.22, OscillatorType::Triangle, 0.12);
}

#[cfg(target_arch = "wasm32")]
fn get_or_init_audio_context(force_new: bool) -> Option<AudioContext> {
    SHARED_AUDIO_CTX.with(|cell| {
        let mut guard = cell.borrow_mut();
        if !force_new && let Some(ref ctx) = *guard {
            return Some(ctx.clone());
        }
        let ctx = AudioContext::new().ok()?;
        *guard = Some(ctx.clone());
        Some(ctx)
    })
}

#[cfg(target_arch = "wasm32")]
fn play_tone(freq_hz: f32, duration_s: f64, wave: OscillatorType, peak_gain: f32) {
    let Some(mut ctx) = get_or_init_audio_context(false) else {
        return;
    };
    let _ = ctx.resume();
    let osc = match ctx.create_oscillator() {
        Ok(osc) => osc,
        Err(_) => {
            let Some(fresh) = get_or_init_audio_context(true) else {
                return;
            };
            ctx = fresh;
            let _ = ctx.resume();
            let Ok(osc) = ctx.create_oscillator() else {
                return;
            };
            osc
        }
    };
    let Ok(gain) = ctx.create_gain() else {
        return;
    };

    let now = ctx.current_time();
    osc.set_type(wave);
    let _ = osc.frequency().set_value_at_time(freq_hz, now);

    let gain_param = gain.gain();
    let _ = gain_param.set_value_at_time(0.0001, now);
    let _ = gain_param.exponential_ramp_to_value_at_time(peak_gain, now + 0.015);
    let _ = gain_param.exponential_ramp_to_value_at_time(0.0001, now + duration_s);

    let dest = ctx.destination();
    let dest_node: &web_sys::AudioNode = dest.unchecked_ref();
    let gain_node: &web_sys::AudioNode = gain.unchecked_ref();
    let osc_node: &web_sys::AudioNode = osc.unchecked_ref();

    if osc_node.connect_with_audio_node(gain_node).is_err() {
        return;
    }
    if gain_node.connect_with_audio_node(dest_node).is_err() {
        return;
    }

    let _ = osc.start_with_when(now);
    let _ = osc.stop_with_when(now + duration_s + 0.03);
}
