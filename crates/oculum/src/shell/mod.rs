//! The atlas application shell: chrome, reading-card sheets, pure search, saved moments,
//! embedded reference content and block-loading integration.
//!
//! Organisation (sharded, functional style):
//! - `icons`   static outline icon set
//! - `chrome`  masthead, tabs, search pill, hints, HUD chips, clean-mode restore
//! - `cards`   shared glass surfaces / menu rows / section chips / progress
//! - `sheets`  every overlay sheet (search, more, help, controls, graphics, reference,
//!             credits, reader, explore, saved, blocks, about)
//! - `search`  pure ranking + activation
//! - `saved`   snapshot model + browser-local persistence
//! - `content` bundled credits + reference reader parser

pub mod cards;
pub mod chrome;
pub mod content;
pub mod icons;
pub mod saved;
pub mod search;
pub mod sheets;

use rune::TextEdit;

use crate::state::{AppState, Mode};

pub use saved::{SavedMoment, resume};
#[cfg(target_arch = "wasm32")]
pub use saved::keep_for_update;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SheetKind {
    Search,
    More,
    Help,
    Controls,
    Graphics,
    Reference,
    Credits,
    Reader,
    Explore,
    Saved,
    Blocks,
    About,
    BodyLayers,
}

impl SheetKind {
    pub const ALL: [SheetKind; 13] = [
        SheetKind::Search,
        SheetKind::More,
        SheetKind::Help,
        SheetKind::Controls,
        SheetKind::Graphics,
        SheetKind::Reference,
        SheetKind::Credits,
        SheetKind::Reader,
        SheetKind::Explore,
        SheetKind::Saved,
        SheetKind::Blocks,
        SheetKind::About,
        SheetKind::BodyLayers,
    ];
}

pub struct UiState {
    pub sheet: Option<SheetKind>,
    /// Systems rail folded (desktop collapse affordance).
    pub rail_folded: bool,
    pub search_query: TextEdit,
    /// Clean mode hides chrome/panels for full-bleed study (H / double-tap restores).
    pub clean: bool,
    pub show_locator: bool,
    pub show_live: bool,
    /// Live performance / frame-view overlay (FPS, CPU, GPU, worker state).
    pub show_frame: bool,
    pub credits_section: usize,
    pub reader_section: usize,
    pub saved: Vec<SavedMoment>,
    /// Read-aloud / synthesized sound toggle mirrored from `AppState::sound`.
    pub sound_notice: bool,
    /// Deferred sheet close deadline (clock seconds). Keyboard closes while a Rune text field is
    /// focused are applied on the next wake so the field's DOM blur never re-enters the key event.
    pub close_at: Option<f64>,
    /// Reference body atlas: map labels shown, mobile systems tray open.
    pub atlas_labels: bool,
    pub annotation_page: usize,
    pub atlas_tray: bool,
    /// The atlas side rail is folded (independent of the Eye mode side panels).
    pub atlas_rail_folded: bool,
    /// Rail sections the reader opened or closed against their default (bit per section).
    pub atlas_sections: u32,
}

impl Default for UiState {
    fn default() -> Self {
        Self::new()
    }
}

impl UiState {
    pub fn new() -> Self {
        let saved = saved::load();
        Self {
            sheet: None,
            rail_folded: false,
            search_query: TextEdit::new(""),
            clean: false,
            show_locator: false,
            show_live: false,
            show_frame: false,
            credits_section: 0,
            reader_section: 0,
            saved,
            sound_notice: false,
            close_at: None,
            atlas_labels: false,
            annotation_page: 0,
            atlas_tray: false,
            atlas_rail_folded: false,
            atlas_sections: 0,
        }
    }
}

/// Switch to a primary workspace mode (leaves the body workspace if needed).
pub fn activate_mode(s: &mut AppState, mode: Mode) {
    if mode == Mode::Atlas {
        crate::body::open_eye(s);
        s.set_mode(Mode::Atlas);
        return;
    }
    if s.body.active {
        crate::body::open_eye(s);
    }
    s.set_mode(mode);
}

/// Open a sheet, toggling it closed when already open (the More/Help buttons behave as popovers).
pub fn toggle_sheet(s: &mut AppState, sheet: SheetKind) {
    s.ui.sheet = if s.ui.sheet == Some(sheet) { None } else { Some(sheet) };
    if sheet == SheetKind::Search {
        s.ui.search_query = TextEdit::new("");
    }
}

impl AppState {
    pub fn open_sheet(&mut self, sheet: SheetKind) {
        self.ui.close_at=None;
        self.ui.sheet = Some(sheet);
        if sheet == SheetKind::Search {
            self.ui.search_query = TextEdit::new("");
        }
        if sheet == SheetKind::Saved {
            // Another tab may have changed the list.
            self.ui.saved = saved::load();
        }
    }

    pub fn close_sheet(&mut self) {
        self.ui.sheet = None;
    }

    pub fn toggle_clean(&mut self) {
        self.ui.clean = !self.ui.clean;
        if self.ui.clean {
            self.ui.sheet = None;
        }
    }

    /// Save the current view in this browser. Returns its id, or `None` if it was not saved. The
    /// reader is told either way.
    pub fn save_moment(&mut self) -> Option<u32> {
        let (title, detail) = if self.body.active {
            crate::body::atlas_moment_label(self)
        } else {
            let title = self
                .selected
                .and_then(|id| oculum_core::structures().iter().find(|s| s.id == id))
                .map(|s| s.name.to_string())
                .unwrap_or_else(|| self.mode.label().to_string());
            let detail = format!("{} · {}", self.mode.label(), self.scenario().short_title);
            (title, detail)
        };
        let created = self.time_label();
        match saved::add(SavedMoment::capture(0, self, title, detail, created)) {
            Ok((id, list)) => {
                self.ui.saved = list;
                self.push_toast(crate::state::ToastKind::Info, "Saved this moment", None, None);
                Some(id)
            }
            Err(why) => {
                self.push_toast(crate::state::ToastKind::Error, format!("Not saved. {why}."), None, None);
                None
            }
        }
    }

    pub fn delete_saved(&mut self, id: u32) {
        match saved::delete(id) {
            Ok(list) => self.ui.saved = list,
            Err(why) => self.push_toast(crate::state::ToastKind::Error, format!("Not deleted. {why}."), None, None),
        }
    }

    pub fn queue_sheet_close(&mut self, tx: &mut rune::Tx) {
        self.ui.close_at = Some(self.clock + 0.06);
        tx.wake_after(std::time::Duration::from_millis(70));
    }
}

/// Render the currently open sheet/modal overlay (or clean-mode restore affordance).
pub fn overlay(s: &AppState, w: f32, h: f32) -> Option<rune::El> {
    if s.ui.clean {
        return Some(chrome::clean_restore(w, h));
    }
    let sheet = s.ui.sheet?;
    Some(sheets::overlay(s, sheet, w, h))
}

/// Persistent HUD items (hint, live values, locator). Each returned element is
/// absolutely positioned by its own builder, so callers append them to the root stack.
pub fn hud(s: &AppState, w: f32, h: f32) -> Vec<rune::El> {
    let mut items = Vec::new();
    if s.ui.clean {
        return items;
    }
    if s.ui.show_live {
        items.push(chrome::live_chip(s, w, h));
    }
    if s.ui.show_frame {
        items.push(chrome::frame_view(s, w, h));
    }
    if s.ui.show_locator {
        items.push(chrome::locator_chip(s, w));
    }
    if s.ui.sheet.is_none() && !(s.body.active && s.body.overview) {
        items.push(chrome::hint(s, w, h));
    }
    items
}


#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn every_sheet_renders_at_desktop_and_phone_sizes() {
        // Rendering each sheet through the real Rune view catches panics, overflow loops and
        // borrow issues without needing a GPU or browser.
        for (w, h) in [(1280.0, 800.0), (390.0, 844.0)] {
            for sheet in SheetKind::ALL {
                let mut s = AppState::new();
                s.ui.sheet = Some(sheet);
                let mut rt = Runtime::new(
                    s,
                    crate::view,
                    (w, h),
                    Env::new(true, 2.0),
                );
                rt.frame(1.0 / 60.0);
                rt.settle_all();
                rt.frame(1.0 / 60.0);
                assert_eq!(rt.state.ui.sheet, Some(sheet), "sheet {sheet:?} closed unexpectedly");
            }
        }
    }

    #[test]
    fn clean_mode_and_masthead_render_without_sheets() {
        let mut s = AppState::new();
        s.ui.clean = true;
        let mut rt = Runtime::new(
            s,
            crate::view,
            (390.0, 844.0),
            Env::new(true, 2.0),
        );
        rt.frame(1.0 / 60.0);
        rt.settle_all();
        assert!(rt.state.ui.clean);
    }

    #[test]
    fn frame_view_overlay_renders_at_desktop_and_phone_sizes() {
        for (w, h) in [(1280.0, 800.0), (390.0, 844.0)] {
            let mut s = AppState::new();
            s.ui.show_frame = true;
            s.body.active = true;
            let mut rt = Runtime::new(s, crate::view, (w, h), Env::new(true, 2.0));
            rt.frame(1.0 / 60.0);
            rt.settle_all();
            rt.frame(1.0 / 60.0);
            assert!(rt.state.ui.show_frame);
        }
        // The More sheet exposes the toggle.
        let mut s = AppState::new();
        s.open_sheet(SheetKind::More);
        assert!(s.ui.sheet == Some(SheetKind::More));
        let mut rt = Runtime::new(s, crate::view, (1280.0, 800.0), Env::new(true, 2.0));
        rt.frame(1.0 / 60.0);
        rt.settle_all();
        let hit = rt.try_click_by_role("button", "Frame view");
        assert!(hit.is_ok(), "Frame view toggle must be reachable in More: {hit:?}");
        rt.frame(1.0 / 60.0);
        rt.settle_all();
        assert!(rt.state.ui.show_frame, "pressing Frame view must enable the overlay");
    }

    #[test]
    fn opening_search_and_saving_a_moment_updates_state() {
        let mut s = AppState::new();
        s.open_sheet(SheetKind::Search);
        assert_eq!(s.ui.sheet, Some(SheetKind::Search));
        let id = s.save_moment();
        assert!(id.is_some());
        assert_eq!(s.ui.saved.first().map(|m| m.id), id);
        s.close_sheet();
        assert!(s.ui.sheet.is_none());
        s.ui.saved.clear();
    }
}
