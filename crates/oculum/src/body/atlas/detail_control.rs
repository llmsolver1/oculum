//! The control at the bottom right of the stage: from faster to finer.
use super::*;
use crate::body::detail::{self, Report};
use crate::shell::icons::ADJUST;

/// Whether pictures of the stage are drawn on this device, so that the choice means something.
fn useful(s: &AppState) -> bool {
    #[cfg(target_arch = "wasm32")]
    if gpu::software() || crate::web::no_gpu() {
        return false;
    }
    !s.ui.clean && s.ui.sheet.is_none() && !s.ui.atlas_tray
}

/// The free area ends here for everything at the bottom of the stage.
fn stage_bottom(s: &AppState, h: f32, compact: bool) -> f32 {
    let inside = s.body.zoom.active || s.body.selected.is_some() || s.body.only.is_some();
    if !compact { h - 128. } else if inside { h - mobile_card_height(h) - 104. } else { h - 114. }
}

fn slider(width: f32) -> El {
    let shown = match detail::chosen() {
        None => "Auto".into(),
        Some(d) => format!("{:.0} %", d.0 * 100.),
    };
    crate::theme::track(
        "Detail, from faster to finer",
        detail::current().0,
        0.,
        1.,
        shown,
        width,
        0.05,
        |_| detail::current().0,
        |_, v| detail::choose(Some(v)),
    )
}
fn small(t: impl Into<String>) -> El {
    text(t.into()).font(sans(11.5, 480.)).color(quiet()).single_line()
}
fn toggle(size: f32) -> El {
    let open = detail::open();
    el().key("detail-more").role("button").label(if open { "Close detail" } else { "Detail and speed" }).focusable(true).expanded(open)
        .size(size, size).center().radius(size * 0.5)
        .hover_fill(Color::srgb(0xfff2e4).alpha(0.10))
        .child(icon(if open { &CHEVRON_DOWN } else { &ADJUST }, 17.).color(ink()))
        .on_press(move |_: &mut AppState, tx: &mut rune::Tx| {
            detail::set_open(!open);
            tx.instant();
        })
}

pub(super) fn overlay(root: El, s: &AppState, w: f32, h: f32) -> El {
    if !useful(s) {
        return root;
    }
    let compact = w < 760.;
    let [.., right] = contrast_area(s, w, h);
    // In a clean view there is no area; the control is not shown there either.
    let right = if right > 0. { right } else { w };
    let bottom = stage_bottom(s, h, compact);
    let [x, y, ..] = detail_corner(right, bottom, compact);
    let [width, height] = DETAIL_CONTROL[usize::from(compact)];
    let shell = |e: El| e.fill(float_fill()).backdrop_blur(quality::blur(21.)).border(1., rim());
    let control = if compact {
        shell(el().size(width, height).center().radius(height * 0.5)).child(toggle(height - 4.))
    } else {
        const ENDS: f32 = 38.;
        let track = width - 2. * ENDS - 34. - 22.;
        shell(row().size(width, height).center_y().pl(12.).pr(4.).gap(3.).radius(height * 0.5))
            .child(small("Faster").w(ENDS))
            .child(slider(track))
            .child(small("Finer").w(ENDS - 6.))
            .child(toggle(34.))
    };
    let root = root.child(control.key("detail-control").absolute(x, y));
    if !detail::open() {
        return root;
    }
    let wide = 272f32.min(w - 24.);
    let high = if compact { 214. } else { 158. };
    let auto = detail::chosen().is_none();
    let line = detail::line().unwrap_or_else(|| "Measuring how fast it is here…".into());
    let (label, action): (&str, Option<String>) = match detail::copy_state() {
        Report::None => ("Copy performance report", None),
        Report::Testing => ("Testing for some seconds…", None),
        Report::Copied => ("Report copied", None),
        Report::Ready(text) => ("Report is ready: copy", Some(text)),
    };
    let testing = detail::copy_state() == Report::Testing;
    let mut panel = shell(col().w(wide).h(high).gap(9.).padding(14.).radius(18.))
        .key("detail-panel").role("group").label("Detail and speed")
        .on_background_press(|_: &mut AppState, _: &mut rune::Tx| {})
        .child(
            row().w_full().center_y().justify_between()
                .child(text("Detail").font(sans(14., 560.)).color(ink()))
                .child(
                    el().key("detail-auto").role("switch").label("Auto").checked(auto).focusable(true)
                        .h(28.).px(12.).center().radius(14.).border(1., rim())
                        .fill(if auto { tint() } else { Color::TRANSPARENT })
                        .child(text("Auto").font(sans(12., 560.)).color(if auto { Color::srgb(0x1c1919) } else { ink() }))
                        .on_press(move |_: &mut AppState, tx: &mut rune::Tx| {
                            detail::choose(auto.then(|| detail::current().0));
                            tx.instant();
                        }),
                ),
        );
    if compact {
        panel = panel.child(col().gap(2.).child(slider(wide - 28.)).child(row().w(wide - 28.).justify_between().child(small("Faster")).child(small("Finer"))));
    }
    let panel = panel
        .child(text(line).font(sans(12.5, 480.)).color(ink()).role("status"))
        .child(
            el().key("detail-report").role("button").label(label).focusable(true).disabled(testing)
                .h(34.).w_full().center().radius(17.).border(1., rim())
                .hover_fill(Color::srgb(0xfff2e4).alpha(0.10))
                .child(text(label).font(sans(12.5, 520.)).color(if testing { quiet() } else { ink() }).single_line())
                .on_press(move |_: &mut AppState, tx: &mut rune::Tx| {
                    match &action {
                        Some(text) => {
                            tx.copy(text.clone());
                            detail::copied();
                        }
                        None => detail::ask(),
                    }
                    tx.instant();
                }),
        )
        .child(small("Nothing is sent. The text stays on your clipboard."));
    root.child(panel.absolute((x + width - wide).max(12.), (y - high - 8.).max(70.)))
}
