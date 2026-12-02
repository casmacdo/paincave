//! Interactive SVG workout profile & live 1Hz telemetry chart with full scrub crosshair & step readout.

use leptos::prelude::*;
use paincave_core::protocol::{FlattenedStep, LiveHistoryPoint};

use crate::chart_math::build_workout_profile_polygons;
use crate::components::analytics_charts::svg_pointer_x;
use crate::i18n::{Locale, tr};
use crate::state_helpers::format_duration_clock;

#[component]
pub fn LiveWorkoutChart(
    #[prop(into)] steps: Signal<Vec<FlattenedStep>>,
    #[prop(into)] ftp_watts: Signal<u16>,
    #[prop(into, default = Signal::derive(|| 0_u32))] elapsed_s: Signal<u32>,
    #[prop(into, default = Signal::derive(Vec::new))] history: Signal<Vec<LiveHistoryPoint>>,
    #[prop(default = 180.0)] height: f64,
    #[prop(default = true)] interactive: bool,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let hover_s = RwSignal::new(Option::<f64>::None);
    let pinned_s = RwSignal::new(Option::<f64>::None);
    let active_s = Signal::derive(move || hover_s.get().or_else(|| pinned_s.get()));

    let profile = Memo::new(move |_| {
        build_workout_profile_polygons(&steps.get(), ftp_watts.get().max(50), height)
    });

    let live_paths = Memo::new(move |_| {
        let hist = history.get();
        let (total_s, _) = profile.get();
        let x_max = total_s.max(hist.last().map_or(600.0, |p| f64::from(p.t_s).max(60.0)));
        let ftp_f = f64::from(ftp_watts.get().max(50));
        let step_max = steps
            .get()
            .iter()
            .filter_map(|s| s.watts_start.max(s.watts_end))
            .map(f64::from)
            .fold(ftp_f * 1.15, f64::max);
        let hist_max = hist
            .iter()
            .filter_map(|p| p.watts.max(p.target_watts))
            .map(f64::from)
            .fold(step_max, f64::max)
            .max(100.0);

        let mut watts_path = String::new();
        let mut target_path = String::new();
        let mut hr_path = String::new();
        let mut first_w = true;
        let mut first_t = true;
        let mut first_hr = true;

        for p in &hist {
            let x = (f64::from(p.t_s) / x_max) * 800.0;
            if let Some(w) = p.watts {
                let y = height - (f64::from(w) / hist_max) * (height - 12.0) - 4.0;
                watts_path.push_str(&format!(
                    "{}{x:.1},{y:.1} ",
                    if first_w { "M" } else { "L" }
                ));
                first_w = false;
            }
            if let Some(tw) = p.target_watts {
                let y = height - (f64::from(tw) / hist_max) * (height - 12.0) - 4.0;
                target_path.push_str(&format!(
                    "{}{x:.1},{y:.1} ",
                    if first_t { "M" } else { "L" }
                ));
                first_t = false;
            }
            if let Some(hr) = p.hr_bpm {
                let hr_norm = ((f64::from(hr) - 60.0) / 145.0).clamp(0.0, 1.0);
                let y = height - hr_norm * (height - 16.0) - 6.0;
                hr_path.push_str(&format!(
                    "{}{x:.1},{y:.1} ",
                    if first_hr { "M" } else { "L" }
                ));
                first_hr = false;
            }
        }
        (watts_path, target_path, hr_path, x_max)
    });

    let viewbox = format!("0 0 800 {height:.0}");

    view! {
        <div
            class="pc-chart-wrap"
            tabindex="0"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    hover_s.set(None);
                    pinned_s.set(None);
                }
            }
        >
            <svg
                viewBox=viewbox
                class="pc-svg-responsive"
                role="img"
                aria-label="Workout profile and telemetry"
                style=if interactive { "cursor: crosshair;" } else { "" }
                on:mousemove=move |ev| {
                    if interactive && let Some(px) = svg_pointer_x(&ev, 800.0) {
                        let (_, _, _, x_max) = live_paths.get_untracked();
                        hover_s.set(Some((px / 800.0) * x_max));
                    }
                }
                on:mouseleave=move |_| hover_s.set(None)
                on:click=move |ev| {
                    if interactive && let Some(px) = svg_pointer_x(&ev, 800.0) {
                        let (_, _, _, x_max) = live_paths.get_untracked();
                        let t = (px / 800.0) * x_max;
                        pinned_s.update(|cur| {
                            *cur = if cur.is_some_and(|v| (v - t).abs() < 3.0) {
                                None
                            } else {
                                Some(t)
                            };
                        });
                    }
                }
            >
                <line
                    x1="0"
                    y1=format!("{:.1}", height - 4.0)
                    x2="800"
                    y2=format!("{:.1}", height - 4.0)
                    stroke="var(--pc-chart-zero)"
                    stroke-width="1"
                />

                {move || {
                    let cur_sec = active_s.get().map(|s| s.round() as u32);
                    let (_, polys) = profile.get();
                    polys.into_iter().map(|poly| {
                        let is_hovered = cur_sec.is_some_and(|t| t >= poly.start_s && t <= poly.end_s);
                        view! {
                            <polygon
                                points=poly.points_attr
                                fill=poly.fill_hex
                                fill-opacity=if is_hovered { "0.62" } else { "0.32" }
                                stroke=poly.fill_hex
                                stroke-width=if is_hovered { "2.0" } else { "1.1" }
                            />
                        }
                    }).collect_view()
                }}

                {move || {
                    let (watts_path, target_path, hr_path, x_max) = live_paths.get();
                    let cur_s = elapsed_s.get();
                    let cursor_x = if cur_s > 0 {
                        Some(((f64::from(cur_s) / x_max) * 800.0).clamp(0.0, 800.0))
                    } else {
                        None
                    };
                    let hover_x = active_s.get().map(|s| ((s / x_max) * 800.0).clamp(0.0, 800.0));
                    view! {
                        <>
                            {(!target_path.is_empty()).then(|| view! {
                                <path
                                    d=target_path
                                    fill="none"
                                    stroke="var(--pc-ochre)"
                                    stroke-width="1.8"
                                    stroke-dasharray="4 3"
                                />
                            })}
                            {(!watts_path.is_empty()).then(|| view! {
                                <path
                                    d=watts_path
                                    fill="none"
                                    stroke="var(--pc-accent)"
                                    stroke-width="2.4"
                                    stroke-linejoin="round"
                                />
                            })}
                            {(!hr_path.is_empty()).then(|| view! {
                                <path
                                    d=hr_path
                                    fill="none"
                                    stroke="var(--pc-rust)"
                                    stroke-width="1.8"
                                    stroke-opacity="0.88"
                                />
                            })}
                            {cursor_x.map(|cx| view! {
                                <line
                                    x1=format!("{cx:.1}")
                                    y1="4"
                                    x2=format!("{cx:.1}")
                                    y2=format!("{:.1}", height - 4.0)
                                    stroke="var(--pc-accent)"
                                    stroke-width="2"
                                />
                            })}
                            {hover_x.map(|hx| view! {
                                <line
                                    x1=format!("{hx:.1}")
                                    y1="4"
                                    x2=format!("{hx:.1}")
                                    y2=format!("{:.1}", height - 4.0)
                                    stroke="var(--pc-chart-cursor)"
                                    stroke-width="1.4"
                                    stroke-dasharray="3 2"
                                />
                            })}
                        </>
                    }
                }}
            </svg>

            {move || {
                interactive.then(|| {
                    let loc = locale.get();
                    let s_opt = active_s.get();
                    let (_, polys) = profile.get();
                    let hist = history.get();
                    match s_opt {
                        Some(sec_f) => {
                            let sec = sec_f.round() as u32;
                            let step = polys.into_iter().find(|p| sec >= p.start_s && sec <= p.end_s);
                            let sample = hist.iter().min_by_key(|h| h.t_s.abs_diff(sec)).filter(|h| h.t_s.abs_diff(sec) <= 10).cloned();
                            view! {
                                <div class="pc-hover-bar">
                                    <div class="pc-row">
                                        <strong>{format_duration_clock(sec)}</strong>
                                        {step.map(|st| {
                                            let dur = st.end_s.saturating_sub(st.start_s);
                                            let target_desc = match (st.watts_start, st.watts_end, st.grade_pct) {
                                                (Some(a), Some(b), _) if a != b => format!("{a} → {b} W"),
                                                (Some(a), _, _) => format!("{a} W"),
                                                (_, _, Some(g)) => format!("{g:.1}%"),
                                                _ => st.mode_label.to_owned(),
                                            };
                                            view! {
                                                <>
                                                    <span class="pc-pill">{st.zone_label}</span>
                                                    <strong>{st.label}</strong>
                                                    <span class="pc-muted">{format!("({})", format_duration_clock(dur))}</span>
                                                    <span>{target_desc}</span>
                                                    {st.ftp_pct.map(|p| view! { <span class="pc-muted">{format!("{p}% FTP")}</span> })}
                                                    {st.cadence_rpm.map(|rpm| view! { <span class="pc-muted">{format!("{rpm} rpm")}</span> })}
                                                </>
                                            }
                                        })}
                                        {sample.map(|smp| view! {
                                            <>
                                                {smp.watts.map(|w| view! { <span class="pc-pill pc-pill-green">{format!("{} {w} W", tr(loc, "common.actual"))}</span> })}
                                                {smp.hr_bpm.map(|hr| view! { <span class="pc-pill pc-pill-red">{format!("{hr} bpm")}</span> })}
                                            </>
                                        })}
                                    </div>
                                    {pinned_s.get().map(|_| view! {
                                        <button type="button" class="pc-btn pc-btn-sm" on:click=move |_| pinned_s.set(None)>{tr(loc, "chart.unpin")}</button>
                                    })}
                                </div>
                            }.into_any()
                        }
                        None => view! {
                            <div class="pc-hover-bar">
                                <span class="pc-muted">{tr(loc, "chart.hover_hint")}</span>
                            </div>
                        }.into_any(),
                    }
                })
            }}
        </div>
    }
}
