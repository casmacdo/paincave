//! Athlete Settings, Dated Thresholds, Training Blocks, Strava/Garmin Backfill, Tokens & Sign Out.

use chrono::Utc;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::api::client::{
    browser_origin, connect_garmin, copy_to_clipboard, create_block, create_device_token,
    create_threshold, delete_device_token, delete_threshold, disconnect_garmin, get_blocks,
    get_garmin_status, get_strava_status, get_thresholds, logout, rebuild_pmc, sync_garmin_now,
    sync_garmin_range, update_profile,
};
use crate::api::{
    AthleteThreshold, CreateThresholdPayload, DeviceTokenRecord, GarminStatusResponse,
    StravaStatusResponse, TrainingBlockRecord, UpdateProfilePayload, UpsertBlockPayload,
};
use crate::i18n::{Locale, tr, tr_phase};
use crate::state_helpers::{
    build_date_chunks, display_weight_to_kg, format_pace_for_units, kg_to_display_weight,
    pace_s_per_display_to_km, pace_s_per_km_to_display,
};

async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(win) = web_sys::window() {
            let cb = Closure::once(move || {
                let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
            });
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                ms,
            );
            cb.forget();
        } else {
            let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
        }
    });
    let _ = JsFuture::from(promise).await;
}

#[component]
pub fn SettingsPage(
    locale: RwSignal<Locale>,
    on_profile_refresh: Callback<()>,
    on_signed_out: Callback<()>,
) -> impl IntoView {
    let today = Utc::now().date_naive();
    let default_from = (today - chrono::Duration::days(60))
        .format("%Y-%m-%d")
        .to_string();
    let default_to = today.format("%Y-%m-%d").to_string();

    // Profile signals
    let display_name = RwSignal::new(String::new());
    let timezone = RwSignal::new("UTC".to_owned());
    let units = RwSignal::new("metric".to_owned());

    // Thresholds signals
    let thresholds = RwSignal::new(Vec::<AthleteThreshold>::new());
    let th_date = RwSignal::new(default_to.clone());
    let th_ftp = RwSignal::new("250".to_owned());
    let th_pace = RwSignal::new(String::new());
    let th_lthr = RwSignal::new(String::new());
    let th_hrmax = RwSignal::new(String::new());
    let th_weight = RwSignal::new(String::new());
    let th_notes = RwSignal::new(String::new());
    let confirm_delete_threshold_id = RwSignal::new(Option::<String>::None);

    // Training blocks
    let blocks = RwSignal::new(Vec::<TrainingBlockRecord>::new());
    let blk_name = RwSignal::new(String::new());
    let blk_phase = RwSignal::new("build".to_owned());
    let blk_start = RwSignal::new(default_to.clone());
    let blk_hours = RwSignal::new("8".to_owned());
    let blk_event = RwSignal::new(String::new());

    // Integrations
    let strava = RwSignal::new(StravaStatusResponse::default());
    let garmin = RwSignal::new(GarminStatusResponse::default());
    let garmin_key = RwSignal::new(String::new());
    let backfill_from = RwSignal::new(default_from);
    let backfill_to = RwSignal::new(default_to);
    let backfill_running = RwSignal::new(false);
    let backfill_cancel = RwSignal::new(false);
    let backfill_status = RwSignal::new(Option::<String>::None);

    // Tokens
    let tokens = RwSignal::new(Vec::<DeviceTokenRecord>::new());
    let tok_label = RwSignal::new("Local CLI".to_owned());
    let tok_scope = RwSignal::new("importer".to_owned());
    let newly_created_token = RwSignal::new(Option::<String>::None);

    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let confirm_disconnect_garmin = RwSignal::new(false);
    let confirm_revoke_hash = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);

    Effect::new(move |_| {
        let _t = refresh_tick.get();
        spawn_local(async move {
            if let Ok(p) = crate::api::client::get_profile().await {
                display_name.set(p.profile.display_name);
                timezone.set(p.profile.timezone);
                units.set(p.profile.units);
                if let Some(lt) = p.latest_thresholds {
                    if let Some(f) = lt.ftp_watts {
                        th_ftp.set(f.to_string());
                    }
                    if let Some(tp) = lt.threshold_pace_s_per_km {
                        th_pace.set(format!(
                            "{:.0}",
                            pace_s_per_km_to_display(tp, units.get().as_str())
                        ));
                    }
                    if let Some(l) = lt.lthr_bpm {
                        th_lthr.set(l.to_string());
                    }
                    if let Some(h) = lt.hrmax_bpm {
                        th_hrmax.set(h.to_string());
                    }
                    if let Some(w) = lt.weight_kg {
                        th_weight.set(format!(
                            "{:.1}",
                            kg_to_display_weight(w, units.get().as_str())
                        ));
                    }
                }
            }
        });
        spawn_local(async move {
            if let Ok(list) = get_thresholds().await {
                thresholds.set(list);
            }
        });
        spawn_local(async move {
            if let Ok(bs) = get_blocks().await {
                blocks.set(bs);
            }
        });
        spawn_local(async move {
            strava.set(get_strava_status().await);
            garmin.set(get_garmin_status().await);
        });
        spawn_local(async move {
            if let Ok(tks) = crate::api::client::list_device_tokens().await {
                tokens.set(tks);
            }
        });
    });

    let on_save_profile = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let loc_now = locale.get_untracked();
        error_msg.set(None);
        status_msg.set(None);
        let payload = UpdateProfilePayload {
            display_name: Some(display_name.get().trim().to_owned()),
            timezone: Some(timezone.get().trim().to_owned()),
            units: Some(units.get()),
            primary_sports: None,
        };
        spawn_local(async move {
            match update_profile(&payload).await {
                Ok(_) => {
                    status_msg.set(Some(tr(loc_now, "settings.profile_saved").to_owned()));
                    on_profile_refresh.run(());
                }
                Err(e) => error_msg.set(Some(e)),
            }
        });
    };

    let on_add_threshold = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let loc_now = locale.get_untracked();
        error_msg.set(None);
        let payload = CreateThresholdPayload {
            effective_from: th_date.get(),
            ftp_watts: th_ftp.get().trim().parse::<u16>().ok(),
            threshold_pace_s_per_km: th_pace
                .get()
                .trim()
                .parse::<f64>()
                .ok()
                .map(|pace| pace_s_per_display_to_km(pace, units.get().as_str())),
            lthr_bpm: th_lthr.get().trim().parse::<u16>().ok(),
            hrmax_bpm: th_hrmax.get().trim().parse::<u16>().ok(),
            weight_kg: th_weight
                .get()
                .trim()
                .parse::<f64>()
                .ok()
                .map(|weight| display_weight_to_kg(weight, units.get().as_str())),
            notes: {
                let n = th_notes.get().trim().to_owned();
                if n.is_empty() { None } else { Some(n) }
            },
        };
        spawn_local(async move {
            match create_threshold(&payload).await {
                Ok(_) => {
                    th_notes.set(String::new());
                    status_msg.set(Some(tr(loc_now, "workouts.saved").to_owned()));
                    refresh_tick.update(|v| *v += 1);
                    on_profile_refresh.run(());
                }
                Err(e) => error_msg.set(Some(e)),
            }
        });
    };

    let on_add_block = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let loc_now = locale.get_untracked();
        let name = blk_name.get().trim().to_owned();
        if name.is_empty() {
            error_msg.set(Some(tr(loc_now, "workouts.enter_name").to_owned()));
            return;
        }
        let hours = blk_hours.get().trim().parse::<f64>().unwrap_or(8.0);
        let payload = UpsertBlockPayload {
            name,
            phase: blk_phase.get(),
            start_date: blk_start.get(),
            end_date: None,
            weekly_hours_target: hours,
            target_event: {
                let ev_s = blk_event.get().trim().to_owned();
                if ev_s.is_empty() { None } else { Some(ev_s) }
            },
            active: Some(true),
        };
        spawn_local(async move {
            match create_block(&payload).await {
                Ok(_) => {
                    blk_name.set(String::new());
                    blk_event.set(String::new());
                    refresh_tick.update(|v| *v += 1);
                }
                Err(e) => error_msg.set(Some(e)),
            }
        });
    };

    let on_connect_garmin = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let loc_now = locale.get_untracked();
        let key = garmin_key.get().trim().to_owned();
        if key.is_empty() {
            return;
        }
        error_msg.set(None);
        spawn_local(async move {
            match connect_garmin(&key).await {
                Ok(res) => {
                    garmin_key.set(String::new());
                    garmin.set(res.status);
                    status_msg.set(Some(tr(loc_now, "settings.connected").to_owned()));
                }
                Err(e) => error_msg.set(Some(e)),
            }
        });
    };

    let on_run_backfill = move |_| {
        let loc_now = locale.get_untracked();
        let chunks = build_date_chunks(&backfill_from.get(), &backfill_to.get(), 7);
        if chunks.is_empty() {
            error_msg.set(Some(format!(
                "{} / {}",
                tr(loc_now, "settings.from"),
                tr(loc_now, "settings.to")
            )));
            return;
        }
        backfill_running.set(true);
        backfill_cancel.set(false);
        error_msg.set(None);

        spawn_local(async move {
            let total = chunks.len();
            let mut imported_total = 0_usize;
            for (idx, (start_d, end_d)) in chunks.into_iter().enumerate() {
                if backfill_cancel.get_untracked() {
                    backfill_status.set(Some(tr(loc_now, "common.cancel").to_owned()));
                    backfill_running.set(false);
                    return;
                }
                backfill_status.set(Some(format!(
                    "{}/{}: {} → {} ({imported_total})...",
                    idx + 1,
                    total,
                    start_d,
                    end_d
                )));

                let mut attempt = 0_u32;
                loop {
                    if backfill_cancel.get_untracked() {
                        backfill_status.set(Some(tr(loc_now, "common.cancel").to_owned()));
                        backfill_running.set(false);
                        return;
                    }
                    match sync_garmin_range(&start_d, &end_d, true, Some(20)).await {
                        Ok(res) if res.rate_limited => {
                            let wait_s = res.retry_after_s.unwrap_or(20).clamp(5, 120);
                            attempt += 1;
                            if attempt > 4 {
                                error_msg.set(Some(format!("Garmin 429 ({start_d})")));
                                backfill_running.set(false);
                                return;
                            }
                            backfill_status
                                .set(Some(format!("{start_d} → {end_d} ({wait_s}s)...")));
                            sleep_ms((wait_s as i32) * 1000).await;
                        }
                        Ok(res) => {
                            imported_total += res.activities_imported;
                            break;
                        }
                        Err(e) => {
                            error_msg.set(Some(e));
                            backfill_running.set(false);
                            return;
                        }
                    }
                }
            }
            let _ = rebuild_pmc().await;
            backfill_status.set(Some(format!(
                "{} {imported_total}",
                tr(loc_now, "settings.backfill_complete")
            )));
            backfill_running.set(false);
            refresh_tick.update(|v| *v += 1);
        });
    };

    let on_create_token = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let lbl = tok_label.get().trim().to_owned();
        let sc = tok_scope.get();
        if lbl.is_empty() {
            return;
        }
        error_msg.set(None);
        spawn_local(async move {
            match create_device_token(&lbl, &sc).await {
                Ok(created) => {
                    newly_created_token.set(Some(created.token));
                    refresh_tick.update(|v| *v += 1);
                }
                Err(e) => error_msg.set(Some(e)),
            }
        });
    };

    let mcp_url = move || format!("{}/mcp", browser_origin());

    view! {
        <div class="pc-page-header">
            <h1 class="pc-h1">{move || tr(locale.get(), "settings.title")}</h1>
            <button
                class="pc-btn pc-btn-danger"
                on:click=move |_| {
                    spawn_local(async move {
                        let _ = logout().await;
                        on_signed_out.run(());
                    });
                }
            >
                {move || tr(locale.get(), "settings.sign_out")}
            </button>
        </div>

        {move || error_msg.get().map(|e| view! {
            <div class="pc-alert pc-alert-error pc-between">
                <span>{e}</span>
                <button class="pc-btn pc-btn-sm" on:click=move |_| error_msg.set(None)>"×"</button>
            </div>
        })}
        {move || status_msg.get().map(|m| view! {
            <div class="pc-alert pc-alert-ok pc-between">
                <span>{m}</span>
                <button class="pc-btn pc-btn-sm" on:click=move |_| status_msg.set(None)>"×"</button>
            </div>
        })}

        <div class="pc-grid pc-grid-2 pc-sec">
            // Profile
            <form class="pc-card pc-stack" on:submit=on_save_profile>
                <h2 class="pc-h2">{move || tr(locale.get(), "settings.profile_title")}</h2>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), "settings.display_name")}</label>
                    <input
                        class="pc-input"
                        prop:value=move || display_name.get()
                        on:input=move |ev| display_name.set(event_target_value(&ev))
                    />
                </div>
                <div class="pc-grid pc-grid-2">
                    <div>
                        <label class="pc-label">{move || tr(locale.get(), "settings.timezone")}</label>
                        <input
                            class="pc-input"
                            prop:value=move || timezone.get()
                            on:input=move |ev| timezone.set(event_target_value(&ev))
                        />
                    </div>
                    <div>
                        <label class="pc-label">{move || tr(locale.get(), "settings.units")}</label>
                        <select
                            class="pc-select"
                            prop:value=move || units.get()
                            on:change=move |ev| {
                                let next = event_target_value(&ev);
                                let previous = units.get();
                                if previous != next {
                                    if let Ok(weight) = th_weight.get().trim().parse::<f64>() {
                                        th_weight.set(format!("{:.1}", if next == "imperial" {
                                            kg_to_display_weight(weight, "imperial")
                                        } else {
                                            display_weight_to_kg(weight, "imperial")
                                        }));
                                    }
                                    if let Ok(pace) = th_pace.get().trim().parse::<f64>() {
                                        th_pace.set(format!("{:.0}", if next == "imperial" {
                                            pace_s_per_km_to_display(pace, "imperial")
                                        } else {
                                            pace_s_per_display_to_km(pace, "imperial")
                                        }));
                                    }
                                }
                                units.set(next);
                            }
                        >
                            <option value="metric">{move || tr(locale.get(), "settings.units_metric")}</option>
                            <option value="imperial">{move || tr(locale.get(), "settings.units_imperial")}</option>
                        </select>
                    </div>
                </div>
                <button type="submit" class="pc-btn pc-btn-primary">{move || tr(locale.get(), "settings.save_profile")}</button>
            </form>

            // Remote MCP & Account
            <div class="pc-card pc-stack">
                <h2 class="pc-h2">{move || tr(locale.get(), "settings.mcp_title")}</h2>
                <p class="pc-muted" style="margin: 0; font-size: 0.85rem;">
                    {move || tr(locale.get(), "settings.mcp_desc")}
                </p>
                <div class="pc-code-block">{mcp_url}</div>
                <button
                    class="pc-btn"
                    on:click=move |_| {
                        let u = mcp_url();
                        let loc_now = locale.get_untracked();
                        spawn_local(async move {
                            let _ = copy_to_clipboard(&u).await;
                            status_msg.set(Some(tr(loc_now, "settings.mcp_copied").to_owned()));
                        });
                    }
                >
                    {move || tr(locale.get(), "overview.copy_url")}
                </button>
            </div>
        </div>

        // Thresholds Snapshot
        <div class="pc-card pc-sec pc-stack">
            <h2 class="pc-h2">{move || tr(locale.get(), "settings.thresholds_title")}</h2>
            <form class="pc-grid pc-grid-5" on:submit=on_add_threshold>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), "settings.effective_date")}</label>
                    <input type="date" class="pc-input" prop:value=move || th_date.get() on:input=move |ev| th_date.set(event_target_value(&ev)) />
                </div>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), "settings.ftp_w")}</label>
                    <input type="number" class="pc-input" prop:value=move || th_ftp.get() on:input=move |ev| th_ftp.set(event_target_value(&ev)) />
                </div>
                <div>
                    <label class="pc-label">
                        {move || tr(locale.get(), if units.get() == "imperial" { "settings.run_pace_imperial" } else { "settings.run_pace" })}
                        {move || {
                            th_pace.get().trim().parse::<f64>().ok().filter(|v| *v > 0.0).map(|p| view! {
                                <span class="pc-muted" style="margin-left: 0.35rem; font-weight: 400;">
                                    {format!("({})", format_pace_for_units(pace_s_per_display_to_km(p, units.get().as_str()), units.get().as_str()))}
                                </span>
                            })
                        }}
                    </label>
                    <input type="number" class="pc-input" prop:value=move || th_pace.get() on:input=move |ev| th_pace.set(event_target_value(&ev)) />
                </div>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), "settings.lthr_hrmax")}</label>
                    <div class="pc-row">
                        <input type="number" class="pc-input" placeholder="LTHR" prop:value=move || th_lthr.get() on:input=move |ev| th_lthr.set(event_target_value(&ev)) />
                        <input type="number" class="pc-input" placeholder="Max" prop:value=move || th_hrmax.get() on:input=move |ev| th_hrmax.set(event_target_value(&ev)) />
                    </div>
                </div>
                <div>
                    <label class="pc-label">{move || tr(locale.get(), if units.get() == "imperial" { "settings.weight_lb" } else { "settings.weight_kg" })}</label>
                    <input type="number" step="0.1" class="pc-input" prop:value=move || th_weight.get() on:input=move |ev| th_weight.set(event_target_value(&ev)) />
                </div>
                <div style="grid-column: 1 / -1;" class="pc-between">
                    <input
                        class="pc-input"
                        style="max-width: 420px;"
                        placeholder=move || tr(locale.get(), "settings.threshold_notes_ph")
                        prop:value=move || th_notes.get()
                        on:input=move |ev| th_notes.set(event_target_value(&ev))
                    />
                    <button type="submit" class="pc-btn pc-btn-primary">
                        {move || tr(locale.get(), "settings.save_thresholds")}
                    </button>
                </div>
            </form>

            <Show when=move || !thresholds.get().is_empty()>
                <table class="pc-table">
                    <thead>
                        <tr>
                            <th>{move || tr(locale.get(), "settings.effective_col")}</th>
                            <th>"FTP"</th>
                            <th>{move || tr(locale.get(), "common.pace")}</th>
                            <th>"LTHR"</th>
                            <th>"FC max"</th>
                            <th>{move || tr(locale.get(), if units.get() == "imperial" { "settings.weight_lb" } else { "settings.weight_kg" })}</th>
                            <th>{move || tr(locale.get(), "common.actions")}</th>
                        </tr>
                    </thead>
                    <tbody>
                        {move || thresholds.get().into_iter().map(|t| {
                            let tid_confirm = t.id.clone();
                            let tid_delete = t.id.clone();
                            let tid_cancel = t.id.clone();
                            let is_confirm = confirm_delete_threshold_id
                                .get()
                                .as_deref()
                                .is_some_and(|id| id == tid_confirm.as_str());
                            view! {
                                <tr>
                                    <td>{t.effective_from}</td>
                                    <td>{t.ftp_watts.map_or_else(|| "--".to_owned(), |v| format!("{v} W"))}</td>
                                    <td>{t.threshold_pace_s_per_km.map_or_else(|| "--".to_owned(), |v| format_pace_for_units(v, units.get().as_str()))}</td>
                                    <td>{t.lthr_bpm.map_or_else(|| "--".to_owned(), |v| v.to_string())}</td>
                                    <td>{t.hrmax_bpm.map_or_else(|| "--".to_owned(), |v| v.to_string())}</td>
                                    <td>{t.weight_kg.map_or_else(|| "--".to_owned(), |v| {
                                        let display = kg_to_display_weight(v, units.get().as_str());
                                        if units.get() == "imperial" {
                                            format!("{display:.1} lb")
                                        } else {
                                            format!("{display:.1} kg")
                                        }
                                    })}</td>
                                    <td>
                                        {if is_confirm {
                                            view! {
                                                <div class="pc-row">
                                                    <button
                                                        type="button"
                                                        class="pc-btn pc-btn-sm pc-btn-danger"
                                                        on:click=move |_| {
                                                            let id = tid_delete.clone();
                                                            spawn_local(async move {
                                                                match delete_threshold(&id).await {
                                                                    Ok(_) => {
                                                                        confirm_delete_threshold_id.set(None);
                                                                        status_msg.set(Some(tr(locale.get_untracked(), "settings.threshold_deleted").to_owned()));
                                                                        refresh_tick.update(|v| *v += 1);
                                                                    }
                                                                    Err(e) => error_msg.set(Some(e)),
                                                                }
                                                            });
                                                        }
                                                    >{tr(locale.get(), "activity.confirm_delete")}</button>
                                                    <button
                                                        type="button"
                                                        class="pc-btn pc-btn-sm"
                                                        on:click=move |_| confirm_delete_threshold_id.set(None)
                                                    >{tr(locale.get(), "activity.cancel")}</button>
                                                </div>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <button
                                                    type="button"
                                                    class="pc-btn pc-btn-sm pc-btn-danger"
                                                    on:click=move |_| confirm_delete_threshold_id.set(Some(tid_cancel.clone()))
                                                >{tr(locale.get(), "common.delete")}</button>
                                            }.into_any()
                                        }}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            </Show>
        </div>

        // Training Blocks & Goals
        <div class="pc-card pc-sec pc-stack">
            <h2 class="pc-h2">{move || tr(locale.get(), "settings.blocks_title")}</h2>
            <form class="pc-grid pc-grid-5" on:submit=on_add_block>
                <input class="pc-input" placeholder=move || tr(locale.get(), "settings.block_name_ph") prop:value=move || blk_name.get() on:input=move |ev| blk_name.set(event_target_value(&ev)) />
                <select class="pc-select" prop:value=move || blk_phase.get() on:change=move |ev| blk_phase.set(event_target_value(&ev))>
                    <option value="base">{move || tr_phase(locale.get(), "base")}</option>
                    <option value="build">{move || tr_phase(locale.get(), "build")}</option>
                    <option value="peak">{move || tr_phase(locale.get(), "peak")}</option>
                    <option value="taper">{move || tr_phase(locale.get(), "taper")}</option>
                    <option value="recovery">{move || tr_phase(locale.get(), "recovery")}</option>
                </select>
                <input type="date" class="pc-input" prop:value=move || blk_start.get() on:input=move |ev| blk_start.set(event_target_value(&ev)) />
                <input type="number" step="0.5" class="pc-input" placeholder=move || tr(locale.get(), "settings.hours_wk_ph") prop:value=move || blk_hours.get() on:input=move |ev| blk_hours.set(event_target_value(&ev)) />
                <button type="submit" class="pc-btn pc-btn-primary">{move || tr(locale.get(), "settings.add_block")}</button>
            </form>
            {move || {
                let loc = locale.get();
                blocks.get().into_iter().map(|b| view! {
                    <div class="pc-inset pc-between">
                        <div>
                            <strong>{b.name}</strong>
                            <span class="pc-pill" style="margin-left: 0.45rem;">{tr_phase(loc, &b.phase)}</span>
                        </div>
                        <span class="pc-muted">{format!("{} · {:.1} h/sem", b.start_date, b.weekly_hours_target)}</span>
                    </div>
                }).collect_view()
            }}
        </div>

        // Strava + Garmin Connect
        <div class="pc-grid pc-grid-2 pc-sec">
            <div class="pc-card pc-stack">
                <div class="pc-between">
                    <h2 class="pc-h2" style="margin: 0;">"Strava"</h2>
                    <span class=move || if strava.get().connected { "pc-pill pc-pill-green" } else { "pc-pill" }>
                        {move || {
                            let loc = locale.get();
                            if strava.get().connected { tr(loc, "settings.connected") } else { tr(loc, "settings.not_connected") }
                        }}
                    </span>
                </div>
                <p class="pc-muted" style="margin: 0; font-size: 0.85rem;">
                    {move || tr(locale.get(), "settings.strava_desc")}
                </p>
                {move || {
                    let loc = locale.get();
                    let st = strava.get();
                    if st.configured {
                        view! {
                            <a class="pc-btn pc-btn-primary" href="/api/strava/connect">
                                {if st.connected { tr(loc, "settings.reconnect_strava") } else { tr(loc, "settings.connect_strava") }}
                            </a>
                        }.into_any()
                    } else {
                        view! { <span class="pc-muted" style="font-size: 0.82rem;">{tr(loc, "settings.strava_unconfigured")}</span> }.into_any()
                    }
                }}
            </div>

            <div class="pc-card pc-stack">
                <div class="pc-between">
                    <h2 class="pc-h2" style="margin: 0;">{move || tr(locale.get(), "settings.garmin_title")}</h2>
                    <span class=move || if garmin.get().connected { "pc-pill pc-pill-green" } else { "pc-pill" }>
                        {move || {
                            let loc = locale.get();
                            if garmin.get().connected { tr(loc, "settings.connected") } else { tr(loc, "settings.not_connected") }
                        }}
                    </span>
                </div>
                <p class="pc-muted" style="margin: 0; font-size: 0.84rem;">{move || tr(locale.get(), "settings.garmin_desc")}</p>

                <form class="pc-row" on:submit=on_connect_garmin>
                    <input
                        type="password"
                        class="pc-input"
                        style="flex: 1;"
                        placeholder=move || tr(locale.get(), "settings.garmin_key_ph")
                        prop:value=move || garmin_key.get()
                        on:input=move |ev| garmin_key.set(event_target_value(&ev))
                    />
                    <button type="submit" class="pc-btn pc-btn-primary">
                        {move || tr(locale.get(), "settings.connect")}
                    </button>
                </form>

                <Show when=move || garmin.get().connected>
                    <div class="pc-row">
                        <button
                            class="pc-btn"
                            on:click=move |_| {
                                let loc_now = locale.get_untracked();
                                spawn_local(async move {
                                    match sync_garmin_now(7).await {
                                        Ok(r) => status_msg.set(Some(format!(
                                            "{} +{} / {}",
                                            tr(loc_now, "settings.garmin_synced"),
                                            r.activities_imported,
                                            r.biometrics_upserted
                                        ))),
                                        Err(e) => error_msg.set(Some(e)),
                                    }
                                    refresh_tick.update(|v| *v += 1);
                                });
                            }
                        >
                            {move || tr(locale.get(), "settings.sync_now")}
                        </button>
                        {move || {
                            let loc = locale.get();
                            if confirm_disconnect_garmin.get() {
                                view! {
                                    <div class="pc-row">
                                        <button
                                            class="pc-btn pc-btn-danger"
                                            on:click=move |_| {
                                                confirm_disconnect_garmin.set(false);
                                                let loc_now = locale.get_untracked();
                                                spawn_local(async move {
                                                    if disconnect_garmin().await.is_ok() {
                                                        status_msg.set(Some(tr(loc_now, "settings.garmin_disconnected").to_owned()));
                                                        refresh_tick.update(|v| *v += 1);
                                                    }
                                                });
                                            }
                                        >{tr(loc, "settings.confirm_disconnect")}</button>
                                        <button class="pc-btn" on:click=move |_| confirm_disconnect_garmin.set(false)>{tr(loc, "common.cancel")}</button>
                                    </div>
                                }.into_any()
                            } else {
                                view! {
                                    <button
                                        class="pc-btn pc-btn-danger"
                                        on:click=move |_| confirm_disconnect_garmin.set(true)
                                    >
                                        {tr(loc, "settings.disconnect")}
                                    </button>
                                }.into_any()
                            }
                        }}
                    </div>

                    <hr class="pc-divider" />
                    <strong style="font-size: 0.9rem;">{move || tr(locale.get(), "settings.garmin_backfill_title")}</strong>
                    <div class="pc-grid pc-grid-3">
                        <input type="date" class="pc-input" prop:value=move || backfill_from.get() on:input=move |ev| backfill_from.set(event_target_value(&ev)) />
                        <input type="date" class="pc-input" prop:value=move || backfill_to.get() on:input=move |ev| backfill_to.set(event_target_value(&ev)) />
                        <div class="pc-row">
                            <button
                                class="pc-btn pc-btn-primary"
                                disabled=move || backfill_running.get()
                                on:click=on_run_backfill
                            >
                                {move || tr(locale.get(), "settings.import_range")}
                            </button>
                            <Show when=move || backfill_running.get()>
                                <button class="pc-btn pc-btn-danger" on:click=move |_| backfill_cancel.set(true)>
                                    {move || tr(locale.get(), "settings.cancel_import")}
                                </button>
                            </Show>
                        </div>
                    </div>
                    {move || backfill_status.get().map(|s| view! { <div class="pc-alert">{s}</div> })}
                </Show>
            </div>
        </div>

        // Device & MCP Tokens
        <div class="pc-card pc-stack">
            <h2 class="pc-h2">{move || tr(locale.get(), "settings.tokens_title")}</h2>
            <p class="pc-muted" style="margin: 0; font-size: 0.84rem;">{move || tr(locale.get(), "settings.tokens_desc")}</p>

            {move || newly_created_token.get().map(|tok| {
                let t_copy = tok.clone();
                view! {
                    <div class="pc-alert pc-alert-ok pc-between">
                        <span class="pc-code-block" style="flex: 1;">{tok}</span>
                        <button
                            class="pc-btn pc-btn-sm"
                            on:click=move |_| {
                                let c = t_copy.clone();
                                spawn_local(async move {
                                    let _ = copy_to_clipboard(&c).await;
                                });
                            }
                        >{move || tr(locale.get(), "common.copy")}</button>
                    </div>
                }
            })}

            <form class="pc-grid pc-grid-3" on:submit=on_create_token>
                <input
                    class="pc-input"
                    placeholder=move || tr(locale.get(), "settings.token_label_ph")
                    prop:value=move || tok_label.get()
                    on:input=move |ev| tok_label.set(event_target_value(&ev))
                />
                <select
                    class="pc-select"
                    prop:value=move || tok_scope.get()
                    on:change=move |ev| tok_scope.set(event_target_value(&ev))
                >
                    <option value="importer">{move || tr(locale.get(), "settings.scope_importer")}</option>
                    <option value="mcp">{move || tr(locale.get(), "settings.scope_mcp")}</option>
                    <option value="bridge">{move || tr(locale.get(), "settings.scope_bridge")}</option>
                </select>
                <button type="submit" class="pc-btn pc-btn-primary">
                    {move || tr(locale.get(), "settings.create_token")}
                </button>
            </form>

            {move || {
                let loc = locale.get();
                tokens.get().into_iter().map(|tok| {
                    let hash = tok.token_hash.clone();
                    let hash_cmp = tok.token_hash.clone();
                    let hash_set = tok.token_hash.clone();
                    view! {
                        <div class="pc-inset pc-between">
                            <div>
                                <strong>{tok.label}</strong>
                                <span class="pc-pill" style="margin-left: 0.45rem;">{tok.scope}</span>
                                <span class="pc-muted" style="margin-left: 0.5rem; font-size: 0.78rem;">
                                    {format!("{} {}", tr(loc, "common.created"), tok.created_at)}
                                </span>
                            </div>
                            {move || {
                                if confirm_revoke_hash.get().as_deref() == Some(hash_cmp.as_str()) {
                                    let h_del = hash.clone();
                                    view! {
                                        <div class="pc-row">
                                            <button
                                                class="pc-btn pc-btn-sm pc-btn-danger"
                                                on:click=move |_| {
                                                    let h = h_del.clone();
                                                    confirm_revoke_hash.set(None);
                                                    spawn_local(async move {
                                                        if delete_device_token(&h).await.is_ok() {
                                                            refresh_tick.update(|v| *v += 1);
                                                        }
                                                    });
                                                }
                                            >{tr(loc, "settings.confirm_revoke")}</button>
                                            <button class="pc-btn pc-btn-sm" on:click=move |_| confirm_revoke_hash.set(None)>{tr(loc, "common.cancel")}</button>
                                        </div>
                                    }.into_any()
                                } else {
                                    let h_set = hash_set.clone();
                                    view! {
                                        <button
                                            class="pc-btn pc-btn-sm pc-btn-danger"
                                            on:click=move |_| confirm_revoke_hash.set(Some(h_set.clone()))
                                        >
                                            {tr(loc, "settings.revoke")}
                                        </button>
                                    }.into_any()
                                }
                            }}
                        </div>
                    }
                }).collect_view()
            }}
        </div>
    }
}
