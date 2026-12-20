//! Saved moments — lightweight browser-local snapshots (mode, selection, scenario).
//! State transitions are pure; persistence is a thin localStorage call on wasm.

use serde::{Deserialize, Serialize};

use crate::state::{AppState, Mode};
use oculum_core::structures;
use oculum_vision::ScenarioId;

const STORAGE_KEY: &str = "oculum.saved.v1";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedMoment {
    pub id: u32,
    pub title: String,
    pub detail: String,
    pub mode: u8,
    pub body_active: bool,
    pub selected: Option<String>,
    pub scenario: Option<String>,
    pub created: String,
    /// The atlas view (system, structure, camera). Absent in moments saved before it existed;
    /// those return to the whole body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atlas: Option<crate::body::AtlasMoment>,
}

fn mode_code(mode: Mode) -> u8 {
    match mode {
        Mode::Atlas => 0,
        Mode::Simulation => 1,
        Mode::Vision => 2,
        Mode::Decision => 3,
        Mode::Flashes => 4,
        Mode::Case => 5,
        Mode::Optics => 6,
    }
}

fn mode_from_code(code: u8) -> Mode {
    match code {
        1 => Mode::Simulation,
        2 => Mode::Vision,
        3 => Mode::Decision,
        4 => Mode::Flashes,
        5 => Mode::Case,
        6 => Mode::Optics,
        _ => Mode::Atlas,
    }
}

impl SavedMoment {
    /// Snapshot the current workspace. `title` is what the moment shows; `detail` is context.
    pub fn capture(id: u32, s: &AppState, title: String, detail: String, created: String) -> Self {
        let (mode, body_active, selected, scenario) = if s.body.active {
            (Mode::Atlas, true, None, None)
        } else {
            (
                s.mode,
                false,
                s.selected.map(str::to_string),
                Some(s.scenario().id.to_string()),
            )
        };
        Self {
            id,
            title,
            detail,
            mode: mode_code(mode),
            body_active,
            selected,
            scenario,
            created,
            atlas: body_active.then(|| crate::body::atlas_moment(&s.body)),
        }
    }

    pub fn subtitle(&self) -> String {
        let mode = if self.body_active { "Body atlas" } else { mode_from_code(self.mode).label() };
        if self.detail.is_empty() {
            mode.to_string()
        } else {
            format!("{mode} · {}", self.detail)
        }
    }

    pub fn restore(&self, s: &mut AppState) {
        if self.body_active {
            match &self.atlas {
                Some(view) => crate::body::atlas_restore(s, view),
                None => crate::body::show_body(s),
            }
            return;
        }
        crate::body::open_eye(s);
        let mode = mode_from_code(self.mode);
        s.set_mode(mode);
        if let Some(id) = self.scenario.as_deref().and_then(ScenarioId::parse) {
            s.set_scenario(id);
        }
        if let Some(id) = self.selected.as_deref() {
            if let Some(st) = structures().iter().find(|st| st.id == id) {
                s.select_structure(Some(st.id));
            }
        }
    }
}

pub fn load() -> Vec<SavedMoment> {
    #[cfg(target_arch = "wasm32")]
    {
        let raw = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|st| st.get_item(STORAGE_KEY).ok().flatten());
        if let Some(raw) = raw {
            if let Ok(list) = serde_json::from_str::<Vec<SavedMoment>>(&raw) {
                return list;
            }
        }
    }
    Vec::new()
}

pub fn store(list: &[SavedMoment]) {
    #[cfg(target_arch = "wasm32")]
    {
        let storage = web_sys::window()
            .and_then(|w| w.local_storage().ok())
            .flatten();
        if let Some(st) = storage {
            if let Ok(raw) = serde_json::to_string(list) {
                let _ = st.set_item(STORAGE_KEY, &raw);
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = list;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_codes_round_trip() {
        for m in Mode::ALL {
            assert_eq!(mode_from_code(mode_code(m)), m);
        }
    }

    #[test]
    fn snapshots_serialize_and_restore_meta() {
        let mut s = AppState::new();
        s.body.active = false;
        s.mode = Mode::Optics;
        s.selected = Some("cornea");
        let m = SavedMoment::capture(7, &s, "Cornea".into(), "Rust · 24 mm".into(), "08:30".into());
        assert!(!m.body_active);
        assert_eq!(m.selected.as_deref(), Some("cornea"));
        let json = serde_json::to_string(&m).unwrap();
        let back: SavedMoment = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, 7);
        assert_eq!(back.mode, 6);
        assert!(back.subtitle().contains("Optics"));
        assert!(back.atlas.is_none(), "eye moments carry no atlas view");
    }

    #[test]
    fn body_moments_keep_their_view_and_old_ones_still_load() {
        let mut s = AppState::new();
        crate::body::atlas_open_system(&mut s, 0);
        let m = SavedMoment::capture(3, &s, "Cardiovascular".into(), "Male body".into(), "09:10".into());
        let back: SavedMoment = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back.atlas.as_ref().and_then(|a| a.system.as_deref()), Some("cardiovascular"));
        crate::body::atlas_home(&mut s);
        back.restore(&mut s);
        assert_eq!(s.body.atlas_system, Some(0));

        // A moment saved before views were stored: no `atlas` key at all.
        let old = r#"{"id":1,"title":"Whole-body atlas","detail":"","mode":0,"body_active":true,
            "selected":null,"scenario":null,"created":"08:00"}"#;
        let old: SavedMoment = serde_json::from_str(old).unwrap();
        assert!(old.atlas.is_none());
        old.restore(&mut s);
        assert_eq!(s.body.atlas_system, None, "old moments open the whole body");
    }
}
