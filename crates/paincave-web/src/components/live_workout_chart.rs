//! Interactive SVG workout profile & live 1Hz telemetry chart with layered zone gradients & scrub crosshair.

use std::sync::atomic::{AtomicU64, Ordering};

use leptos::prelude::*;
use paincave_core::protocol::{FlattenedStep, LiveHistoryPoint};

use crate::chart_math::{
    build_workout_profile_polygons_with_max, workout_profile_ftp_y_with_max,
    workout_profile_max_watts,
};
use crate::components::analytics_charts::svg_pointer_x;
use crate::i18n::{Locale, tr};
use crate::state_helpers::format_duration_clock;

static NEXT_WORKOUT_CHART_ID: AtomicU64 = AtomicU64::new(1);

fn zone_grad_url(prefix: &str, fill_hex: &str, hovered: bool) -> String {
    let slot = match (fill_hex, hovered) {
        ("#8b857a", false) => "z1",
        ("#8b857a", true) => "z1-hi",
        ("#2e7d9b", false) => "z2",
        ("#2e7d9b", true) => "z2-hi",
        ("#2d8a5e", false) => "z3",
        ("#2d8a5e", true) => "z3-hi",
        ("#c9820a", false) => "z4",
        ("#c9820a", true) => "z4-hi",
        ("#d4502a", false) => "z5",
        ("#d4502a", true) => "z5-hi",
        ("#b83232", false) => "z6",
        ("#b83232", true) => "z6-hi",
        (_, false) => "z7",
        (_, true) => "z7-hi",
    };
    format!("url(#{prefix}-{slot})")
}

fn localized_step_label(locale: Locale, raw: &'static str) -> &'static str {
    match raw {
        "Slope" => tr(locale, "mode.slope"),
        "Free" => tr(locale, "mode.free"),
        "Resistance" => tr(locale, "mode.resistance"),
        other => other,
    }
}

#[component]
pub fn LiveWorkoutChart(
    #[prop(into)] steps: Signal<Vec<FlattenedStep>>,
    #[prop(into)] ftp_watts: Signal<u16>,
    #[prop(into, default = Signal::derive(|| 0_u32))] elapsed_s: Signal<u32>,
    #[prop(into, default = Signal::derive(|| 0_usize))] step_index: Signal<usize>,
    #[prop(into, default = Signal::derive(|| 0_u32))] step_elapsed_s: Signal<u32>,
    #[prop(into, default = Signal::derive(Vec::new))] history: Signal<Vec<LiveHistoryPoint>>,
    #[prop(default = 180.0)] height: f64,
    #[prop(default = true)] interactive: bool,
    #[prop(default = false)] compact: bool,
    #[prop(default = None)] on_step_click: Option<Callback<usize>>,
    #[prop(into, default = Signal::derive(|| Locale::FrCa))] locale: Signal<Locale>,
) -> impl IntoView {
    let chart_prefix = format!(
        "pc-lwc-{}",
        NEXT_WORKOUT_CHART_ID.fetch_add(1, Ordering::Relaxed)
    );
    let prefix_for_polys = chart_prefix.clone();
    let live_area_url = format!("url(#{chart_prefix}-live-area)");

    let hover_s = RwSignal::new(Option::<f64>::None);
    let pinned_s = RwSignal::new(Option::<f64>::None);
    let active_s = Signal::derive(move || hover_s.get().or_else(|| pinned_s.get()));
    let workout_cursor_s = Memo::new(move |_| {
        let steps = steps.get();
        if let Some(step) = steps.get(step_index.get()) {
            step.start_offset_s.saturating_add(step_elapsed_s.get())
        } else {
            elapsed_s.get()
        }
    });

    let y_max = Memo::new(move |_| {
        let step_max = workout_profile_max_watts(&steps.get(), ftp_watts.get().max(50));
        history
            .with(|hist| {
                hist.iter()
                    .filter_map(|p| p.watts.max(p.target_watts))
                    .map(f64::from)
                    .fold(step_max, f64::max)
            })
            .max(100.0)
    });

    let profile = Memo::new(move |_| {
        build_workout_profile_polygons_with_max(
            &steps.get(),
            ftp_watts.get().max(50),
            height,
            y_max.get(),
        )
    });

    let live_paths = Memo::new(move |_| {
        let hist = history.get();
        let (total_s, _) = profile.get();
        let cur_el = f64::from(workout_cursor_s.get());
        let hist_last = hist.last().map_or(0.0, |p| f64::from(p.t_s));
        let x_max = if total_s > 0.0 {
            total_s.max(cur_el).max(hist_last)
        } else {
            cur_el.max(hist_last).max(60.0)
        };
        let max_watts = y_max.get();

        let base_y = height - 6.0;
        let mut watts_path = String::new();
        let mut watts_area = String::new();
        let mut target_path = String::new();
        let mut hr_path = String::new();
        let mut first_w = true;
        let mut first_t = true;
        let mut first_hr = true;
        let mut first_wx = 0.0_f64;
        let mut last_wx = 0.0_f64;

        for p in &hist {
            let x = (f64::from(p.t_s) / x_max) * 800.0;
            if let Some(w) = p.watts {
                let y = height - (f64::from(w) / max_watts) * (height - 16.0) - 6.0;
                watts_path.push_str(&format!(
                    "{}{x:.1},{y:.1} ",
                    if first_w { "M" } else { "L" }
                ));
                if first_w {
                    first_wx = x;
                }
                last_wx = x;
                first_w = false;
            }
            if let Some(tw) = p.target_watts {
                let y = height - (f64::from(tw) / max_watts) * (height - 16.0) - 6.0;
                target_path.push_str(&format!(
                    "{}{x:.1},{y:.1} ",
                    if first_t { "M" } else { "L" }
                ));
                first_t = false;
            }
            if let Some(hr) = p.hr_bpm {
                let hr_norm = ((f64::from(hr) - 60.0) / 145.0).clamp(0.0, 1.0);
                let y = height - hr_norm * (height - 18.0) - 7.0;
                hr_path.push_str(&format!(
                    "{}{x:.1},{y:.1} ",
                    if first_hr { "M" } else { "L" }
                ));
                first_hr = false;
            }
        }
        if !watts_path.is_empty() && last_wx > first_wx {
            watts_area =
                format!("{watts_path} L{last_wx:.1},{base_y:.1} L{first_wx:.1},{base_y:.1} Z");
        }
        (watts_path, watts_area, target_path, hr_path, x_max)
    });

    let viewbox = format!("0 0 800 {height:.0}");
    let wrap_class = if compact {
        "pc-chart-wrap pc-chart-compact"
    } else {
        "pc-chart-wrap"
    };

    view! {
        <div
            class=wrap_class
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
                aria-label=move || tr(locale.get(), "aria.workout_chart")
                style=if interactive { "cursor: crosshair;" } else { "" }
                on:mousemove=move |ev| {
                    if interactive && let Some(px) = svg_pointer_x(&ev, 800.0) {
                        let (_, _, _, _, x_max) = live_paths.get_untracked();
                        hover_s.set(Some((px / 800.0) * x_max));
                    }
                }
                on:mouseleave=move |_| hover_s.set(None)
                on:click=move |ev| {
                    if interactive && let Some(px) = svg_pointer_x(&ev, 800.0) {
                        let (_, _, _, _, x_max) = live_paths.get_untracked();
                        let t = (px / 800.0) * x_max;
                        pinned_s.update(|cur| {
                            *cur = if cur.is_some_and(|v| (v - t).abs() < 3.0) {
                                None
                            } else {
                                Some(t)
                            };
                        });
                        if let Some(cb) = on_step_click
                            && let Some(step) = steps.get_untracked().into_iter().find(|step| {
                                let start = f64::from(step.start_offset_s);
                                let end = start + f64::from(step.duration_s);
                                t >= start && t < end
                            })
                        {
                            cb.run(step.step_index);
                        }
                    }
                }
            >
                <defs>
                    <linearGradient id=format!("{chart_prefix}-z1") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#8b857a" stop-opacity="0.58" /><stop offset="100%" stop-color="#8b857a" stop-opacity="0.16" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z1-hi") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#8b857a" stop-opacity="0.88" /><stop offset="100%" stop-color="#8b857a" stop-opacity="0.34" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z2") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2e7d9b" stop-opacity="0.62" /><stop offset="100%" stop-color="#2e7d9b" stop-opacity="0.18" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z2-hi") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2e7d9b" stop-opacity="0.90" /><stop offset="100%" stop-color="#2e7d9b" stop-opacity="0.38" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z3") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2d8a5e" stop-opacity="0.64" /><stop offset="100%" stop-color="#2d8a5e" stop-opacity="0.18" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z3-hi") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2d8a5e" stop-opacity="0.90" /><stop offset="100%" stop-color="#2d8a5e" stop-opacity="0.38" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z4") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#c9820a" stop-opacity="0.66" /><stop offset="100%" stop-color="#c9820a" stop-opacity="0.20" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z4-hi") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#c9820a" stop-opacity="0.92" /><stop offset="100%" stop-color="#c9820a" stop-opacity="0.40" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z5") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#d4502a" stop-opacity="0.68" /><stop offset="100%" stop-color="#d4502a" stop-opacity="0.22" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z5-hi") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#d4502a" stop-opacity="0.92" /><stop offset="100%" stop-color="#d4502a" stop-opacity="0.42" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z6") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#b83232" stop-opacity="0.72" /><stop offset="100%" stop-color="#b83232" stop-opacity="0.24" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z6-hi") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#b83232" stop-opacity="0.94" /><stop offset="100%" stop-color="#b83232" stop-opacity="0.44" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z7") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#6e4499" stop-opacity="0.72" /><stop offset="100%" stop-color="#6e4499" stop-opacity="0.24" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-z7-hi") x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#6e4499" stop-opacity="0.94" /><stop offset="100%" stop-color="#6e4499" stop-opacity="0.44" /></linearGradient>
                    <linearGradient id=format!("{chart_prefix}-live-area") x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stop-color="#2d6a4f" stop-opacity="0.32" />
                        <stop offset="100%" stop-color="#2d6a4f" stop-opacity="0.03" />
                    </linearGradient>
                </defs>

                // Subtle gridlines + 100% FTP reference line
                {move || {
                    let ftp_y = workout_profile_ftp_y_with_max(ftp_watts.get().max(50), height, y_max.get());
                    let mid_y = (height - 6.0) * 0.52;
                    view! {
                        <>
                            <line
                                x1="0"
                                y1=format!("{mid_y:.1}")
                                x2="800"
                                y2=format!("{mid_y:.1}")
                                stroke="var(--pc-chart-grid)"
                                stroke-width="0.8"
                            />
                            <line
                                x1="0"
                                y1=format!("{ftp_y:.1}")
                                x2="800"
                                y2=format!("{ftp_y:.1}")
                                stroke="var(--pc-ochre)"
                                stroke-width="1"
                                stroke-opacity="0.55"
                                stroke-dasharray="4 4"
                            />
                            {(!compact).then(|| view! {
                                <text
                                    x="764"
                                    y=format!("{:.1}", (ftp_y - 3.5).max(11.0))
                                    font-size="9.5"
                                    font-weight="600"
                                    fill="var(--pc-ochre)"
                                >"FTP"</text>
                            })}
                        </>
                    }
                }}

                <line
                    x1="0"
                    y1=format!("{:.1}", height - 6.0)
                    x2="800"
                    y2=format!("{:.1}", height - 6.0)
                    stroke="var(--pc-chart-zero)"
                    stroke-width="1.2"
                />

                {move || {
                    let cur_sec = active_s.get().map(|s| s.round() as u32);
                    let (total_s, polys) = profile.get();
                    let has_polys = !polys.is_empty();
                    let total_u32 = total_s.round() as u32;
                    view! {
                        <>
                            {polys.into_iter().map(|poly| {
                                let is_hovered = cur_sec.is_some_and(|t| t >= poly.start_s && t <= poly.end_s);
                                let fill_url = zone_grad_url(&prefix_for_polys, poly.fill_hex, is_hovered);
                                view! {
                                    <>
                                        <polygon
                                            points=poly.points_attr
                                            fill=fill_url
                                            stroke="rgba(255,255,255,0.42)"
                                            stroke-width="0.6"
                                        />
                                        <path
                                            d=poly.top_line_attr
                                            fill="none"
                                            stroke=poly.fill_hex
                                            stroke-width=if is_hovered { "2.8" } else { "2.0" }
                                            stroke-linecap="round"
                                        />
                                    </>
                                }
                            }).collect_view()}
                            {(!compact && has_polys && total_u32 >= 60).then(|| view! {
                                <>
                                    <text x="6" y=format!("{:.1}", height - 9.0) font-size="9" fill="var(--pc-chart-axis)">"0:00"</text>
                                    <text x="386" y=format!("{:.1}", height - 9.0) font-size="9" fill="var(--pc-chart-axis)">{format_duration_clock(total_u32 / 2)}</text>
                                    <text x="760" y=format!("{:.1}", height - 9.0) font-size="9" fill="var(--pc-chart-axis)">{format_duration_clock(total_u32)}</text>
                                </>
                            })}
                        </>
                    }
                }}

                {move || {
                    let (watts_path, watts_area, target_path, hr_path, x_max) = live_paths.get();
                    let cur_s = workout_cursor_s.get();
                    let cursor_x = if cur_s > 0 {
                        Some(((f64::from(cur_s) / x_max) * 800.0).clamp(0.0, 800.0))
                    } else {
                        None
                    };
                    let hover_x = active_s.get().map(|s| ((s / x_max) * 800.0).clamp(0.0, 800.0));
                    let has_polys = profile.with(|(_, polys)| !polys.is_empty());
                    let no_steps_no_hist = !has_polys && watts_path.is_empty();
                    let loc = locale.get();
                    view! {
                        <>
                            {no_steps_no_hist.then(|| view! {
                                <text
                                    x="400"
                                    y=format!("{:.1}", height * 0.52)
                                    text-anchor="middle"
                                    font-size="12"
                                    fill="var(--pc-text-muted)"
                                >{tr(loc, "ride.chart_empty_prompt")}</text>
                            })}
                            {(!watts_area.is_empty()).then(|| view! {
                                <path d=watts_area fill=live_area_url.clone() stroke="none" />
                            })}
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
                                    y2=format!("{:.1}", height - 6.0)
                                    stroke="var(--pc-accent)"
                                    stroke-width="2"
                                />
                            })}
                            {hover_x.map(|hx| view! {
                                <line
                                    x1=format!("{hx:.1}")
                                    y1="4"
                                    x2=format!("{hx:.1}")
                                    y2=format!("{:.1}", height - 6.0)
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
                if !interactive {
                    return None;
                }
                let loc = locale.get();
                let s_opt = active_s.get();
                if compact && s_opt.is_none() {
                    return None;
                }
                let (_, polys) = profile.get();
                let hist = history.get();
                Some(match s_opt {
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
                                            _ => localized_step_label(loc, st.mode_label).to_owned(),
                                        };
                                        let zone_lbl = localized_step_label(loc, st.zone_label);
                                        view! {
                                            <>
                                                <span class="pc-pill" style=format!("border-color: {}; color: {};", st.fill_hex, st.fill_hex)>{zone_lbl}</span>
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
                })
            }}
        </div>
    }
}
