//! Grade-colored SVG route elevation profile & synced 2D GPS map with interactive hover scrub.

use leptos::prelude::*;
use paincave_core::protocol::RoutePoint;

use crate::chart_math::{build_route_svg_data, find_nearest_x_index, grade_color_hex};
use crate::components::analytics_charts::svg_pointer_x;
use crate::i18n::{Locale, tr};

#[component]
pub fn RouteElevationMap(
    #[prop(into)] points: Signal<Vec<RoutePoint>>,
    #[prop(into, default = Signal::derive(|| None))] rider_distance_m: Signal<Option<f64>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let hover_idx = RwSignal::new(Option::<usize>::None);
    let pinned_idx = RwSignal::new(Option::<usize>::None);
    let active_idx = Signal::derive(move || hover_idx.get().or_else(|| pinned_idx.get()));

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
                let xs: Vec<f64> = d.samples.iter().map(|s| s.prof_x).collect();
                let xs_move = xs.clone();
                let xs_click = xs;
                let hovered = active_idx.get().and_then(|i| d.samples.get(i).cloned());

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
                                    aria-label="Elevation profile"
                                    style="cursor: crosshair;"
                                    on:mousemove=move |ev| {
                                        if let Some(px) = svg_pointer_x(&ev, 640.0) {
                                            hover_idx.set(find_nearest_x_index(&xs_move, px));
                                        }
                                    }
                                    on:mouseleave=move |_| hover_idx.set(None)
                                    on:click=move |ev| {
                                        if let Some(px) = svg_pointer_x(&ev, 640.0) {
                                            let next = find_nearest_x_index(&xs_click, px);
                                            pinned_idx.update(|cur| {
                                                *cur = if *cur == next { None } else { next };
                                            });
                                        }
                                    }
                                >
                                    {d.profile_strips.into_iter().map(|(poly, color)| {
                                        view! {
                                            <polygon points=poly fill=color fill-opacity="0.72" />
                                        }
                                    }).collect_view()}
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
                                <svg viewBox="0 0 210 150" class="pc-svg-responsive" role="img" aria-label="GPS Route Map">
                                    <polyline
                                        points=d.gps_polyline
                                        fill="none"
                                        stroke="var(--pc-route-track)"
                                        stroke-width="2.5"
                                        stroke-linecap="round"
                                        stroke-linejoin="round"
                                    />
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
                            {match hovered {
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
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}
