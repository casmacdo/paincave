//! Comprehensive in-app Completed Activity Detail view & dismissible modal (zero PNG export needed).

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use wasm_bindgen_futures::spawn_local;

use crate::api::client::{
    delete_ride, extract_route_from_ride, get_ride_detail, get_ride_timeseries, patch_ride,
    retry_strava_upload,
};
use crate::api::{
    PatchRidePayload, RideDetailResponse, RideTimeseriesPoint, ride_fit_download_url,
};
use crate::calendar_templates::rpe_descriptor;
use crate::chart_math::{
    ZoneBarItem, build_hr_zone_bars, build_power_zone_bars, format_mmp_duration,
};
use crate::components::analytics_charts::RideTimeseriesChart;
use crate::components::maplibre_map::MapLibreMap;
use crate::i18n::{Locale, tr, tr_source, tr_sport, tr_status};
use crate::state_helpers::{AppRoute, format_duration_clock, format_pace_per_km};

#[component]
fn ZoneBarsCard(title: &'static str, bars: Vec<ZoneBarItem>) -> impl IntoView {
    let has_data = bars.iter().any(|b| b.seconds > 0);
    if !has_data {
        return view! { <div></div> }.into_any();
    }
    view! {
        <div class="pc-card pc-stack">
            <h3 class="pc-h2" style="margin: 0;">{title}</h3>
            {bars.into_iter().map(|b| view! {
                <div class="pc-zone-row" title=format!("{}: {} ({:.1}%)", b.label, format_duration_clock(b.seconds), b.pct)>
                    <span>{b.label}</span>
                    <div class="pc-zone-track">
                        <div
                            class="pc-zone-fill"
                            style=format!("width: {:.1}%; background: {};", b.pct.clamp(0.0, 100.0), b.color_hex)
                        ></div>
                    </div>
                    <span class="pc-muted" style="text-align: right;">
                        {format!("{} ({:.0}%)", format_duration_clock(b.seconds), b.pct)}
                    </span>
                </div>
            }).collect_view()}
        </div>
    }.into_any()
}

/// Reusable completed activity review panel embedded on Trends or shown inside `ActivityDetailModal`.
#[component]
pub fn ActivityDetailPanel(
    #[prop(into)] ride_uuid: Signal<String>,
    locale: RwSignal<Locale>,
    #[prop(optional)] on_changed: Option<Callback<()>>,
    #[prop(optional)] on_deleted: Option<Callback<()>>,
    #[prop(optional)] on_navigate: Option<Callback<AppRoute>>,
) -> impl IntoView {
    let detail = RwSignal::new(Option::<RideDetailResponse>::None);
    let ts_points = RwSignal::new(Vec::<RideTimeseriesPoint>::new());
    let bucket_s = RwSignal::new(15_u32);
    let loading = RwSignal::new(true);

    let rpe_edit = RwSignal::new(Option::<u8>::None);
    let rpe_saved = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let confirm_delete = RwSignal::new(false);
    let status_msg = RwSignal::new(Option::<String>::None);
    let error_msg = RwSignal::new(Option::<String>::None);
    let hover_map_pos = RwSignal::new(Option::<(f64, f64)>::None);

    // Fetch ride detail whenever ride_uuid changes
    Effect::new(move |_| {
        let uuid = ride_uuid.get();
        if uuid.is_empty() {
            detail.set(None);
            ts_points.set(Vec::new());
            hover_map_pos.set(None);
            return;
        }
        loading.set(true);
        detail.set(None);
        ts_points.set(Vec::new());
        hover_map_pos.set(None);
        rpe_saved.set(false);
        confirm_delete.set(false);
        status_msg.set(None);
        error_msg.set(None);
        spawn_local(async move {
            match get_ride_detail(&uuid).await {
                Ok(det) => {
                    if ride_uuid.try_get_untracked().as_deref() != Some(uuid.as_str()) {
                        return;
                    }
                    let _ = rpe_edit.try_set(det.ride.rpe);
                    if det.ride.duration_s < 30 {
                        let _ = bucket_s.try_set(1);
                    } else if bucket_s.try_get_untracked().is_some_and(|b| b < 5) {
                        let _ = bucket_s.try_set(15);
                    }
                    let _ = detail.try_set(Some(det));
                }
                Err(e) => {
                    if ride_uuid.try_get_untracked().as_deref() == Some(uuid.as_str()) {
                        let _ = error_msg.try_set(Some(e));
                    }
                }
            }
            if ride_uuid.try_get_untracked().as_deref() == Some(uuid.as_str()) {
                let _ = loading.try_set(false);
            }
        });
    });

    // Fetch timeseries whenever loaded ride detail (with FIT data) or bucket_s changes
    Effect::new(move |_| {
        let Some(det) = detail.get() else {
            ts_points.set(Vec::new());
            return;
        };
        let b = bucket_s.get();
        if !det.ride.has_fit_file() {
            ts_points.set(Vec::new());
            return;
        }
        let uuid = det.ride.ride_uuid;
        spawn_local(async move {
            let is_current = || {
                detail
                    .try_get_untracked()
                    .flatten()
                    .is_some_and(|cur| cur.ride.ride_uuid == uuid)
                    && bucket_s.try_get_untracked() == Some(b)
            };
            if let Ok(ts) = get_ride_timeseries(&uuid, b).await {
                if is_current() {
                    let _ = ts_points.try_set(ts.points);
                }
            } else if is_current() {
                let _ = ts_points.try_set(Vec::new());
            }
        });
    });

    let ts_sig = Signal::derive(move || ts_points.get());
    let map_points_sig = Memo::new(move |_| {
        ts_points
            .get()
            .into_iter()
            .filter_map(|point| match (point.lon_deg, point.lat_deg) {
                (Some(lon), Some(lat))
                    if lon.is_finite() && lat.is_finite() && !(lon == 0.0 && lat == 0.0) =>
                {
                    Some((lon, lat))
                }
                _ => None,
            })
            .collect::<Vec<(f64, f64)>>()
    });
    let has_map_points = Memo::new(move |_| map_points_sig.get().len() >= 2);
    let loc_sig = Signal::derive(move || locale.get());

    view! {
        <div class="pc-stack">
            {move || loading.get().then(|| view! { <div class="pc-alert">{tr(locale.get(), "activity.loading")}</div> })}
            {move || error_msg.get().map(|e| view! { <div class="pc-alert pc-alert-error">{e}</div> })}
            {move || status_msg.get().map(|m| view! { <div class="pc-alert pc-alert-ok">{m}</div> })}

            {move || {
                let Some(det) = detail.get() else {
                    return view! { <div></div> }.into_any();
                };
                let loc = locale.get();
                let ride = det.ride.clone();
                let uuid = ride.ride_uuid.clone();
                let uuid_strava = uuid.clone();
                let uuid_route = uuid.clone();
                let uuid_patch = uuid.clone();
                let uuid_del = uuid.clone();
                let sport = ride.sport.clone().unwrap_or_else(|| "cycling".to_owned());

                let power_bars = ride
                    .power_zones
                    .as_ref()
                    .map(|z| build_power_zone_bars(z, loc))
                    .unwrap_or_default();
                let hr_bars = ride
                    .hr_zones
                    .as_ref()
                    .map(|z| build_hr_zone_bars(z, loc))
                    .unwrap_or_default();

                let qf_warnings: Vec<String> = ride
                    .quality_flags
                    .as_ref()
                    .map(|q| {
                        let mut w = Vec::new();
                        if q.power_dropouts_s > 0 {
                            w.push(format!("{}s {}", q.power_dropouts_s, tr(loc, "activity.power_dropouts")));
                        }
                        if q.hr_dropouts_s > 0 {
                            w.push(format!("{}s {}", q.hr_dropouts_s, tr(loc, "activity.hr_dropouts")));
                        }
                        if q.erg_smoothing_detected {
                            w.push(tr(loc, "activity.erg_smoothing").to_owned());
                        }
                        w
                    })
                    .unwrap_or_default();

                view! {
                    <>
                        // Header + Action Bar
                        <div class="pc-between">
                            <div>
                                <div class="pc-row">
                                    <span class="pc-pill">{tr_sport(loc, &sport)}</span>
                                    <span class="pc-pill">{tr_source(loc, &ride.source)}</span>
                                    {ride.ftp_snapshot.map(|f| view! {
                                        <span class="pc-muted" style="font-size: 0.78rem;">{format!("FTP {f} W")}</span>
                                    })}
                                </div>
                                <h2 class="pc-h1" style="margin-top: 0.25rem;">{ride.name.clone()}</h2>
                                <div class="pc-muted" style="font-size: 0.84rem;">
                                    {format!(
                                        "{} · {} · Strava: {}",
                                        ride.ride_day,
                                        format_duration_clock(ride.duration_s),
                                        tr_status(loc, &ride.strava_upload_status)
                                    )}
                                </div>
                                {ride.strava_error.as_ref().filter(|e| !e.trim().is_empty()).map(|err| view! {
                                    <div class="pc-alert pc-alert-warn" style="margin-top: 0.35rem; margin-bottom: 0; font-size: 0.78rem;">
                                        {format!("Strava: {err}")}
                                    </div>
                                })}
                            </div>

                            <div class="pc-row">
                                {ride.has_fit_file().then(|| view! {
                                    <a class="pc-btn pc-btn-sm" href=ride_fit_download_url(&uuid) download="">".FIT"</a>
                                })}
                                {(sport == "cycling" && ride.has_fit_file()).then(|| view! {
                                    <button
                                        type="button"
                                        class="pc-btn pc-btn-sm"
                                        on:click=move |_| {
                                            let u = uuid_route.clone();
                                            let loc_now = locale.get_untracked();
                                            spawn_local(async move {
                                                match extract_route_from_ride(&u).await {
                                                    Ok(r) => {
                                                        if status_msg
                                                            .try_set(Some(format!(
                                                                "{} {}",
                                                                tr(loc_now, "activity.route_extracted"),
                                                                r.route.name
                                                            )))
                                                            .is_none()
                                                            && let Some(nav) = on_navigate
                                                        {
                                                            nav.run(AppRoute::TrainerRoutes);
                                                        }
                                                    }
                                                    Err(e) => {
                                                        let _ = error_msg.try_set(Some(e));
                                                    }
                                                }
                                            });
                                        }
                                    >{tr(loc, "activity.extract_route")}</button>
                                })}
                                <button
                                    type="button"
                                    class="pc-btn pc-btn-sm"
                                    on:click=move |_| {
                                        let u = uuid_strava.clone();
                                        let loc_now = locale.get_untracked();
                                            spawn_local(async move {
                                                match retry_strava_upload(&u).await {
                                                    Ok(r) => {
                                                        if ride_uuid.try_get_untracked().as_deref()
                                                            == Some(u.as_str())
                                                        {
                                                            let _ = status_msg.try_set(Some(format!(
                                                                "Strava: {}",
                                                                tr_status(loc_now, &r.status)
                                                            )));
                                                        }
                                                    }
                                                    Err(e) => {
                                                        if ride_uuid.try_get_untracked().as_deref()
                                                            == Some(u.as_str())
                                                        {
                                                            let _ = error_msg.try_set(Some(e));
                                                        }
                                                    }
                                                }
                                            });
                                    }
                                >{tr(loc, "trends.retry_strava")}</button>

                                {move || if confirm_delete.get() {
                                    let u = uuid_del.clone();
                                    view! {
                                        <div class="pc-row">
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm pc-btn-danger"
                                                on:click=move |_| {
                                                    let u = u.clone();
                                                    spawn_local(async move {
                                                        match delete_ride(&u).await {
                                                            Ok(()) => {
                                                                if error_msg.try_get_untracked().is_some()
                                                                    && let Some(cb) = on_deleted
                                                                {
                                                                    cb.run(());
                                                                }
                                                            }
                                                            Err(e) => {
                                                                let _ = error_msg.try_set(Some(e));
                                                            }
                                                        }
                                                    });
                                                }
                                            >{tr(loc, "activity.confirm_delete")}</button>
                                            <button
                                                type="button"
                                                class="pc-btn pc-btn-sm"
                                                on:click=move |_| confirm_delete.set(false)
                                            >{tr(loc, "activity.cancel")}</button>
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <button
                                            type="button"
                                            class="pc-btn pc-btn-sm pc-btn-danger"
                                            on:click=move |_| confirm_delete.set(true)
                                        >{tr(loc, "calendar.delete")}</button>
                                    }.into_any()
                                }}
                            </div>
                        </div>

                        {(!qf_warnings.is_empty()).then(|| view! {
                            <div class="pc-alert pc-alert-warn" style="margin-bottom: 0;">
                                {qf_warnings.join(" · ")}
                            </div>
                        })}

                        // Complete In-App KPI Grid
                        <div class="pc-grid pc-grid-6">
                            {ride.np_watts.map(|w| view! {
                                <div class="pc-inset">
                                    <div class="pc-kpi-label">{tr(loc, "activity.kpi_np_avg")}</div>
                                    <div style="font-size: 1.15rem; font-weight: 700;">
                                        {format!(
                                            "{} W / {}",
                                            js_round(w) as i64,
                                            ride.avg_power.map_or_else(|| "--".to_owned(), |a| format!("{} W", js_round(a) as i64))
                                        )}
                                    </div>
                                </div>
                            })}
                            {ride.avg_pace_s_per_km.map(|p| view! {
                                <div class="pc-inset">
                                    <div class="pc-kpi-label">{tr(loc, "activity.kpi_pace_gap")}</div>
                                    <div style="font-size: 1.15rem; font-weight: 700;">
                                        {format!(
                                            "{}{}",
                                            format_pace_per_km(p),
                                            ride.gap_s_per_km.map_or_else(String::new, |g| format!(" ({})", format_pace_per_km(g)))
                                        )}
                                    </div>
                                </div>
                            })}
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_tss_if")}</div>
                                <div style="font-size: 1.15rem; font-weight: 700;">
                                    {format!(
                                        "{}{}",
                                        js_round(ride.tss) as i64,
                                        ride.intensity_factor.map_or_else(String::new, |v| format!(" · IF {v:.2}"))
                                    )}
                                </div>
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_hr")}</div>
                                <div style="font-size: 1.15rem; font-weight: 700;">
                                    {format!(
                                        "{} / {}",
                                        ride.avg_hr.map_or_else(|| "--".to_owned(), |h| format!("{} bpm", js_round(h) as i64)),
                                        ride.max_hr.map_or_else(|| "--".to_owned(), |m| format!("{}", js_round(m) as i64))
                                    )}
                                </div>
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_work_dist")}</div>
                                <div style="font-size: 1.15rem; font-weight: 700;">
                                    {ride.distance_m
                                        .filter(|d| *d > 0.0)
                                        .map(|d| format!("{:.2} km", d / 1000.0))
                                        .unwrap_or_else(|| format!("{} kJ", js_round(ride.work_kj) as i64))}
                                </div>
                                {ride.elevation_gain_m.map(|e| view! {
                                    <div class="pc-muted" style="font-size: 0.74rem;">{format!("+{e:.0} m {}", tr(loc, "chart.elev"))}</div>
                                })}
                            </div>
                            <div class="pc-inset">
                                <div class="pc-kpi-label">{tr(loc, "activity.kpi_eff_comp")}</div>
                                <div style="font-size: 1.15rem; font-weight: 700;">
                                    {ride.compliance_pct
                                        .map(|c| format!("{}% {}", js_round(c) as i64, tr(loc, "activity.target_pct")))
                                        .or_else(|| ride.efficiency_factor.map(|ef| format!("EF {ef:.2}")))
                                        .unwrap_or_else(|| "--".to_owned())}
                                </div>
                                {ride.pw_hr_decoupling.or(ride.pa_hr_decoupling).map(|dec| view! {
                                    <div class="pc-muted" style="font-size: 0.74rem;">{format!("{} {dec:.1}%", tr(loc, "activity.drift"))}</div>
                                })}
                            </div>
                        </div>

                        // Interactive Timeseries Chart with Resolution Switcher (only when raw FIT exists)
                        {ride.has_fit_file().then(|| {
                            let bucket_opts = if ride.duration_s < 30 {
                                [1_u32, 5, 15, 30]
                            } else {
                                [5_u32, 15, 30, 60]
                            };
                            view! {
                                <div>
                                    <div class="pc-between" style="margin-bottom: 0.35rem;">
                                        <strong style="font-size: 0.88rem;">{tr(loc, "activity.telemetry_scrub")}</strong>
                                        <div class="pc-row">
                                            {bucket_opts.into_iter().map(|b| view! {
                                                <button
                                                    type="button"
                                                    class=move || if bucket_s.get() == b { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                                    on:click=move |_| bucket_s.set(b)
                                                >{format!("{b}s")}</button>
                                            }).collect_view()}
                                        </div>
                                    </div>
                                    <RideTimeseriesChart
                                        points=ts_sig
                                        on_hover_point=Some(Callback::new(move |pos| hover_map_pos.set(pos)))
                                        locale=loc_sig
                                    />
                                    <Show when=move || has_map_points.get()>
                                        <MapLibreMap
                                            points=map_points_sig
                                            hover_pos=hover_map_pos
                                            locale=loc_sig
                                            height=300.0
                                        />
                                    </Show>
                                </div>
                            }
                        })}

                        // Power Zones & HR Zones Breakdown
                        <div class="pc-grid pc-grid-2">
                            <ZoneBarsCard title=tr(loc, "activity.power_zones") bars=power_bars />
                            <ZoneBarsCard title=tr(loc, "activity.hr_zones") bars=hr_bars />
                        </div>

                        // Peak Power Matrix
                        {(!det.peaks.is_empty()).then(|| view! {
                            <div class="pc-card pc-stack">
                                <h3 class="pc-h2" style="margin: 0;">{tr(loc, "activity.peak_power")}</h3>
                                <div class="pc-grid pc-grid-6">
                                    {det.peaks.into_iter().map(|pk| view! {
                                        <div class="pc-inset">
                                            <div class="pc-kpi-label">{format_mmp_duration(pk.duration_s)}</div>
                                            <div style="font-weight: 700; font-size: 1.05rem;">{format!("{} W", js_round(pk.watts) as i64)}</div>
                                            {pk.w_per_kg.map(|wk| view! {
                                                <div class="pc-muted" style="font-size: 0.75rem;">{format!("{wk:.2} W/kg")}</div>
                                            })}
                                        </div>
                                    }).collect_view()}
                                </div>
                            </div>
                        })}

                        // Structured Cycling Intervals Table
                        {(!det.intervals.is_empty()).then(|| view! {
                            <div class="pc-card pc-stack">
                                <h3 class="pc-h2" style="margin: 0;">{tr(loc, "activity.intervals")}</h3>
                                <table class="pc-table">
                                    <thead>
                                        <tr>
                                            <th>{tr(loc, "activity.interval_col")}</th>
                                            <th>{tr(loc, "common.duration")}</th>
                                            <th>{tr(loc, "common.target")}</th>
                                            <th>{tr(loc, "common.actual")}</th>
                                            <th>{tr(loc, "activity.hr_drift_col")}</th>
                                            <th>{tr(loc, "common.status")}</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {det.intervals.into_iter().map(|iv| {
                                            let dur = iv.actual_duration_s.or(iv.planned_duration_s).unwrap_or(0);
                                            let compliance_cls = match iv.pct_of_target {
                                                Some(p) if (90.0..=110.0).contains(&p) => "pc-pill pc-pill-green",
                                                Some(p) if p < 90.0 => "pc-pill pc-pill-amber",
                                                _ => "pc-pill",
                                            };
                                            let st_txt = tr_status(loc, &iv.status).to_owned();
                                            view! {
                                                <tr>
                                                    <td><strong>{iv.label}</strong></td>
                                                    <td>{format_duration_clock(dur)}</td>
                                                    <td>{iv.target_watts.map_or_else(|| "--".to_owned(), |w| format!("{w:.0} W"))}</td>
                                                    <td>{iv.actual_avg_watts.map_or_else(|| "--".to_owned(), |w| format!("{w:.0} W"))}</td>
                                                    <td>{format!(
                                                        "{}{}",
                                                        iv.avg_hr.map_or_else(|| "--".to_owned(), |h| format!("{h:.0} bpm")),
                                                        iv.hr_drift_bpm.map_or_else(String::new, |d| format!(" ({d:+.0})"))
                                                    )}</td>
                                                    <td>
                                                        <span class=compliance_cls>
                                                            {iv.pct_of_target.map_or(st_txt.clone(), |p| format!("{p:.0}% ({st_txt})"))}
                                                        </span>
                                                    </td>
                                                </tr>
                                            }
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            </div>
                        })}

                        // Laps / Splits Table
                        {(!det.laps.is_empty()).then(|| view! {
                            <div class="pc-card pc-stack">
                                <h3 class="pc-h2" style="margin: 0;">{tr(loc, "activity.laps")}</h3>
                                <table class="pc-table">
                                    <thead>
                                        <tr>
                                            <th>"#"</th>
                                            <th>{tr(loc, "common.duration")}</th>
                                            <th>{tr(loc, "common.distance")}</th>
                                            <th>{tr(loc, "activity.pace_power_col")}</th>
                                            <th>"GAP"</th>
                                            <th>{tr(loc, "activity.avg_max_hr_col")}</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {det.laps.into_iter().map(|lap| view! {
                                            <tr>
                                                <td>{lap.lap_index + 1}</td>
                                                <td>{format_duration_clock(lap.duration_s)}</td>
                                                <td>{lap.distance_m.map_or_else(|| "--".to_owned(), |d| format!("{:.2} km", d / 1000.0))}</td>
                                                <td>{lap.avg_power
                                                    .map(|w| format!("{w:.0} W"))
                                                    .or_else(|| lap.avg_pace_s_per_km.map(format_pace_per_km))
                                                    .unwrap_or_else(|| "--".to_owned())}</td>
                                                <td>{lap.gap_s_per_km.map_or_else(|| "--".to_owned(), format_pace_per_km)}</td>
                                                <td>{format!(
                                                    "{} / {}",
                                                    lap.avg_hr.map_or_else(|| "--".to_owned(), |h| format!("{h:.0}")),
                                                    lap.max_hr.map_or_else(|| "--".to_owned(), |m| format!("{m:.0}"))
                                                )}</td>
                                            </tr>
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            </div>
                        })}

                        // Perceived Effort (RPE) — instant 1-click save
                        <div class="pc-card pc-stack">
                            <div class="pc-between">
                                <strong style="font-size: 0.92rem;">{tr(loc, "activity.rpe_title")}</strong>
                                <div class="pc-row">
                                    {move || rpe_edit.get().map(|n| view! {
                                        <span class="pc-pill">
                                            {format!("{n}/10 · {}", rpe_descriptor(n, locale.get()))}
                                        </span>
                                    })}
                                    {move || rpe_saved.get().then(|| view! {
                                        <span class="pc-pill pc-pill-green">{tr(locale.get(), "activity.done")}</span>
                                    })}
                                </div>
                            </div>
                            <div class="pc-row">
                                {(1_u8..=10).map(|n| {
                                    let u = uuid_patch.clone();
                                    view! {
                                        <button
                                            type="button"
                                            class=move || if rpe_edit.get() == Some(n) { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                            disabled=move || saving.get()
                                            on:click=move |_| {
                                                let u = u.clone();
                                                rpe_edit.set(Some(n));
                                                rpe_saved.set(false);
                                                saving.set(true);
                                                error_msg.set(None);
                                                spawn_local(async move {
                                                    let payload = PatchRidePayload {
                                                        rpe: Some(n),
                                                        feel: None,
                                                        notes: None,
                                                        upload_strava: false,
                                                    };
                                                    match patch_ride(&u, &payload).await {
                                                        Ok(updated) => {
                                                            if ride_uuid.try_get_untracked().as_deref()
                                                                != Some(u.as_str())
                                                            {
                                                                return;
                                                            }
                                                            if saving.try_set(false).is_some() {
                                                                return;
                                                            }
                                                            let _ = rpe_saved.try_set(true);
                                                            let _ = detail.try_update(|d| {
                                                                if let Some(det) = d {
                                                                    det.ride = updated;
                                                                }
                                                            });
                                                            if let Some(cb) = on_changed {
                                                                cb.run(());
                                                            }
                                                        }
                                                        Err(e) => {
                                                            if ride_uuid.try_get_untracked().as_deref()
                                                                == Some(u.as_str())
                                                            {
                                                                let _ = saving.try_set(false);
                                                                let _ = error_msg.try_set(Some(e));
                                                            }
                                                        }
                                                    }
                                                });
                                            }
                                        >{n}</button>
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

/// Dismissible modal displaying a completed activity's full review in-app.
#[component]
pub fn ActivityDetailModal(
    #[prop(into)] ride_uuid: Signal<String>,
    locale: RwSignal<Locale>,
    on_close: Callback<()>,
    #[prop(optional)] on_changed: Option<Callback<()>>,
    #[prop(optional)] on_deleted: Option<Callback<String>>,
    #[prop(optional)] on_navigate: Option<Callback<AppRoute>>,
) -> impl IntoView {
    let esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            on_close.run(());
        }
    });
    on_cleanup(move || esc.remove());

    view! {
        <div
            class="pc-modal-backdrop"
            on:click=move |_| on_close.run(())
        >
            <div class="pc-modal pc-modal-lg" on:click=move |ev| ev.stop_propagation()>
                <div class="pc-between pc-sec">
                    <span class="pc-kpi-label">{move || tr(locale.get(), "activity.review_title")}</span>
                    <button type="button" class="pc-btn pc-btn-sm" aria-label=move || tr(locale.get(), "common.close") on:click=move |_| on_close.run(())>"×"</button>
                </div>
                <ActivityDetailPanel
                    ride_uuid=ride_uuid
                    locale=locale
                    on_changed=on_changed.unwrap_or_else(|| Callback::new(|_| {}))
                    on_deleted=Callback::new(move |_| {
                        if let Some(cb) = on_deleted {
                            cb.run(ride_uuid.get_untracked());
                        }
                        if let Some(cb) = on_changed {
                            cb.run(());
                        }
                        on_close.run(());
                    })
                    on_navigate=Callback::new(move |r| {
                        on_close.run(());
                        if let Some(nav) = on_navigate {
                            nav.run(r);
                        }
                    })
                />
            </div>
        </div>
    }
}
