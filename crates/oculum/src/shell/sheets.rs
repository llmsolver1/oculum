//! Overlay sheets: Search, More menu, How to explore, Controls, Graphics, Reference body,
//! About, the complete Credits register, Reference reader, Explore journeys, Saved moments and
//! Blocks/cache. Every sheet is a pure view over `AppState` + the ui state.

use rune::{Color, El, TextEdit, TextStyle, col, el, row, text, text_input};

use crate::blocks::{Group, Scheduler};
use crate::state::{AppState, Mode, Quality, tour_steps};
use crate::theme::*;

use super::cards::{
    close_button, dot, kbd, menu_row, menu_rule, progress_line, round_icon, scrolling,
    section_chips, sheet_heading, term_row,
};
use super::content::{self, Block, Section};
use super::icons::*;
use super::search::{self, Hit, SearchHit};
use super::SheetKind;

/* ------------------------------ shared frame ------------------------------ */

fn scrim(sheet: SheetKind) -> impl Fn(&mut AppState) + 'static {
    move |s: &mut AppState| {
        if s.ui.sheet == Some(sheet) {
            s.ui.sheet = None;
        }
    }
}

fn phone(u: f32) -> bool {
    u < 760.0
}

/// Floating card over a dimmed stage scrim.
fn floating(sheet: SheetKind, w: f32, h: f32, x: f32, y: f32, card_w: f32, card_h: Option<f32>, content: El) -> El {
    let mut card = col()
        .on_background_press(|_: &mut AppState| {})
        .absolute(x, y)
        .w(card_w)
        .min_w(0.0)
        .radius(if phone(w) { 24.0 } else { 22.0 })
        .clip_rounded(if phone(w) { 24.0 } else { 22.0 })
        .padding(if phone(w) { 14.0 } else { 16.0 })
        .gap(8.0)
        .fill(PANEL.alpha(0.94))
        .backdrop_blur(crate::body::quality::blur(30.0))
        .border(1.0, BORDER_HI)
        .shadow(4.0, 28.0, Color::srgb(0x000000).alpha(0.5));
    if let Some(ch) = card_h {
        card = card.h(ch).max_h(ch);
    }
    el()
        .key("sheet-layer")
        .absolute(0.0, 0.0)
        .w(w)
        .h(h)
        .child(
            el().absolute(0.0, 0.0).w(w).h(h)
                .fill(Color::srgb(0x020305).alpha(0.52))
                .on_press(scrim(sheet)),
        )
        .child(card.child(content))
}

/// Bottom sheet for phones (full-width minus margins, safe-area padded, capped height).
fn bottom_sheet(sheet: SheetKind, w: f32, h: f32, max_frac: f32, content: El) -> El {
    let card_w = w - 16.0;
    let max_h = h * max_frac;
    let card = col()
        .on_background_press(|_: &mut AppState| {})
        .absolute(8.0, (h - max_h).max(52.0))
        .w(card_w)
        .max_h(max_h)
        .radius(24.0)
        .clip_rounded(24.0)
        .padding(14.0)
        .pb(18.0)
        .gap(8.0)
        .fill(PANEL.alpha(0.96))
        .backdrop_blur(crate::body::quality::blur(30.0))
        .border(1.0, BORDER_HI)
        .shadow(4.0, 28.0, Color::srgb(0x000000).alpha(0.55));
    el()
        .key("sheet-layer")
        .absolute(0.0, 0.0)
        .w(w)
        .h(h)
        .child(
            el().absolute(0.0, 0.0).w(w).h(h)
                .fill(Color::srgb(0x020305).alpha(0.55))
                .on_press(scrim(sheet)),
        )
        .child(card.child(content))
}

/// Top-right anchored popover (Help on desktop, like the site's "How to explore" card).
fn popover(sheet: SheetKind, w: f32, h: f32, card_w: f32, content: El) -> El {
    let x = (w - card_w - 22.0).max(8.0);
    floating(sheet, w, h, x, 62.0, card_w, Some((h - 86.0).max(220.0)), content)
}

/* ---------------------------------- entry --------------------------------- */

pub fn overlay(s: &AppState, sheet: SheetKind, w: f32, h: f32) -> El {
    match sheet {
        SheetKind::Search => search_sheet(s, w, h),
        SheetKind::More => more_sheet(s, w, h),
        SheetKind::Help => help_sheet(s, w, h),
        SheetKind::Controls => controls_sheet(s, w, h),
        SheetKind::Graphics => graphics_sheet(s, w, h),
        SheetKind::Reference => reference_sheet(s, w, h),
        SheetKind::Credits => credits_sheet(s, w, h),
        SheetKind::Reader => reader_sheet(s, w, h),
        SheetKind::Explore => explore_sheet(s, w, h),
        SheetKind::Saved => saved_sheet(s, w, h),
        SheetKind::Blocks => blocks_sheet(s, w, h),
        SheetKind::About => about_sheet(s, w, h),
        SheetKind::BodyLayers => body_layers_sheet(s, w, h),
    }
}

/* --------------------------------- search --------------------------------- */

fn hit_icon(hit: &Hit) -> (&'static rune::Icon, Color) {
    match hit {
        Hit::Mode(mode) => match mode {
            Mode::Atlas => (&EYE, Color::srgb(0xb9c3cc)),
            Mode::Vision => (&EYE, Color::srgb(0x8fb6c9)),
            Mode::Case => (&BOOK, Color::srgb(0xd6b39a)),
            Mode::Optics => (&SPARK, Color::srgb(0xf2c2a4)),
            Mode::Decision => (&COMPASS, Color::srgb(0xc6b28f)),
            Mode::Flashes => (&PULSE, Color::srgb(0xe2a16c)),
            Mode::Simulation => (&SPARK, Color::srgb(0xd6b39a)),
        },
        Hit::BodyAtlas => (&HEART_ORGAN, Color::srgb(0xd9756b)),
        Hit::Sheet(sheet) => match sheet {
            SheetKind::Search => (&SEARCH, Color::srgb(0xd9d5cf)),
            SheetKind::Help | SheetKind::Controls => (&HELP, Color::srgb(0xd9d5cf)),
            SheetKind::Credits | SheetKind::Reader => (&BOOK, Color::srgb(0xf2c2a4)),
            SheetKind::Explore => (&COMPASS, Color::srgb(0xe2b28c)),
            SheetKind::Saved => (&BOOKMARK, Color::srgb(0xe2b28c)),
            SheetKind::Reference | SheetKind::BodyLayers => (&LAYERS, Color::srgb(0xc9b8a2)),
            SheetKind::Graphics => (&SLIDERS, Color::srgb(0xc9b8a2)),
            SheetKind::Blocks => (&DOWNLOAD, Color::srgb(0xc9b8a2)),
            _ => (&INFO, Color::srgb(0xc9b8a2)),
        },
        Hit::System(_) => (&SYSTEMS, Color::srgb(0xe6b08e)),
        Hit::EyeStructure(_) => (&EYE, Color::srgb(0xb7b2aa)),
        Hit::BodyPart(idx) => {
            let layer = crate::body::catalog().parts.get(*idx).map(|p| p.layer).unwrap_or(0);
            let (icon_, col) = match layer {
                3 | 4 | 5 => (&HEART_ORGAN, Color::srgb(0xd9756b)),
                7 => (&LUNG_ORGAN, Color::srgb(0xe5a59b)),
                6 | 15 => (&BRAIN_ORGAN, Color::srgb(0xd6b39a)),
                8 => (&STOMACH_ORGAN, Color::srgb(0xde9a82)),
                9 => (&KIDNEY_ORGAN, Color::srgb(0xc98673)),
                0 => (&SKULL_ORGAN, Color::srgb(0xe7dcc2)),
                1 => (&MUSCLE_ORGAN, Color::srgb(0xc96f62)),
                _ => (&TAG, Color::srgb(0xd6b39a)),
            };
            (icon_, col)
        }
        Hit::Tour(_) => (&COMPASS, Color::srgb(0xe2b28c)),
        Hit::OpenSaved(_) => (&BOOKMARK, Color::srgb(0xe2b28c)),
    }
}

fn search_result_row(hit: SearchHit, active: bool) -> El {
    let (icon_, color_) = hit_icon(&hit.hit);
    let hit2 = hit.hit.clone();
    let title2 = hit.title.clone();
    row()
        .role("button")
        .label(hit.title.clone())
        .focusable(true)
        .w_full()
        .min_h(52.0)
        .px(12.0)
        .gap(13.0)
        .center_y()
        .radius(13.0)
        .fill(if active { Color::srgb(0x343232).alpha(0.78) } else { Color::TRANSPARENT })
        .hover_fill(Color::srgb(0x2a2a2c).alpha(0.72))
        .child(el().size(34.0, 34.0).center().child(ic(icon_, 27.0, color_)))
        .child(
            col().grow(1.0).min_w(0.0).gap(1.0)
                .child(
                    text(hit.title)
                        .font(display_style(18.5, 420.0))
                        .color(Color::srgb(0xf4f0ea))
                        .single_line(),
                )
                .child(
                    text(hit.subtitle)
                        .font(TextStyle::new(11.4, 430.0).family(rune::Family::Named("Source Sans 3")))
                        .color(Color::srgb(0x9da3ad))
                        .single_line(),
                ),
        )
        .child(ic(&CHEVRON_RIGHT, 15.0, Color::srgb(0x7b818c)))
        .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
            let hit = hit2.clone();
            if let Hit::BodyPart(idx) = hit {
                s.ui.sheet = None;
                crate::body::atlas_open_part(s, idx, Some(title2.clone()), false);
            } else {
                let close = search::activate(s, hit);
                if close {
                    s.ui.sheet = None;
                }
            }
            tx.instant();
        })
}

fn search_sheet(s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let card_w = (w - 24.0).min(594.0);
    let x = (w - card_w) * 0.5;
    let card_h = if compact { (h - 108.0).max(300.0) } else { (h - 78.0).clamp(360.0, 700.0) };
    let y = if compact { 50.0 } else { ((h - card_h) * 0.45).max(24.0) };
    let query = s.ui.search_query.text.clone();
    let hits = search::search(s, &query);
    let close = el()
        .role("button")
        .label("Close")
        .focusable(true)
        .size(34.0, 34.0)
        .center()
        .radius(17.0)
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.10))
        .child(ic(&CLOSE, 17.0, Color::srgb(0xd9d5cf)))
        .on_press(|s: &mut AppState| s.ui.sheet = None);
    let header = row()
        .w_full()
        .items_center()
        .px(8.0)
        .child(
            text("Search the atlas")
                .font(display_style(if compact { 22.0 } else { 21.0 }, 420.0))
                .color(Color::srgb(0xfaf8f4))
                .grow(1.0)
                .single_line(),
        )
        .child(close);
    let mut input_row = row()
        .w_full()
        .h(46.0)
        .gap(12.0)
        .center_y()
        .px(10.0)
        .child(ic(&SEARCH, 20.0, Color::srgb(0xc0c2c8)))
        .child(
            text_input(&s.ui.search_query, TextStyle::new(15.0, 430.0).family(rune::Family::Named("Source Sans 3")))
                .key("shell-search-input")
                .label("Search anatomy, systems, values and sheets")
                .placeholder("Name, structure or ID", Color::srgb(0x777c87))
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .h(40.0)
                .padding(0.0)
                .fill(Color::TRANSPARENT)
                .border(0.0, Color::TRANSPARENT)
                .color(Color::srgb(0xf2eee8))
                .on_edit(|s: &mut AppState| &mut s.ui.search_query),
        );
    if !query.trim().is_empty() {
        input_row = input_row.child(
            el()
                .role("button")
                .label("Clear search")
                .focusable(true)
                .h(30.0)
                .px(8.0)
                .center()
                .radius(8.0)
                .hover_fill(Color::srgb(0xfff2e4).alpha(0.08))
                .child(
                    text("Clear")
                        .font(TextStyle::new(12.0, 450.0).family(rune::Family::Named("Source Sans 3")))
                        .color(Color::srgb(0xb9b4ad))
                        .single_line(),
                )
                .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
                    s.ui.search_query = TextEdit::new("");
                    tx.focus("shell-search-input", true);
                    tx.instant();
                }),
        );
    }
    let field = col().w_full().gap(2.0).child(input_row).child(
        el().w_full().h(1.0).mx(10.0).fill(Color::srgb(0xfff9f0).alpha(0.38)),
    );
    let mut list = col().w_full().min_h(0.0).gap(2.0).padding(4.0);
    if hits.is_empty() {
        list = list.child(
            col().w_full().padding(22.0).gap(5.0)
                .child(text("No matches").font(display_style(21.0, 420.0)).color(TEXT))
                .child(para("Try a structure name (heart, iris, femur), a sheet (graphics, credits) or a mode (Vision Lab).", 12.0, MUTED)),
        );
    } else {
        for (i, hit) in hits.into_iter().enumerate() {
            list = list.child(search_result_row(hit, i == 0));
        }
    }
    let card = col()
        .key("search-modal")
        .absolute(x, y)
        .w(card_w)
        .h(card_h)
        .radius(20.0)
        .clip_rounded(20.0)
        .fill(Color::srgb(0x191b20).alpha(0.985))
        .backdrop_blur(crate::body::quality::blur(28.0))
        .border(1.0, Color::srgb(0xf2e8da).alpha(0.085))
        .shadow(6.0, 32.0, Color::srgb(0x000000).alpha(0.50))
        .padding(16.0)
        .gap(8.0)
        .child(header)
        .child(field)
        .child(
            scrolling(
                "shell-search-results".to_string(),
                list.max_h((card_h - 140.0).max(100.0)),
            ),
        );
    el()
        .key("sheet-layer")
        .absolute(0.0, 0.0)
        .w(w)
        .h(h)
        .child(
            el().absolute(0.0, 0.0).w(w).h(h)
                .fill(Color::srgb(0x04070b).alpha(0.79))
                .on_press(scrim(SheetKind::Search)),
        )
        .child(card)
}

/* ---------------------------------- more ---------------------------------- */

fn more_sheet(s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let q = s.quality.label().to_string();
    let labels = if s.view_labels() { "On" } else { "Off" };
    let locator = if s.ui.show_locator { "On" } else { "Off" };
    let live = if s.ui.show_live { "On" } else { "Off" };
    let frame = if s.ui.show_frame { "On" } else { "Off" };
    let listen = if s.sound { "On" } else { "Off" };
    let body_hint = if s.body.active {
        if s.body.variant == 1 { "BodyParts3D · Female reference" } else { "BodyParts3D · Male reference" }
    } else { "Procedural eye · 24 mm" };

    let mut list = col().w_full().gap(1.0);
    list = list
        .child(menu_row(&REFERENCE, "Reference body", Some(body_hint.to_string()), None, |s| {
            s.ui.sheet = Some(SheetKind::Reference);
        }))
        .child(menu_row(&SPARK, "Female reference", Some("Switch the whole-body model between male and female".into()), Some(if s.body.variant == 1 { "On".into() } else { "Off".into() }), |s| {
            crate::body::atlas_set_variant(s, if s.body.variant == 1 { 0 } else { 1 });
        }))
        .child(menu_row(&BOOKMARK, "Saved moments", None, Some(format!("{}", s.ui.saved.len())), |s| {
            s.ui.sheet = Some(SheetKind::Saved);
        }))
        .child(menu_rule())
        .child(menu_row(&TAG, "Anatomical labels", None, Some(labels.to_string()), |s| {
            s.toggle_view_labels();
        }))
        .child(menu_row(&LAYERS, "Body layers", Some("Toggle reference layers".into()), None, |s| {
            s.ui.sheet = Some(SheetKind::BodyLayers);
        }))
        .child(menu_row(&LOCATOR, "Body locator", None, Some(locator.to_string()), |s| {
            s.ui.show_locator = !s.ui.show_locator;
        }))
        .child(menu_row(&PULSE, "Live values", None, Some(live.to_string()), |s| {
            s.ui.show_live = !s.ui.show_live;
        }))
        .child(menu_row(&SPARK, "Frame view", Some("Live FPS, frame time, CPU, GPU and worker diagnostics (bottom-right overlay)".into()), Some(frame.to_string()), |s| {
            s.ui.show_frame = !s.ui.show_frame;
        }))
        .child(menu_row(&SOUND, "Listen to the model", Some("Synthesised cues follow the body clock.".into()), Some(listen.to_string()), |s| {
            s.sound = !s.sound;
            if s.sound {
                crate::picking::tick();
            }
        }))
        .child(menu_row(&SPARK, "Model style", Some("Realistic · Textbook · Porcelain (explicit choices)".into()), Some(["Realistic", "Textbook", "Porcelain"][s.body.style.min(2)].to_string()), |s| {
            s.body.style = (s.body.style + 1) % 3;
        }))
        .child(menu_row(&SLIDERS, "Graphics", Some("Low · Balanced · High".into()), Some(q), |s| {
            s.ui.sheet = Some(SheetKind::Graphics);
        }))
        .child(menu_row(&FULLSCREEN, "Full screen", None, None, |s| {
            s.ui.sheet = None;
            crate::toggle_fullscreen_native_safe();
        }))
        .child(menu_row(&CLEAN, "Hide controls", Some("Double-tap or press H to bring the controls back.".into()), None, |s| {
            s.ui.clean = true;
            s.ui.sheet = None;
        }))
        .child(menu_rule())
        .child(menu_row(&HELP, "Controls and shortcuts", None, None, |s| {
            s.ui.sheet = Some(SheetKind::Controls);
        }))
        .child(menu_row(&INFO, "About and credits", None, None, |s| {
            s.ui.sheet = Some(SheetKind::About);
        }))
        .child(menu_rule())
        .child(menu_row(&COMPASS, "Explore journeys", Some("Clinical workspaces · study tools".into()), None, |s| {
            s.ui.sheet = Some(SheetKind::Explore);
        }))
        .child(menu_row(&LAYERS, "Classic study workspace", Some("Slice view · compare · add · layers · imaging · library".into()), None, |s| {
            s.ui.sheet = None;
            crate::body::atlas_open_classic(s);
        }))
        .child(menu_row(&BOOK, "Reference reader", None, None, |s| {
            s.ui.sheet = Some(SheetKind::Reader);
        }))
        .child(menu_row(&DOWNLOAD, "Blocks and cache", Some("Downloaded content blocks · offline".into()), None, |s| {
            s.ui.sheet = Some(SheetKind::Blocks);
        }));
    if compact {
        let max_h = h * 0.82;
        let view = col()
            .w_full()
            .h((max_h - 32.0).max(1.0))
            .min_h(0.0)
            .child(
                scrolling("more-scroll".to_string(), list.pb(14.0))
                    .grow(1.0)
                    .min_h(0.0)
                    .on_background_press(|_: &mut AppState| {}),
            );
        bottom_sheet(SheetKind::More, w, h, 0.82, view)
    } else {
        floating(
            SheetKind::More,
            w,
            h,
            12.0,
            64.0,
            308.0,
            Some((h - 86.0).max(240.0)),
            scrolling("more-scroll".to_string(), list),
        )
    }
}

/* ---------------------------------- help ---------------------------------- */

fn help_row(term: &'static str, desc: &'static str) -> El {
    row()
        .w_full()
        .items_start()
        .gap(12.0)
        .py(5.0)
        .child(
            text(term)
                .font(TextStyle::new(12.2, 540.0).family(rune::Family::Named("Source Sans 3")))
                .color(Color::srgb(0xe9e4dc))
                .w(82.0)
                .single_line(),
        )
        .child(
            text(desc)
                .font(TextStyle::new(12.3, 420.0).family(rune::Family::Named("Source Sans 3")).lh(17.4))
                .color(Color::srgb(0xbcb7b0))
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        )
}

fn help_action(icon_: &'static rune::Icon, label: &'static str, on_press: impl Fn(&mut AppState) + 'static) -> El {
    row()
        .role("button")
        .label(label)
        .focusable(true)
        .h(34.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(9.0)
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.08))
        .child(ic(icon_, 16.0, Color::srgb(0xd2d0cd)))
        .child(
            text(label)
                .font(TextStyle::new(12.0, 440.0).family(rune::Family::Named("Source Sans 3")))
                .color(Color::srgb(0xd9d5cf))
                .single_line(),
        )
        .on_press(move |s: &mut AppState| on_press(s))
}

fn help_sheet(s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let close = el()
        .role("button")
        .label("Close help")
        .focusable(true)
        .size(32.0, 32.0)
        .center()
        .radius(16.0)
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.10))
        .child(ic(&CLOSE, 16.0, Color::srgb(0xd9d5cf)))
        .on_press(|s: &mut AppState| s.ui.sheet = None);
    let mut body = col()
        .w_full()
        .gap(2.0)
        .child(
            row().w_full().items_center()
                .child(
                    text("How to explore")
                        .font(display_style(if compact { 25.0 } else { 25.0 }, 420.0))
                        .color(Color::srgb(0xf4f0ea))
                        .grow(1.0)
                        .single_line(),
                )
                .child(close),
        )
        .child(help_row("Explore", "Choose a body system on the left, or click any structure on the body. Hover to see a name first."))
        .child(help_row("Rotate", "Drag the model."))
        .child(help_row("Zoom", "Scroll with the mouse wheel or pinch on a trackpad, wherever you want to look closer."))
        .child(help_row("Go deeper", "Zoom towards a structure until it is named, then click it to open it on its own."))
        .child(help_row("Same view", "The + and − buttons zoom the current view without opening anything new."));
    if !compact && s.body.active && (s.body.atlas_is_inside()) {
        body = body
            .child(help_row("Return", "Back takes you one step up. Whole body shows all systems."));
    }
    body = body
        .child(
            row().w_full().pt(6.0)
                .child(
                    el()
                        .role("button")
                        .label("Sources and credits")
                        .focusable(true)
                        .py(4.0)
                        .hover_fill(Color::srgb(0xfff2e4).alpha(0.05))
                        .child(
                            text("Sources and credits")
                                .font(TextStyle::new(13.6, 420.0).family(rune::Family::Named("Source Sans 3")))
                                .color(Color::srgb(0xf4c6a6))
                                .single_line(),
                        )
                        .on_press(|s: &mut AppState| s.ui.sheet = Some(SheetKind::Credits)),
                ),
        );
    let mut options = row().w_full().gap(6.0).pt(4.0).border_sides([1.0, 0.0, 0.0, 0.0], Color::srgb(0xffffff).alpha(0.12));
    let labels_label = if s.view_labels() { "Hide labels" } else { "Show labels" };
    options = options.child(help_action(&EYE, labels_label, move |s| {
        s.toggle_view_labels();
        s.ui.sheet = None;
    }));
    if s.body.active && s.body.overview {
        options = options.child(help_action(&LAYERS, "Body layers", |s| {
            s.ui.sheet = Some(SheetKind::BodyLayers);
        }));
    }
    body = body.child(options);
    if compact {
        bottom_sheet(SheetKind::Help, w, h, 0.78, body)
    } else {
        let card_w = 354.0;
        let x = (w - card_w - 12.0).max(8.0);
        let card = col()
            .key("help-popover")
            .absolute(x, 70.0)
            .w(card_w)
            .max_h((h - 90.0).max(260.0))
            .padding(16.0)
            .pb(10.0)
            .gap(5.0)
            .radius(19.0)
            .clip_rounded(19.0)
            .fill(Color::srgb(0x1d1e24).alpha(0.94))
            .backdrop_blur(crate::body::quality::blur(32.0))
            .border(1.0, Color::srgb(0xffffff).alpha(0.10))
            .shadow(4.0, 28.0, Color::srgb(0x000000).alpha(0.40))
            .child(scrolling("help-scroll".to_string(), body));
        el()
            .key("sheet-layer")
            .absolute(0.0, 0.0)
            .w(w)
            .h(h)
            .child(
                el().absolute(0.0, 0.0).w(w).h(h)
                    .on_press(scrim(SheetKind::Help)),
            )
            .child(card)
    }
}

/* ------------------------------ body layers ------------------------------- */

fn body_layers_sheet(s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let b = &s.body;
    // Only the layers this view is built from; their state is what is actually drawn.
    let base = b.atlas_base_layers();
    let mut list = col().w_full().gap(2.0);
    for (i, layer) in crate::body::LAYERS.iter().enumerate() {
        if base & (1 << i) == 0 {
            continue;
        }
        let name = layer.1;
        let active = b.atlas_hidden_layers & (1 << i) == 0;
        list = list.child(
            row()
                .role("button")
                .label(format!("Layer: {name}"))
                .focusable(true)
                .w_full()
                .min_h(38.0)
                .px(9.0)
                .gap(10.0)
                .center_y()
                .radius(10.0)
                .hover_fill(Color::srgb(0xfff2e4).alpha(0.07))
                .child(el().size(9.0, 9.0).radius(4.5).fill(Color::srgb(layer.2).alpha(if active { 0.95 } else { 0.28 })))
                .child(
                    text(name)
                        .font(TextStyle::new(13.4, 430.0).family(rune::Family::Named("Source Sans 3")))
                        .color(if active { Color::srgb(0xede8e1) } else { Color::srgb(0x8d9098) })
                        .grow(1.0)
                        .min_w(0.0)
                        .single_line(),
                )
                .child(
                    text(if active { "On" } else { "Off" })
                        .font(TextStyle::new(11.0, 480.0).family(rune::Family::Named("Source Sans 3")))
                        .color(if active { Color::srgb(0xf2c2a4) } else { Color::srgb(0x777c87) })
                        .single_line(),
                )
                .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                    s.body.toggle_atlas_layer(i);
                    tx.instant();
                }),
        );
    }
    let content = col()
        .w_full()
        .gap(8.0)
        .child(sheet_heading("DISPLAY", "Body layers", Some(close_button())))
        .child(para("Switch the layers of this view on or off. The whole body combines vessels, nerves, organs, glands and a translucent skin shell; each system shows its own layers.", 11.4, Color::srgb(0xbcb7b0)))
        .child(list)
        .child(
            row().w_full().gap(6.0).pt(4.0)
                .child(button("Show all", false, |s| {
                    s.body.reset_atlas_layers();
                }))
                .child(el().grow(1.0)),
        );
    if compact {
        bottom_sheet(SheetKind::BodyLayers, w, h, 0.78, content)
    } else {
        let cw = 430.0;
        let card = col()
            .key("body-layers-card")
            .absolute((w - cw) * 0.5, 78.0)
            .w(cw)
            .max_h((h - 140.0).max(300.0))
            .padding(16.0)
            .gap(8.0)
            .radius(20.0)
            .clip_rounded(20.0)
            .fill(Color::srgb(0x1b1c21).alpha(0.96))
            .backdrop_blur(crate::body::quality::blur(28.0))
            .border(1.0, rim_border())
            .shadow(4.0, 26.0, Color::srgb(0x000000).alpha(0.45));
        el()
            .key("sheet-layer")
            .absolute(0.0, 0.0)
            .w(w)
            .h(h)
            .child(
                el().absolute(0.0, 0.0).w(w).h(h)
                    .fill(Color::srgb(0x04070b).alpha(0.55))
                    .on_press(scrim(SheetKind::BodyLayers)),
            )
            .child(card.child(scrolling("body-layers-scroll".to_string(), content)))
    }
}

fn rim_border() -> Color {
    Color::srgb(0xcdd8e6).alpha(0.16)
}

/* -------------------------------- controls -------------------------------- */

fn shortcut_row(keys: &'static str, action: &'static str) -> El {
    row()
        .w_full()
        .gap(10.0)
        .center_y()
        .py(3.0)
        .child(el().w(116.0).child(kbd(keys)))
        .child(
            text(action)
                .font(style(11.4, 430.0))
                .color(PANEL_TEXT)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        )
}

fn controls_sheet(_s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let mut body = col().w_full().gap(2.0)
        .child(sheet_heading("CONTROLS", "Controls and shortcuts", Some(close_button())))
        .child(kicker("WORKSPACES"))
        .child(shortcut_row("1 – 7", "Switch mode: Eye atlas, Vision Lab, Differential, Flashes, Case, Optics, Simulation"))
        .child(shortcut_row("Ctrl/⌘ K  ·  /", "Search the atlas and all sheets"))
        .child(shortcut_row("H", "Hide or restore controls (double-tap restores on touch)"))
        .child(shortcut_row("S", "Save this moment"))
        .child(kicker("ATLAS & EYE"))
        .child(shortcut_row("Drag · pinches", "Orbit · pinch/scroll to zoom toward the pointer · two fingers pan"))
        .child(shortcut_row("Tap / click", "Select a structure; click empty stage to clear"))
        .child(shortcut_row("R  ·  L  ·  C  ·  E", "Heavier SDF mode · labels · cutaway · explode"))
        .child(shortcut_row("+  −  0", "Zoom in / out · reset view"))
        .child(shortcut_row("[  ]", "Step through sections in 2D slice view"))
        .child(kicker("GENERAL"))
        .child(shortcut_row("Space", "Play or pause the episode, movement or mechanism"))
        .child(shortcut_row("?", "Open How to explore"))
        .child(shortcut_row("Esc", "Close sheets → clear selection → leave tour"));
    if compact {
        bottom_sheet(SheetKind::Controls, w, h, 0.80, scrolling("controls-scroll".to_string(), body))
    } else {
        floating(SheetKind::Controls, w, h, ((w - 520.0) * 0.5).max(12.0), 8.0, 520.0, None, scrolling("controls-scroll".to_string(), body))
    }
}

/* -------------------------------- graphics -------------------------------- */

fn graphics_sheet(s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let q_button = |label: &'static str, q: Quality| -> El {
        let active = s.quality == q;
        el()
            .role("button")
            .label(format!("Graphics quality: {label}"))
            .focusable(true)
            .grow(1.0)
            .h(36.0)
            .center()
            .radius(18.0)
            .fill(if active { ACCENT } else { CARD.alpha(0.72) })
            .border(1.0, if active { ACCENT } else { BORDER })
            .hover_fill(if active { ACCENT_INK } else { CARD_HI })
            .child(
                text(label)
                    .font(style(11.2, 560.0))
                    .color(if active { BG } else { PANEL_TEXT }),
            )
            .on_press(move |s: &mut AppState| {
                s.set_quality(q);
                s.push_toast(crate::state::ToastKind::Info, format!("Graphics: {}", q.label()), None, None);
            })
    };
    let st = s.blocks.stats();
    let mut body = col().w_full().gap(8.0)
        .child(sheet_heading("DISPLAY", "Graphics", Some(close_button())))
        .child(para("Pixel budget, MSAA and lens taps follow OCULUM's quality profile. Low is the default on phones.", 11.0, MUTED))
        .child(
            row().w_full().gap(6.0)
                .child(q_button("Low", Quality::Performance))
                .child(q_button("Balanced", Quality::Balanced))
                .child(q_button("High", Quality::Cinematic)),
        )
        .child(menu_rule())
        .child(menu_row(&SPARK, "Heavier SDF mode", Some("More steps, soft shadow and gloss; switch off any time with R.".into()), Some(if s.ray_tracing { "On".into() } else { "Off".into() }), |s| {
            let on = !s.ray_tracing;
            s.set_ray_tracing(on);
        }))
        .child(menu_rule())
        .child(
            col().w_full().gap(6.0)
                .child(
                    row().w_full().center_y().justify_between()
                        .child(text("Content blocks").font(style(11.4, 560.0)).color(TEXT))
                        .child(txt(format!("{} / {} ready", st.done(), st.total), 10.4, 520.0, ACCENT_INK)),
                )
                .child(progress_line(st.fraction(), (w - 96.0).min(300.0), 4.0, ACCENT))
                .child(para(
                    format!(
                        "{} of {} local · {:.0} MB fetched · {} cached from browser storage · {} loading, {} queued, {} failed.",
                        format_bytes(st.bytes_local),
                        format_bytes(st.bytes_total),
                        st.bytes_local as f64 / 1_048_576.0,
                        st.cached,
                        st.loading,
                        st.queued,
                        st.failed
                    ),
                    10.2,
                    MUTED,
                )),
        )
        .child(
            row().w_full().gap(6.0)
                .child(button("Blocks and cache", false, |s| s.ui.sheet = Some(SheetKind::Blocks)))
                .child(button("Close", false, |s| s.ui.sheet = None)),
        );
    if compact {
        bottom_sheet(SheetKind::Graphics, w, h, 0.80, body)
    } else {
        floating(SheetKind::Graphics, w, h, ((w - 430.0) * 0.5).max(12.0), 70.0, 430.0, None, body)
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.2} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{:.0} MB", bytes as f64 / 1e6)
    } else if bytes >= 1000 {
        format!("{:.0} KB", bytes as f64 / 1e3)
    } else {
        format!("{bytes} B")
    }
}

/* ------------------------------- reference -------------------------------- */

fn reference_sheet(s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let body_active = s.body.active;
    let eye_active = !s.body.active && s.mode == Mode::Atlas;
    let mut list = col().w_full().gap(1.0)
        .child(sheet_heading("REFERENCE BODY", "Reference body", Some(close_button())))
        .child(para("Each reference anchors its own coordinate frame. Different models are not registered to one another; surface clipping and layer isolation are display tools.", 11.0, MUTED))
        .child(menu_rule())
        .child(menu_row(&SYSTEMS, "Whole-body reference", Some("BodyParts3D 4.0 · adult male · 19 layers · 2,234 FMA meshes".into()), Some(if body_active { "Active".into() } else { "Open".into() }), |s| {
            s.ui.sheet = None;
            crate::body::show_body(s);
        }))
        .child(menu_row(&EYE, "Procedural right eye", Some("24 mm SDF eye · optical axis · 29 structures".into()), Some(if eye_active { "Active".into() } else { "Open".into() }), |s| {
            s.ui.sheet = None;
            super::activate_mode(s, Mode::Atlas);
        }))
        .child(menu_row(&IMAGE, "MR-Eye templates", Some("1.5 T population templates · orbital tissue labels".into()), None, |s| {
            s.ui.sheet = None;
            crate::body::shell_panel(s, "mri");
        }))
        .child(menu_row(&LAYERS, "Female pelvis · HRA", Some("HuBMAP female genital layer · separate reference".into()), None, |s| {
            s.ui.sheet = None;
            crate::body::shell_panel(s, "female_pelvis");
        }))
        .child(menu_rule())
        .child(para("Source credits and licenses are listed in About and credits.", 10.4, MUTED));
    if compact {
        bottom_sheet(SheetKind::Reference, w, h, 0.72, list)
    } else {
        floating(SheetKind::Reference, w, h, ((w - 430.0) * 0.5).max(12.0), 70.0, 430.0, None, list)
    }
}

/* ---------------------------------- about --------------------------------- */

fn about_sheet(_s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let mut body = col().w_full().gap(9.0)
        .child(sheet_heading("ABOUT THIS MODEL", "OCULUM — Anatomy atlas", Some(close_button())))
        .child(para("Explore the adult body in 3D, then follow an organ down to its tissues, cells and molecules. The eye atlas, visual-field lab and clinical cases offer more ways to study vision.", 12.0, PANEL_TEXT))
        .child(
            el().w_full().padding(10.0).radius(12.0).fill(INSET.alpha(0.75)).border(1.0, BORDER)
                .child(para("These teaching models cannot diagnose a condition or predict an individual’s health.", 10.8, PANEL_TEXT)),
        )
        .child(kicker("WHAT IS MOVING"))
        .child(para("One frame clock drives the shared scene motion, eye animation and mechanism simulations; overlays and panels use the same easing and settle behaviour. The heavier SDF mode is optional and never turns itself on.", 11.2, PANEL_TEXT))
        .child(kicker("WHAT IS MEASURED"))
        .child(para("Reference anatomy, MR-Eye templates, imaging studies and licensed experimental structures keep their source-specific coordinates and licenses. Transitions to smaller anatomy may open representative regions, sometimes from a different specimen or scale.", 11.2, PANEL_TEXT))
        .child(kicker("HOW TO READ THE IMAGE"))
        .child(para("A dark editorial stage keeps the anatomy as the illustration; warm rim light, controlled depth of field, restrained bloom and fine grain guide focus. Scale and magnification are read at the focal plane.", 11.2, PANEL_TEXT))
        .child(menu_rule())
        .child(menu_row(&BOOK, "Sources and credits", Some("Complete reference credits register and licenses".into()), None, |s| {
            s.ui.sheet = Some(SheetKind::Credits);
        }))
        .child(menu_row(&COMPASS, "Reference reader", Some("Overview, systems, eye, cells, imaging, limits".into()), None, |s| {
            s.ui.sheet = Some(SheetKind::Reader);
        }))
        .child(menu_row(&SHIELD, "Safety and limitations", Some("Educational use · evidence tiers · red flags".into()), None, |s| {
            s.ui.sheet = Some(SheetKind::Reader);
            s.ui.reader_section = content::reader_sections().len().saturating_sub(1);
        }));
    if compact {
        bottom_sheet(SheetKind::About, w, h, 0.84, scrolling("about-scroll".to_string(), body))
    } else {
        floating(SheetKind::About, w, h, ((w - 500.0) * 0.5).max(12.0), 62.0, 500.0, Some((h - 86.0).max(260.0)), scrolling("about-scroll".to_string(), body))
    }
}

/* --------------------------- credits / reader docs ------------------------- */

fn doc_block(block: &Block) -> El {
    match block {
        Block::Heading(h) => text(h.clone())
            .font(display_style(17.0, 440.0))
            .color(TEXT)
            .w_full()
            .wrap()
            .pt(6.0),
        Block::Para(p) => text(p.clone())
            .font(reader_style(12.2, 400.0))
            .color(PANEL_TEXT)
            .w_full()
            .wrap_anywhere(),
        Block::Bullet(b) => row()
            .w_full()
            .items_start()
            .gap(8.0)
            .py(1.0)
            .child(el().size(4.0, 4.0).mt(7.0).radius(2.0).fill(ACCENT))
            .child(
                text(b.clone())
                    .font(reader_style(11.8, 400.0))
                    .color(PANEL_TEXT)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap_anywhere(),
            ),
    }
}

fn set_credits_section(s: &mut AppState, i: usize) {
    s.ui.credits_section = i;
}

fn set_reader_section(s: &mut AppState, i: usize) {
    s.ui.reader_section = i;
}

fn doc_sheet(
    sheet: SheetKind,
    w: f32,
    h: f32,
    kicker_text: &'static str,
    title: &'static str,
    sections: &'static [Section],
    active: usize,
    setter: fn(&mut AppState, usize),
    link_to: Option<(SheetKind, &'static str)>,
) -> El {
    let compact = phone(w);
    let active = active.min(sections.len().saturating_sub(1));
    let Some(section) = sections.get(active) else {
        return popover(sheet, w, h, 320.0, col().child(kicker(kicker_text)).child(close_button()));
    };
    let labels: Vec<String> = sections.iter().map(|s| s.title.clone()).collect();
    let chips = section_chips(&labels, active, setter)
        .key("document-index")
        .max_h(if h<530. {61.} else {96.})
        .scroll(rune::ScrollSpec {stick_bottom:false})
        .on_background_press(|_: &mut AppState| {});
    let height=if compact { (h*0.9).min(h-52.) }else{h-68.};
    let mut body = col()
        .w_full()
        .h((height-34.).max(1.))
        .min_h(0.0)
        .gap(8.0)
        .child(
            row().w_full().items_start().gap(8.0)
                .child(
                    col().grow(1.0).min_w(0.0).gap(2.0)
                        .child(kicker(kicker_text))
                        .child(display(title, if compact { 22.0 } else { 27.0 }, 430.0, TEXT)),
                )
                .child(close_button()),
        )
        .child(chips);
    let mut doc = col().w_full().gap(8.0).pb(16.0).child(
        row().w_full().center_y().gap(8.0).pt(4.0)
            .child(dot(ACCENT, 6.0))
            .child(
                text(section.title.clone())
                    .font(display_style(if compact { 20.0 } else { 23.0 }, 440.0))
                    .color(ACCENT_INK)
                    .grow(1.).min_w(0.).wrap_anywhere(),
            )
            .child(txt(format!("{} / {}", active + 1, sections.len()), 10.0, 520.0, MUTED)),
    );
    for block in &section.blocks {
        doc = doc.child(doc_block(block));
    }
    if let Some((target, label)) = link_to {
        doc=doc.child(button(label,false,move |s|s.open_sheet(target)));
    }
    // Both touch and mouse presses inside the viewport belong to the
    // document, including the empty end of a short section.
    body = body.child(scrolling(format!("doc-{}-{}", kicker_text, active), doc)
        .grow(1.).min_h(0.).on_background_press(|_:&mut AppState|{}));
    if compact {
        bottom_sheet(sheet, w, h, 0.90, body)
    } else {
        let cw = (w - 32.0).min(880.0);
        floating(sheet, w, h, (w - cw) * 0.5, 54.0, cw, Some(h - 68.0), body)
    }
}

fn credits_sheet(s: &AppState, w: f32, h: f32) -> El {
    doc_sheet(
        SheetKind::Credits,
        w,
        h,
        "SOURCES AND CREDITS",
        content::credits_title(),
        content::credits_sections(),
        s.ui.credits_section,
        set_credits_section,
        Some((SheetKind::Reader, "Reference reader")),
    )
}

fn reader_sheet(s: &AppState, w: f32, h: f32) -> El {
    doc_sheet(
        SheetKind::Reader,
        w,
        h,
        "REFERENCE READER",
        "Reference reader",
        content::reader_sections(),
        s.ui.reader_section,
        set_reader_section,
        Some((SheetKind::Credits, "All sources and licenses")),
    )
}

/* --------------------------------- explore -------------------------------- */

fn explore_sheet(_s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let mut list = col().w_full().gap(2.0)
        .child(sheet_heading("EXPLORE", "Explore journeys & study tools", Some(close_button())))
        .child(kicker("GUIDED JOURNEYS"))
        .child(para("Move through the eye, vision and mechanism sequences with the same camera, cards and motion as direct navigation.", 10.8, MUTED));
    for (i, step) in tour_steps().iter().enumerate() {
        let body_text: String = step.body.chars().take(88).collect();
        list = list.child(menu_row(
            &COMPASS,
            step.title,
            Some(format!("{}…", body_text.trim_end())),
            None,
            move |s| {
                s.ui.sheet = None;
                crate::body::open_eye(s);
                s.start_tour();
                s.apply_tour_step(i, false);
            },
        ));
    }
    list = list
        .child(menu_rule())
        .child(kicker("CLINICAL WORKSPACES"))
        .child(menu_row(&SPARK, "Differential decision tree", Some("Three triage questions → mechanistic areas".into()), None, |s| {
            s.ui.sheet = None;
            super::activate_mode(s, Mode::Decision);
        }))
        .child(menu_row(&PULSE, "Flashes simulation", Some("Vasospasm, cortical spreading depression, traction, TIA".into()), None, |s| {
            s.ui.sheet = None;
            super::activate_mode(s, Mode::Flashes);
        }))
        .child(menu_row(&EYE, "Eye simulation", Some("Interactive eye model and course".into()), None, |s| {
            s.ui.sheet = None;
            super::activate_mode(s, Mode::Simulation);
        }))
        .child(menu_rule())
        .child(kicker("STUDY TOOLS"))
        .child(menu_row(&IMAGE, "Plates", Some("Study plates sharing the atlas camera".into()), None, |s| {
            s.ui.sheet = None;
            crate::body::shell_panel(s, "plates");
        }))
        .child(menu_row(&BOOKMARK, "Learning rounds", Some("Anatomy quiz and recognition".into()), None, |s| {
            s.ui.sheet = None;
            crate::body::shell_panel(s, "learning");
        }))
        .child(menu_row(&IMAGE, "Imaging", Some("CT, radiographs, MRI, sections, exams".into()), None, |s| {
            s.ui.sheet = None;
            crate::body::shell_panel(s, "imaging");
        }))
        .child(menu_row(&BOOK, "Library", Some("Search meshes, FMA concepts and relationships".into()), None, |s| {
            s.ui.sheet = None;
            crate::body::shell_panel(s, "library");
        }))
        .child(menu_row(&LAYERS, "Other study tools", Some("Voxels, illustrated sections, historical archive".into()), None, |s| {
            s.ui.sheet = None;
            crate::body::shell_panel(s, "other");
        }))
        .child(menu_row(&DOWNLOAD, "Offline cache", Some("Save imaging studies, plates and meshes".into()), None, |s| {
            s.ui.sheet = None;
            crate::body::shell_panel(s, "offline");
        }));
    if compact {
        bottom_sheet(SheetKind::Explore, w, h, 0.86, scrolling("explore-scroll".to_string(), list))
    } else {
        floating(SheetKind::Explore, w, h, ((w - 520.0) * 0.5).max(12.0), 62.0, 520.0, Some((h - 86.0).max(260.0)), scrolling("explore-scroll".to_string(), list))
    }
}

/* ---------------------------------- saved --------------------------------- */

fn saved_sheet(s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let mut list = col().w_full().gap(2.0)
        .child(sheet_heading("SAVED MOMENTS", "Saved moments", Some(close_button())))
        .child(para("Snapshots stay in this browser. Restore a moment to return to its workspace, selection and mode.", 10.8, MUTED))
        .child(
            row().w_full().gap(6.0).pt(4.0)
                .child(button("Save this moment  ·  S", true, |s| {
                    s.save_moment();
                }))
                .child(el().grow(1.0))
                .child(txt(format!("{} saved", s.ui.saved.len()), 10.2, 500.0, MUTED)),
        )
        .child(menu_rule());
    if s.ui.saved.is_empty() {
        list = list.child(
            col().w_full().padding(16.0).gap(6.0).items_start()
                .child(display("No saved moments yet", 20.0, 430.0, TEXT))
                .child(para("Open any workspace, then choose Save this moment or press S. The body atlas and every eye workspace can be saved.", 11.0, MUTED)),
        );
    } else {
        for m in &s.ui.saved {
            let id = m.id;
            let title = m.title.clone();
            let subtitle = format!("{} · saved {}", m.subtitle(), m.created);
            let row = row().w_full().gap(4.0).center_y()
                .child(
                    menu_row(&BOOKMARK, title, Some(subtitle), None, move |s| {
                        if let Some(saved) = s.ui.saved.iter().find(|m| m.id == id).cloned() {
                            saved.restore(s);
                        }
                        s.ui.sheet = None;
                    })
                    .grow(1.0),
                )
                .child(round_icon(&TRASH, "Delete saved moment", false, move |s| s.delete_saved(id)));
            list = list.child(row);
        }
    }
    if compact {
        bottom_sheet(SheetKind::Saved, w, h, 0.78, scrolling("saved-scroll".to_string(), list))
    } else {
        floating(SheetKind::Saved, w, h, ((w - 440.0) * 0.5).max(12.0), 70.0, 440.0, None, list)
    }
}

/* ---------------------------------- blocks -------------------------------- */

fn blocks_sheet(s: &AppState, w: f32, h: f32) -> El {
    let compact = phone(w);
    let st = s.blocks.stats();
    let bar_w = (if compact { w - 96.0 } else { 400.0 }).max(160.0);
    let mut groups = col().w_full().gap(3.0);
    for group in Group::ALL {
        let mut total = 0usize;
        let mut done = 0usize;
        let mut bytes = 0u64;
        for (idx, spec) in crate::blocks::MANIFEST.iter().enumerate() {
            if spec.group == group {
                total += 1;
                bytes += u64::from(spec.bytes);
                if s.blocks.state(idx).done() {
                    done += 1;
                }
            }
        }
        if total == 0 {
            continue;
        }
        let complete = done == total;
        groups = groups.child(
            row().w_full().center_y().gap(8.0).px(8.0).py(5.0).radius(10.0)
                .fill(if complete { ACCENT_DIM } else { CARD.alpha(0.45) })
                .child(dot(if complete { GREEN } else { ACCENT }, 6.0))
                .child(
                    col().grow(1.0).min_w(0.0)
                        .child(text(group.label()).font(style(11.6, 550.0)).color(TEXT))
                        .child(text(group.description()).font(style(9.8, 420.0)).color(MUTED).single_line()),
                )
                .child(txt(format!("{done}/{total} · {}", format_bytes(bytes)), 9.8, 520.0, PANEL_TEXT)),
        );
    }
    let failed = st.failed > 0;
    let mut actions = row().w_full().gap(6.0).flex_wrap()
        .child(button("Prefetch this workspace", true, |s| {
            s.request_workspace_blocks();
            s.push_toast(crate::state::ToastKind::Info, "Prefetching view blocks", None, None);
        }))
        .child(button("Load clinical sets", false, |s| {
            for i in 2..crate::blocks::VIEW_TAGS.len() {
                crate::blocks::request_view(&mut s.blocks, crate::blocks::VIEW_TAGS[i]);
            }
            s.push_toast(crate::state::ToastKind::Info, "Caching imaging & extras blocks", None, None);
        }))
        .child(button("Close", false, |s| s.ui.sheet = None));
    if failed {
        actions = actions.child(button("Retry failed", false, |s| {
            s.blocks.retry_failed();
        }));
    }
    let body = col().w_full().gap(8.0)
        .child(sheet_heading("CONTENT BLOCKS", "Blocks and cache", Some(close_button())))
        .child(para("The atlas is sharded into immutable, content-addressed blocks. Each view requests only its own groups at priority; a splash line reports real byte progress and every fetched block is cached by the browser for instant, offline revisits. Downloads never block the frame loop.", 11.0, PANEL_TEXT))
        .child(
            col().w_full().gap(5.0).padding(10.0).radius(12.0).fill(INSET.alpha(0.7)).border(1.0, BORDER)
                .child(
                    row().w_full().justify_between().center_y()
                        .child(text("Workspace blocks").font(style(11.4, 560.0)).color(TEXT))
                        .child(txt(format!("{} / {} ready  ·  {:.0}%", st.done(), st.total, st.fraction() * 100.0), 10.2, 550.0, ACCENT_INK)),
                )
                .child(progress_line(st.fraction(), bar_w, 5.0, ACCENT))
                .child(para(
                    format!(
                        "{} fetched ({}) · {} served from cache · {} loading · {} queued · {} failed. Scheduler budget: {} concurrent fetches; retries up to {}.",
                        format_bytes(st.bytes_local),
                        format_bytes(st.bytes_cached),
                        st.cached,
                        st.loading,
                        st.queued,
                        st.failed,
                        4,
                        Scheduler::max_attempts(),
                    ),
                    10.2,
                    MUTED,
                )),
        )
        .child(actions);
    let content = col().w_full().gap(8.0).child(body).child(scrolling("blocks-scroll".to_string(), col().w_full().gap(2.0).child(groups)));
    if compact {
        bottom_sheet(SheetKind::Blocks, w, h, 0.86, content)
    } else {
        floating(SheetKind::Blocks, w, h, ((w - 540.0) * 0.5).max(12.0), 58.0, 540.0, Some((h - 78.0).max(260.0)), content)
    }
}
