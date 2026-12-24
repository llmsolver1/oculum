//! Shared building blocks for the atlas shell: glass surfaces, editorial headers,
//! menu rows and stat rows. Pure functions returning Rune elements.

use rune::{Color, El, Icon, ScrollSpec, col, el, row, text};

use crate::theme::*;

use super::icons::{CHEVRON_RIGHT, ic};
use crate::body::quality::blur;

/// Translucent warm-dark glass panel with a hairline rim and soft depth.
pub fn glass_panel(content: El) -> El {
    content
        .fill(PANEL.alpha(0.94))
        .backdrop_blur(blur(26.0))
        .border(1.0, BORDER)
        .shadow(2.0, 18.0, Color::BLACK.alpha(0.38))
}

/// Floating capsule (zoom cluster, search pill, hint) on the stage.
pub fn capsule(content: El) -> El {
    content
        .fill(PANEL.alpha(0.92))
        .backdrop_blur(blur(20.0))
        .border(1.0, BORDER)
        .shadow(1.0, 10.0, Color::BLACK.alpha(0.32))
}

/// Editorial sheet heading: uppercase warm kicker, Newsreader title, optional close button.
pub fn sheet_heading(kicker_text: &'static str, title: impl Into<String>, close: Option<El>) -> El {
    let mut head = row()
        .w_full()
        .items_start()
        .gap(8.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(kicker(kicker_text))
                .child(display(title, 26.0, 420.0, TEXT).wrap()),
        );
    if let Some(c) = close {
        head = head.child(c);
    }
    head
}

/// Small round glass icon button used in masthead/sheets.
pub fn round_icon(icon_: &'static Icon, label: &'static str, active: bool, on_press: impl Fn(&mut crate::state::AppState) + 'static) -> El {
    el()
        .role("button")
        .label(label)
        .focusable(true)
        .size(34.0, 34.0)
        .center()
        .radius(17.0)
        .fill(if active { ACCENT_DIM } else { CARD.alpha(0.70) })
        .border(1.0, if active { ACCENT.alpha(0.55) } else { BORDER })
        .hover_fill(CARD_HI)
        .press_fill(INSET)
        .child(ic(icon_, 17.0, if active { ACCENT_INK } else { PANEL_TEXT }))
        .on_press(move |s: &mut crate::state::AppState| on_press(s))
}

/// Close button for sheets.
pub fn close_button() -> El {
    let glyph = crate::theme::txt("×", 15.0, 500.0, PANEL_TEXT);
    el()
        .role("button")
        .label("Close")
        .focusable(true)
        .size(32.0, 32.0)
        .center()
        .radius(16.0)
        .fill(CARD.alpha(0.55))
        .border(1.0, BORDER)
        .hover_fill(CARD_HI)
        .child(glyph)
        .on_press(|s: &mut crate::state::AppState| {
            s.ui.sheet = None;
        })
}

/// Row in a More menu or list sheet: icon, title, optional subtitle/description and trailing text.
pub fn menu_row(
    icon_: &'static Icon,
    title: impl Into<String>,
    subtitle: Option<String>,
    trailing: Option<String>,
    on_press: impl Fn(&mut crate::state::AppState) + 'static,
) -> El {
    let title = title.into();
    let arrow = trailing.is_none();
    let mut label = col().min_w(0.0).grow(1.0).gap(1.0).child(
        text(title.clone())
            .font(style(12.4, 550.0))
            .color(TEXT)
            .single_line(),
    );
    if let Some(sub) = subtitle {
        label = label.child(
            text(sub)
                .font(style(10.2, 430.0))
                .color(MUTED)
                .w_full()
                .wrap(),
        );
    }
    let mut r = row()
        .role("button")
        .focusable(true)
        .label(title)
        .w_full()
        .min_h(42.0)
        .px(10.0)
        .py(6.0)
        .gap(10.0)
        .center_y()
        .radius(12.0)
        .hover_fill(CARD_HI)
        .press_fill(INSET)
        .child(ic(icon_, 17.0, PANEL_TEXT))
        .child(label);
    if let Some(t) = trailing {
        r = r.child(txt(t, 10.6, 500.0, ACCENT_INK));
    }
    if arrow {
        r = r.child(ic(&CHEVRON_RIGHT, 15.0, DIM));
    }
    r.on_press(move |s: &mut crate::state::AppState| on_press(s))
}

/// Divider line used between menu groups.
pub fn menu_rule() -> El {
    // The space around the line is not part of the line.
    el().w_full().py(4.0).child(el().w_full().h(1.0).fill(BORDER))
}

/// Two-column desktop-style info row (term + description) like the site's "How to explore".
pub fn term_row(term: &'static str, desc: impl Into<String>) -> El {
    row()
        .w_full()
        .items_start()
        .gap(12.0)
        .py(4.0)
        .child(
            text(term)
                .font(style(10.6, 620.0))
                .color(TEXT)
                .w(74.0),
        )
        .child(
            text(desc.into())
                .font(body_style(10.8, 420.0))
                .color(PANEL_TEXT)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        )
}

/// Horizontal scrollable section chips for reader-like sheets.
pub fn section_chips(labels: &[String], active: usize, on_select: fn(&mut crate::state::AppState, usize)) -> El {
    let mut strip = row().w_full().gap(5.0).flex_wrap();
    for (i, label) in labels.iter().enumerate() {
        let is_active = i == active;
        strip = strip.child(
            el()
                .role("button")
                .label(format!("Section: {label}"))
                .focusable(true)
                .min_h(28.0)
                .max_w(250.)
                .px(9.0)
                .center()
                .radius(13.0)
                .fill(if is_active { ACCENT } else { CARD.alpha(0.65) })
                .border(1.0, if is_active { ACCENT } else { BORDER })
                .hover_fill(if is_active { ACCENT_INK } else { CARD_HI })
                .child(
                    text(label.clone())
                        .font(style(9.8, 550.0))
                        .color(if is_active { BG } else { PANEL_TEXT })
                        .min_w(0.).wrap_anywhere(),
                )
                .on_press(move |s: &mut crate::state::AppState| on_select(s, i)),
        );
    }
    strip
}

/// Scrollable body wrapper with a stable key and slim overlay thumb. It gives way in a card of limited
/// height: without that it would grow beyond the card, and nothing could be scrolled.
pub fn scrolling(key: String, content: El) -> El {
    content.scroll(ScrollSpec { stick_bottom: false }).key(key).shrink().min_h(0.0)
}

/// Tiny progress line (determinate fraction 0..1).
pub fn progress_line(fraction: f32, width: f32, height: f32, fill: Color) -> El {
    let f = fraction.clamp(0.0, 1.0);
    let inner = (width * f).max(0.0);
    el()
        .w(width)
        .h(height)
        .radius(height * 0.5)
        .fill(BORDER_HI)
        .child(
            el()
                .w(inner)
                .h(height)
                .radius(height * 0.5)
                .fill(fill),
        )
}

/// Key chord chip (Ctrl K, /, Esc…).
pub fn kbd(label: &'static str) -> El {
    el()
        .h(20.0)
        .px(6.0)
        .center()
        .radius(6.0)
        .fill(CARD.alpha(0.75))
        .border(1.0, BORDER)
        .child(txt(label, 8.8, 550.0, PANEL_TEXT))
}

/// Small colored status dot.
pub fn dot(color: Color, size: f32) -> El {
    el().size(size, size).radius(size * 0.5).fill(color)
}
