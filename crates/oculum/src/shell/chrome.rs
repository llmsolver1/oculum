//! The shared atlas chrome: brand mark and wordmark, reference/workflow tabs, search
//! pill, utility buttons, bottom hints and the clean-mode restore affordance.

use rune::{Color, El, TextEdit, TextStyle, col, el, row, text};

use crate::state::{AppState, Mode};
use crate::theme::*;

use super::cards::{capsule, kbd, round_icon};
use super::icons::{CLOSE, EYE, HELP, MORE, SEARCH, SYSTEMS, ic};
use super::SheetKind;

/// Brand mark: warm ink ring with a peach core. Pressing returns to the whole-body atlas.
pub fn brand(s: &AppState, compact: bool) -> El {
    let _ = s;
    let mark = el()
        .size(if compact { 20.0 } else { 25.0 }, if compact { 20.0 } else { 25.0 })
        .center()
        .radius(14.0)
        .border(1.6, TEXT)
        .child(
            el()
                .size(if compact { 8.0 } else { 9.0 }, if compact { 8.0 } else { 9.0 })
                .radius(6.0)
                .fill(ACCENT),
        );
    let mut labels = col().gap(0.0).items_start().child(
        text("OCULUM")
            .font(display_style(if compact { 15.5 } else { 22.0 }, 480.0))
            .color(TEXT)
            .single_line(),
    );
    if !compact {
        labels = labels.child(
            text("ANATOMY ATLAS")
                .font(TextStyle::new(7.2, 620.0).tracking(1.6))
                .color(MUTED)
                .single_line(),
        );
    }
    row()
        .key("brand")
        .role("button")
        .label("OCULUM · return to the whole-body atlas")
        .focusable(true)
        .h(if compact { 34.0 } else { 42.0 })
        .px(if compact { 2.0 } else { 4.0 })
        .gap(if compact { 5.0 } else { 9.0 })
        .center_y()
        .radius(14.0)
        .hover_fill(CARD.alpha(0.35))
        .child(mark)
        .child(labels)
        .on_press(|s: &mut AppState| crate::body::show_body(s))
}

fn tab(label: &'static str, active: bool, compact: bool, on_press: impl Fn(&mut AppState) + 'static) -> El {
    let ink = if active { TEXT } else { PANEL_TEXT };
    col()
        .role("button")
        .label(label)
        .focusable(true)
        .h(34.0)
        .px(if compact { 4.0 } else { 8.0 })
        .gap(3.0)
        .justify_end()
        .radius(8.0)
        .hover_fill(CARD.alpha(0.35))
        .child(
            text(label)
                .font(style(if compact { 11.4 } else { 13.0 }, if active { 600.0 } else { 450.0 }))
                .color(ink)
                .single_line(),
        )
        .child(
            el()
                .w_full()
                .h(2.0)
                .radius(1.0)
                .fill(if active { ACCENT } else { Color::TRANSPARENT }),
        )
        .on_press(move |s: &mut AppState| on_press(s))
}

fn mode_tab_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Atlas => "Eye",
        Mode::Vision => "Vision Lab",
        Mode::Case => "Case",
        Mode::Optics => "Optics",
        Mode::Decision => "Differential",
        Mode::Flashes => "Flashes",
        Mode::Simulation => "Simulation",
    }
}

/// Reference/workflow tabs. Desktop shows the five primary destinations; phones keep the
/// two-tab Body/Eye pair plus the active clinical tab (mirroring the site's compact tabs).
pub fn tabs(s: &AppState, w: f32) -> El {
    let compact = w < 760.0;
    let body_active = s.body.active;
    let mut t = row().gap(if compact { 0.0 } else { 4.0 }).center_y();
    t = t.child(tab("Body", body_active, compact, |s| crate::body::show_body(s)));
    t = t.child(tab(
        "Eye",
        !body_active && s.mode == Mode::Atlas,
        compact,
        |s| super::activate_mode(s, Mode::Atlas),
    ));
    if !compact {
        for (label, mode) in [
            ("Vision", Mode::Vision),
            ("Case", Mode::Case),
            ("Optics", Mode::Optics),
        ] {
            t = t.child(tab(label, !body_active && s.mode == mode, false, move |s| {
                super::activate_mode(s, mode)
            }));
        }
    } else if !body_active && !matches!(s.mode, Mode::Atlas) {
        let active = s.mode;
        t = t.child(tab(mode_tab_label(active), true, true, move |s| {
            super::activate_mode(s, active)
        }));
    }
    t
}

fn open_search(s: &mut AppState, tx: &mut rune::Tx) {
    s.ui.sheet = Some(SheetKind::Search);
    s.ui.search_query = TextEdit::new("");
    tx.focus("shell-search-input", true);
    tx.instant();
}

/// Search pill (desktop) or round icon (phone).
pub fn search_button(s: &AppState, w: f32) -> El {
    let _ = s;
    let compact = w < 760.0;
    if compact {
        return round_icon(&SEARCH, "Search anatomy", false, |s| {
            s.ui.sheet = Some(SheetKind::Search);
            s.ui.search_query = TextEdit::new("");
        });
    }
    capsule(
        row()
            .key("search-pill")
            .role("button")
            .label("Search anatomy")
            .focusable(true)
            .h(38.0)
            .w(232.0)
            .px(12.0)
            .gap(8.0)
            .center_y()
            .radius(19.0)
            .child(ic(&SEARCH, 16.0, PANEL_TEXT))
            .child(text("Search anatomy").font(style(12.2, 450.0)).color(PANEL_TEXT).grow(1.0).min_w(0.0).single_line())
            .child(kbd("Ctrl K")),
    )
    .hover_fill(CARD_HI)
    .on_press(|s: &mut AppState, tx: &mut rune::Tx| open_search(s, tx))
}

pub fn help_button() -> El {
    round_icon(&HELP, "How to explore", false, |s| s.ui.sheet = Some(SheetKind::Help))
}

pub fn more_button(s: &AppState) -> El {
    let active = matches!(s.ui.sheet, Some(SheetKind::More));
    round_icon(&MORE, "More options", active, |s| {
        s.ui.sheet = if s.ui.sheet == Some(SheetKind::More) { None } else { Some(SheetKind::More) };
    })
}

/// Shared masthead used by the eye/clinical workspace and injected into the body workspace.
pub fn masthead(s: &AppState, w: f32) -> El {
    let compact = w < 760.0;
    let mut m = row()
        .key("masthead")
        .w_full()
        .h(52.0)
        .px(if compact { 6.0 } else { 20.0 })
        .gap(if compact { 2.0 } else { 10.0 })
        .center_y()
        .child(brand(s, compact))
        .child(tabs(s, w));
    m = m.child(el().grow(1.0));
    m = m.child(search_button(s, w));
    m = m.child(help_button());
    m = m.child(more_button(s));
    // Subtle warm hairline under the floating masthead.
    m.child(el().absolute(0.0, 51.0).w_full().h(1.0).fill(BORDER.alpha(0.55)))
}

/// Contextual bottom hint for each workspace.
pub fn hint_text(s: &AppState) -> &'static str {
    if s.body.active {
        return "Select a structure or zoom closer  ·  Drag to rotate";
    }
    match s.mode {
        Mode::Atlas if s.micro => "Pinch or scroll to zoom  ·  Tap a cell structure  ·  Drag to rotate",
        Mode::Atlas if s.camera == crate::state::CameraPreset::Section => "Slide slices with [ ] or the scroll bar  ·  Click to identify",
        Mode::Atlas => "Drag to rotate  ·  Scroll or pinch to zoom  ·  Click a structure",
        Mode::Vision => "Play or scrub the episode  ·  Perimetry maps are illustrative",
        Mode::Case => "Scroll the dossier  ·  Filter hypotheses by evidence tier",
        Mode::Optics => "Adjust axial length, accommodation and pupil  ·  Watch the ray focus",
        Mode::Decision => "Answer the three triage questions  ·  Branches are curated teaching notes",
        Mode::Flashes => "Play the mechanism  ·  Compare the perceived field with the circuit",
        Mode::Simulation => "Interact with the simulation  ·  Esc returns to the eye",
    }
}

/// Bottom-centre hint capsule.
fn compact_hint_text(s: &AppState) -> &'static str {
    if s.body.active {
        return "Tap a part or zoom in  ·  Drag to rotate";
    }
    match s.mode {
        Mode::Atlas if s.micro => "Pinch to zoom  ·  Tap a cell structure",
        Mode::Atlas if s.camera == crate::state::CameraPreset::Section => "Slide slices with [ ]  ·  Tap to identify",
        Mode::Atlas => "Drag · Pinch to zoom · Tap a structure",
        Mode::Vision => "Play or scrub the episode",
        Mode::Case => "Scroll the dossier · Filter hypotheses",
        Mode::Optics => "Adjust the eye · Watch the rays focus",
        Mode::Decision => "Answer the three triage questions",
        Mode::Flashes => "Play the mechanism · Compare the field",
        Mode::Simulation => "Interact · Esc returns to the eye",
    }
}

pub fn hint(s: &AppState, w: f32, h: f32) -> El {
    let compact = w < 760.0;
    capsule(
        row()
            .h(if compact { 32.0 } else { 36.0 })
            .px(if compact { 11.0 } else { 16.0 })
            .center_y()
            .radius(18.0)
            .child(
                text(if compact { compact_hint_text(s) } else { hint_text(s) })
                    .font(style(if compact { 10.2 } else { 11.6 }, 450.0))
                    .color(PANEL_TEXT)
                    .single_line(),
            ),
    )
    .absolute(0.0, h - if compact { 44.0 } else { 44.0 })
    .w_full()
    .justify_center()
}

/// Live-values readout (zoom, mode, quality) shown when toggled from More.
pub fn live_chip(s: &AppState, w: f32, _h: f32) -> El {
    let readout = if s.body.active {
        format!("Body atlas · {} layers · quality {}", crate::body::LAYERS.len(), s.quality.label())
    } else {
        format!(
            "{} · zoom {:.2}× · {} · {}",
            s.mode.label(),
            s.zoom,
            s.quality.label(),
            if s.ray_tracing { "heavy mode" } else { "standard" }
        )
    };
    capsule(
        row()
            .h(30.0)
            .px(11.0)
            .center_y()
            .gap(7.0)
            .radius(15.0)
            .child(el().size(6.0, 6.0).radius(3.0).fill(GREEN))
            .child(text(readout).font(style(10.2, 500.0)).color(PANEL_TEXT).single_line()),
    )
    .absolute(if w < 760.0 { 10.0 } else { 20.0 }, if w < 760.0 { 92.0 } else { 72.0 })
}

/// Live performance / frame-view overlay: FPS, frame time, long tasks, CPU/heap,
/// render path, GPU adapter and worker/scene timings. Toggled from More options.
pub fn frame_view(s: &AppState, w: f32, h: f32) -> El {
    let data: serde_json::Value = serde_json::from_str(&crate::frame_perf_json())
        .unwrap_or(serde_json::Value::Null);
    let n = |v: &serde_json::Value| v.as_f64().unwrap_or(0.);
    let stats = |key: &str| -> (f64, f64, f64) {
        let a = &data[key];
        (n(&a[0]), n(&a[1]), n(&a[2]))
    };
    let ms = |v: f64| {
        if v >= 1000. { format!("{:.1}s", v / 1000.) } else if v >= 10. { format!("{:.0}ms", v) } else { format!("{:.1}ms", v) }
    };
    let (fps, avg, max) = (n(&data["fps"]), n(&data["avg"]), n(&data["max"]));
    let (long_last, long_max) = (n(&data["longLast"]), n(&data["longMax"]));
    let cores = n(&data["cores"]);
    let dpr = n(&data["dpr"]);
    let (vw, vh) = (n(&data["w"]), n(&data["h"]));
    let heap = if let Some(a) = data["heap"].as_array().filter(|a| a.len() >= 2) {
        format!("heap {:.0}/{:.0}M", n(&a[0]), n(&a[1]))
    } else {
        "heap n/a".to_string()
    };
    let body_frame = stats("bodyFrame");
    let body_apply = stats("bodyApply");
    let body_job = stats("bodyJob");
    let body_fail = stats("bodyFail");
    let body_ready = stats("bodyReady");
    let body_release = stats("bodyRelease");
    let software_mark = stats("software");
    let scene_res = stats("sceneResolved");
    let scene_job = stats("sceneJob");
    let scene_fail = stats("sceneFail");
    let scene_ready = stats("sceneReady");
    let thumb = stats("thumb");
    let (mut adapter, worker_state, software_flag) = crate::body::backend_info();
    if adapter.is_empty() { adapter = "WebGPU".into(); }
    if adapter.chars().count() > 34 {
        adapter = adapter.chars().take(31).collect::<String>() + "…";
    }
    let software = software_flag || software_mark.1 > 0.5;
    let path = match worker_state {
        2 => "shared worker",
        1 => "worker starting",
        3 => "window fallback",
        _ => if body_ready.0 > 0. { "shared worker" } else { "window" },
    };
    let mode = if s.body.active { "atlas" } else { s.mode.label() };
    let dot = if fps >= 45. { GREEN } else if fps >= 20. { ACCENT } else { WARN };
    let width = 296.0_f32.min((w - 16.0).max(220.0));
    let value_w = width - 72.0;
    let row_ = |label: &str, value: String| {
        row().w_full().gap(6.0).center_y()
            .child(text(label).font(style(8.6, 650.0)).color(MUTED).w(54.0).single_line())
            .child(text(value).font(style(9.4, 500.0)).color(PANEL_TEXT).w(value_w).single_line())
    };
    let height = 154.0;
    let x = (w - width - 12.0).max(8.0);
    let y = if s.body.active {
        // Sit just above the atlas controls in the bottom-right corner.
        (h - 114.0 - height - 8.0).max(64.0).min((h - height - 8.0).max(8.0))
    } else {
        (h - height - 12.0).max(8.0)
    };
    col()
        .key("frame-view")
        .absolute(x, y)
        .w(width)
        .max_w(width)
        .gap(2.0)
        .padding(9.0)
        .radius(11.0)
        .clip_rounded(11.0)
        .fill(Color::srgb(0x080b10).alpha(0.88))
        .border(1.0, BORDER_HI)
        .shadow(2.0, 18.0, Color::srgb(0x000000).alpha(0.45))
        .inert()
        .child(
            row().w_full().gap(5.0).center_y()
                .child(el().size(6.0, 6.0).radius(3.0).fill(dot))
                .child(text("FRAME VIEW").font(style(8.6, 680.0).tracking(1.2)).color(ACCENT_INK).single_line())
                .child(text(format!("· {}", path)).font(style(8.8, 550.0)).color(MUTED).grow(1.0).min_w(0.0).single_line()),
        )
        .child(row_("FRAME", format!("{:.0} fps · avg {} · max {}", fps, ms(avg), ms(max))))
        .child(row_("CPU", format!("{:.0} cores · long {} / {} · {}", cores, ms(long_last), ms(long_max), heap)))
        .child(row_("FRONTEND", format!("Rune {} · {:.2}× dpr · {:.0}×{:.0} · {} frames", mode, dpr, vw, vh, n(&data["frames"]))))
        .child(row_("BACKEND", format!("{} jobs · frame {} max {} · apply {}", body_job.0, ms(body_frame.1), ms(body_frame.2), ms(body_apply.2))))
        .child(row_("WORKER", format!("{} failed · {} released · {} thumbs stored", body_fail.0, body_release.0, thumb.0)))
        .child(row_("GUIDE", format!("{} jobs · {} ready · frame {} · {} failed", scene_job.0, scene_ready.0, ms(scene_res.1), scene_fail.0)))
        .child(row_("GPU", format!("{} · {}", adapter, if software { "software" } else { "hardware" })))
}

/// Reference-body locator chip shown when toggled from More.
pub fn locator_chip(s: &AppState, w: f32) -> El {
    let label = if s.body.active {
        "Reference body · BodyParts3D 4.0 · adult male · HRA female pelvis layer"
    } else {
        "Reference eye · procedural 24 mm · population-average anatomy"
    };
    capsule(
        row()
            .h(30.0)
            .px(11.0)
            .center_y()
            .gap(7.0)
            .radius(15.0)
            .child(ic(&SYSTEMS, 14.0, ACCENT_INK))
            .child(
                text(label)
                    .font(style(10.2, 500.0))
                    .color(PANEL_TEXT)
                    .max_w((w - 48.0).max(160.0))
                    .single_line(),
            ),
    )
    .absolute(if w < 760.0 { 10.0 } else { 20.0 }, if w < 760.0 { 128.0 } else { 108.0 })
}

/// Clean-mode (controls hidden) restore affordance. Double-press or the pill restores chrome;
/// `H` is handled by the keyboard hook.
pub fn clean_restore(w: f32, h: f32) -> El {
    let card = capsule(
        row()
            .role("button")
            .label("Restore controls")
            .focusable(true)
            .h(38.0)
            .px(14.0)
            .center_y()
            .gap(8.0)
            .radius(19.0)
            .child(ic(&EYE, 16.0, PANEL_TEXT))
            .child(text("Hide controls · press H or double-tap to restore").font(style(11.0, 500.0)).color(PANEL_TEXT)),
    )
    .on_double_press(|s: &mut AppState, tx: &mut rune::Tx| {
        s.ui.clean = false;
        tx.instant();
    })
    .on_press(|s: &mut AppState| s.ui.clean = false);
    el()
        .key("clean-mode")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .on_double_press(|s: &mut AppState, tx: &mut rune::Tx| {
            s.ui.clean = false;
            tx.instant();
        })
        .child(card.absolute((w - 360.0).max(8.0) * 0.5, h - 58.0))
}

/// Loading / transition splash shown while the first content blocks are being fetched.
/// (Boot HTML shows the full splash; this is the in-app determinate progress line.)
pub fn preparing_chip(s: &AppState, w: f32, _h: f32) -> Option<El> {
    let st = s.blocks.stats();
    if st.cached + st.ready > 0 || st.loading + st.queued == 0 {
        return None;
    }
    let label = if st.loading > 0 { "Preparing the anatomy" } else { "Preparing the anatomy" };
    let width = (w - 40.0).min(320.0);
    Some(
        capsule(
            col()
                .w(width)
                .padding(12.0)
                .gap(7.0)
                .radius(18.0)
                .child(
                    row().w_full().center_y().gap(7.0)
                        .child(el().size(7.0, 7.0).radius(3.5).fill(ACCENT))
                        .child(text(label).font(style(11.6, 500.0)).color(TEXT).grow(1.0))
                        .child(text(format!("{}%", (st.fraction() * 100.0) as i32)).font(style(10.4, 550.0)).color(ACCENT_INK)),
                )
                .child(super::cards::progress_line(st.fraction(), width - 24.0, 3.0, ACCENT)),
        )
        .absolute(if w < 760.0 { 12.0 } else { 22.0 }, 64.0),
    )
}

/// Tiny fullscreen/close icon helper for callers.
pub fn close_icon() -> El {
    ic(&CLOSE, 16.0, PANEL_TEXT)
}


/// Compact phone mode bar under the masthead: the two reachable side sheets for every
/// clinical workspace (mirrors the site's systems chip under the mobile masthead).
pub fn phone_mode_bar(s: &AppState, _w: f32) -> El {
    let layer_open = s.phone_sheet == 1;
    let detail_open = s.phone_sheet == 2;
    let chip = |label: &'static str, active: bool, action: fn(&mut AppState)| {
        el()
            .role("button")
            .label(label)
            .focusable(true)
            .h(34.0)
            .px(11.0)
            .center_y()
            .radius(17.0)
            .fill(if active { ACCENT_DIM } else { PANEL.alpha(0.82) })
            .border(1.0, if active { ACCENT.alpha(0.55) } else { BORDER })
            .hover_fill(CARD_HI)
            .child(text(label).font(style(11.0, 560.0)).color(if active { ACCENT_INK } else { PANEL_TEXT }))
            .on_press(move |s: &mut AppState| action(s))
    };
    row()
        .key("phone-mode-bar")
        .absolute(8.0, 54.0)
        .gap(6.0)
        .child(chip("Systems", layer_open, |s| {
            s.phone_sheet = if s.phone_sheet == 1 { 0 } else { 1 };
        }))
        .child(chip("Details", detail_open, |s| {
            s.phone_sheet = if s.phone_sheet == 2 { 0 } else { 2 };
        }))
        .child(
            text(mode_short(s))
                .font(style(10.0, 500.0))
                .color(MUTED)
                .px(4.0)
                .single_line(),
        )
}

fn mode_short(s: &AppState) -> &'static str {
    if s.body.active {
        "Body atlas"
    } else if s.mri.is_some() {
        "Orbital MRI"
    } else {
        mode_tab_label(s.mode)
    }
}

/// Hidden on wide screens; place inside a root stack when `w < 760`.
pub fn phone_mode_bar_for(_w: f32) -> bool {
    true
}
