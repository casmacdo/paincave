//! Interactive pure-Rust SVG charts (PMC, MMP, Weekly Bars, Ride Timeseries) with hover crosshairs & drag-range stats.

use leptos::prelude::*;
use paincave_core::physiology::js_round;
use wasm_bindgen::JsCast;

use crate::api::{BiometricsDayRow, DailyPmcRow, MmpRow, RideTimeseriesPoint, WeeklyRollupRow};
use crate::chart_math::{
    MmpInputPoint, PmcInputPoint, build_mmp_svg_path, build_pmc_svg, compute_mmp_range_stats,
    compute_pmc_range_stats, compute_timeseries_range_stats, find_nearest_x_index,
    format_mmp_duration, tsb_form_label,
};
use crate::i18n::{Locale, tr};
use crate::state_helpers::format_duration_clock;

/// Convert a browser mouse event on an `<svg>` into horizontal `viewBox` coordinates (`0..=viewbox_w`).
pub fn svg_pointer_x(ev: &web_sys::MouseEvent, viewbox_w: f64) -> Option<f64> {
    let target = ev.current_target()?;
    let el = target.dyn_ref::<web_sys::Element>()?;
    let rect = el.get_bounding_client_rect();
    let w = rect.width();
    if w <= 0.0 {
        return None;
    }
    let rel = ((f64::from(ev.client_x()) - rect.left()) / w).clamp(0.0, 1.0);
    Some(rel * viewbox_w)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WeeklyMetric {
    Tss,
    Hours,
    WorkKj,
}

#[component]
pub fn HrvChart(
    #[prop(into)] points: Signal<Vec<BiometricsDayRow>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let hover_idx = RwSignal::new(Option::<usize>::None);
    view! {
        {move || {
            let loc = locale.get();
            let mut hrv: Vec<(String, f64, Option<String>)> = points
                .get()
                .into_iter()
                .filter_map(|row| {
                    row.hrv_rmssd_ms
                        .map(|value| (row.day, value, row.source))
                })
                .collect();
            hrv.sort_by(|a, b| a.0.cmp(&b.0));
            if hrv.is_empty() {
                return view! {
                    <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_hrv")}</p>
                }.into_any();
            }

            let values: Vec<f64> = hrv.iter().map(|(_, value, _)| *value).collect();
            let raw_min = values.iter().copied().fold(f64::INFINITY, f64::min);
            let raw_max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let min_val = (((raw_min - 5.0) / 5.0).floor() * 5.0).max(0.0);
            let max_val = (((raw_max + 5.0) / 5.0).ceil() * 5.0).max(min_val + 10.0);
            let span = max_val - min_val;
            let count = hrv.len();
            let coords: Vec<(String, f64, f64, f64, Option<String>)> = hrv
                .iter()
                .enumerate()
                .map(|(index, (day, value, source))| {
                    let x = if count == 1 {
                        392.0
                    } else {
                        36.0 + (index as f64 / (count - 1) as f64) * 712.0
                    };
                    let y = 14.0 + ((max_val - value) / span) * 176.0;
                    (day.clone(), x, y, *value, source.clone())
                })
                .collect();
            let path = coords
                .iter()
                .enumerate()
                .map(|(index, (_, x, y, _, _))| {
                    format!("{} {:.1} {:.1}", if index == 0 { "M" } else { "L" }, x, y)
                })
                .collect::<Vec<_>>()
                .join(" ");
            let first_day = coords.first().map(|point| point.0.clone()).unwrap_or_default();
            let mid_day = coords
                .get(coords.len() / 2)
                .map(|point| point.0.clone())
                .unwrap_or_default();
            let last_day = coords.last().map(|point| point.0.clone()).unwrap_or_default();
            let latest = coords.last().map(|point| point.3).unwrap_or_default();
            let xs: Vec<f64> = coords.iter().map(|point| point.1).collect();
            let xs_move = xs.clone();
            let active_hover = hover_idx
                .get()
                .and_then(|index| coords.get(index).cloned());

            view! {
                <>
                    <div class="pc-between" style="margin-bottom: 0.35rem; font-size: 0.78rem;">
                        <div class="pc-row">
                            <span class="pc-pill pc-pill-green">{tr(loc, "chart.hrv_source_polar")}</span>
                            <span class="pc-pill pc-pill-blue">{tr(loc, "chart.hrv_source_other")}</span>
                        </div>
                        <strong>{format!("{latest:.0} ms")}</strong>
                    </div>
                    <svg
                        viewBox="0 0 760 210"
                        class="pc-svg-responsive"
                        role="img"
                        aria-label=move || tr(locale.get(), "aria.hrv_chart")
                        on:mousemove=move |ev| {
                            if let Some(px) = svg_pointer_x(&ev, 760.0) {
                                hover_idx.set(find_nearest_x_index(&xs_move, px));
                            }
                        }
                        on:mouseleave=move |_| hover_idx.set(None)
                    >
                        <text x="38" y="10" fill="var(--pc-chart-axis)" font-size="10">{tr(loc, "chart.hrv_axis")}</text>
                        <line x1="36" y1="14" x2="748" y2="14" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="102" x2="748" y2="102" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="190" x2="748" y2="190" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <line x1="36" y1="14" x2="36" y2="190" stroke="var(--pc-chart-grid)" stroke-width="1" />
                        <text x="38" y="27" fill="var(--pc-chart-axis)" font-size="9">{format!("{max_val:.0}")}</text>
                        <text x="38" y="188" fill="var(--pc-chart-axis)" font-size="9">{format!("{min_val:.0}")}</text>
                        <text x="38" y="208" fill="var(--pc-chart-axis)" font-size="11">{first_day}</text>
                        <text x="392" y="208" fill="var(--pc-chart-axis)" font-size="11" text-anchor="middle">{mid_day}</text>
                        <text x="748" y="208" fill="var(--pc-chart-axis)" font-size="11" text-anchor="end">{last_day}</text>
                        <path d=path fill="none" stroke="var(--pc-accent)" stroke-width="2.4" />
                        {coords.into_iter().map(|(day, x, y, value, source)| {
                            let fill = if source.as_deref() == Some("polar_h10") {
                                "#387556"
                            } else {
                                "#2c6478"
                            };
                            view! {
                                <circle
                                    cx=x
                                    cy=y
                                    r="4"
                                    fill=fill
                                    stroke="var(--pc-bg)"
                                    stroke-width="1.5"
                                >
                                    <title>{format!("{day}: {value:.0} ms")}</title>
                                </circle>
                            }
                        }).collect_view()}
                    </svg>
                    <div class="pc-hover-bar">
                        {match active_hover {
                            Some((day, _x, _y, value, source)) => view! {
                                <div class="pc-row">
                                    <strong>{day}</strong>
                                    <span class="pc-pill pc-pill-green">{format!("{value:.0} ms")}</span>
                                    <span class="pc-muted">{if source.as_deref() == Some("polar_h10") { tr(loc, "chart.hrv_source_polar") } else { tr(loc, "chart.hrv_source_other") }}</span>
                                </div>
                            }.into_any(),
                            None => view! {
                                <span class="pc-muted">{tr(loc, "chart.hrv_hover_hint")}</span>
                            }.into_any(),
                        }}
                    </div>
                </>
            }.into_any()
        }}
    }
}

#[component]
pub fn PmcChart(
    #[prop(into)] points: Signal<Vec<DailyPmcRow>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let show_ctl = RwSignal::new(true);
    let show_atl = RwSignal::new(true);
    let show_tsb = RwSignal::new(true);
    let hover_idx = RwSignal::new(Option::<usize>::None);
    let pinned_idx = RwSignal::new(Option::<usize>::None);
    let drag_start = RwSignal::new(Option::<usize>::None);
    let drag_cur = RwSignal::new(Option::<usize>::None);
    let range_sel = RwSignal::new(Option::<(usize, usize)>::None);

    let inputs_memo = Memo::new(move |_| {
        points
            .get()
            .into_iter()
            .map(|r| PmcInputPoint {
                day: r.day,
                total_tss: r.total_tss,
                ctl: r.ctl,
                atl: r.atl,
                tsb: r.tsb,
            })
            .collect::<Vec<_>>()
    });
    let geom = Memo::new(move |_| build_pmc_svg(&inputs_memo.get()));

    let active_idx = Signal::derive(move || hover_idx.get().or_else(|| pinned_idx.get()));
    let active_range = Signal::derive(move || {
        drag_start
            .get()
            .zip(drag_cur.get())
            .map(|(a, b)| (a.min(b), a.max(b)))
            .filter(|(a, b)| a != b)
            .or_else(|| range_sel.get())
    });

    Effect::new(move |_| {
        points.track();
        hover_idx.set(None);
        pinned_idx.set(None);
        drag_start.set(None);
        drag_cur.set(None);
        range_sel.set(None);
    });

    view! {
        <div
            class="pc-chart-wrap"
            tabindex="0"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    hover_idx.set(None);
                    pinned_idx.set(None);
                    drag_start.set(None);
                    drag_cur.set(None);
                    range_sel.set(None);
                }
            }
        >
            {move || {
                let pts = points.get();
                let inputs = inputs_memo.get();
                let loc = locale.get();
                if pts.is_empty() {
                    return view! {
                        <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_pmc")}</p>
                    }.into_any();
                }
                let g = geom.get();
                let xs: Vec<f64> = g.coords.iter().map(|c| c.0).collect();
                let xs_down = xs.clone();
                let xs_move = xs.clone();
                let xs_up = xs;

                let y_of = |v: f64| -> f64 { 14.0 + ((g.max_val - v) / g.span) * 176.0 };
                let mid_val = g.max_val - g.span * 0.5;
                let first_day = pts.first().map(|p| p.day.clone()).unwrap_or_default();
                let mid_day = pts.get(pts.len() / 2).map(|p| p.day.clone()).unwrap_or_default();
                let last_day = pts.last().map(|p| p.day.clone()).unwrap_or_default();

                let valid_range = active_range
                    .get()
                    .filter(|&(a, b)| a < b && b < pts.len() && b < g.coords.len());
                let range_stats = valid_range
                    .and_then(|(lo, hi)| compute_pmc_range_stats(&inputs, lo, hi));
                let range_rect = valid_range.and_then(|(lo, hi)| {
                    let x0 = g.coords.get(lo)?.0;
                    let x1 = g.coords.get(hi)?.0;
                    Some((x0.min(x1), (x1 - x0).abs().max(2.0)))
                });

                let sel_idx = if valid_range.is_none() {
                    active_idx.get().filter(|&i| i < pts.len() && i < g.coords.len())
                } else {
                    None
                };
                let sel_pt = sel_idx.and_then(|i| pts.get(i).cloned());
                let sel_x = sel_idx.and_then(|i| g.coords.get(i).map(|c| c.0));

                view! {
                    <>
                        <div class="pc-between" style="margin-bottom: 0.35rem; font-size: 0.78rem; flex-wrap: wrap; gap: 0.35rem;">
                            <div class="pc-row">
                                <button
                                    type="button"
                                    class=move || if show_ctl.get() { "pc-pill pc-pill-blue" } else { "pc-pill" }
                                    style="cursor: pointer;"
                                    on:click=move |_| show_ctl.update(|v| *v = !*v)
                                >{tr(loc, "chart.ctl_legend")}</button>
                                <button
                                    type="button"
                                    class=move || if show_atl.get() { "pc-pill pc-pill-amber" } else { "pc-pill" }
                                    style="cursor: pointer;"
                                    on:click=move |_| show_atl.update(|v| *v = !*v)
                                >{tr(loc, "chart.atl_legend")}</button>
                                <button
                                    type="button"
                                    class=move || if show_tsb.get() { "pc-pill pc-pill-green" } else { "pc-pill" }
                                    style="cursor: pointer;"
                                    on:click=move |_| show_tsb.update(|v| *v = !*v)
                                >{tr(loc, "chart.tsb_legend")}</button>
                            </div>
                            <span class="pc-muted" style="font-size: 0.74rem;">
                                {tr(loc, "chart.range_hint")}
                            </span>
                        </div>

                        <svg
                            viewBox="0 0 760 210"
                            class="pc-svg-responsive"
                            role="img"
                            aria-label=move || tr(locale.get(), "aria.pmc_chart")
                            style="cursor: crosshair; user-select: none; -webkit-user-select: none;"
                            on:mousedown=move |ev| {
                                if ev.button() == 0 && let Some(px) = svg_pointer_x(&ev, 760.0) {
                                    let idx = find_nearest_x_index(&xs_down, px);
                                    drag_start.set(idx);
                                    drag_cur.set(idx);
                                }
                            }
                            on:mousemove=move |ev| {
                                if let Some(px) = svg_pointer_x(&ev, 760.0) {
                                    let idx = find_nearest_x_index(&xs_move, px);
                                    hover_idx.set(idx);
                                    if drag_start.get_untracked().is_some() {
                                        drag_cur.set(idx);
                                    }
                                }
                            }
                            on:mouseup=move |ev| {
                                if let Some(a) = drag_start.get_untracked() {
                                    let b = svg_pointer_x(&ev, 760.0)
                                        .and_then(|px| find_nearest_x_index(&xs_up, px))
                                        .or_else(|| drag_cur.get_untracked())
                                        .unwrap_or(a);
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    } else {
                                        range_sel.set(None);
                                        pinned_idx.update(|cur| {
                                            *cur = if *cur == Some(a) { None } else { Some(a) };
                                        });
                                    }
                                }
                            }
                            on:mouseleave=move |_| {
                                hover_idx.set(None);
                                if let (Some(a), Some(b)) = (drag_start.get_untracked(), drag_cur.get_untracked()) {
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    }
                                }
                            }
                        >
                            // Gridlines & axis labels
                            <line x1="36" y1="14" x2="748" y2="14" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="36" y1="102" x2="748" y2="102" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line
                                x1="36"
                                y1=format!("{:.1}", g.zero_y)
                                x2="748"
                                y2=format!("{:.1}", g.zero_y)
                                stroke="var(--pc-chart-zero)"
                                stroke-width="1"
                                stroke-dasharray="3 3"
                            />
                            <text x="4" y="18" font-size="10" fill="var(--pc-chart-axis)">{format!("{:.0}", g.max_val)}</text>
                            <text x="4" y="106" font-size="10" fill="var(--pc-chart-axis)">{format!("{mid_val:.0}")}</text>
                            <text x="36" y="205" font-size="10" fill="var(--pc-chart-axis)">{first_day}</text>
                            <text x="372" y="205" font-size="10" fill="var(--pc-chart-axis)">{mid_day}</text>
                            <text x="688" y="205" font-size="10" fill="var(--pc-chart-axis)">{last_day}</text>

                            {range_rect.map(|(rx, rw)| view! {
                                <>
                                    <rect
                                        x=format!("{rx:.1}")
                                        y="14"
                                        width=format!("{rw:.1}")
                                        height="176"
                                        fill="rgba(45, 106, 79, 0.14)"
                                        stroke="rgba(45, 106, 79, 0.45)"
                                        stroke-width="1"
                                    />
                                    <line x1=format!("{rx:.1}") y1="14" x2=format!("{rx:.1}") y2="190" stroke="var(--pc-accent)" stroke-width="1.5" />
                                    <line x1=format!("{:.1}", rx + rw) y1="14" x2=format!("{:.1}", rx + rw) y2="190" stroke="var(--pc-accent)" stroke-width="1.5" />
                                </>
                            })}

                            {show_tsb.get().then(|| view! {
                                <path d=g.tsb_path fill="none" stroke="#387556" stroke-width="1.8" />
                            })}
                            {show_atl.get().then(|| view! {
                                <path d=g.atl_path fill="none" stroke="#8f5f14" stroke-width="2" />
                            })}
                            {show_ctl.get().then(|| view! {
                                <path d=g.ctl_path fill="none" stroke="#2c6478" stroke-width="2.6" />
                            })}

                            {sel_x.zip(sel_pt.clone()).map(|(cx, p)| view! {
                                <>
                                    <line
                                        x1=format!("{cx:.1}")
                                        y1="14"
                                        x2=format!("{cx:.1}")
                                        y2="190"
                                        stroke="var(--pc-chart-cursor)"
                                        stroke-width="1.4"
                                        stroke-dasharray="3 2"
                                    />
                                    {show_ctl.get().then(|| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_of(p.ctl)) r="4.5" fill="#2c6478" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.8" />
                                    })}
                                    {show_atl.get().then(|| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_of(p.atl)) r="4.5" fill="#8f5f14" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.8" />
                                    })}
                                    {show_tsb.get().then(|| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_of(p.tsb)) r="4.5" fill="#387556" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.8" />
                                    })}
                                </>
                            })}
                        </svg>

                        <div class="pc-hover-bar">
                            {if let Some(st) = range_stats {
                                view! {
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <span class="pc-pill pc-pill-green">
                                            {format!("{} → {} ({} {})", st.start_day, st.end_day, st.days, tr(loc, "trends.day_suffix"))}
                                        </span>
                                        <span class="pc-pill">{format!("Total {:.0} TSS ({:.1}/{})", st.total_tss, st.avg_tss, tr(loc, "trends.day_suffix"))}</span>
                                        <span>{format!("CTL {:.1} → {:.1} ({:+.1})", st.start_ctl, st.end_ctl, st.delta_ctl)}</span>
                                        <span class="pc-muted">{format!("{} {:+.1}/{}", tr(loc, "chart.ramp"), st.ramp_per_wk, tr(loc, "chart.week_short"))}</span>
                                        <span class="pc-muted">{format!("ATL {:.1} (max {:.1})", st.avg_atl, st.max_atl)}</span>
                                        <span class="pc-muted">{format!("TSB {:.1}..{:.1}", st.min_tsb, st.max_tsb)}</span>
                                    </div>
                                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| range_sel.set(None)>{tr(loc, "common.clear")}</button>
                                }.into_any()
                            } else {
                                match sel_pt {
                                    Some(p) => {
                                        let (form_lbl, form_cls) = tsb_form_label(p.tsb, loc);
                                        view! {
                                            <div class="pc-row">
                                                <strong>{p.day}</strong>
                                                <span class="pc-pill">{format!("TSS {:.0}", p.total_tss)}</span>
                                                <span>{format!("CTL {:.1}", p.ctl)}</span>
                                                <span>{format!("ATL {:.1}", p.atl)}</span>
                                                <span>{format!("TSB {:+.1}", p.tsb)}</span>
                                                <span class=form_cls>{form_lbl}</span>
                                                <span class="pc-muted">{format!("{} {:+.1}", tr(loc, "chart.ramp"), p.ramp_rate_7d)}</span>
                                            </div>
                                            {pinned_idx.get().map(|_| view! {
                                                <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_idx.set(None)>{tr(loc, "chart.unpin")}</button>
                                            })}
                                        }.into_any()
                                    }
                                    None => {
                                        let latest = pts.last().cloned();
                                        view! {
                                            <span class="pc-muted">
                                                {latest.map_or_else(
                                                    || tr(loc, "chart.range_hint").to_owned(),
                                                    |l| format!("{} ({}) · CTL {:.1} · ATL {:.1} · TSB {:+.1}", tr(loc, "chart.latest"), l.day, l.ctl, l.atl, l.tsb)
                                                )}
                                            </span>
                                        }.into_any()
                                    }
                                }
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

#[component]
pub fn MmpChart(
    #[prop(into)] mmp_42d: Signal<Vec<MmpRow>>,
    #[prop(into)] mmp_90d: Signal<Vec<MmpRow>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let hover_idx = RwSignal::new(Option::<usize>::None);
    let pinned_idx = RwSignal::new(Option::<usize>::None);
    let drag_start = RwSignal::new(Option::<usize>::None);
    let drag_cur = RwSignal::new(Option::<usize>::None);
    let range_sel = RwSignal::new(Option::<(usize, usize)>::None);

    let active_idx = Signal::derive(move || hover_idx.get().or_else(|| pinned_idx.get()));
    let active_range = Signal::derive(move || {
        drag_start
            .get()
            .zip(drag_cur.get())
            .map(|(a, b)| (a.min(b), a.max(b)))
            .filter(|(a, b)| a != b)
            .or_else(|| range_sel.get())
    });

    Effect::new(move |_| {
        mmp_42d.track();
        mmp_90d.track();
        hover_idx.set(None);
        pinned_idx.set(None);
        drag_start.set(None);
        drag_cur.set(None);
        range_sel.set(None);
    });

    view! {
        <div
            class="pc-chart-wrap"
            tabindex="0"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    hover_idx.set(None);
                    pinned_idx.set(None);
                    drag_start.set(None);
                    drag_cur.set(None);
                    range_sel.set(None);
                }
            }
        >
            {move || {
                let p42: Vec<MmpRow> = mmp_42d.get().into_iter().filter(|m| m.watts > 0.0).collect();
                let p90: Vec<MmpRow> = mmp_90d.get().into_iter().filter(|m| m.watts > 0.0).collect();
                let loc = locale.get();
                if p42.is_empty() && p90.is_empty() {
                    return view! {
                        <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_mmp")}</p>
                    }.into_any();
                }
                let max_w = p42
                    .iter()
                    .chain(p90.iter())
                    .map(|m| m.watts)
                    .fold(250.0_f64, f64::max);

                let to_inputs = |rows: &[MmpRow]| -> Vec<MmpInputPoint> {
                    rows.iter()
                        .map(|r| MmpInputPoint {
                            duration_s: r.duration_s,
                            watts: js_round(r.watts) as u16,
                            w_per_kg: r.w_per_kg,
                        })
                        .collect()
                };
                let in_42 = to_inputs(&p42);
                let in_90 = to_inputs(&p90);
                let c42 = build_mmp_svg_path(&in_42, max_w);
                let c90 = build_mmp_svg_path(&in_90, max_w);
                let mut ref_coords: Vec<(f64, u32)> = Vec::new();
                for (x, _, pt) in c42.iter().chain(c90.iter()) {
                    if !ref_coords.iter().any(|(_, d)| *d == pt.duration_s) {
                        ref_coords.push((*x, pt.duration_s));
                    }
                }
                ref_coords.sort_by_key(|(_, d)| *d);
                let xs: Vec<f64> = ref_coords.iter().map(|c| c.0).collect();
                let xs_down = xs.clone();
                let xs_move = xs.clone();
                let xs_up = xs;

                let to_path = |coords: &[(f64, f64, MmpInputPoint)]| -> String {
                    coords
                        .iter()
                        .enumerate()
                        .map(|(i, (x, y, _))| format!("{}{x:.1},{y:.1}", if i == 0 { "M" } else { "L" }))
                        .collect::<Vec<String>>()
                        .join(" ")
                };

                let path_42 = to_path(&c42);
                let path_90 = to_path(&c90);

                let valid_range = active_range.get().filter(|&(a, b)| a < b && b < ref_coords.len());
                let range_stats = valid_range.and_then(|(lo, hi)| {
                    let d0 = ref_coords.get(lo)?.1;
                    let d1 = ref_coords.get(hi)?.1;
                    compute_mmp_range_stats(&in_42, &in_90, d0, d1)
                });
                let range_rect = valid_range.and_then(|(lo, hi)| {
                    let x0 = ref_coords.get(lo)?.0;
                    let x1 = ref_coords.get(hi)?.0;
                    Some((x0.min(x1), (x1 - x0).abs().max(2.0)))
                });

                let sel_idx = if valid_range.is_none() {
                    active_idx.get().filter(|&i| i < ref_coords.len())
                } else {
                    None
                };
                let sel_x = sel_idx.and_then(|i| ref_coords.get(i).map(|c| c.0));
                let sel_dur = sel_idx.and_then(|i| ref_coords.get(i).map(|c| c.1));
                let pt42 = sel_dur.and_then(|d| c42.iter().find(|c| c.2.duration_s == d).cloned());
                let pt90 = sel_dur.and_then(|d| c90.iter().find(|c| c.2.duration_s == d).cloned());

                view! {
                    <>
                        <div class="pc-between" style="margin-bottom: 0.35rem; font-size: 0.78rem;">
                            <div class="pc-row">
                                <span class="pc-pill pc-pill-green">{tr(loc, "chart.mmp_42d")}</span>
                                <span class="pc-pill">{tr(loc, "chart.mmp_90d")}</span>
                            </div>
                            <span class="pc-muted">{format!("{} {} W", tr(loc, "chart.peak"), js_round(max_w) as u32)}</span>
                        </div>
                        <svg
                            viewBox="0 0 560 200"
                            class="pc-svg-responsive"
                            role="img"
                            aria-label=move || tr(locale.get(), "aria.mmp_chart")
                            style="cursor: crosshair; user-select: none; -webkit-user-select: none;"
                            on:mousedown=move |ev| {
                                if ev.button() == 0 && let Some(px) = svg_pointer_x(&ev, 560.0) {
                                    let idx = find_nearest_x_index(&xs_down, px);
                                    drag_start.set(idx);
                                    drag_cur.set(idx);
                                }
                            }
                            on:mousemove=move |ev| {
                                if let Some(px) = svg_pointer_x(&ev, 560.0) {
                                    let idx = find_nearest_x_index(&xs_move, px);
                                    hover_idx.set(idx);
                                    if drag_start.get_untracked().is_some() {
                                        drag_cur.set(idx);
                                    }
                                }
                            }
                            on:mouseup=move |ev| {
                                if let Some(a) = drag_start.get_untracked() {
                                    let b = svg_pointer_x(&ev, 560.0)
                                        .and_then(|px| find_nearest_x_index(&xs_up, px))
                                        .or_else(|| drag_cur.get_untracked())
                                        .unwrap_or(a);
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    } else {
                                        range_sel.set(None);
                                        pinned_idx.update(|cur| {
                                            *cur = if *cur == Some(a) { None } else { Some(a) };
                                        });
                                    }
                                }
                            }
                            on:mouseleave=move |_| {
                                hover_idx.set(None);
                                if let (Some(a), Some(b)) = (drag_start.get_untracked(), drag_cur.get_untracked()) {
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    }
                                }
                            }
                        >
                            <line x1="38" y1="14" x2="544" y2="14" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="38" y1="96" x2="544" y2="96" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="38" y1="178" x2="544" y2="178" stroke="var(--pc-chart-zero)" stroke-width="1" />
                            <text x="4" y="18" font-size="10" fill="var(--pc-chart-axis)">{format!("{}W", js_round(max_w) as u32)}</text>
                            <text x="4" y="100" font-size="10" fill="var(--pc-chart-axis)">{format!("{}W", js_round(max_w * 0.5) as u32)}</text>

                            {range_rect.map(|(rx, rw)| view! {
                                <>
                                    <rect
                                        x=format!("{rx:.1}")
                                        y="14"
                                        width=format!("{rw:.1}")
                                        height="164"
                                        fill="rgba(45, 106, 79, 0.14)"
                                        stroke="rgba(45, 106, 79, 0.45)"
                                        stroke-width="1"
                                    />
                                    <line x1=format!("{rx:.1}") y1="14" x2=format!("{rx:.1}") y2="178" stroke="var(--pc-accent)" stroke-width="1.5" />
                                    <line x1=format!("{:.1}", rx + rw) y1="14" x2=format!("{:.1}", rx + rw) y2="178" stroke="var(--pc-accent)" stroke-width="1.5" />
                                </>
                            })}

                            {(!path_90.is_empty()).then(|| view! {
                                <path d=path_90 fill="none" stroke="#8c8273" stroke-width="1.8" stroke-dasharray="4 3" />
                            })}
                            {(!path_42.is_empty()).then(|| view! {
                                <path d=path_42 fill="none" stroke="var(--pc-accent)" stroke-width="2.6" />
                            })}
                            {c42.iter().map(|(x, y, pt)| {
                                let is_sel = sel_dur == Some(pt.duration_s);
                                view! {
                                    <circle
                                        cx=format!("{x:.1}")
                                        cy=format!("{y:.1}")
                                        r=if is_sel { "5" } else { "2.8" }
                                        fill="var(--pc-accent)"
                                    />
                                }
                            }).collect_view()}
                            {ref_coords.iter().map(|(x, dur)| view! {
                                <text x=format!("{:.1}", x - 8.0) y="194" font-size="9.5" fill="var(--pc-chart-axis)">
                                    {format_mmp_duration(*dur)}
                                </text>
                            }).collect_view()}
                            {sel_x.map(|cx| view! {
                                <line
                                    x1=format!("{cx:.1}")
                                    y1="14"
                                    x2=format!("{cx:.1}")
                                    y2="178"
                                    stroke="var(--pc-chart-cursor)"
                                    stroke-width="1.3"
                                    stroke-dasharray="3 2"
                                />
                            })}
                            {pt90.clone().map(|(x, y, _)| view! {
                                <circle cx=format!("{x:.1}") cy=format!("{y:.1}") r="4.5" fill="#8c8273" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.5" />
                            })}
                        </svg>

                        <div class="pc-hover-bar">
                            {if let Some(st) = range_stats {
                                view! {
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <span class="pc-pill pc-pill-green">
                                            {format!("{} – {}", format_mmp_duration(st.start_dur_s), format_mmp_duration(st.end_dur_s))}
                                        </span>
                                        {st.peak_42_w.zip(st.min_42_w).map(|(hi, lo)| view! {
                                            <span>{format!("{} {}–{} W", tr(loc, "chart.mmp_42_short"), lo, hi)}</span>
                                        })}
                                        {st.peak_90_w.map(|w| view! {
                                            <span class="pc-muted">{format!("{} max {w} W", tr(loc, "chart.mmp_90_short"))}</span>
                                        })}
                                        {st.best_delta_w.map(|d| {
                                            let cls = if d >= 0 { "pc-pill pc-pill-green" } else { "pc-pill pc-pill-amber" };
                                            view! {
                                                <span class=cls>
                                                    {format!("Δ {d:+} W")}
                                                </span>
                                            }
                                        })}
                                    </div>
                                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| range_sel.set(None)>{tr(loc, "common.clear")}</button>
                                }.into_any()
                            } else {
                                match sel_dur {
                                    Some(d) => {
                                        let p42_txt = pt42.as_ref().map_or_else(|| "--".to_owned(), |(_, _, p)| {
                                            p.w_per_kg.map_or_else(|| format!("{} W", p.watts), |wk| format!("{} W ({wk:.2} W/kg)", p.watts))
                                        });
                                        let p90_txt = pt90.as_ref().map_or_else(|| "--".to_owned(), |(_, _, p)| {
                                            p.w_per_kg.map_or_else(|| format!("{} W", p.watts), |wk| format!("{} W ({wk:.2} W/kg)", p.watts))
                                        });
                                        view! {
                                            <div class="pc-row">
                                                <strong>{format_mmp_duration(d)}</strong>
                                                <span class="pc-pill pc-pill-green">{format!("{}: {p42_txt}", tr(loc, "chart.mmp_42_short"))}</span>
                                                <span class="pc-pill">{format!("{}: {p90_txt}", tr(loc, "chart.mmp_90_short"))}</span>
                                            </div>
                                            {pinned_idx.get().map(|_| view! {
                                                <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_idx.set(None)>{tr(loc, "chart.unpin")}</button>
                                            })}
                                        }.into_any()
                                    }
                                    None => view! { <span class="pc-muted">{tr(loc, "chart.range_hint")}</span> }.into_any(),
                                }
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

#[component]
pub fn WeeklyLoadBars(
    #[prop(into)] weeks: Signal<Vec<WeeklyRollupRow>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let metric = RwSignal::new(WeeklyMetric::Tss);
    let hover_week = RwSignal::new(Option::<WeeklyRollupRow>::None);
    let pinned_week = RwSignal::new(Option::<WeeklyRollupRow>::None);
    let active_week = Signal::derive(move || hover_week.get().or_else(|| pinned_week.get()));

    view! {
        <div class="pc-chart-wrap">
            <Show when=move || !weeks.get().is_empty()>
                <div class="pc-row" style="margin-bottom: 0.35rem;">
                    {[WeeklyMetric::Tss, WeeklyMetric::Hours, WeeklyMetric::WorkKj]
                        .into_iter()
                        .map(|kind| {
                            view! {
                                <button
                                    type="button"
                                    class=move || if metric.get() == kind { "pc-btn pc-btn-sm pc-btn-primary" } else { "pc-btn pc-btn-sm" }
                                    on:click=move |_| metric.set(kind)
                                >
                                    {move || match kind {
                                        WeeklyMetric::Tss => "TSS",
                                        WeeklyMetric::Hours => tr(locale.get(), "chart.hours"),
                                        WeeklyMetric::WorkKj => "kJ",
                                    }}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </Show>
            {move || {
                let mut rows = weeks.get();
                let loc = locale.get();
                if rows.is_empty() {
                    return view! {
                        <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_weekly")}</p>
                    }.into_any();
                }
                rows.sort_by(|a, b| a.week_start.cmp(&b.week_start));
                let slice: Vec<WeeklyRollupRow> = rows.into_iter().rev().take(12).rev().collect();
                let m = metric.get();
                let val_of = |w: &WeeklyRollupRow| -> f64 {
                    match m {
                        WeeklyMetric::Tss => w.tss,
                        WeeklyMetric::Hours => w.hours,
                        WeeklyMetric::WorkKj => w.work_kj,
                    }
                };
                let max_val = slice.iter().map(val_of).fold(1.0_f64, f64::max);
                let sel_start = active_week.get().map(|w| w.week_start);

                view! {
                    <>
                        <div class="pc-weekly-bars" on:mouseleave=move |_| hover_week.set(None)>
                            {slice.into_iter().map(|w| {
                                let v = val_of(&w);
                                let pct = ((v / max_val) * 100.0).clamp(4.0, 100.0);
                                let short_lbl: String = w.week_start.chars().skip(5).collect();
                                let label_val = match m {
                                    WeeklyMetric::Tss => format!("{}", js_round(v) as i64),
                                    WeeklyMetric::Hours => format!("{v:.1}h"),
                                    WeeklyMetric::WorkKj => format!("{:.0}", v),
                                };
                                let is_sel = sel_start.as_deref() == Some(&w.week_start);
                                let w_hover = w.clone();
                                let w_click = w.clone();
                                view! {
                                    <div
                                        class="pc-weekly-col"
                                        style="cursor: pointer;"
                                        on:mouseenter=move |_| hover_week.set(Some(w_hover.clone()))
                                        on:click=move |_| {
                                            let next = w_click.clone();
                                            pinned_week.update(|cur| {
                                                *cur = if cur.as_ref().is_some_and(|c| c.week_start == next.week_start) {
                                                    None
                                                } else {
                                                    Some(next)
                                                };
                                            });
                                        }
                                    >
                                        <span class="pc-muted" style="font-size: 0.68rem;">{label_val}</span>
                                        <div
                                            class=if is_sel { "pc-weekly-bar active" } else { "pc-weekly-bar" }
                                            style=format!("height: {pct:.1}%;")
                                        ></div>
                                        <span class="pc-muted" style="font-size: 0.68rem;">{short_lbl}</span>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                        <div class="pc-hover-bar">
                            {match active_week.get() {
                                Some(w) => view! {
                                    <div class="pc-row">
                                        <strong>{format!("{} {}", tr(loc, "chart.week"), w.week_start)}</strong>
                                        <span class="pc-pill">{format!("{} {}", w.rides, tr(loc, "chart.activities"))}</span>
                                        <span class="pc-pill pc-pill-green">{format!("{} TSS", js_round(w.tss) as i64)}</span>
                                        <span>{format!("{:.1} h", w.hours)}</span>
                                        <span class="pc-muted">{format!("{:.0} kJ", w.work_kj)}</span>
                                    </div>
                                    {pinned_week.get().map(|_| view! {
                                        <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_week.set(None)>{tr(loc, "chart.unpin")}</button>
                                    })}
                                }.into_any(),
                                None => view! { <span class="pc-muted">{tr(loc, "chart.hover_hint")}</span> }.into_any(),
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

#[component]
pub fn RideTimeseriesChart(
    #[prop(into)] points: Signal<Vec<RideTimeseriesPoint>>,
    #[prop(default = None)] on_hover_point: Option<Callback<Option<(f64, f64)>>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let show_power = RwSignal::new(true);
    let show_hr = RwSignal::new(true);
    let show_cadence = RwSignal::new(true);
    let show_speed = RwSignal::new(true);
    let hover_idx = RwSignal::new(Option::<usize>::None);
    let pinned_idx = RwSignal::new(Option::<usize>::None);
    let drag_start = RwSignal::new(Option::<usize>::None);
    let drag_cur = RwSignal::new(Option::<usize>::None);
    let range_sel = RwSignal::new(Option::<(usize, usize)>::None);

    let active_idx = Signal::derive(move || hover_idx.get().or_else(|| pinned_idx.get()));
    let active_range = Signal::derive(move || {
        drag_start
            .get()
            .zip(drag_cur.get())
            .map(|(a, b)| (a.min(b), a.max(b)))
            .filter(|(a, b)| a != b)
            .or_else(|| range_sel.get())
    });

    Effect::new(move |_| {
        points.track();
        hover_idx.set(None);
        pinned_idx.set(None);
        drag_start.set(None);
        drag_cur.set(None);
        range_sel.set(None);
    });

    if let Some(cb) = on_hover_point {
        Effect::new(move |_| {
            let pts = points.get();
            let valid_range = active_range.get().filter(|&(a, b)| a < b && b < pts.len());
            let pos = if valid_range.is_none() {
                active_idx.get().and_then(|idx| {
                    let pt = pts.get(idx)?;
                    match (pt.lon_deg, pt.lat_deg) {
                        (Some(lon), Some(lat))
                            if lon.is_finite()
                                && lat.is_finite()
                                && !(lon == 0.0 && lat == 0.0) =>
                        {
                            Some((lon, lat))
                        }
                        _ => None,
                    }
                })
            } else {
                None
            };
            cb.run(pos);
        });
    }

    view! {
        <div
            class="pc-chart-wrap"
            tabindex="0"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    hover_idx.set(None);
                    pinned_idx.set(None);
                    drag_start.set(None);
                    drag_cur.set(None);
                    range_sel.set(None);
                }
            }
        >
            {move || {
                let pts = points.get();
                let loc = locale.get();
                if pts.len() < 2 {
                    return view! {
                        <p class="pc-muted" style="margin: 0.5rem;">{tr(loc, "chart.no_timeseries")}</p>
                    }.into_any();
                }
                let max_t = f64::from(pts.last().map_or(1, |p| p.t_s)).max(1.0);
                let max_w = pts.iter().filter_map(|p| p.watts).fold(200.0_f64, f64::max);
                let min_hr = 60.0_f64;
                let max_hr = pts.iter().filter_map(|p| p.hr_bpm).fold(190.0_f64, f64::max);
                let hr_span = (max_hr - min_hr).max(20.0);
                let max_cad = pts.iter().filter_map(|p| p.cadence_rpm).fold(120.0_f64, f64::max).max(90.0);
                let max_spd = pts.iter().filter_map(|p| p.speed_kph).fold(45.0_f64, f64::max).max(20.0);

                let has_w = pts.iter().any(|p| p.watts.is_some());
                let has_hr = pts.iter().any(|p| p.hr_bpm.is_some());
                let has_cad = pts.iter().any(|p| p.cadence_rpm.is_some());
                let has_spd = pts.iter().any(|p| p.speed_kph.is_some());

                let x_of = |t: u32| -> f64 { 26.0 + (f64::from(t) / max_t) * 714.0 };
                let y_w = |w: f64| -> f64 { 165.0 - (w / max_w) * 145.0 };
                let y_hr = |hr: f64| -> f64 { 165.0 - (((hr - min_hr) / hr_span).clamp(0.0, 1.0)) * 145.0 };
                let y_cad = |c: f64| -> f64 { 165.0 - (c / max_cad) * 145.0 };
                let y_spd = |s: f64| -> f64 { 165.0 - (s / max_spd) * 145.0 };

                let mut w_path = String::new();
                let mut hr_path = String::new();
                let mut cad_path = String::new();
                let mut spd_path = String::new();
                let mut first_w = true;
                let mut first_hr = true;
                let mut first_cad = true;
                let mut first_spd = true;
                let mut xs = Vec::with_capacity(pts.len());

                for p in &pts {
                    let x = x_of(p.t_s);
                    xs.push(x);
                    if let Some(w) = p.watts {
                        w_path.push_str(&format!("{}{x:.1},{:.1} ", if first_w { "M" } else { "L" }, y_w(w)));
                        first_w = false;
                    }
                    if let Some(hr) = p.hr_bpm {
                        hr_path.push_str(&format!("{}{x:.1},{:.1} ", if first_hr { "M" } else { "L" }, y_hr(hr)));
                        first_hr = false;
                    }
                    if let Some(cad) = p.cadence_rpm {
                        cad_path.push_str(&format!("{}{x:.1},{:.1} ", if first_cad { "M" } else { "L" }, y_cad(cad)));
                        first_cad = false;
                    }
                    if let Some(spd) = p.speed_kph {
                        spd_path.push_str(&format!("{}{x:.1},{:.1} ", if first_spd { "M" } else { "L" }, y_spd(spd)));
                        first_spd = false;
                    }
                }

                let xs_down = xs.clone();
                let xs_move = xs.clone();
                let xs_up = xs;

                let valid_range = active_range.get().filter(|&(a, b)| a < b && b < pts.len());
                let range_stats = valid_range
                    .and_then(|(lo, hi)| compute_timeseries_range_stats(&pts, lo, hi));
                let range_rect = valid_range.and_then(|(lo, hi)| {
                    let x0 = x_of(pts.get(lo)?.t_s);
                    let x1 = x_of(pts.get(hi)?.t_s);
                    Some((x0.min(x1), (x1 - x0).abs().max(2.0)))
                });

                let sel_idx = if valid_range.is_none() {
                    active_idx.get().filter(|&i| i < pts.len())
                } else {
                    None
                };
                let sel_pt = sel_idx.and_then(|i| pts.get(i).cloned());
                let sel_x = sel_pt.as_ref().map(|p| x_of(p.t_s));
                let mid_t = (max_t * 0.5).round() as u32;
                let end_t = max_t.round() as u32;

                view! {
                    <>
                        <div class="pc-between" style="margin-bottom: 0.35rem; font-size: 0.78rem; flex-wrap: wrap; gap: 0.35rem;">
                            <div class="pc-row">
                                {has_w.then(|| view! {
                                    <button
                                        type="button"
                                        class=move || if show_power.get() { "pc-pill pc-pill-green" } else { "pc-pill" }
                                        style="cursor: pointer;"
                                        on:click=move |_| show_power.update(|v| *v = !*v)
                                    >{tr(loc, "chart.power_w")}</button>
                                })}
                                {has_hr.then(|| view! {
                                    <button
                                        type="button"
                                        class=move || if show_hr.get() { "pc-pill pc-pill-red" } else { "pc-pill" }
                                        style="cursor: pointer;"
                                        on:click=move |_| show_hr.update(|v| *v = !*v)
                                    >{tr(loc, "chart.hr_bpm")}</button>
                                })}
                                {has_cad.then(|| view! {
                                    <button
                                        type="button"
                                        class=move || if show_cadence.get() { "pc-pill pc-pill-amber" } else { "pc-pill" }
                                        style="cursor: pointer;"
                                        on:click=move |_| show_cadence.update(|v| *v = !*v)
                                    >{tr(loc, "common.cadence")}</button>
                                })}
                                {has_spd.then(|| view! {
                                    <button
                                        type="button"
                                        class=move || if show_speed.get() { "pc-pill pc-pill-blue" } else { "pc-pill" }
                                        style="cursor: pointer;"
                                        on:click=move |_| show_speed.update(|v| *v = !*v)
                                    >{tr(loc, "common.speed")}</button>
                                })}
                            </div>
                            <span class="pc-muted" style="font-size: 0.74rem;">{tr(loc, "chart.range_hint")}</span>
                        </div>
                        <svg
                            viewBox="0 0 760 190"
                            class="pc-svg-responsive"
                            role="img"
                            aria-label=move || tr(locale.get(), "aria.timeseries_chart")
                            style="cursor: crosshair; user-select: none; -webkit-user-select: none;"
                            on:mousedown=move |ev| {
                                if ev.button() == 0 && let Some(px) = svg_pointer_x(&ev, 760.0) {
                                    let idx = find_nearest_x_index(&xs_down, px);
                                    drag_start.set(idx);
                                    drag_cur.set(idx);
                                }
                            }
                            on:mousemove=move |ev| {
                                if let Some(px) = svg_pointer_x(&ev, 760.0) {
                                    let idx = find_nearest_x_index(&xs_move, px);
                                    hover_idx.set(idx);
                                    if drag_start.get_untracked().is_some() {
                                        drag_cur.set(idx);
                                    }
                                }
                            }
                            on:mouseup=move |ev| {
                                if let Some(a) = drag_start.get_untracked() {
                                    let b = svg_pointer_x(&ev, 760.0)
                                        .and_then(|px| find_nearest_x_index(&xs_up, px))
                                        .or_else(|| drag_cur.get_untracked())
                                        .unwrap_or(a);
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    } else {
                                        range_sel.set(None);
                                        pinned_idx.update(|cur| {
                                            *cur = if *cur == Some(a) { None } else { Some(a) };
                                        });
                                    }
                                }
                            }
                            on:mouseleave=move |_| {
                                hover_idx.set(None);
                                if let (Some(a), Some(b)) = (drag_start.get_untracked(), drag_cur.get_untracked()) {
                                    drag_start.set(None);
                                    drag_cur.set(None);
                                    if a != b {
                                        pinned_idx.set(None);
                                        range_sel.set(Some((a.min(b), a.max(b))));
                                    }
                                }
                            }
                        >
                            <line x1="26" y1="20" x2="740" y2="20" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="26" y1="92" x2="740" y2="92" stroke="var(--pc-chart-grid)" stroke-width="1" />
                            <line x1="26" y1="165" x2="740" y2="165" stroke="var(--pc-chart-zero)" stroke-width="1" />
                            {has_w.then(|| view! {
                                <>
                                    <text x="2" y="24" font-size="9.5" fill="var(--pc-chart-axis)">{format!("{:.0}W", max_w)}</text>
                                    <text x="2" y="96" font-size="9.5" fill="var(--pc-chart-axis)">{format!("{:.0}W", max_w * 0.5)}</text>
                                </>
                            })}
                            <text x="26" y="182" font-size="9.5" fill="var(--pc-chart-axis)">"0:00"</text>
                            <text x="368" y="182" font-size="9.5" fill="var(--pc-chart-axis)">{format_duration_clock(mid_t)}</text>
                            <text x="708" y="182" font-size="9.5" fill="var(--pc-chart-axis)">{format_duration_clock(end_t)}</text>

                            {range_rect.map(|(rx, rw)| view! {
                                <>
                                    <rect
                                        x=format!("{rx:.1}")
                                        y="18"
                                        width=format!("{rw:.1}")
                                        height="147"
                                        fill="rgba(45, 106, 79, 0.14)"
                                        stroke="rgba(45, 106, 79, 0.45)"
                                        stroke-width="1"
                                    />
                                    <line x1=format!("{rx:.1}") y1="18" x2=format!("{rx:.1}") y2="165" stroke="var(--pc-accent)" stroke-width="1.5" />
                                    <line x1=format!("{:.1}", rx + rw) y1="18" x2=format!("{:.1}", rx + rw) y2="165" stroke="var(--pc-accent)" stroke-width="1.5" />
                                </>
                            })}

                            {(show_speed.get() && !spd_path.is_empty()).then(|| view! {
                                <path d=spd_path fill="none" stroke="var(--pc-river)" stroke-width="1.6" stroke-opacity="0.8" />
                            })}
                            {(show_cadence.get() && !cad_path.is_empty()).then(|| view! {
                                <path d=cad_path fill="none" stroke="var(--pc-ochre)" stroke-width="1.6" stroke-opacity="0.85" />
                            })}
                            {(show_power.get() && !w_path.is_empty()).then(|| view! {
                                <path d=w_path fill="none" stroke="var(--pc-accent)" stroke-width="2" />
                            })}
                            {(show_hr.get() && !hr_path.is_empty()).then(|| view! {
                                <path d=hr_path fill="none" stroke="var(--pc-rust)" stroke-width="1.8" />
                            })}

                            {sel_x.zip(sel_pt.clone()).map(|(cx, p)| view! {
                                <>
                                    <line
                                        x1=format!("{cx:.1}")
                                        y1="16"
                                        x2=format!("{cx:.1}")
                                        y2="165"
                                        stroke="var(--pc-chart-cursor)"
                                        stroke-width="1.4"
                                        stroke-dasharray="3 2"
                                    />
                                    {show_power.get().then(|| p.watts.map(|w| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_w(w)) r="4.5" fill="var(--pc-accent)" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.6" />
                                    })).flatten()}
                                    {show_hr.get().then(|| p.hr_bpm.map(|hr| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_hr(hr)) r="4.5" fill="var(--pc-rust)" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.6" />
                                    })).flatten()}
                                    {show_cadence.get().then(|| p.cadence_rpm.map(|c| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_cad(c)) r="4" fill="var(--pc-ochre)" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.5" />
                                    })).flatten()}
                                    {show_speed.get().then(|| p.speed_kph.map(|s| view! {
                                        <circle cx=format!("{cx:.1}") cy=format!("{:.1}", y_spd(s)) r="4" fill="var(--pc-river)" stroke="var(--pc-chart-dot-stroke)" stroke-width="1.5" />
                                    })).flatten()}
                                </>
                            })}
                        </svg>
                        <div class="pc-hover-bar">
                            {if let Some(st) = range_stats {
                                view! {
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <span class="pc-pill pc-pill-green">
                                            {format!("{} – {} ({})", format_duration_clock(st.start_s), format_duration_clock(st.end_s), format_duration_clock(st.duration_s))}
                                        </span>
                                        {st.avg_watts.map(|aw| view! {
                                            <span class="pc-pill">
                                                {format!(
                                                    "{} {:.0} W{}{}",
                                                    tr(loc, "chart.avg_short"),
                                                    aw,
                                                    st.np_watts.map_or_else(String::new, |np| format!(" · NP {np:.0} W")),
                                                    st.max_watts.map_or_else(String::new, |mx| format!(" · max {mx:.0} W")),
                                                )}
                                            </span>
                                        })}
                                        {st.work_kj.map(|kj| view! { <span class="pc-muted">{format!("{kj:.0} kJ")}</span> })}
                                        {st.avg_hr.map(|hr| view! {
                                            <span class="pc-pill pc-pill-red">
                                                {format!("{hr:.0}{} bpm", st.max_hr.map_or_else(String::new, |mx| format!(" / {mx:.0}")))}
                                            </span>
                                        })}
                                        {st.avg_cadence.map(|c| view! { <span class="pc-pill pc-pill-amber">{format!("{c:.0} rpm")}</span> })}
                                        {st.avg_speed_kph.map(|s| view! { <span class="pc-pill pc-pill-blue">{format!("{s:.1} km/h")}</span> })}
                                        {st.distance_m.filter(|d| *d > 10.0).map(|d| view! { <span class="pc-muted">{format!("{:.2} km", d / 1000.0)}</span> })}
                                        {st.elevation_gain_m.filter(|e| *e >= 1.0).map(|e| view! { <span class="pc-muted">{format!("+{e:.0} m")}</span> })}
                                        {st.ef.map(|ef| view! { <span class="pc-muted">{format!("EF {ef:.2}")}</span> })}
                                    </div>
                                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| range_sel.set(None)>{tr(loc, "common.clear")}</button>
                                }.into_any()
                            } else {
                                match sel_pt {
                                    Some(p) => view! {
                                        <div class="pc-row">
                                            <strong>{format_duration_clock(p.t_s)}</strong>
                                            {p.watts.map(|w| view! { <span class="pc-pill pc-pill-green">{format!("{:.0} W", w)}</span> })}
                                            {p.hr_bpm.map(|hr| view! { <span class="pc-pill pc-pill-red">{format!("{:.0} bpm", hr)}</span> })}
                                            {p.cadence_rpm.map(|c| view! { <span class="pc-pill pc-pill-amber">{format!("{:.0} rpm", c)}</span> })}
                                            {p.speed_kph.map(|s| view! { <span class="pc-pill pc-pill-blue">{format!("{s:.1} km/h")}</span> })}
                                        </div>
                                        {pinned_idx.get().map(|_| view! {
                                            <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_idx.set(None)>{tr(loc, "chart.unpin")}</button>
                                        })}
                                    }.into_any(),
                                    None => view! { <span class="pc-muted">{tr(loc, "chart.range_hint")}</span> }.into_any(),
                                }
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}
