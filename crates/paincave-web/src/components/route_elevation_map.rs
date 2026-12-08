//! Grade-colored SVG route elevation profile & synced 2D GPS map with interactive hover scrub & drag-range stats.

use leptos::prelude::*;
use paincave_core::protocol::RoutePoint;

use crate::chart_math::{
    build_route_svg_data, compute_route_range_stats, find_nearest_x_index, grade_color_hex,
};
use crate::components::analytics_charts::svg_pointer_x;
use crate::i18n::{Locale, tr};

#[component]
pub fn RouteElevationMap(
    #[prop(into)] points: Signal<Vec<RoutePoint>>,
    #[prop(into, default = Signal::derive(|| None))] rider_distance_m: Signal<Option<f64>>,
    #[prop(into, default = Signal::derive(|| None))] trim_range: Signal<Option<(usize, usize)>>,
    #[prop(default = None)] on_range_selected: Option<Callback<(usize, usize)>>,
    #[prop(default = None)] on_hover_point: Option<Callback<Option<(f64, f64)>>>,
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
                    (pt.lon_deg.is_finite()
                        && pt.lat_deg.is_finite()
                        && !(pt.lon_deg == 0.0 && pt.lat_deg == 0.0))
                        .then_some((pt.lon_deg, pt.lat_deg))
                })
            } else {
                None
            };
            cb.run(pos);
        });
    }

    let svg_data = Memo::new(move |_| {
        build_route_svg_data(
            &points.get(),
            rider_distance_m.get(),
            640.0,
            150.0,
            210.0,
            150.0,
        )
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
                let loc = locale.get();
                let d = svg_data.get();
                if d.profile_strips.is_empty() {
                    return view! {
                        <p class="pc-muted" style="margin: 0.4rem;">{tr(loc, "chart.route_unavailable")}</p>
                    }.into_any();
                }
                let n_samples = d.samples.len();
                let xs: Vec<f64> = d.samples.iter().map(|s| s.prof_x).collect();
                let xs_down = xs.clone();
                let xs_move = xs.clone();
                let xs_up = xs;

                let trim_win = trim_range
                    .get()
                    .filter(|&(lo, hi)| lo < hi && hi < n_samples);
                let valid_range = active_range
                    .get()
                    .filter(|&(a, b)| a < b && b < n_samples);
                let range_stats = valid_range
                    .and_then(|(lo, hi)| compute_route_range_stats(&d.samples, lo, hi));
                let range_rect = valid_range.and_then(|(lo, hi)| {
                    let x0 = d.samples.get(lo)?.prof_x;
                    let x1 = d.samples.get(hi)?.prof_x;
                    Some((x0.min(x1), (x1 - x0).abs().max(2.0)))
                });
                let highlight_map_poly = valid_range
                    .or(trim_win)
                    .map(|(lo, hi)| {
                        d.samples[lo..=hi]
                            .iter()
                            .map(|s| format!("{:.1},{:.1}", s.map_x, s.map_y))
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();

                let hovered = if valid_range.is_none() {
                    active_idx.get().and_then(|i| d.samples.get(i).cloned())
                } else {
                    None
                };

                view! {
                    <>
                        <div class="pc-grid" style="grid-template-columns: 3fr 1fr; align-items: center;">
                            <div>
                                <div class="pc-between" style="font-size: 0.76rem; margin-bottom: 0.25rem;">
                                    <span class="pc-muted">{format!("{:.1} km", d.total_distance_m / 1000.0)}</span>
                                    <span class="pc-muted">{format!("{:.0} m – {:.0} m", d.min_elev_m, d.max_elev_m)}</span>
                                </div>
                                <svg
                                    viewBox="0 0 640 150"
                                    class="pc-svg-responsive"
                                    role="img"
                                    aria-label=move || tr(locale.get(), "aria.elevation_profile")
                                    style="cursor: crosshair; user-select: none; -webkit-user-select: none;"
                                    on:mousedown=move |ev| {
                                        if ev.button() == 0 && let Some(px) = svg_pointer_x(&ev, 640.0) {
                                            let idx = find_nearest_x_index(&xs_down, px);
                                            drag_start.set(idx);
                                            drag_cur.set(idx);
                                        }
                                    }
                                    on:mousemove=move |ev| {
                                        if let Some(px) = svg_pointer_x(&ev, 640.0) {
                                            let idx = find_nearest_x_index(&xs_move, px);
                                            hover_idx.set(idx);
                                            if drag_start.get_untracked().is_some() {
                                                drag_cur.set(idx);
                                            }
                                        }
                                    }
                                    on:mouseup=move |ev| {
                                        if let Some(a) = drag_start.get_untracked() {
                                            let b = svg_pointer_x(&ev, 640.0)
                                                .and_then(|px| find_nearest_x_index(&xs_up, px))
                                                .or_else(|| drag_cur.get_untracked())
                                                .unwrap_or(a);
                                            drag_start.set(None);
                                            drag_cur.set(None);
                                            if a != b {
                                                pinned_idx.set(None);
                                                let bounds = (a.min(b), a.max(b));
                                                range_sel.set(Some(bounds));
                                                if let Some(cb) = on_range_selected {
                                                    cb.run(bounds);
                                                }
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
                                                let bounds = (a.min(b), a.max(b));
                                                range_sel.set(Some(bounds));
                                                if let Some(cb) = on_range_selected {
                                                    cb.run(bounds);
                                                }
                                            }
                                        }
                                    }
                                >
                                    {d.profile_strips.into_iter().enumerate().map(|(seg_idx, (poly, color))| {
                                        let in_trim = trim_win.is_none_or(|(lo, hi)| seg_idx >= lo && seg_idx < hi);
                                        let op = if in_trim { "0.78" } else { "0.18" };
                                        view! {
                                            <polygon points=poly fill=color fill-opacity=op />
                                        }
                                    }).collect_view()}
                                    {range_rect.map(|(rx, rw)| view! {
                                        <>
                                            <rect
                                                x=format!("{rx:.1}")
                                                y="8"
                                                width=format!("{rw:.1}")
                                                height="132"
                                                fill="rgba(45, 106, 79, 0.16)"
                                                stroke="rgba(45, 106, 79, 0.55)"
                                                stroke-width="1"
                                            />
                                            <line x1=format!("{rx:.1}") y1="8" x2=format!("{rx:.1}") y2="140" stroke="var(--pc-accent)" stroke-width="1.6" />
                                            <line x1=format!("{:.1}", rx + rw) y1="8" x2=format!("{:.1}", rx + rw) y2="140" stroke="var(--pc-accent)" stroke-width="1.6" />
                                        </>
                                    })}
                                    {d.rider_profile_pos.map(|(rx, ry)| view! {
                                        <circle
                                            cx=format!("{rx:.1}")
                                            cy=format!("{ry:.1}")
                                            r="5.5"
                                            fill="#ffffff"
                                            stroke="var(--pc-accent)"
                                            stroke-width="2.5"
                                        />
                                    })}
                                    {hovered.as_ref().map(|smp| view! {
                                        <>
                                            <line
                                                x1=format!("{:.1}", smp.prof_x)
                                                y1="8"
                                                x2=format!("{:.1}", smp.prof_x)
                                                y2="140"
                                                stroke="var(--pc-chart-cursor)"
                                                stroke-width="1.3"
                                                stroke-dasharray="3 2"
                                            />
                                            <circle
                                                cx=format!("{:.1}", smp.prof_x)
                                                cy=format!("{:.1}", smp.prof_y)
                                                r="4.5"
                                                fill="var(--pc-ochre)"
                                                stroke="#ffffff"
                                                stroke-width="1.8"
                                            />
                                        </>
                                    })}
                                </svg>
                            </div>
                            <div>
                                <svg viewBox="0 0 210 150" class="pc-svg-responsive" role="img" aria-label=move || tr(locale.get(), "aria.gps_route_map")>
                                    <polyline
                                        points=d.gps_polyline
                                        fill="none"
                                        stroke="var(--pc-route-track)"
                                        stroke-width="2.2"
                                        stroke-opacity="0.55"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                    />
                                    {(!highlight_map_poly.is_empty()).then(|| view! {
                                        <polyline
                                            points=highlight_map_poly
                                            fill="none"
                                            stroke="var(--pc-accent)"
                                            stroke-width="3.2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                        />
                                    })}
                                    {d.rider_map_pos.map(|(mx, my)| view! {
                                        <circle
                                            cx=format!("{mx:.1}")
                                            cy=format!("{my:.1}")
                                            r="5.5"
                                            fill="var(--pc-accent)"
                                            stroke="#ffffff"
                                            stroke-width="2"
                                        />
                                    })}
                                    {hovered.as_ref().map(|smp| view! {
                                        <circle
                                            cx=format!("{:.1}", smp.map_x)
                                            cy=format!("{:.1}", smp.map_y)
                                            r="4.8"
                                            fill="var(--pc-ochre)"
                                            stroke="#ffffff"
                                            stroke-width="1.8"
                                        />
                                    })}
                                </svg>
                            </div>
                        </div>
                        <div class="pc-hover-bar">
                            {if let Some(st) = range_stats {
                                view! {
                                    <div class="pc-row" style="flex-wrap: wrap;">
                                        <span class="pc-pill pc-pill-green">
                                            {format!("{:.2} – {:.2} km ({:.2} km)", st.start_dist_m / 1000.0, st.end_dist_m / 1000.0, st.dist_m / 1000.0)}
                                        </span>
                                        <span>{format!("+{:.0} m / -{:.0} m", st.ascent_m, st.descent_m)}</span>
                                        <span class="pc-pill">{format!("{:+.1}% {} · max {:.1}%", st.avg_grade_pct, tr(loc, "chart.avg_short"), st.max_grade_pct)}</span>
                                        <span class="pc-muted">{format!("{:.0}–{:.0} m ({:+.0} m)", st.min_elev_m, st.max_elev_m, st.net_elev_m)}</span>
                                    </div>
                                    <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| range_sel.set(None)>{tr(loc, "common.clear")}</button>
                                }.into_any()
                            } else {
                                match hovered {
                                    Some(smp) => {
                                        let g_color = grade_color_hex(smp.grade_pct);
                                        view! {
                                            <div class="pc-row">
                                                <strong>{format!("{:.2} km", smp.dist_m / 1000.0)}</strong>
                                                <span>{format!("{} {:.0} m", tr(loc, "chart.elev"), smp.elev_m)}</span>
                                                <span
                                                    class="pc-pill"
                                                    style=format!("border-color: {g_color}; color: {g_color};")
                                                >{format!("{:+.1}% {}", smp.grade_pct, tr(loc, "chart.grade"))}</span>
                                            </div>
                                            {pinned_idx.get().map(|_| view! {
                                                <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_idx.set(None)>{tr(loc, "chart.unpin")}</button>
                                            })}
                                        }.into_any()
                                    }
                                    None => view! {
                                        <span class="pc-muted">{tr(loc, "chart.route_hover_hint")}</span>
                                    }.into_any(),
                                }
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}
