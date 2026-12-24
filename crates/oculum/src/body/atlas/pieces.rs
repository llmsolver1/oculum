//! The parts of the interface that a movement of the view does not change: bars, lists, cards and
//! controls. Each is built again only when its version changes (`rune::memo`), so turning the body
//! costs none of them. Beside each version stands what the piece depends on. The app tests build
//! every reused piece once more and compare (`verify_memos`), so a missing input fails there.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

/// `id` is also the key of the element that is built: `memo` puts it in the place of its own.
fn piece(id: &'static str, version: impl Hash, build: impl FnOnce() -> El) -> El {
    rune::memo(id, version, || {
        crate::work::built(id);
        build()
    })
}
/// The size of the window, whether panels blur what is behind them, and the texts: every piece
/// uses them.
fn frame(w: f32, h: f32) -> ([u32; 3], u64) {
    ([w, h, quality::blur(1.)].map(f32::to_bits), oculum_content::registry().version())
}

/// Which system, structure, station or level is open and what is chosen in it, but not where it
/// is seen from: camera, clock, pointer and pictures are left out on purpose.
fn open(s: &AppState) -> u64 {
    let (b, z) = (&s.body, &s.body.zoom);
    let mut hash = DefaultHasher::new();
    (b.atlas_system, b.atlas_parent, &b.only, b.selected, &b.atlas_title, b.exposed_eye).hash(&mut hash);
    // A row that lights something is marked while that is lit.
    b.spotlight.as_ref().map(|(_, title)| title).hash(&mut hash);
    b.focused.as_ref().map(|f| f.station.key.as_str()).hash(&mut hash);
    z.active.hash(&mut hash);
    if z.active {
        (z.chain, z.level, z.part, z.show_detail, z.map_open, z.field as u8, z.dive.is_some()).hash(&mut hash);
    }
    hash.finish()
}

/// Window, figure, and the opening animation of the name.
pub(super) fn top_bar(s: &AppState, w: f32, compact: bool) -> El {
    piece("atlas-top", (frame(w, 0.), compact, s.body.variant, intro::stamp()), || super::top_bar(s, w, compact))
}
/// Window, figure, what is open, the pictures that have arrived for a system, the folded sections.
pub(super) fn rail(s: &AppState, w: f32, h: f32) -> El {
    let version = (frame(w, h), s.body.variant, open(s), s.ui.atlas_rail_folded, s.ui.atlas_sections, super::super::thumbs::arrived());
    piece("atlas-rail", version, || {
        if s.body.zoom.active {
            ladder_rail(s, w, h)
        } else if s.body.atlas_system.is_some() {
            system_view_rail(s, w, h)
        } else if s.body.only.is_some() || s.body.selected.is_some() {
            inside_rail(s, w, h)
        } else {
            overview_rail(s, w, h)
        }
    })
}
/// Window, what is open, the open menu.
pub(super) fn pills(s: &AppState, w: f32) -> El {
    piece("atlas-mobile-pills", (frame(w, 0.), open(s), s.ui.atlas_tray), || mobile_pills(s, w))
}
/// Window, what is open, the opened notes.
pub(super) fn card(s: &AppState, w: f32, h: f32) -> Option<El> {
    s.body.selected.filter(|&i| i < catalog().parts.len())?;
    let version = (frame(w, h), open(s), s.ui.atlas_sections, s.body.disclosure);
    Some(piece("reading-card", version, || reading_card(s, w, h).unwrap_or_else(el)))
}
pub(super) fn step_card(s: &AppState, w: f32, h: f32, compact: bool) -> El {
    piece("reading-card", (frame(w, h), open(s)), || ladder_card(s, w, h, compact))
}
/// Window, whether something is open, labels on or off.
pub(super) fn hint(s: &AppState, w: f32, h: f32, compact: bool) -> El {
    let b = &s.body;
    let inside = b.selected.is_some() || b.only.is_some() || b.atlas_system.is_some();
    piece("atlas-hint", (frame(w, h), compact, inside, s.ui.atlas_labels), || hint_el(s, w, h, compact))
}
/// Window, whether something is open and can move, the level of a guide, the ruler (it changes with
/// zoom, not with a turn), the pages of labels, a paused motion, an open sheet, the layout of the
/// row, the chosen detail.
pub(super) fn controls(s: &AppState, w: f32, h: f32, compact: bool) -> El {
    let z = &s.body.zoom;
    let ruler = if z.active { ladder_ruler(s, w, h, compact) } else { scale_readout(s, w, h) };
    let b = &s.body;
    let walks = b.specimen_view().is_some_and(|v| v.walk);
    let place = bottom_row(s, w, h, compact);
    let version = (
        (b.selected.is_some(), b.only.is_some(), walks, z.active.then_some((z.chain, z.level, z.field as u8))),
        (frame(w, h), compact, ruler.0, ruler.1, ruler.2.to_bits()),
        (s.ui.atlas_labels, annotations::pages(s), s.ui.sheet.is_some()),
        // The list on the left and the hint decide this too, but only the result counts.
        (place.width.to_bits(), detail_control::shown_in_row(s, &place)),
        super::super::detail::stamp(),
        (s.body.motion_paused, zoom::calm(), z.active && z.paused, z.active && z.replays()),
    );
    let id = if compact { "atlas-mobile-controls" } else { "atlas-controls" };
    piece(id, version, || if z.active { ladder_controls(s, w, h, compact) } else { zoom_controls(s, w, h, compact) })
}

#[cfg(test)]
#[path = "pieces_tests.rs"]
mod tests;
