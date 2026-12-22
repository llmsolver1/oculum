//! Saved moments: views the reader keeps in this browser.
//!
//! Stored as `{"version": 2, "moments": [...]}`. Entries are read one by one. An entry this
//! version cannot read is kept and written back unchanged, so nothing is lost by an update or a
//! damaged entry. Every change reads the store again first, so two open tabs keep each other's.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::state::{AppState, CameraPreset, Mode};
use oculum_core::structures;
use oculum_vision::ScenarioId;

const KEY: &str = "oculum.saved";
const VERSION: u64 = 2;
/// The list of the first version: a plain array. Read when there is no newer one, never changed.
const FIRST_KEY: &str = "oculum.saved.v1";
/// A store that could not be read at all is copied here before it is replaced.
const DAMAGED_KEY: &str = "oculum.saved.unreadable";
/// The view to return to after an update, for this tab only.
#[cfg(target_arch = "wasm32")]
const RESUME_KEY: &str = "oculum.resume";
pub const MOST: usize = 200;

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
    /// The camera and clock of an eye workspace. Absent in older moments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eye: Option<EyeView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EyeView {
    pub camera: String,
    pub orbit: [f32; 2],
    pub zoom: f32,
    pub pan: [f32; 2],
    pub cutaway: f32,
    pub explode: f32,
    /// Offset of the section plane, in millimetres.
    pub slice: f32,
    /// The scenario clock.
    pub time: f64,
}

impl Default for EyeView {
    fn default() -> Self {
        Self {
            camera: CameraPreset::Home.label().into(), orbit: [0.; 2], zoom: 1., pan: [0.; 2],
            cutaway: 0., explode: 0., slice: 0., time: 0.,
        }
    }
}

impl EyeView {
    fn capture(s: &AppState) -> Self {
        Self {
            camera: s.camera.label().into(),
            orbit: [s.orbit_yaw, s.orbit_pitch],
            zoom: s.zoom,
            pan: s.pan,
            cutaway: s.cutaway,
            explode: s.explode,
            slice: s.slice_offset,
            time: s.scenario_t,
        }
    }

    fn restore(&self, s: &mut AppState) {
        let numbers = [self.orbit[0], self.orbit[1], self.zoom, self.pan[0], self.pan[1], self.cutaway, self.explode, self.slice];
        if !numbers.iter().all(|v| v.is_finite()) || !self.time.is_finite() {
            return;
        }
        let presets = CameraPreset::ALL.into_iter().chain([CameraPreset::Section]);
        if let Some(preset) = presets.into_iter().find(|p| p.label() == self.camera) {
            s.set_camera(preset);
        }
        [s.orbit_yaw, s.orbit_pitch] = self.orbit;
        s.zoom = self.zoom.max(0.05);
        s.pan = self.pan;
        s.cutaway = self.cutaway.clamp(0., 1.);
        s.explode = self.explode.clamp(0., 1.);
        s.slice_offset = self.slice;
        s.set_scenario_t(self.time);
    }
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
            eye: (!body_active).then(|| EyeView::capture(s)),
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
        if let Some(eye) = &self.eye {
            eye.restore(s);
        }
    }
}

/// Where moments are kept: the browser's storage, or memory in tests.
trait Shelf {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str) -> Result<(), String>;
}

#[cfg(target_arch = "wasm32")]
struct Browser;
#[cfg(target_arch = "wasm32")]
impl Shelf for Browser {
    fn get(&self, key: &str) -> Option<String> {
        crate::web::storage_get(key)
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        crate::web::storage_set(key, value)
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Memory(std::cell::RefCell<std::collections::BTreeMap<String, String>>);
#[cfg(not(target_arch = "wasm32"))]
impl Shelf for Memory {
    fn get(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.0.borrow_mut().insert(key.into(), value.into());
        Ok(())
    }
}

fn with_shelf<T>(f: impl FnOnce(&dyn Shelf) -> T) -> T {
    #[cfg(target_arch = "wasm32")]
    return f(&Browser);
    #[cfg(not(target_arch = "wasm32"))]
    {
        thread_local! { static SHELF: Memory = Memory::default(); }
        SHELF.with(|shelf| f(shelf))
    }
}

#[derive(Default)]
struct Entries {
    /// In stored order, newest first. `Err`: an entry this version cannot read.
    list: Vec<Result<SavedMoment, Value>>,
}

impl Entries {
    fn read(shelf: &dyn Shelf) -> Self {
        let Some(raw) = shelf.get(KEY).or_else(|| shelf.get(FIRST_KEY)) else { return Self::default() };
        let rows = match serde_json::from_str(&raw) {
            Ok(Value::Array(rows)) => Some(rows),
            Ok(Value::Object(mut store)) => match store.remove("moments") {
                Some(Value::Array(rows)) => Some(rows),
                _ => None,
            },
            _ => None,
        };
        let Some(rows) = rows else {
            // Not a list at all. Keep the text where the next save does not replace it.
            if shelf.get(DAMAGED_KEY).is_none() {
                let _ = shelf.set(DAMAGED_KEY, &raw);
            }
            return Self::default();
        };
        Self { list: rows.into_iter().map(|row| SavedMoment::deserialize(&row).map_err(|_| row)).collect() }
    }

    fn write(&self, shelf: &dyn Shelf) -> Result<(), String> {
        let moments = self
            .list
            .iter()
            .map(|entry| match entry {
                Ok(m) => serde_json::to_value(m).map_err(|e| e.to_string()),
                Err(row) => Ok(row.clone()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        shelf.set(KEY, &serde_json::json!({ "version": VERSION, "moments": moments }).to_string())
    }

    fn moments(&self) -> Vec<SavedMoment> {
        self.list.iter().flatten().cloned().collect()
    }

    fn next_id(&self) -> u32 {
        let used = |entry: &Result<SavedMoment, Value>| match entry {
            Ok(m) => m.id,
            Err(row) => row.get("id").and_then(Value::as_u64).and_then(|id| id.try_into().ok()).unwrap_or(0),
        };
        self.list.iter().map(used).max().unwrap_or(0).saturating_add(1)
    }
}

pub fn load() -> Vec<SavedMoment> {
    with_shelf(|shelf| Entries::read(shelf).moments())
}

/// Adds a moment and returns its id with the whole list, or why it could not be saved.
pub fn add(moment: SavedMoment) -> Result<(u32, Vec<SavedMoment>), String> {
    with_shelf(|shelf| add_to(shelf, moment))
}

pub fn delete(id: u32) -> Result<Vec<SavedMoment>, String> {
    with_shelf(|shelf| delete_from(shelf, id))
}

fn add_to(shelf: &dyn Shelf, mut moment: SavedMoment) -> Result<(u32, Vec<SavedMoment>), String> {
    let mut entries = Entries::read(shelf);
    if entries.list.len() >= MOST {
        return Err(format!("You have {MOST} saved moments. Delete one first"));
    }
    moment.id = entries.next_id();
    let id = moment.id;
    entries.list.insert(0, Ok(moment));
    entries.write(shelf)?;
    Ok((id, entries.moments()))
}

fn delete_from(shelf: &dyn Shelf, id: u32) -> Result<Vec<SavedMoment>, String> {
    let mut entries = Entries::read(shelf);
    entries.list.retain(|entry| entry.as_ref().map_or(true, |m| m.id != id));
    entries.write(shelf)?;
    Ok(entries.moments())
}

/// Before the page reloads for an update: remember the view for this tab.
#[cfg(target_arch = "wasm32")]
pub fn keep_for_update(s: &AppState) {
    let moment = SavedMoment::capture(0, s, String::new(), String::new(), String::new());
    if let Ok(raw) = serde_json::to_string(&moment) {
        crate::web::set_tab_note(RESUME_KEY, &raw);
    }
}

/// After such a reload: return to that view.
pub fn resume(s: &mut AppState) {
    #[cfg(target_arch = "wasm32")]
    if let Some(moment) = crate::web::tab_note(RESUME_KEY)
        .and_then(|raw| serde_json::from_str::<SavedMoment>(&raw).ok())
    {
        moment.restore(s);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = s;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(title: &str) -> SavedMoment {
        SavedMoment::capture(0, &AppState::new(), title.into(), String::new(), "08:00".into())
    }
    fn titles(list: &[SavedMoment]) -> Vec<&str> {
        list.iter().map(|m| m.title.as_str()).collect()
    }

    #[test]
    fn a_bad_entry_is_kept_and_does_not_hide_the_others() {
        let shelf = Memory::default();
        let good = serde_json::to_value(SavedMoment { id: 4, ..moment("Heart") }).unwrap();
        let mut future = good.clone();
        future["id"] = 9.into();
        future["mode"] = "a mode of a later version".into();
        let old = serde_json::json!([{ "id": 7, "title": "no created field" }, good, future]).to_string();
        shelf.set(FIRST_KEY, &old).unwrap();
        assert_eq!(titles(&Entries::read(&shelf).moments()), ["Heart"]);

        let (id, list) = add_to(&shelf, moment("Lungs")).unwrap();
        assert_eq!((id, titles(&list)), (10, vec!["Lungs", "Heart"]), "ids of unreadable entries are not reused");
        delete_from(&shelf, 4).unwrap();
        let store: Value = serde_json::from_str(&shelf.get(KEY).unwrap()).unwrap();
        assert_eq!(store["version"], VERSION);
        assert_eq!(store["moments"].as_array().unwrap().len(), 3);
        assert_eq!(store["moments"][2], future, "written back unchanged");
        assert_eq!(shelf.get(FIRST_KEY).unwrap(), old, "the first version's list stays as it was");
    }

    #[test]
    fn a_store_that_is_not_a_list_is_put_aside() {
        let shelf = Memory::default();
        shelf.set(KEY, "{\"version\": 2, \"mom").unwrap();
        add_to(&shelf, moment("Heart")).unwrap();
        assert_eq!(shelf.get(DAMAGED_KEY).unwrap(), "{\"version\": 2, \"mom");
        assert_eq!(titles(&Entries::read(&shelf).moments()), ["Heart"]);
    }

    #[test]
    fn two_tabs_keep_each_others_moments() {
        // Both tabs loaded the empty list. Each change reads the store again.
        let shelf = Memory::default();
        let (first, _) = add_to(&shelf, moment("Tab one")).unwrap();
        let (second, list) = add_to(&shelf, moment("Tab two")).unwrap();
        assert_ne!(first, second);
        assert_eq!(titles(&list), ["Tab two", "Tab one"]);
        assert_eq!(titles(&delete_from(&shelf, second).unwrap()), ["Tab one"]);
    }

    #[test]
    fn a_full_store_or_list_is_reported_and_changes_nothing() {
        struct Full(Memory);
        impl Shelf for Full {
            fn get(&self, key: &str) -> Option<String> { self.0.get(key) }
            fn set(&self, _: &str, _: &str) -> Result<(), String> { Err("full".into()) }
        }
        assert_eq!(add_to(&Full(Memory::default()), moment("Heart")).unwrap_err(), "full");
        let shelf = Memory::default();
        for i in 0..MOST {
            add_to(&shelf, moment(&i.to_string())).unwrap();
        }
        assert!(add_to(&shelf, moment("one more")).unwrap_err().contains("Delete one"));
        assert_eq!(Entries::read(&shelf).list.len(), MOST, "the oldest is not dropped");
    }

    #[test]
    fn eye_moments_return_to_the_same_camera_section_and_time() {
        let mut s = AppState::new();
        crate::body::open_eye(&mut s);
        s.set_camera(CameraPreset::Fundus);
        (s.orbit_yaw, s.orbit_pitch, s.zoom, s.pan) = (0.4, -0.2, 1.7, [0.3, 0.1]);
        s.slice_offset = 2.5;
        let end = s.scenario().time.max;
        s.set_scenario_t(end * 0.5);
        let saved = SavedMoment::capture(1, &s, "Fundus".into(), String::new(), "08:00".into());
        let back: SavedMoment = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        let mut other = AppState::new();
        back.restore(&mut other);
        assert_eq!(EyeView::capture(&other), saved.eye.unwrap());
    }

    #[test]
    fn a_system_returns_with_its_camera_section_and_clock() {
        let mut s = AppState::new();
        crate::body::atlas_open_system(&mut s, 1);
        crate::body::section_example(&mut s);
        let saved = SavedMoment::capture(1, &s, "Section".into(), String::new(), "08:00".into());
        let view = saved.atlas.clone().unwrap();
        assert_eq!((view.section, view.clock), ((2, 14.5), 3.25));
        let back: SavedMoment = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        let mut other = AppState::new();
        back.restore(&mut other);
        crate::body::land(&mut other);
        assert_eq!(crate::body::atlas_moment(&other.body), view);
    }

    #[test]
    fn the_classic_workspace_returns_with_its_system_structure_and_section() {
        let mut s = AppState::new();
        crate::body::atlas_open_classic(&mut s);
        crate::body::classic_example(&mut s);
        let saved = SavedMoment::capture(1, &s, "Classic".into(), String::new(), "08:00".into());
        let back: SavedMoment = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        let mut other = AppState::new();
        back.restore(&mut other);
        assert_eq!(crate::body::atlas_moment(&other.body), saved.atlas.unwrap());
    }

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
