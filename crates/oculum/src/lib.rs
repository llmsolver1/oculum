//! OCULUM — a browser-native 3D eye atlas, pathology scenario explorer, case dossier and
//! visual-field / optics lab, written entirely in Rust and rendered with Rune (WebGPU) on wasm32.

#![forbid(unsafe_code)]

#[cfg(target_arch="wasm32")]
pub fn is_window()->bool { web_sys::window().is_some() }
#[cfg(target_arch = "wasm32")]
mod warm;

/// Lightweight wasm-only frame/perf telemetry for verification and benchmark docs.
/// It simply increments `window.__oculum.frames` per drawn Rune frame and records rolling FPS;
/// nothing is sent anywhere.
#[cfg(target_arch = "wasm32")]
mod perf {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
// Observe real input before Rune dispatch. Never wait for a GPU callback
// to discover that the user has asked for a different view.
let inputAt = -Infinity;
if (typeof window !== 'undefined') {
    const note = () => { inputAt = performance.now(); };
    for (const event of ['pointerdown','pointerup','wheel','keydown','touchmove'])
        window.addEventListener(event,note,{capture:true,passive:true});
    window.addEventListener('pointermove', e=>{ if(e.buttons) note(); },{capture:true,passive:true});
}
export function ocInputAge() { return performance.now() - inputAt; }
// Long-task observer for the optional live Frame view (never sent anywhere).
if (typeof window !== 'undefined' && typeof PerformanceObserver !== 'undefined') {
    try {
        const obs = new PerformanceObserver(list => {
            const st = window.__oculum || (window.__oculum = { frames: 0, fps: 0, firstFrameMs: 0, marks: [] });
            for (const e of list.getEntries()) {
                st.longLast = Math.round(e.duration);
                st.longMax = Math.max(st.longMax || 0, st.longLast);
                st.longCount = (st.longCount || 0) + 1;
            }
        });
        obs.observe({entryTypes: ['longtask']});
    } catch (_) {}
}
export function ocFrame() {
    const st = window.__oculum || (window.__oculum = { frames: 0, fps: 0, firstFrameMs: 0, marks: [] });
    const now = performance.now();
    if (st.frames === 0) {
        st.firstFrameMs = Math.round(now - (window.__oculumStart || 0));
        st._t0 = now;
        st._f0 = 0;
        st.deltas = [];
            st._prev = 0;
    }
    if (st.frames > 0 && st._prev) {
        if (!st.deltas) st.deltas = [];
        st.deltas.push(Math.round(now - st._prev));
        if (st.deltas.length > 40) st.deltas.shift();
    }
    st._prev = now;
    st.frames += 1;
    if (!st._t0) { st._t0 = now; st._f0 = st.frames - 1; }
    if (now - st._t0 >= 500) {
        st.fps = Math.round((st.frames - st._f0) * 1000 / (now - st._t0));
        st._t0 = now;
        st._f0 = st.frames;
    }
}
export function ocNow() { return performance.now(); }
export function ocFps() {
    const st = window.__oculum;
    if (!st || !st._prev) return 0;
    // Nothing drawn for >1.2 s: the stage is idle (Rune only redraws on change).
    if (performance.now() - st._prev > 1200) return 0;
    return st.fps || 0;
}
export function ocShaderState(ready, failed) {
    const st = window.__oculum || (window.__oculum = { frames: 0, fps: 0, firstFrameMs: 0, marks: [] });
    if ((ready || failed) && !st.shaderSettledMs) st.shaderSettledMs = Math.round(performance.now());
    st.shaderReady = !!ready;
    st.shaderFailed = !!failed;
}
export function ocUi(sheet, clean, typing, done, total, bodyActive, mode) {
    const st = window.__oculum || (window.__oculum = { frames: 0, fps: 0, firstFrameMs: 0, marks: [] });
    st.ui = { sheet, clean: !!clean, typing: !!typing, done, total, bodyActive: !!bodyActive, mode: mode | 0 };
}
export function ocTyping(typing) {
    const st = window.__oculum || (window.__oculum = { frames: 0, fps: 0, firstFrameMs: 0, marks: [] });
    st.typing = !!typing;
}
export function ocPerfJson() {
    const st = window.__oculum || {};
    const s = st.summary || {};
    const g = name => s[name] ? [s[name].n, s[name].last, s[name].max] : [0, 0, 0];
    const deltas = st.deltas || [];
    let sum = 0, mx = 0;
    for (const d of deltas) { sum += d; if (d > mx) mx = d; }
    let heap = null;
    try {
        if (performance.memory) heap = [Math.round(performance.memory.usedJSHeapSize / 1048576), Math.round(performance.memory.jsHeapSizeLimit / 1048576)];
    } catch (_) {}
    const active = st._prev && performance.now() - st._prev <= 1200;
    return JSON.stringify({
        fps: active ? (st.fps || 0) : 0,
        frames: st.frames || 0,
        avg: deltas.length ? Math.round(sum / deltas.length * 10) / 10 : 0,
        max: mx,
        longLast: st.longLast || 0,
        longMax: st.longMax || 0,
        longCount: st.longCount || 0,
        cores: navigator.hardwareConcurrency || 0,
        dpr: Math.round((window.devicePixelRatio || 1) * 100) / 100,
        w: window.innerWidth || 0,
        h: window.innerHeight || 0,
        heap: heap,
        bodyFrame: g('body-frame-worker'),
        bodyApply: g('body-worker-apply'),
        bodyJob: g('body-worker-job'),
        bodyFail: g('body-worker-failed'),
        bodyReady: g('body-worker-ready'),
        bodyRelease: g('body-worker-release'),
        software: g('gpu-software'),
        sceneResolved: g('scene-resolved'),
        sceneWorker: g('scene-frame-worker'),
        sceneJob: g('scene-worker-job'),
        sceneFail: g('scene-worker-failed'),
        sceneReady: g('scene-worker-ready'),
        thumb: g('thumb-store'),
        firstBody: st.firstBodyMs || 0
    });
}
export function ocMark(name, ms) {
    if (typeof window === 'undefined') return;
    const st = window.__oculum || (window.__oculum = { frames: 0, fps: 0, firstFrameMs: 0, marks: [] });
    st.marks.push({ name, ms: Math.round(ms * 100) / 100 });
    if (name === 'first-body' && !st.firstBodyMs) st.firstBodyMs = Math.round(ms - (window.__oculumStart || 0));
    if (st.marks.length > 64) st.marks.shift();
    const agg = st.summary || (st.summary = {});
    const cur = agg[name] || (agg[name] = { n: 0, last: 0, max: 0, first: 0 });
    if (cur.n === 0) cur.first = Math.round(performance.now() * 10) / 10;
    cur.n += 1;
    cur.last = Math.round(ms * 100) / 100;
    cur.max = Math.max(cur.max, cur.last);
}
"#)]
    extern "C" {
        #[wasm_bindgen(js_name = ocFrame)]
        pub fn frame();
        #[wasm_bindgen(js_name = ocNow)]
        pub fn now() -> f64;
        #[wasm_bindgen(js_name = ocInputAge)]
        pub fn input_age() -> f64;
        #[wasm_bindgen(js_name = ocFps)]
        pub fn fps() -> f32;
        #[wasm_bindgen(js_name = ocShaderState)]
        pub fn shader_state(ready: bool, failed: bool);
        #[wasm_bindgen(js_name = ocUi)]
        pub fn ui(sheet: u8, clean: bool, typing: bool, done: u32, total: u32, body_active: bool, mode: u8);
        #[wasm_bindgen(js_name = ocTyping)]
        pub fn typing(typing: bool);
        #[wasm_bindgen(js_name = ocMark)]
        pub fn mark(name: &str, ms: f64);
        #[wasm_bindgen(js_name = ocPerfJson)]
        pub fn perf_json() -> String;
    }
}

/// Snapshot JSON for the optional live Frame view (wasm only; "{}" natively).
pub(crate) fn frame_perf_json() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        perf::perf_json()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        "{}".to_string()
    }
}

/// Live frame rate reported by the browser frame callback (the rolling 500 ms average).
pub(crate) fn live_fps() -> f32 {
    #[cfg(target_arch = "wasm32")]
    {
        perf::fps()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}

/// True once the eye shader pipeline is ready or has failed (no more boot polling needed).
static SHADER_SETTLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_arch = "wasm32")]
thread_local! {
    static FRAME_VIEW_AT: std::cell::Cell<f64> = const { std::cell::Cell::new(-1.0) };
}

/// While the Frame view overlay is on, redraw it at ~7 Hz without forcing a
/// full UI rebuild on every unrelated wake.
fn frame_view_tick(s: &AppState, t: f64, tx: &mut Tx) -> bool {
    #[cfg(target_arch = "wasm32")]
    if s.ui.show_frame {
        let last = FRAME_VIEW_AT.with(|v| v.get());
        if last < 0. || t < last || t - last >= 0.14 {
            FRAME_VIEW_AT.with(|v| v.set(t));
            return true;
        }
        tx.wake_after(Duration::from_millis((((last + 0.14 - t) * 1000.0).ceil() as u64).max(10)));
        return false;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (s, t, tx);
    }
    false
}


pub(crate) fn shader_settled() -> bool {
    SHADER_SETTLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Publish WebGPU shader pipeline state to the boot shell so it can keep its single loading
/// screen up until the 3D viewport is actually ready (or clearly failed).
pub(crate) fn publish_shader_state(ready: bool, failed: bool) {
    use std::sync::atomic::Ordering;
    let settled = ready || failed;
    if SHADER_SETTLED.swap(settled, Ordering::Relaxed) == settled && settled {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    {
        perf::shader_state(ready, failed);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (ready, failed);
    }
}

mod body;
mod case;
mod cells;
mod ddx;
mod downloads;
mod eye;
mod flashes;
mod gesture;
mod optics;
mod picking;
mod raster;
mod shell;
mod simulation;
mod soft;
mod state;
mod theme;
mod vision;
mod work;
#[cfg(target_arch = "wasm32")]
mod web;

use std::time::Duration;

use rune::{
    App, AppSpec, Color, Cx, Drag, El, Key, KeyEvent, Phase, ScrollSpec, Tx, col, el, row, text,
};
use state::{
    AppState, Mode, Quality, ToastAction, ToastKind, evidence_color, tour_steps,
};

use crate::theme::*;

/// Locally bundled interface fonts (SIL OFL 1.1; notices in assets/fonts/NOTICE.md).
/// Rune decodes WOFF2 directly; no web font request leaves the page.
static FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/geist.woff2"),
    include_bytes!("../assets/fonts/newsreader.woff2"),
    include_bytes!("../assets/fonts/source-sans-3.woff2"),
];

fn fonts() -> &'static [&'static [u8]] {
    #[cfg(target_arch = "wasm32")]
    if let Some(fonts) = warm::fonts() {
        return fonts;
    }
    FONTS
}

/* -------------------------------------------------------------------------- */
/* Top bar                                                                    */
/* -------------------------------------------------------------------------- */

/// Native-safe wrapper for the wasm fullscreen bridge.
pub(crate) fn toggle_fullscreen_native_safe() {
    #[cfg(target_arch = "wasm32")]
    web::toggle_fullscreen();
}

fn kbd(label: &'static str) -> El {
    el()
        .h(16.0)
        .px(4.0)
        .center()
        .radius(2.0)
        .fill(CARD)
        .border(1.0, BORDER)
        .child(txt(label, 8.0, 650.0, MUTED))
}

fn mode_tab(mode: Mode, active: bool, compact: bool) -> El {
    let mut tab = el()
        .key(format!("tab-{}", mode.id()))
        .role("tab")
        .focusable(true)
        .h(34.0)
        .px(if compact { 7.0 } else { 10.0 })
        .center_y()
        .gap(6.0)
        .radius(17.0)
        .fill(if active { TEXT } else { Color::TRANSPARENT })
        .hover_fill(if active {TEXT}else{CARD_HI})
        .child(txt(
            mode.label(),
            10.8,
            600.0,
            if active { BG } else { PANEL_TEXT },
        ))
        .on_press(move |s: &mut AppState,tx:&mut Tx| {s.set_mode(mode);tx.instant();});
    if !compact {
        tab = tab.child(
            el()
                .size(15.0, 15.0)
                .center()
                .radius(8.0)
                .fill(if active { GOLD } else { INSET })
                .child(txt(mode.hotkey(), 8.0, 650.0, if active { BG } else { MUTED })),
        );
    }
    tab
}

fn render_controls(s: &AppState, w: f32) -> El {
    let narrow = (860.0..980.0).contains(&w);
    let ray_on = s.ray_tracing;
    let ray_btn = el()
        .key("ray-toggle")
        .role("button")
        .focusable(true)
        .h(32.0)
        .px(10.0)
        .center_y()
        .gap(5.0)
        .radius(16.0)
        .fill(if ray_on { GOLD_BG } else { CARD })
        .border(1.0, if ray_on { GOLD.alpha(0.65) } else { BORDER })
        .hover_fill(if ray_on { GOLD_BG } else { CARD_HI })
        .child(el().size(26.,16.).radius(8.).fill(if ray_on{GREEN}else{BORDER_HI})
            .child(el().size(12.,12.).absolute(if ray_on{12.}else{2.},2.).radius(6.).fill(TEXT)))
        .child(txt("Ray tracing", 10.5, 600.0, if ray_on { GOLD } else { PANEL_TEXT }))
        .on_press(|s: &mut AppState| {
            let on = !s.ray_tracing;
            s.set_ray_tracing(on);
        });
    let q_seg = |label: &'static str, q: Quality| -> El {
        segment_button(label,s.quality==q,10.,move|s|s.set_quality(q))
            .label(format!("Render quality: {}", q.label()))
    };
    let quality_btn = segmented()
        .key("quality-seg")
        .child(q_seg("Fast", Quality::Performance))
        .child(q_seg("Balanced", Quality::Balanced))
        .child(q_seg(if narrow { "Max" } else { "Cinematic" }, Quality::Cinematic));
    row().w_full().gap(6.0).flex_wrap().child(quality_btn).child(ray_btn)
}

fn topbar(s: &AppState, w: f32) -> El {
    crate::shell::chrome::masthead(s, w)
}

/* -------------------------------------------------------------------------- */
/* Docked bottom timeline                                                     */
/* -------------------------------------------------------------------------- */

fn time_slider(s: &AppState, width: f32) -> El {
    const KNOB: f32 = 11.0;
    const BAR: f32 = 4.0;
    const H: f32 = 20.0;
    let sc = s.scenario();
    let time = sc.time;
    let static_scenario = time.play_speed <= 0.0;
    let min = time.min as f32;
    let max = time.max as f32;
    let value = s.scenario_t as f32;
    let width = width.max(48.0);
    let travel = (width - KNOB).max(1.0);
    let u = ((value - min) / (max - min).max(1e-6)).clamp(0.0, 1.0);
    let to_value = move |x: f32| f64::from(min + ((x - KNOB / 2.0) / travel).clamp(0.0, 1.0) * (max - min));
    let step = ((max - min) / 100.0).max(1e-4);
    el()
        .key("time-slider")
        .role("slider")
        .label("Scenario clock")
        .range_value(s.scenario_t, time.min, time.max)
        .range_step(f64::from(step))
        .a11y_value(s.time_label())
        .focusable(true)
        .size(width, H)
        .on_step(move |s: &mut AppState, steps: i32, _| {
            if !static_scenario {
                let t = s.scenario_t + f64::from(step) * f64::from(steps);
                s.set_scenario_t(t);
            }
        })
        .on_set_value(move |s: &mut AppState, v: f64, _| {
            if !static_scenario {
                s.set_scenario_t(v);
            }
        })
        .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
            if static_scenario {
                return;
            }
            match d.phase {
                Phase::Down => {
                    let t = to_value(d.x);
                    s.set_scenario_t(t);
                }
                Phase::Move => {
                    let t = to_value(d.x);
                    s.set_scenario_t(t);
                    tx.instant();
                }
                _ => {}
            }
        })
        .child(
            el()
                .size(width, BAR)
                .absolute(0.0, (H - BAR) / 2.0)
                .radius(2.0)
                .fill(Color::srgb(0xd3dce4)),
        )
        .child(
            el()
                .size(KNOB / 2.0 + u * travel, BAR)
                .absolute(0.0, (H - BAR) / 2.0)
                .radius(2.0)
                .fill(if static_scenario { DIM } else { ACCENT }),
        )
        .child(
            el()
                .size(KNOB, 14.0)
                .absolute(u * travel, (H - 14.0) / 2.0)
                .radius(2.5)
                .fill(Color::WHITE)
                .border(1.0, if static_scenario { DIM } else { ACCENT })
                .shadow(0.0, 2.0, Color::srgb(0x1e2a34).alpha(0.25)),
        )
}

fn tour_controls(s: &AppState) -> El {
    if let Some(step) = s.tour_step {
        let count = tour_steps().len();
        row()
            .gap(3.0)
            .center_y()
            .child(icon_button("‹", false, |s: &mut AppState| s.prev_tour()))
            .child(txt(
                if count > 9 { format!("{}/{count}", step + 1) } else { format!("{} / {count}", step + 1) },
                9.0,
                650.0,
                ACCENT_INK,
            ))
            .child(icon_button(if s.tour_playing { "⏸" } else { "▶" }, s.tour_playing, |s: &mut AppState| s.toggle_tour_playing()))
            .child(button("Next", false, |s: &mut AppState| {
                let keep = s.tour_playing;
                s.next_tour(keep);
            }))
            .child(button("Exit", false, |s: &mut AppState| s.exit_tour()))
    } else {
        row().gap(4.0).center_y().child(button("▶  Guided tour", false, |s: &mut AppState| s.start_tour()))
    }
}

fn footer(s: &AppState, w: f32) -> El {
    // Phone eye workspace keeps the shared bottom mode strip; desktop clinical modes float
    // their controls over the stage. Vision & Simulation always keep their transport.
    if w < 860.0 && !s.body.active && s.mode == Mode::Atlas && s.mri.is_none() {
        return body::phone_nav(s, w, FOOTER_H);
    }
    if !matches!(s.mode, Mode::Vision | Mode::Simulation) {
        return el().h(0.0);
    }
    if w<860.{
        if s.mode==Mode::Atlas && s.mri.is_none(){
            return body::phone_nav(s, w, FOOTER_H);
        }
        let mut bar=row().w_full().center_y().h(FOOTER_H).px(5.).gap(4.).fill(PANEL)
            .child(button("Details",s.phone_sheet==2,move|s|s.phone_sheet=if s.phone_sheet==2{0}else{2}).h(34.).grow(1.));
        return bar.child(if s.mode==Mode::Simulation{
            button(if s.simulation.playing{"Pause"}else{"Play"},true,|s|s.simulation.toggle()).h(34.)
        }else{button("Simulation",false,|s|s.set_mode(Mode::Simulation)).h(34.)});
    }
    if s.mode == Mode::Simulation { return simulation::transport(s,w); }
    if s.mri.is_some() {
        return row().w_full().h(FOOTER_H).px(14.).center_y().gap(10.).fill(PANEL)
            .child(txt("MR-Eye  ·  1.5 T  ·  population template",11.,600.,TEXT))
            .child(el().grow(1.))
            .child(button("Patient case simulation",false,|s|s.set_mode(Mode::Simulation)));
    }
    let show_scenario = s.mode == Mode::Vision;
    let mut bar = row()
        .w_full()
        .h(FOOTER_H)
        .px(8.0)
        .gap(7.0)
        .center_y()
        .fill(PANEL)
        .border_sides([1.0, 0.0, 0.0, 0.0], BORDER);
    if show_scenario {
        let sc = s.scenario();
        let colr = evidence_color(sc.tier);
        let play = icon_button(
            if s.scenario_playing { "⏸" } else { "▶" },
            s.scenario_playing,
            |s: &mut AppState| s.toggle_play(),
        );
        let label = s.time_label();
        let speed = button(
            format!("{:.1}×", s.play_mult).replace(".0×", "×"),
            false,
            |s: &mut AppState| {
                s.play_mult = match s.play_mult {
                    x if x < 0.75 => 1.0,
                    x if x < 1.5 => 2.0,
                    x if x < 3.0 => 4.0,
                    _ => 0.5,
                };
            },
        );
        // Keep the timeline scrubber flexible but bounded so the transport group never overflows.
        let tour_est = if s.tour_step.is_some() { 176.0 } else { 108.0 };
        let fixed = 8.0 * 2.0 + 7.0 * 6.0 + 146.0 + 26.0 + 76.0 + 36.0 + tour_est;
        let slider_w = (w - fixed).clamp(64.0, 420.0);
        bar = bar
            .child(
                col()
                    .gap(1.0)
                    .w(146.0)
                    .child(
                        text(format!("SCENARIO · {}", sc.tier.label().to_uppercase()))
                            .font(caption_style(7.6, 700.0))
                            .color(colr),
                    )
                    .child(
                        text(sc.short_title.to_string())
                            .font(style(10.4, 600.0))
                            .color(TEXT)
                            .single_line(),
                    ),
            )
            .child(play)
            .child(time_slider(s, slider_w))
            .child(
                text(label)
                    .font(style(9.4, 600.0))
                    .color(PANEL_TEXT)
                    .w(76.0),
            )
            .child(speed)
            .child(el().grow(1.0))
            .child(tour_controls(s));
    } else {
        bar = bar
            .child(txt("OCULUM", 10.4, 700.0, TEXT))
            .child(el().size(1.0, 16.0).fill(BORDER))
            .child(note("Rust + Rune + WebGPU · illustrative educational model, not a diagnosis", MUTED).grow(1.0))
            .child(tour_controls(s));
    }
    bar
}

/* -------------------------------------------------------------------------- */
/* Overlays: tour card, toasts, help modal                                    */
/* -------------------------------------------------------------------------- */

fn tour_overlay(s: &AppState, m: &Metrics) -> Option<El> {
    let step = s.tour_step?;
    let steps = tour_steps();
    let st = steps.get(step)?;
    let w = m.center_w.min(352.0);
    Some(
        col()
            .absolute(m.center_x, TOPBAR_H + 82.0)
            .w(w)
            .padding(10.0)
            .gap(4.0)
            .radius(3.0)
            .fill(glass())
            .border(1.0, ACCENT.alpha(0.55))
            .shadow(2.0, 10.0, Color::srgb(0x0b1119).alpha(0.22))
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .center_y()
                    .child(txt(
                        format!("GUIDED TOUR  ·  {}/{}", step + 1, steps.len()),
                        8.4,
                        700.0,
                        ACCENT_INK,
                    ))
                    .child(
                        txt("Close", 8.8, 600.0, MUTED)
                            .role("button")
                            .focusable(true)
                            .on_press(|s: &mut AppState| s.exit_tour()),
                    ),
            )
            .child(display(st.title, 18.0, 440.0, TEXT))
            .child(para(st.body, 10.3, PANEL_TEXT))
            .child(tour_controls(s)),
    )
}

fn toasts_overlay(s: &AppState, m: &Metrics) -> Option<El> {
    if s.toasts.is_empty() {
        return None;
    }
    let w = m.center_w.min(356.0);
    let x = m.center_x + (m.center_w - w).max(0.0) * 0.5;
    let mut stack = col().absolute(x, TOPBAR_H + 66.0).w(w).gap(5.0);
    for t in &s.toasts {
        let colr = match t.kind {
            ToastKind::Info => ACCENT,
            ToastKind::Warn => GOLD,
            ToastKind::Error => RED,
        };
        let id = t.id;
        let has_action = t.action_label;
        let action = t.action;
        let mut card = col()
            .key(format!("toast-{}", t.id))
            .w_full()
            .padding(9.0)
            .gap(6.0)
            .radius(3.0)
            .fill(CARD)
            .border(1.0, BORDER)
            .shadow(2.0, 8.0, Color::srgb(0x0b1119).alpha(0.18))
            .child(
                row().w_full().gap(6.0).items_start()
                    .child(el().size(6.0, 6.0).mt(4.0).radius(1.5).fill(colr))
                    .child(flex_para(t.message.clone(), 10.2, TEXT)),
            );
        let mut actions = row().w_full().gap(5.0).center_y();
        if let Some(label) = has_action {
            actions = actions.child(button(label, false, move |s: &mut AppState| {
                if action == Some(ToastAction::DisableRay) {
                    s.run_toast_action(id);
                } else {
                    s.dismiss_toast(id);
                }
            }));
        }
        actions = actions.child(el().grow(1.0)).child(button(
            "Dismiss",
            false,
            move |s: &mut AppState| s.dismiss_toast(id),
        ));
        card = card.child(actions);
        stack = stack.child(card);
    }
    Some(stack)
}

fn help_modal(s: &AppState, root_w: f32, root_h: f32) -> Option<El> {
    if !s.help_open {
        return None;
    }
    let shortcut = |keys: &'static str, desc: &'static str| {
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(el().w(122.0).child(kbd(keys)))
            .child(flex_para(desc, 10.5, PANEL_TEXT))
    };
    let section = |title: &'static str| {
        row().w_full().gap(8.0).center_y().pt(4.0)
            .child(txt(title, 8.8, 700.0, ACCENT))
            .child(el().grow(1.0).h(1.0).fill(BORDER))
    };
    let card_w = (root_w - 36.0).clamp(360.0, 600.0);
    let card_h = (root_h - 44.0).clamp(320.0, 760.0);
    let body = col()
        .w_full()
        .gap(8.0)
        .child(eyebrow("OCULUM · HELP"))
        .child(txt("Help, shortcuts & safety", 19.0, 650.0, TEXT))
        .child(lead("A browser-native 3D eye atlas, pathology scenario explorer, case dossier, visual-field lab and optics lab — written entirely in Rust with Rune and compiled to WebAssembly/WebGPU. No Blender, no external models, no TypeScript."))
        .child(section("MODES"))
        .child(bullet("Atlas · Eye — the procedural 24 mm right eye. 'What goes wrong?' plays a pathophysiology in the right view with narration; 3D / 2D switch (2D = MRI-style axial / sagittal / coronal sections with a slice scroll bar and localizer); 3D slicer; Realistic / Textbook / Engraving styles; focus presets (Inside · Cutaway, blood supply, nerves); click-to-inspect, fundus camera.", ACCENT))
        .child(bullet("Atlas · Cells — rods and cones with mitochondria-packed inner segments, RPE, Bruch's membrane, choriocapillaris and the retinal capillary plexuses, bipolar / horizontal / amacrine / ganglion cells and Müller glia; O₂ / ROS map; 'What can kill these cells?' plays each mechanism from onset to end stage; 2D illustration or H&E histology.", ACCENT))
        .child(bullet("Vision Lab — perimetry-style OD/OS maps + first-person scene composited from the same deterministic field engine, with episode playback and aura/TIA comparators.", ACCENT))
        .child(bullet("Differential — an interactive visual decision tree: three simple questions about one eye vs homonymous, timing and positive vs negative phenomena route to mechanistic areas (autoimmune, blood/vascular, viral, cancer-associated antibody, bacterial, genetic, cortical/mechanical) with examples, questions and discriminating tests.", ACCENT))
        .child(bullet("Flashes — an animated mechanism-level simulation of how the patient's flashes arise: retinal vasospasm, cortical spreading depression (aura comparator), vitreoretinal traction and occipital TIA/stroke; shows the anatomy, pathway and perceived visual field.", ACCENT))
        .child(bullet("Case — structured dossier with evidence-tiered hypotheses, red flags and open questions.", ACCENT))
        .child(bullet("Optics — ray tracing through the cornea and lens of a schematic eye, with refraction, estimated acuity and a blur preview.", ACCENT))
        .child(section("SHORTCUTS"))
        .child(shortcut("1 – 6", "switch mode (Atlas / Vision Lab / Differential / Flashes / Case / Optics)"))
        .child(shortcut("Scroll / pinch", "zoom in / out in the 3D Atlas (also − and +, 0 resets)"))
        .child(shortcut("Right-drag / Shift-drag", "pan (also the Pan toggle); Fit resets zoom + pan"))
        .child(shortcut("[  ]", "previous / next slice in the 2D section (or use the scroll bar)"))
        .child(shortcut("Space", "play / pause the episode (Eye, Vision Lab) or the disease progression (Cells)"))
        .child(shortcut("R", "toggle ray-traced heavy mode"))
        .child(shortcut("L", "toggle 3D labels"))
        .child(shortcut("C", "toggle cutaway (50%)"))
        .child(shortcut("E", "toggle explode (60%)"))
        .child(shortcut("?", "open / close this help"))
        .child(shortcut("Esc", "close help, deselect structure, exit tour"))
        .child(section("ANATOMY & PATHOPHYSIOLOGY"))
        .child(para("The globe is procedural SDF anatomy in millimetres: sclera, cornea, limbus, iris and pupil, lens, ciliary body, zonules, aqueous and vitreous, retina, macula/fovea, RPE, choroid, optic disc and nerve, retinal vessels, vortex veins, extraocular muscles, the visual pathway and V1. Every scenario carries its mechanism, involved anatomy, evidence tier, caveats and discriminating tests; visual-field simulations come from the deterministic Rust field engine (calibrated near the patient's ~7% right-eye estimate, model loss ≈7.7%).", 10.6, PANEL_TEXT))
        .child(section("RAY-TRACED MODE"))
        .child(para("Ray-traced mode is optional and deliberately heavy: the procedural eye shader switches to more steps, SDF soft shadows and extra glossy environment reflections. It is a heavier real-time mode, not a progressive accumulator; if it is slow on your GPU, turn it off any time with R or the top-bar toggle. It never turns itself on.", 10.6, PANEL_TEXT))
        .child(section("EVIDENCE & LIMITS"))
        .child(bullet("Not a medical device, not a diagnosis, not medical advice. The case is a patient narrative without raw imaging, fields, CSF or hospital records.", GOLD))
        .child(bullet("Anatomy is procedural and population-average, not patient-specific. Visual-field defects and percentages are illustrative model output — the ~8% right-eye model loss is calibrated near the patient's subjective ~7% estimate.", GOLD))
        .child(bullet("Retinal vasospasm, embolic / thrombophilic disease, VZV vasculopathy, Susac syndrome, outer retinopathy (AZOOR / MEWDS), post-infectious immune injury and mitochondrial disease are hypotheses with gaps, not conclusions — the monocular episodes' mechanism is undetermined until tested.", GOLD))
        .child(bullet("Seek emergency care for sudden vision loss, half-field loss, facial droop/weakness/speech trouble, vision loss with fever/severe headache/neck stiffness, known VZV meningitis with new eye symptoms, or new flashes/floaters/curtain.", RED))
        .child(section("TECHNOLOGY"))
        .child(para("Rust workspace: oculum-core (anatomy + case data), oculum-optics (schematic eye + Snell tracer), oculum-vision (field engine, scenarios, metrics), oculum (Rune UI + WGSL shaders + CPU rasterizers), apps/web (thin wasm32 entry). The domain crates are pure safe Rust and covered by tests; a native Ajika query crate caches scenario/field/optics derivations for fast iteration.", 10.6, PANEL_TEXT))
        .child(para("Design language: flat CAD/simulation workspace (white docked strips, thin rules, engineering blue accent) over a dark technical viewport.", 10.0, MUTED));
    let card = col()
        .w(card_w)
        .h(card_h)
        .min_w(0.0)
        .radius(4.0)
        .fill(PANEL)
        .border(1.0, BORDER_HI)
        .shadow(4.0, 22.0, Color::srgb(0x0b1119).alpha(0.35))
        .child(panel_strip(
            "HELP · SHORTCUTS · SAFETY",
            Some(txt("OCULUM", 8.8, 650.0, ACCENT_INK)),
        ))
        .child(
            col().w_full().grow(1.0).min_h(0.0).padding(16.0).gap(8.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(body),
        )
        .child(rule_line())
        .child(
            row().w_full().justify_between().center_y().px(14.0).py(9.0)
                .child(note("Educational visualization only.", GOLD))
                .child(button("Close (Esc)", true, |s: &mut AppState| s.help_open = false)),
        );
    Some(
        el()
            .absolute(0.0, 0.0)
            .w(root_w)
            .h(root_h)
            .fill(Color::srgb(0x0b1119).alpha(0.55))
            .center()
            .child(card),
    )
}

/* -------------------------------------------------------------------------- */
/* App shell, poll, keys                                                      */
/* -------------------------------------------------------------------------- */

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    work::add(work::Kind::Frames, 1);
    #[cfg(target_arch = "wasm32")]
    if warm::opening() {
        return el().w_full().h_full();
    }
    let [w, h] = cx.layout_size("app-root").unwrap_or_else(|| {
        let (w,h) = cx.window_size();
        if w>0. && h>0. { [w,h] } else { [1280.,860.] }
    });
    if s.body.active {
        let root = body::view(s,cx,w,h);
        return match toasts_overlay(s, &Metrics::atlas(w, h, false, false)) {
            Some(toasts) => root.child(toasts),
            None => root,
        };
    }
    let m = if s.mode==Mode::Atlas && s.mri.is_none(){
        Metrics::atlas(w,h,s.left_open,s.right_open)
    }else{Metrics::compute(w, h, s.left_open, s.right_open)};
    if s.mode != Mode::Atlas && !shader_settled() {
        // No 3D viewport on this tab: let the boot shell hide, but do not latch the eye shader as
        // settled — its real status is still published when the Atlas is shown.
        #[cfg(target_arch = "wasm32")]
        perf::shader_state(true, false);
    }
    let (left, stage, right) = match s.mode {
        Mode::Atlas => eye::view::panels(s, cx, &m),
        Mode::Simulation => simulation::panels(s, cx, &m),
        Mode::Vision => vision::panels(s, cx, &m),
        Mode::Decision => ddx::panels(s, cx, &m),
        Mode::Flashes => flashes::panels(s, cx, &m),
        Mode::Case => case::panels(s, cx, &m),
        Mode::Optics => optics::panels(s, cx, &m),
    };
    // Full-bleed stage; the atlas rail/cards float over it as glass surfaces.
    let mut root = col()
        .key("app-root")
        .w_full()
        .h_full()
        .fill(BG);
    if s.ui.clean {
        root = root.child(stage);
    } else {
        let mut main = el()
            .key("main-stack")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .fill(BG)
            .child(stage);
        if w >= 1100.0 && !s.ui.rail_folded {
            main = main.child(left).child(right);
        } else if w < 860.0 && s.phone_sheet != 0 {
            let content = match s.phone_sheet {
                1 => left,
                2 => right,
                _ => {
                    let mut options = col().w_full().gap(8.).padding(12.).scroll(ScrollSpec { stick_bottom: false });
                    for mode in Mode::ALL {
                        options = options.child(button(mode.label(), s.mode == mode, move |s| s.set_mode(mode)).h(34.));
                    }
                    options = options.child(button("Human anatomy", false, body::show_body).h(34.));
                    flat_panel(8., 8., w - 16., m.panel_h(), "EXPLORE", None, None, options)
                }
            };
            main = main.child(content);
        } else if w < 1100.0 {
            // Compact viewports: floating rail/cards can still be opened from the sheet system.
            main = main.child(left).child(right);
        }
        root = root
            .child(topbar(s, w))
            .child(main)
            .child(footer(s, w));
    }
    if let Some(t) = toasts_overlay(s, &m) {
        root = root.child(t);
    }
    if let Some(tc) = tour_overlay(s, &m) {
        root = root.child(tc);
    }
    if w < 760.0 && !s.ui.clean && s.ui.sheet.is_none() {
        root = root.child(shell::chrome::phone_mode_bar(s, w));
    }
    if let Some(ov) = shell::overlay(s, w, h) {
        root = root.child(ov);
    }
    for item in shell::hud(s, w, h) {
        root = root.child(item);
    }
    gesture::guard(root)
}

/// Removes notices whose time is over, in every workspace.
fn expire_toasts(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let before = s.toasts.len();
    for toast in s.toasts.iter_mut().filter(|t| t.expires_at.is_infinite()) {
        toast.expires_at = now + 8.;
    }
    s.toasts.retain(|t| t.expires_at > now);
    if !s.toasts.is_empty() {
        tx.wake_after(Duration::from_millis(500));
    }
    s.toasts.len() != before
}

/// Carries out what was pressed on the page before the app was there. The names are those of
/// `index.html`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn grant(s: &mut AppState, wish: &str) {
    match wish {
        "search" => s.ui.sheet = Some(shell::SheetKind::Search),
        "more" => s.ui.sheet = Some(shell::SheetKind::More),
        "help" => s.ui.sheet = Some(shell::SheetKind::Help),
        "female" => body::atlas_set_variant(s, 1),
        _ => {
            if let Some(system) = wish.strip_prefix("system:").and_then(body::atlas_system_index) {
                body::atlas_open_system(s, system);
            }
        }
    }
}

fn poll(s: &mut AppState, t: f64, tx: &mut Tx) -> bool {
    #[cfg(target_arch = "wasm32")]
    let mut deferred_close = web::wish().is_some_and(|wish| {
        grant(s, &wish);
        true
    });
    #[cfg(not(target_arch = "wasm32"))]
    let mut deferred_close = false;
    if let Some(at) = s.ui.close_at {
        if t >= at {
            s.ui.close_at = None;
            s.ui.sheet = None;
            deferred_close = true;
        } else {
            tx.wake_after(Duration::from_millis((((at - t) * 1000.0).ceil() as u64).max(1)));
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let typing = tx.text_focused();
        perf::typing(typing);
        let copied = downloads::progress();
        perf::ui(
            s.ui.sheet.map_or(0, |k| k as u8 + 1),
            s.ui.clean,
            typing,
            copied.files as u32,
            copied.of_files as u32,
            s.body.active,
            s.mode as u8,
        );
    }
    let frame_tick = frame_view_tick(s, t, tx);
    let copying = s.ui.sheet == Some(shell::SheetKind::Blocks) && body::offline::changing();
    if copying {
        tx.wake_after(Duration::from_millis(250));
    }
    let mut shell_changed = deferred_close || frame_tick || copying;
    #[cfg(target_arch="wasm32")]
    let eye_changed = eye::tiles::poll(s,tx);
    shell_changed |= expire_toasts(s, t, tx);
    if s.body.active {
        let reading = s.ui.sheet.is_some() || s.ui.atlas_tray;
        let body_changed = body::poll(&mut s.body, t, tx, reading) | body::labels(s, tx);
        s.clock = t;
        return body_changed || shell_changed;
    }
    #[cfg(target_arch="wasm32")]
    body::rest();
    let dt = (t - s.last_clock).clamp(0.0, 0.25);
    s.last_clock = t;
    s.clock = t;
    if s.mode == Mode::Simulation { return vision::poll(s,t,tx) | simulation::poll(s,dt as f32,tx); }
    let mut changed = shell_changed;
    #[cfg(target_arch="wasm32")]
    {changed |= eye_changed;}
    let animating = s.auto_rotate || s.scenario_playing || s.tour_playing;
    let new_time = t as f32;
    if new_time != s.shader_time {
        s.shader_time = new_time;
        if animating {
            changed = true;
        }
    }
    // Adaptive rendering: while the camera is moving (drag, wheel, auto-rotate) the Atlas draws
    // a low-resolution draft; once movement has been still for ~120 ms, refine at full quality.
    // Until the WebGPU eye pipeline has settled, keep redrawing at a modest cadence so the boot
    // shell (the single loading screen) learns about it promptly. Bounded to the first minute.
    if s.mode == Mode::Atlas && !shader_settled() && t < 60.0 {
        changed = true;
        tx.wake_after(Duration::from_millis(150));
    }
    if s.interact_until.is_infinite() {
        s.interact_until = t + 0.15;
    }
    if s.interact_until > 0.0 && !s.pointer_drag && !s.auto_rotate {
        if t >= s.interact_until {
            s.interact_until = 0.0;
            s.slider_active = false;
            changed = true;
        } else {
            let wait = ((s.interact_until - t) * 1000.0).ceil().max(1.0) as u64;
            tx.wake_after(Duration::from_millis(wait));
        }
    }
    #[cfg(target_arch="wasm32")]
    let cells_ready=eye::tiles::retina::ready();
    #[cfg(not(target_arch="wasm32"))]
    let cells_ready=true;
    if s.cell_playing && s.mode == Mode::Atlas && s.micro && cells_ready {
        if s.cell_stress!=0 {
            s.cell_sev=(s.cell_sev+dt as f32/24.).min(1.);
            s.cell_playing=s.cell_sev<1.;
        }
        s.circulation.advance(dt,s.cell_stress,s.cell_sev);
        changed = true;
        tx.wake_after(Duration::from_millis(33));
    }
    if s.auto_rotate && s.mode == Mode::Atlas {
        s.orbit_yaw = (s.orbit_yaw + dt as f32 * 0.35).rem_euclid(std::f32::consts::TAU);
        changed = true;
        // Keep polling at display cadence so the live FPS readout stays fresh while rotating.
        tx.wake_after(Duration::from_millis(16));
    }
    if s.scenario_playing {
        s.play_accum += dt;
        if s.play_accum >= 0.10 {
            let step = s.play_accum;
            s.play_accum = 0.0;
            s.advance_playback(step);
            changed = true;
        }
        tx.wake_after(Duration::from_millis(100));
    }
    if s.tour_playing && s.tour_step.is_some() {
        s.tour_elapsed += dt;
        if s.tour_elapsed >= 10.0 {
            s.tour_elapsed = 0.0;
            let cur = s.tour_step.unwrap_or(0);
            if cur + 1 < tour_steps().len() {
                s.next_tour(true);
                changed = true;
            } else {
                s.tour_playing = false;
                changed = true;
            }
        }
        tx.wake_after(Duration::from_millis(250));
    }
    changed |= vision::poll(s,t,tx);
    if s.mode == Mode::Optics && s.optics_dirty {
        s.refresh_optics_if_needed();
        changed = true;
    }
    if s.mode == Mode::Flashes {
        if s.flash_playing {
            let next = s.flash_t + dt as f32 / raster::FLASH_SECONDS as f32;
            s.flash_t = if next >= 1.0 { 0.0 } else { next };
            s.flash_dirty = true;
            tx.wake_after(Duration::from_millis(55));
        }
        if s.flash_dirty {
            s.refresh_flash_caches();
            changed = true;
        }
    }
    changed
}

fn on_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // Global atlas shortcuts. While a sheet text field is focused, keys go to the field
    // first (Rune handles Escape/blur); sheet-dismiss on Escape runs once focus has left the field.
    if ev.is_command('k') && !tx.text_focused() {
        s.open_sheet(shell::SheetKind::Search);
        tx.focus("shell-search-input", true);
        tx.instant();
        return true;
    }
    // F2 is the bootstrap's Escape stand-in while a Rune text field is focused: Rune's
    // web text-field blur path re-enters the event loop, so index.html turns that Escape into
    // F2 before it reaches the field. Text fields ignore function keys; we close/blur cleanly.
    if matches!(ev.key, Key::Function(2)) {
        if s.ui.sheet.is_some() {
            // Defer the tree change out of the key event (Rune web text-field blur re-entrancy).
            s.queue_sheet_close(tx);
        } else {
            tx.blur();
        }
        return true;
    }
    if tx.text_focused() {
        return false;
    }
    if matches!(ev.key, Key::Escape) && s.ui.sheet.is_some() {
        s.ui.sheet = None;
        return true;
    }
    if let Key::Text(t) = &ev.key {
        if s.ui.clean && t.eq_ignore_ascii_case("h") {
            s.ui.clean = false;
            return true;
        }
    }
    if let Key::Text(t) = &ev.key {
        if t == "/" {
            s.open_sheet(shell::SheetKind::Search);
            tx.focus("shell-search-input", true);
            tx.instant();
            return true;
        }
        if t.eq_ignore_ascii_case("h") && s.ui.sheet.is_none() {
            s.toggle_clean();
            return true;
        }
        if t.eq_ignore_ascii_case("s") && s.ui.sheet.is_none() {
            s.save_moment();
            return true;
        }
        if s.body.active && t.eq_ignore_ascii_case("g") && s.ui.sheet.is_none() {
            s.toggle_view_labels();
            tx.instant();
            return true;
        }
        if s.body.active && t.eq_ignore_ascii_case("f") && s.ui.sheet.is_none() {
            body::atlas_recenter(s);
            tx.instant();
            return true;
        }
    }
    if s.body.active && matches!(ev.key, Key::Escape) && s.body.returning_from_story() {
        body::atlas_up(s);
        tx.instant();
        return true;
    }
    if s.body.active { return body::key(&mut s.body, &ev.key, tx); }
    if s.mode == Mode::Simulation && !s.help_open {
        match &ev.key {
            Key::Escape => { s.set_mode(Mode::Atlas); return true; }
            Key::Text(t) if t == " " => { s.simulation.toggle(); return true; }
            _ => {}
        }
    }
    match &ev.key {
        Key::Delete if s.mode == Mode::Atlas && !s.micro => {
            if let Some(id) = s.selected.take() {
                s.isolate = false;
                if !s.hidden.contains(&id) { s.toggle_structure_visibility(id); }
                s.hovered = None;
                return true;
            }
            false
        }
        Key::Escape => {
            if s.help_open {
                s.help_open = false;
                true
            } else if s.selected.is_some() {
                s.selected = None;
                s.isolate = false;
                true
            } else if s.tour_step.is_some() {
                s.exit_tour();
                true
            } else {
                false
            }
        }
        Key::Text(t) => match t.as_str() {
            "1" => { s.set_mode(Mode::Atlas); true }
            "2" => { s.set_mode(Mode::Vision); true }
            "3" => { s.set_mode(Mode::Decision); true }
            "4" => { s.set_mode(Mode::Flashes); true }
            "5" => { s.set_mode(Mode::Case); true }
            "6" => { s.set_mode(Mode::Optics); true }
            "7" => { s.set_mode(Mode::Simulation); true }
            " " => {
                if s.mode == Mode::Atlas && s.micro {
                    s.toggle_cell_play();
                    true
                } else if matches!(s.mode, Mode::Atlas | Mode::Vision) {
                    s.toggle_play();
                    true
                } else {
                    false
                }
            }
            "r" | "R" => {
                let on = !s.ray_tracing;
                s.set_ray_tracing(on);
                true
            }
            "l" | "L" => { s.toggle_labels(); true }
            "c" | "C" => {
                let v = if s.cutaway > 0.05 { 0.0 } else { 0.5 };
                s.set_cutaway(v);
                true
            }
            "e" | "E" => {
                let v = if s.explode > 0.05 { 0.0 } else { 0.6 };
                s.set_explode(v);
                true
            }
            "+" | "=" => { s.zoom_by(1.16); true }
            "-" | "_" => { s.zoom_by(1.0 / 1.16); true }
            "0" => { s.reset_zoom(); true }
            "?" => {
                s.ui.sheet = if s.ui.sheet == Some(shell::SheetKind::Help) { None } else { Some(shell::SheetKind::Help) };
                true
            }
            "[" | "]" if s.camera == state::CameraPreset::Section && s.mode == Mode::Atlas => {
                let step = if t == "]" { 0.5 } else { -0.5 };
                let v = s.slice_offset + step;
                s.set_slice_offset(v);
                true
            }
            _ => false,
        },
        _ => false,
    }
}

fn app() -> App<AppState> {
    App::new(AppSpec {
        title: "OCULUM — Anatomy atlas",
        size: (1280.0, 860.0),
        min_size: Some((320.0, 480.0)),
        init: || {
            #[cfg(target_arch = "wasm32")]
            let mut s = warm::state();
            #[cfg(not(target_arch = "wasm32"))]
            let mut s = AppState::new();
            shell::resume(&mut s);
            s
        },
        view,
        scenes: &[],
        fonts: fonts(),
        families: ("Geist", "ui-monospace"),
        setup: None,
        poll: Some(poll),
        on_key: Some(on_key),
    })
}

pub fn start() {
    let app = app();
    // The 3D stage is a canvas of its own behind this one (see `body/link.rs`).
    #[cfg(target_arch = "wasm32")]
    let app = app.window_options(rune::WindowOptions::default().transparent(true));
    #[cfg(target_arch = "wasm32")]
    {
        let handle = app.handle();
        body::set_waker(move || handle.wake());
    }
    #[cfg(target_arch = "wasm32")]
    let opened = app.handle();
    #[cfg(target_arch = "wasm32")]
    let app = app.cpu_first(if web::cpu_interface() { rune::CpuFirst::Only } else { rune::CpuFirst::Off }).on_frame_drawn(move |_rt| {
        if warm::opened() {
            // In a task of its own.
            let opened = opened.clone();
            wasm_bindgen_futures::spawn_local(async move {
                web::sleep(0).await;
                opened.update(|_, _| {});
            });
            return;
        }
        perf::frame();
        body::quality::drew();
    });
    #[cfg(target_arch = "wasm32")]
    {
        let handle = app.handle();
        web::before_update(move || handle.update(|s, _| shell::keep_for_update(s)));
    }
    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_of_the_page_does_something_in_the_app() {
        let page = include_str!("../../../apps/web/index.html");
        let wishes = page.split("data-wish=\"").skip(1).filter_map(|t| t.split('"').next()).map(String::from);
        let systems = body::ATLAS_SYSTEMS.iter().map(|s| format!("system:{}", s.key));
        let mut n = 0;
        for wish in wishes.chain(systems).filter(|w| w != "male") {
            let mut s = AppState::new();
            let before = (s.ui.sheet, s.body.variant, s.body.atlas_system);
            grant(&mut s, &wish);
            assert_ne!((s.ui.sheet, s.body.variant, s.body.atlas_system), before, "{wish}");
            n += 1;
        }
        assert!(n > 14, "{n}");
        let mut s = AppState::new();
        grant(&mut s, "system:unknown");
        assert_eq!(s.body.atlas_system, None);
    }
}
