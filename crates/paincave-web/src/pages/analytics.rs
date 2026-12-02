//! Health & Load Trends page: interactive charts + sport filters + full ActivityDetailPanel review.

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::api::client::{get_biometrics, get_fitness_overview, get_rides_page};
use crate::api::{AthleteThreshold, BiometricsResponse, FitnessOverviewResponse, RideRecord};
use crate::components::activity_detail_modal::ActivityDetailPanel;
use crate::components::analytics_charts::{MmpChart, PmcChart, WeeklyLoadBars};
use crate::i18n::{Locale, tr};
use crate::pages::shared::parse_and_upload_fit_file;
use crate::state_helpers::{AppRoute, format_duration_clock, format_pace_per_km};

#[component]
pub fn AnalyticsPage(
    locale: RwSignal<Locale>,
    latest_thresholds: Signal<Option<AthleteThreshold>>,
    on_navigate: Callback<AppRoute>,
) -> impl IntoView {
    let days = RwSignal::new(42_u32);
    let fitness = RwSignal::new(Option::<FitnessOverviewResponse>::None);
    let biometrics = RwSignal::new(Option::<BiometricsResponse>::None);
    let rides = RwSignal::new(Vec::<RideRecord>::new());
    let selected_uuid = RwSignal::new(Option::<String>::None);
    let sport_filter = RwSignal::new("all".to_owned());
    let search_q = RwSignal::new(String::new());
    let rides_page = RwSignal::new(0_u32);
    let rides_total = RwSignal::new(0_usize);
    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let refresh_tick = RwSignal::new(0_u32);
    let fitness_loading = RwSignal::new(true);
    let biometrics_loading = RwSignal::new(true);
    let rides_loading = RwSignal::new(true);

    Effect::new(move |_| {
        let d = days.get();
        let _tick = refresh_tick.get();
        let page = rides_page.get();
        let sport = sport_filter.get();
        let query = search_q.get();
        spawn_local(async move {
            match get_fitness_overview(d).await {
                Ok(ov) => {
                    fitness.set(Some(ov));
                    fitness_loading.set(false);
                }
                Err(e) => {
                    fitness_loading.set(false);
                    error_msg.set(Some(format!("Trends data: {e}")));
                }
            }
        });
        spawn_local(async move {
            biometrics.set(get_biometrics(d).await);
            biometrics_loading.set(false);
        });
        spawn_local(async move {
            let offset = page as usize * 10;
            if let Ok(res) = get_rides_page(
                10,
                offset,
                (sport != "all").then_some(sport.as_str()),
                (!query.trim().is_empty()).then_some(query.as_str()),
            )
            .await
            {
                rides_total.set(res.total);
                let selected_is_visible = selected_uuid.get_untracked().is_some_and(|selected| {
                    res.rides.iter().any(|ride| ride.ride_uuid == selected)
                });
                if !selected_is_visible {
                    selected_uuid.set(res.rides.first().map(|ride| ride.ride_uuid.clone()));
                }
                rides.set(res.rides);
            }
            rides_loading.set(false);
        });
    });

    let on_upload_fit = move |ev: web_sys::Event| {
        let Some(target) = ev.target() else { return };
        let Ok(input) = target.dyn_into::<HtmlInputElement>() else {
            return;
        };
        let Some(files) = input.files() else { return };
        let Some(file) = files.get(0) else { return };
        input.set_value("");
        let th = latest_thresholds.get_untracked();
        let loc_now = locale.get_untracked();
        status_msg.set(Some(tr(loc_now, "trends.uploading_fit").to_owned()));
        error_msg.set(None);
        spawn_local(async move {
            match parse_and_upload_fit_file(&file, th.as_ref()).await {
                Ok(uuid) => {
                    status_msg.set(Some(format!(
                        "{} ({uuid})",
                        tr(loc_now, "overview.uploaded")
                    )));
                    selected_uuid.set(Some(uuid));
                    refresh_tick.update(|v| *v += 1);
                }
                Err(e) => {
                    status_msg.set(None);
                    error_msg.set(Some(e));
                }
            }
        });
    };

    let loc_sig = Signal::derive(move || locale.get());
    let pmc_sig = Signal::derive(move || fitness.get().map(|f| f.daily_pmc).unwrap_or_default());
    let mmp42_sig = Signal::derive(move || fitness.get().map(|f| f.mmp_42d).unwrap_or_default());
    let mmp90_sig = Signal::derive(move || fitness.get().map(|f| f.mmp_90d).unwrap_or_default());
    let weeks_sig =
        Signal::derive(move || fitness.get().map(|f| f.weekly_rollups).unwrap_or_default());

    view! {
        <div class="pc-page-header">
            <div>
                <h1 class="pc-h1">{move || tr(locale.get(), "trends.title")}</h1>
            </div>
            <div class="pc-row">
                {[30_u32, 90, 180, 365].into_iter().map(|d| {
                    view! {
                        <button
                            class=move || if days.get() == d { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                            on:click=move |_| days.set(d)
                        >
                            {move || format!("{d}{}", tr(locale.get(), "trends.day_suffix"))}
                        </button>
                    }
                }).collect_view()}
                <label class="pc-btn pc-btn-primary">
                    {move || tr(locale.get(), "trends.upload_fit")}
                    <input
                        type="file"
                        accept=".fit,.FIT,.zip"
                        style="display: none;"
                        on:change=on_upload_fit
                    />
                </label>
            </div>
        </div>

        {move || error_msg.get().map(|e| view! { <div class="pc-alert pc-alert-error">{e}</div> })}
        {move || status_msg.get().map(|m| view! { <div class="pc-alert pc-alert-ok">{m}</div> })}

        <div class="pc-card pc-sec">
            <h2 class="pc-h2">{move || tr(locale.get(), "trends.pmc_title")}</h2>
            <Show when=move || fitness_loading.get()>
                <p class="pc-muted" style="margin: 0.5rem;">{move || tr(locale.get(), "common.loading")}</p>
            </Show>
            <PmcChart points=pmc_sig locale=loc_sig />
        </div>

        <div class="pc-grid pc-grid-2 pc-sec">
            <div class="pc-card">
                <div class="pc-between">
                    <h2 class="pc-h2">{move || tr(locale.get(), "trends.mmp_title")}</h2>
                    {move || fitness.get().and_then(|f| f.cp_estimate_42d).map(|cp| view! {
                        <span class="pc-pill pc-pill-blue">
                            {format!("CP {} W · W' {:.1} kJ", js_round(cp.cp_watts) as i64, cp.w_prime_j / 1000.0)}
                        </span>
                    })}
                </div>
                <MmpChart mmp_42d=mmp42_sig mmp_90d=mmp90_sig locale=loc_sig />
            </div>
            <div class="pc-card">
                <h2 class="pc-h2">{move || tr(locale.get(), "trends.weekly_title")}</h2>
                <WeeklyLoadBars weeks=weeks_sig locale=loc_sig />
            </div>
        </div>

        {move || {
            let loc = locale.get();
            if biometrics_loading.get() {
                return view! {
                    <div class="pc-card pc-sec">
                        <p class="pc-muted" style="margin: 0;">{tr(loc, "common.loading")}</p>
                    </div>
                }.into_any();
            }
            match biometrics.get() {
                Some(b) => view! {
                    <div class="pc-card pc-sec">
                        <div class="pc-row">
                            <span class="pc-pill">{format!("{}: {}", tr(loc, "overview.hrv_7d"), b.summary.hrv_7d_avg.map_or_else(|| "--".to_owned(), |v| format!("{v:.0} ms")))}</span>
                            <span class="pc-pill">{format!("{}: {}", tr(loc, "overview.rhr_7d"), b.summary.resting_hr_7d_avg.map_or_else(|| "--".to_owned(), |v| format!("{v:.0} bpm")))}</span>
                            <span class="pc-pill">{format!("{}: {}", tr(loc, "overview.sleep_7d"), b.summary.sleep_hours_7d_avg.map_or_else(|| "--".to_owned(), |v| format!("{v:.1} h")))}</span>
                        </div>
                    </div>
                }.into_any(),
                None => view! {
                    <div class="pc-card pc-sec">
                        <p class="pc-muted" style="margin: 0;">{tr(loc, "chart.no_biometrics")}</p>
                    </div>
                }.into_any(),
            }
        }}

        <div class="pc-grid" style="grid-template-columns: minmax(270px, 1fr) 2fr; align-items: start;">
            // Filterable Recent Completed Activities selector
            <div class="pc-card pc-stack">
                <h2 class="pc-h2" style="margin: 0;">{move || tr(locale.get(), "trends.recent_activities")}</h2>
                <Show when=move || rides_loading.get()>
                    <p class="pc-muted" style="margin: 0;">{move || tr(locale.get(), "common.loading")}</p>
                </Show>
                <div class="pc-row">
                    {[
                        ("all", "sport.all"),
                        ("cycling", "sport.cycling"),
                        ("running", "sport.running"),
                        ("strength", "sport.strength"),
                    ].into_iter().map(|(val, key)| {
                        let v_str = val.to_owned();
                        let v_cmp = val.to_owned();
                        view! {
                            <button
                                class=move || if sport_filter.get() == v_cmp { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                on:click=move |_| {
                                    rides_page.set(0);
                                    sport_filter.set(v_str.clone());
                                }
                            >{move || tr(locale.get(), key)}</button>
                        }
                    }).collect_view()}
                </div>
                <input
                    type="search"
                    class="pc-input"
                    placeholder=move || tr(locale.get(), "trends.filter_activities")
                    prop:value=move || search_q.get()
                    on:input=move |ev| {
                        rides_page.set(0);
                        search_q.set(event_target_value(&ev));
                    }
                />
                <div class="pc-stack">
                    {move || {
                        let sel = selected_uuid.get();
                        let sf = sport_filter.get();
                        let q = search_q.get().trim().to_ascii_lowercase();
                        rides
                            .get()
                            .into_iter()
                            .filter(|r| sf == "all" || r.sport.as_deref().unwrap_or("cycling") == sf)
                            .filter(|r| q.is_empty() || r.name.to_ascii_lowercase().contains(&q) || r.ride_day.contains(&q))
                            .map(|r| {
                                let uuid = r.ride_uuid.clone();
                                let is_sel = sel.as_deref() == Some(uuid.as_str());
                                let pace = r.avg_pace_s_per_km.map(format_pace_per_km);
                                view! {
                                    <button
                                        class=if is_sel { "pc-list-btn pc-clickable-row selected" } else { "pc-list-btn pc-clickable-row" }
                                        on:click=move |_| selected_uuid.set(Some(uuid.clone()))
                                    >
                                        <div>
                                            <div style="font-weight: 600;">{r.name}</div>
                                            <div class="pc-muted" style="font-size: 0.78rem;">
                                                {format!(
                                                    "{} · {}{}",
                                                    r.ride_day,
                                                    format_duration_clock(r.duration_s),
                                                    r.np_watts
                                                        .map(|w| format!(" · {} W", js_round(w) as i64))
                                                        .or(pace.map(|p| format!(" · {p}")))
                                                        .unwrap_or_default()
                                                )}
                                            </div>
                                        </div>
                                        <span class="pc-pill">{format!("{} TSS", js_round(r.tss) as i64)}</span>
                                    </button>
                                }
                            }).collect_view()
                    }}
                </div>
                <div class="pc-between" style="font-size: 0.78rem;">
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm"
                        disabled=move || rides_page.get() == 0
                        on:click=move |_| {
                            rides_page.update(|page| *page = page.saturating_sub(1));
                        }
                    >"←"</button>
                    {move || {
                        let page = rides_page.get();
                        let pages = (rides_total.get().saturating_add(9) / 10).max(1);
                        view! { <span class="pc-muted">{format!("{} / {}", page + 1, pages)}</span> }.into_any()
                    }}
                    <button
                        type="button"
                        class="pc-btn pc-btn-sm"
                        disabled=move || {
                            let page = rides_page.get();
                            (page as usize + 1) * 10 >= rides_total.get()
                        }
                        on:click=move |_| rides_page.update(|page| *page = page.saturating_add(1))
                    >"→"</button>
                </div>
            </div>

            // Embedded In-App Activity & Split Detail Review
            <div class="pc-card">
                {move || {
                    let loc = locale.get();
                    let Some(uuid) = selected_uuid.get() else {
                        return view! { <p class="pc-muted">{tr(loc, "trends.select_prompt")}</p> }.into_any();
                    };
                    let uuid_sig = Signal::derive(move || uuid.clone());
                    view! {
                        <ActivityDetailPanel
                            ride_uuid=uuid_sig
                            locale=locale
                            on_changed=Callback::new(move |_| refresh_tick.update(|v| *v += 1))
                            on_deleted=Callback::new(move |_| {
                                selected_uuid.set(None);
                                refresh_tick.update(|v| *v += 1);
                            })
                            on_navigate=on_navigate
                        />
                    }.into_any()
                }}
            </div>
        </div>
    }
}
