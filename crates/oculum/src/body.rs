//! Whole-body workspace. BodyParts3D mesh IDs, not label positions, drive interaction.
use crate::{
    state::{AppState, Mode},
    theme::*,
};
use rune::{
    Color, Cx, Drag, El, GesturePhase, Key, Phase, Pixels, ScrollSpec, TextEdit, Tx, WheelEvent,
    col, el, row, text_input,
};
use serde::Deserialize;
use std::sync::OnceLock;
mod add;
mod archive;
mod atlas;
mod compare;
mod detail;
mod content;
#[cfg(test)]
mod controls;
mod exams;
#[cfg(target_arch = "wasm32")]
mod cpu;
#[cfg(target_arch = "wasm32")]
mod first;
#[cfg(target_arch = "wasm32")]
mod gpu;
#[cfg(target_arch = "wasm32")]
mod guides;
mod imaging;
mod landmarks;
mod material;
mod learning;
mod library;
#[cfg(target_arch = "wasm32")]
mod link;
#[cfg(target_arch = "wasm32")]
mod live;
#[cfg(target_arch = "wasm32")]
mod march;
mod menu;
mod micro;
mod zoom;
pub(crate) use zoom::{calm, find_guides};
mod muscles;
mod notes;
pub(crate) mod offline;
mod organs;
mod phone;
mod plates;
mod practice;
#[cfg(any(test, target_arch = "wasm32"))]
mod preload;
pub(crate) mod quality;
mod radiograph;
#[cfg(all(feature = "review", target_arch = "wasm32"))]
mod review;
mod scans;
#[cfg(target_arch = "wasm32")]
mod screen;
#[cfg(target_arch = "wasm32")]
mod reel;
#[cfg(target_arch = "wasm32")]
mod stage;
mod sections;
mod slice;
mod station;
mod systems;
mod thumbs;
pub(crate) mod tree;
mod volumes;
mod voxels;
mod wheel;
mod wire;
#[cfg_attr(not(target_arch = "wasm32"), allow(unused_imports))]
use oculum_stage::{film, flight, jobs, phases, plan, reproject, source, tiles};
#[cfg(target_arch = "wasm32")]
mod worker;
#[cfg(target_arch = "wasm32")]
pub(crate) use link::set_waker;
#[cfg(test)]
#[path = "body/tests/navigation.rs"]
mod navigation_tests;
#[cfg(test)]
#[path = "body/tests/sexes.rs"]
mod sex_tests;

const LAYER_COUNT: usize = 19;
// These views retain indexing for the mesh loader, classic study tools and atlas rails.
pub(crate) static LAYERS: content::Layers = content::Layers;
static SYSTEMS: content::ClassicSystems = content::ClassicSystems;
static REGIONS: content::Regions = content::Regions;
pub(crate) static ATLAS_SYSTEMS: content::AtlasSystems = content::AtlasSystems;

use content::{caption, tables};
use oculum_content::{catalogue, tr};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pack: usize,
    name: String,
    id: String,
    concept_id: String,
    pub layer: usize,
    bounds: [[f32; 3]; 2],
    pub vertex_count: usize,
    pub index_count: usize,
    /// Set when the other body does not have it (`sex` in the model manifest).
    #[serde(default)]
    sex: Option<content::Variant>,
}
impl Part {
    /// Whether the male (0) or female (1) body has this part.
    pub(crate) fn fits(&self, variant: u8) -> bool {
        self.sex.is_none_or(|v| v.index() == variant)
    }
    /// A muscle's origin or insertion on the bone.
    pub fn attachment(&self) -> bool {
        self.layer == 14 && self.detailed() && (self.name.starts_with("Origin") || self.name.starts_with("Insertion"))
    }
    pub fn detailed(&self) -> bool {
        oculum_mesh::model(self.pack).is_some_and(|m| m.detail)
    }
    pub fn pack(&self) -> usize {
        self.pack
    }
    /// Part of the first view, and of the overview file that shows it. The female pelvis is not,
    /// except for the urinary organs: hers are in it.
    fn overview(&self) -> bool {
        OVERVIEW_MASK & (1 << self.layer) != 0 || self.layer == 18 && self.urinary()
    }
    /// A urinary organ of the female pelvis model.
    fn urinary(&self) -> bool {
        part_index(&self.id).is_some_and(|i| material::group("urinary:female").binary_search(&i).is_ok())
    }
    /// A close-up specimen of the `regional` pack, shown by itself.
    pub(crate) fn specimen(&self) -> bool {
        (37..42).contains(&self.pack)
    }
    fn primary(&self) -> bool {
        oculum_mesh::model(self.pack).is_some_and(|m| m.primary)
    }
}
#[derive(Deserialize)]
struct Concept {
    name: String,
    id: String,
    elements: Vec<usize>,
}
#[derive(Deserialize)]
pub struct Catalog {
    pub parts: Vec<Part>,
    concepts: Vec<Concept>,
}
pub fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(oculum_mesh::CATALOG).expect("build-validated catalogue"))
}
/// Atlas zoom limits (half-height in metres): organ detail to whole body.
/// Adapter label, shared-worker state (0 none/1 starting/2 ready/3 fallback) and software flag.
#[cfg(target_arch = "wasm32")]
pub(crate) fn backend_info() -> (String, u8, bool) {
    (gpu::adapter_info(), link::state(), gpu::software())
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn backend_info() -> (String, u8, bool) {
    (String::new(), 0, false)
}

const ATLAS_ZOOM: (f32, f32) = (0.02, 2.2);
/// Composite overview visible layers: arteries, veins, heart, central nervous system, lungs,
/// digestive, urinary, endocrine, lymphatic, skin shell and peripheral nerves. Skeleton,
/// muscle, connective tissue, sense organs and reproductive organs stay off so the body
/// reads like the reference home; their systems show them.
const OVERVIEW_MASK: u32 = (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6) | (1 << 7)
    | (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11) | (1 << 14) | (1 << 15);

pub struct Body {
    /// Identity of the geometry in the current RGBA/pick pair, independent of animation time.
    presented_view: u64,
    /// Hash of the visible picking geometry/pose of the delivered frame (no style or clock).
    presented_geometry: u64,
    /// Camera of the delivered colour frame, including screen-size corrections.
    presented_camera: Option<[f32; 8]>,
    add: add::Added,
    pair: compare::Pair,
    imaging_ui: imaging::Workspace,
    exams: exams::Exams,
    sections: sections::Sections,
    slice: slice::State,
    micro: micro::Study,
    zoom: zoom::Ladder,
    /// A rail row under the pointer: its parts (sorted) stay lit, the rest dims, and its
    /// name floats beside it on the stage.
    spotlight: Option<(Vec<usize>, String)>,
    focused: Option<station::Focus>,
    offline: bool,
    previous: Option<Box<Scene>>,
    learning: learning::Learning,
    library: library::Library,
    plates: plates::Plates,
    volumes: volumes::Volumes,
    scans: scans::Scans,
    voxels: voxels::Voxels,
    practice: practice::Practice,
    archive: archive::Archive,
    radiograph: radiograph::Radiograph,
    other: bool,
    phone: phone::Sheet,
    tree: tree::Tree,
    flight: Option<Flight>,
    last_frame: f64,
    muscle: muscles::Explorer,
    bone_opacity: f32,
    opacity: [f32; LAYER_COUNT],
    opacity_editor: Option<usize>,
    orbit: bool,
    system: usize,
    layers: bool,
    tools: bool,
    adding: bool,
    listing: bool,
    compare_mode: bool,
    subsection: usize,
    path: Vec<&'static str>,
    pointer: [f32; 2],
    disclosure: u8,
    landmarks: bool,
    labels: landmarks::Labels,
    colored: bool,
    pub active: bool,
    /// Structure ids of the delivered frame (part index + 1, 0 none) on a grid of `size`.
    ids: Vec<u16>,
    size: [u32; 2],
    /// A point on the surface of each of them, and how often there were new ones.
    spots: Vec<wire::Seen>,
    spots_news: u64,
    spots_view: u64,
    /// Logical stage size (points) covered by the displayed frame.
    stage: [f32; 2],
    /// Wheel/pinch zoom renders the fast, unsupersampled frame until this time (unix ms).
    moving_until: i64,
    error: Option<String>,
    mask: u32,
    selected: Option<usize>,
    hover: Option<usize>,
    hidden: Vec<usize>,
    only: Option<Vec<usize>>,
    search: TextEdit,
    region: usize,
    pivot: [f32; 3],
    half: f32,
    angles: [f32; 2],
    pan: [f32; 2],
    start: [f32; 2],
    dragging: bool,
    plane: i32,
    cut: f32, // millimetres from the pivot, independent of zoom
    pub(crate) style: usize,
    left: bool,
    resources: bool,
    question: Option<usize>,
    page: usize,
    scenes: bool,
    compare: Option<usize>,
    /// Reference-style atlas state: overview composite, selected system filter, body variant.
    pub variant: u8,
    pub overview: bool,
    pub atlas_system: Option<usize>,
    pub anim_t: f64,
    pub motion_paused: bool,
    exposed_eye: bool,
    story_back: Vec<AtlasMoment>,
    pub atlas_title: Option<String>,
    pub atlas_hidden_layers: u32,
    /// The system an inside view was opened from: Back returns there.
    pub atlas_parent: Option<usize>,
}
impl Body {
    pub(crate) fn returning_from_story(&self) -> bool {
        self.overview && !self.story_back.is_empty() && !self.zoom.active
            && !self.micro.active && !self.subworkspace()
    }

    fn retry_models(&mut self) {
        self.error = None;
        #[cfg(target_arch="wasm32")]
        link::retry();
    }
    /// What stopped the 3D view, if anything did.
    fn problem(&self) -> Option<String> {
        #[cfg(target_arch="wasm32")]
        if let Some(message) = link::error() {
            return Some(message);
        }
        self.error.clone()
    }
    pub fn new() -> Self {
        Self {
            phone: Default::default(),
            previous: None,
            offline: false,
            library: Default::default(),
            plates: Default::default(),
            volumes: Default::default(),
            scans: Default::default(),
            slice: Default::default(),
            add: Default::default(),
            pair: Default::default(),
            imaging_ui: Default::default(),
            exams: Default::default(),
            sections: Default::default(),
            micro: Default::default(),
            zoom: Default::default(),
            spotlight: None,
            focused: None,
            voxels: Default::default(),
            practice: Default::default(),
            archive: Default::default(),
            radiograph: Default::default(),
            other: false,
            tree: Default::default(),
            flight: None,
            last_frame: 0.,
            orbit: false,
            muscle: Default::default(),
            bone_opacity: 1.,
            opacity: [1.; LAYER_COUNT],
            opacity_editor: None,
            system: 0,
            layers: false,
            tools: false,
            adding: false,
            listing: false,
            compare_mode: false,
            subsection: 0,
            path: Vec::new(),
            pointer: [0.0; 2],
            disclosure: 1,
            landmarks: false,
            labels: Default::default(),
            colored: false,
            active: true,
            ids: vec![],
            presented_view: 0,
            presented_geometry: 0,
            presented_camera: None,
            size: [0, 0],
            spots: vec![],
            spots_news: 0,
            spots_view: 0,
            stage: [0., 0.],
            moving_until: 0,
            error: None,
            mask: OVERVIEW_MASK,
            selected: None,
            hover: None,
            hidden: vec![],
            only: None,
            search: TextEdit::new(""),
            region: 0,
            pivot: [0.0, 0.88, 0.0],
            half: 1.02,
            angles: [0.0; 2],
            pan: [0.0; 2],
            start: [0.0; 2],
            dragging: false,
            scenes: false,
            compare: None,
            plane: 0,
            cut: 0.0,
            style: 0,
            left: true,
            resources: false,
            question: None,
            learning: Default::default(),
            page: 0,
            variant: 0,
            overview: true,
            atlas_system: None,
            anim_t: 0.0,
            motion_paused: false,
            exposed_eye: false,
            story_back: Vec::new(),
            atlas_title: None,
            atlas_hidden_layers: 0,
            atlas_parent: None,
        }
    }
    fn pose(&self) -> [f32; 8] {
        let mut to = [
            self.pivot[0],
            self.pivot[1],
            self.pivot[2],
            self.half,
            self.angles[0],
            self.angles[1],
            self.pan[0],
            self.pan[1],
        ];
        if let Some(f) = &self.flight {
            let t = (f.elapsed / FLIGHT_SECONDS).clamp(0.,1.);
            let smooth = t * t * t * (10. + t * (6. * t - 15.));
            // Interpolate the projected target in screen space. The same
            // path in reverse keeps the small organ centred on the way out.
            let ratio = (to[3] / f.from[3]).max(1e-5);
            let centre = if ratio < 1. {
                1. - (1.-smooth) * ratio.powf(smooth)
            } else { smooth * ratio.powf(smooth-1.) };
            for (i, v) in to.iter_mut().enumerate() {
                let mut diff = *v - f.from[i];
                if i == 4 {
                    diff = diff.sin().atan2(diff.cos());
                }
                *v = if i == 3 {
                    f.from[i]
                        * (*v / f.from[i]).powf(smooth)
                        * (1. + f.pull * (std::f32::consts::PI * t).sin())
                } else if i < 3 {
                    f.from[i] + diff * centre
                } else {
                    f.from[i] + diff * smooth
                };
            }
        }
        to
    }
    fn fly(&mut self, pull: f32) {
        if self.on_stage() && !zoom::calm() {
            self.flight = Some(Flight {
                from: self.pose(),
                elapsed: 0.,
                pull,
                exit: None,
            });
        }
    }
    /// Starts a camera flight from an earlier pose (state resets in between must not snap).
    fn fly_from(&mut self, from: [f32; 8]) {
        if self.on_stage() && !zoom::calm() {
            self.flight = Some(Flight { from, elapsed: 0., pull: 0., exit: None });
        }
    }
    /// Stops a flight where the camera is now. The section is stored relative to the pivot,
    /// so it is moved the other way and stays at the same place in the body.
    fn interrupt(&mut self) {
        let [x, y, z, half, yaw, pitch, px, py] = self.pose();
        if self.plane != 0 {
            let axis = self.plane.unsigned_abs() as usize - 1;
            self.cut += (self.pivot[axis] - [x, y, z][axis]) * 1000.;
        }
        self.pivot = [x, y, z];
        self.half = half;
        self.angles = [yaw, pitch];
        self.pan = [px, py];
        self.flight = None;
    }
    /// Screen offset the renderer adds to `pan`: panel clearance and phone framing.
    fn shift(&self, w: f32, h: f32) -> [f32; 2] {
        let context = self.system == 0
            && self.tree.scene.is_some()
            && self.plane == 0
            && self.mask() & 1 != 0
            && !self.landmarks;
        let wide = self.left && self.selected.is_none() && w >= 980.;
        [
            if self.plane != 0 && wide && !self.overview {
                198. / w
            } else if context && wide {
                286. / w
            } else {
                0.
            },
            if self.overview && w < 760. {
                // Atlas phone layout: the body sits just below centre under the masthead;
                // an opened structure rises above the bottom reading sheet.
                if self.only.is_none() { -0.04 }
                else if self.selected.is_some() || self.zoom.active { atlas::mobile_stage(w,h)[1] }
                else { 0. }
            } else if w < 860. && self.region == 0 && self.only.is_none() {
                0.10
            } else {
                0.
            },
        ]
    }
    /// The study sub-workspaces, quizzes and overlays that own the stage and hold the
    /// breathing clock.
    fn subworkspace(&self) -> bool {
        self.offline
            || self.library.active
            || self.imaging_ui.active
            || self.voxels.active
            || self.practice.active
            || self.archive.active
            || self.plates.active
            || self.question.is_some()
            || self.volumes.active
            || self.scans.active
            || self.radiograph.active
            || self.sections.active
            || self.adding
            || self.listing
            || self.compare_mode
    }
    /// Moving/clock state shared by rendering, the breathing clock and films.
    pub(super) fn mode(&self, now_ms: i64) -> quality::Mode {
        quality::mode(quality::ModeInput {
            dragging: self.dragging,
            flight: self.flight.is_some(),
            now_ms,
            moving_until_ms: self.moving_until,
            sectioned: (self.plane != 0 && !self.zoom.active) || self.micro.active,
            paused: zoom::calm() || if self.zoom.active { self.zoom.paused } else { self.motion_paused },
            subworkspace: self.subworkspace(),
            review: cfg!(feature = "review"),
        })
    }
    /// Half-height the renderer frames at this stage width. Phones show the whole atlas body
    /// with headroom for the masthead and pills, as the reference does.
    pub(super) fn view_half(&self, half: f32, w: f32, h: f32) -> f32 {
        if self.overview && w < 760. && self.only.is_none() {
            let fit = self.system_view().map_or(0.0, |v| {
                v.min_width * 0.5 * h / (w.max(1.) * v.half)
            });
            half * 1.16f32.max(fit)
        } else if self.overview && self.only.is_some() && w < 760. && (self.selected.is_some() || self.zoom.active) {
            // Fit both the narrow side and the vertical space left by the reading card.
            let [_,top,_,bottom] = atlas::mobile_stage_rect(w,h);
            half * (h / (bottom-top)).max(0.84*h/w.max(1.))
        } else if self.overview && self.only.is_some() && w < h * 0.84 {
            // A structure fitted by height overflows a portrait phone sideways: also fit
            // its width (focus() sizes `half` from the largest extent).
            half * (0.84 * h / w.max(1.))
        } else if w < 860. && self.region == 0 && self.only.is_none() {
            half * 1.03
        } else {
            half
        }
    }
    /// Half-height limits: the atlas stops at organ detail and the whole body; the classic
    /// workspace reaches cell scale. Shared by wheel, pinch, keys and the zoom buttons.
    pub(crate) fn zoom_range(&self) -> (f32, f32) {
        if self.zoom.active && let Some(cut) = &self.zoom.current().cut {
            return (cut.half * 0.3, cut.half * 2.2);
        }
        if self.overview { ATLAS_ZOOM } else { (0.002, 3.0) }
    }
    /// Zooms by a button or key. During a flight the destination is scaled, never the pose
    /// the camera happens to pass through.
    pub(crate) fn zoom_step(&mut self, factor: f32) {
        let from = self.pose();
        let (lo, hi) = self.zoom_range();
        self.half = (self.half / factor).clamp(lo, hi);
        if self.flight.is_some() {
            self.fly_from(from);
        }
    }
    /// Zooms by `factor` (> 1 magnifies) keeping window point (x, y) in place.
    fn zoom_at(&mut self, factor: f32, x: f32, y: f32, w: f32, h: f32) {
        let (lo, hi) = self.zoom_range();
        // A framing already outside the range may only move back into it.
        let half = (self.half / factor.max(0.2)).clamp(lo.min(self.half), hi.max(self.half));
        let f = self.half / half;
        let [sx, sy] = self.shift(w,h);
        let m = [2. * x / w - 1. - sx, 1. - 2. * y / h - sy];
        if m.iter().all(|v| v.is_finite()) {
            self.pan = [m[0] - f * (m[0] - self.pan[0]), m[1] - f * (m[1] - self.pan[1])];
        }
        self.half = half;
    }
    /// Two-finger touch drag moves the model with the fingers.
    fn pan_by(&mut self, dx: f32, dy: f32, w: f32, h: f32) {
        self.pan = [self.pan[0] + 2. * dx / w, self.pan[1] - 2. * dy / h];
    }
    fn region(&mut self, i: usize) {
        self.previous = None;
        self.fly(0.06);
        self.tree = Default::default();
        let Some(&(_, y, half)) = REGIONS.get(i) else { return };
        self.region = i;
        self.pivot = [0.0, y, 0.0];
        self.half = half;
        self.angles = [0.0; 2];
        self.pan = [0.0; 2];
        self.cut = 0.0;
        self.hover = None;
    }
    fn load_system(&mut self, index: usize) {
        self.overview = false;
        self.atlas_system = None;
        self.add = Default::default();
        self.path.clear();
        self.slice = Default::default();
        if self.system != index {
            self.phone = phone::Sheet::None;
        }
        self.muscle = Default::default();
        self.error = None;
        self.bone_opacity = 1.;
        self.opacity = [1.; LAYER_COUNT];
        self.opacity_editor = None;
        self.orbit = false;
        self.question = None;
        self.system = index;
        self.subsection = 0;
        self.restore();
        self.mask = SYSTEMS[index].1;
        self.region(0);
        if let Some(camera) = tables().classic_defs.get(index).and_then(|d| d.camera) {
            self.pivot[1] = camera.y;
            self.half = camera.half;
            self.angles[0] = camera.yaw.unwrap_or_default();
        }
    }
    /// Visible layer mask for the reference-style atlas (overview or one of the 14 systems).
    pub(crate) fn atlas_mask(&self) -> u32 {
        let mask = self
            .atlas_system
            .and_then(|i| ATLAS_SYSTEMS.get(i))
            .map_or(OVERVIEW_MASK, |s| s.mask);
        atlas_layers(mask, self.variant) & !self.atlas_hidden_layers
    }
    /// Return to the reference overview: composite body, full framing, no card/selection.
    pub(crate) fn home_overview(&mut self) {
        // Hidden layers belong to the view they were chosen in.
        self.atlas_hidden_layers = 0;
        self.exposed_eye = false;
        self.story_back.clear();
        self.focused = None;
        self.error = None;
        self.spotlight = None;
        self.overview = true;
        self.atlas_system = None;
        self.mask = OVERVIEW_MASK;
        self.plane = 0;
        self.cut = 0.0;
        self.selected = None;
        self.hover = None;
        self.hidden.clear();
        self.only = None;
        self.previous = None;
        self.compare_mode = false;
        self.compare = None;
        self.adding = false;
        self.listing = false;
        self.resources = false;
        self.layers = false;
        self.tools = false;
        self.orbit = false;
        self.question = None;
        self.landmarks = false;
        self.muscle = Default::default();
        self.opacity = [1.0; LAYER_COUNT];
        self.bone_opacity = 1.0;
        self.region = 0;
        self.pivot = [0.0, 0.88, 0.0];
        self.half = 1.02;
        self.angles = [0.0; 2];
        self.pan = [0.0; 2];
        self.flight = None;
        self.dragging = false;
        self.phone = phone::Sheet::None;
        self.search = TextEdit::new("");
        self.page = 0;
        self.atlas_title = None;
        self.atlas_parent = None;
    }
    pub(crate) fn open_atlas_system(&mut self, index: usize) {
        self.home_overview();
        self.atlas_system = ATLAS_SYSTEMS.len().checked_sub(1).map(|last| index.min(last));
        self.frame_system();
    }
    fn respiratory(&self) -> bool {
        self.overview && self.only.is_none()
            && self.atlas_system.and_then(|i| ATLAS_SYSTEMS.get(i)).is_some_and(|s| s.key == "respiratory")
    }
    fn paired_lungs(&self) -> bool {
        self.only.as_ref().is_some_and(|ids| {
            let lobes = material::group("lung:lobes");
            !lobes.is_empty() && lobes.iter().all(|i| ids.contains(i))
        })
    }
    fn specimen_view(&self) -> Option<&'static material::View> {
        if self.paired_lungs() {
            return material::view("lung");
        }
        let group = self.only.as_ref()?;
        if !self.exposed_eye && let Some(view) = material::eye(group) {
            return Some(view);
        }
        if let Some(key) = atlas::related::study(group).and_then(|e| e.view.as_deref()) {
            return material::view(key);
        }
        (group.iter().filter(|&&i| catalog().parts[i].layer == 5).count() >= 3)
            .then(|| material::view("heart")).flatten()
    }
    fn frame_specimen(&mut self) {
        if let Some(view) = self.specimen_view() {
            self.pivot = view.centre;
            self.half = view.half;
            self.angles = view.angles;
        }
    }
    fn system_view(&self) -> Option<&'static material::View> {
        let system = ATLAS_SYSTEMS.get(self.atlas_system?)?;
        if self.variant == 1 && let Some(view) = material::view(&format!("{}:female", system.key)) {
            return Some(view);
        }
        material::view(system.key)
    }
    fn system_shell(&self) -> bool {
        self.overview && self.only.is_none() && self.plane == 0
            && self.atlas_system.and_then(|i| ATLAS_SYSTEMS.get(i))
                .is_some_and(|system| system.mask & (1 << 14) == 0)
    }
    fn frame_system(&mut self) {
        (self.pivot, self.half) = if let Some(view) = self.system_view() {
            self.angles = view.angles;
            (view.centre, view.half)
        } else {
            ([0.0, 0.88, 0.0], 1.02)
        };
    }

    /// An adjacent structure can be outside the saved camera. Preview its own bounds
    /// without changing the selection, parent, or camera the user is returning to.
    fn preview(&self) -> Option<(&[usize], [f32;8])> {
        let (group,_) = self.spotlight.as_ref()?;
        if self.zoom.active || self.plane != 0 || !self.overview {return None;}
        if let Some(view) = atlas::related::study(group).and_then(|e| e.view.as_deref()).and_then(material::view)
            && self.only.as_deref() != Some(group.as_slice())
        {
            let [x,y,z] = view.centre;
            return Some((group, [x, y, z, view.half, view.angles[0], view.angles[1], 0., 0.]));
        }
        if let Some(current) = &self.only {
            if group.iter().any(|i|current.contains(i)) {return None;}
            if self.paired_lungs() && group.iter().any(|i| material::group("lung:context").contains(i)) {
                return None;
            }
        } else if group.iter().any(|&i| {
            let p=&catalog().parts[i];
            (p.primary() && self.atlas_mask() & (1<<p.layer)!=0) ||
                (self.variant == 1 && self.atlas_system.is_none() && p.overview() && self.atlas_hidden_layers & (1<<9)==0) ||
                (self.respiratory() && material::group("lung:context").binary_search(&i).is_ok()) ||
                (self.atlas_hidden_layers & (1 << p.layer) == 0
                    && self.system_view().is_some_and(|view| view.additions().any(|id| id == i)))
        }) {return None;}
        let ([x,y,z],half)=thumbs::framing(group)?;
        Some((group,[x,y,z,(half*1.24).max(0.01),0.,0.,0.,0.]))
    }
    /// Set the reference body variant (0 male/BodyParts3D, 1 female/HRA+CT shell + female pelvis).
    pub(crate) fn set_variant(&mut self, variant: u8) {
        let before = self.system_view();
        self.variant = variant.min(1);
        // Female variant shows the female genital layer in place of the male reproductive layer.
        if self.atlas_system.is_none() {
            self.mask = OVERVIEW_MASK;
        } else if before != self.system_view() {
            self.frame_system();
            self.pan = [0.; 2];
            self.flight = None;
            self.spotlight = None;
        }
    }
    /// Layers the current atlas view is built from, before the Body layers sheet hides any:
    /// the open structure's layers, or the system's (overview's) for this body variant.
    pub(crate) fn atlas_base_layers(&self) -> u32 {
        if self.respiratory() || self.paired_lungs() {
            return self.lung_context().fold((1<<7)|(1<<14), |mask, i| mask | (1 << catalog().parts[i].layer));
        }
        if let Some(group) = &self.only {
            return group.iter().fold(0, |m, &i| m | (1 << catalog().parts[i].layer));
        }
        let base = self.atlas_system.and_then(|i| ATLAS_SYSTEMS.get(i)).map_or(OVERVIEW_MASK, |sys| sys.mask);
        let mut mask = atlas_layers(base, self.variant);
        if self.system_shell() {
            mask |= 1 << 14;
        }
        if let Some(view) = self.system_view() {
            for i in view.additions() {
                mask |= 1 << catalog().parts[i].layer;
            }
        }
        mask
    }
    fn lung_context(&self) -> impl Iterator<Item = usize> {
        let upper_airway = self.respiratory();
        material::group("lung:context").iter().copied().filter(move |&i| {
            // The upper pharynx lies above the thoracic close-up.
            upper_airway || catalog().parts[i].layer != 8
        })
    }
    pub(crate) fn atlas_is_inside(&self) -> bool {
        self.selected.is_some() || self.only.is_some()
    }
    pub(crate) fn toggle_atlas_layer(&mut self, layer: usize) {
        self.atlas_hidden_layers ^= 1 << layer;
    }
    pub(crate) fn reset_atlas_layers(&mut self) {
        self.atlas_hidden_layers = 0;
    }
    fn toggle(&mut self, i: usize) {
        tree::toggle(self, i);
    }
    fn focus(&mut self, group: &[usize]) {
        self.fly(0.);
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for &i in group {
            let p = &catalog().parts[i];
            for k in 0..3 {
                lo[k] = lo[k].min(p.bounds[0][k]);
                hi[k] = hi[k].max(p.bounds[1][k]);
            }
        }
        self.half = 0.01;
        for k in 0..3 {
            self.pivot[k] = (lo[k] + hi[k]) * 0.5;
            self.half = self.half.max((hi[k] - lo[k]) * 0.83);
        }
        self.pan = [0.0; 2];
        self.cut = 0.0;
    }
    /// Keep what one body has. A group that only the other body has brings that body with it.
    fn one_body(&mut self, group: &mut Vec<usize>) {
        let fits = |v: u8| move |i: &usize| catalog().parts[*i].fits(v);
        if !group.iter().any(fits(self.variant)) && group.iter().any(fits(1 - self.variant)) {
            self.variant = 1 - self.variant;
        }
        group.retain(fits(self.variant));
    }
    fn isolate(&mut self, mut group: Vec<usize>) {
        self.previous = None;
        self.phone = phone::Sheet::None;
        if group.is_empty() {
            return;
        }
        self.one_body(&mut group);
        self.tree.original = group.clone();
        self.tree.scene = None;
        self.focus(&group);
        self.hover = None;
        self.selected = (group.len() == 1).then_some(group[0]);
        self.only = Some(group);
    }
    // Explicit isolation is temporary. Keep the preset and layer edits for Back.
    fn inspect(&mut self, ids: Vec<usize>) {
        if ids.is_empty() {
            return;
        }
        let previous = self.previous.take().unwrap_or_else(|| {
            Box::new(Scene {
                tree: std::mem::take(&mut self.tree),
                only: self.only.take(),
                hidden: std::mem::take(&mut self.hidden),
                pose: self.pose(),
                plane: self.plane,
                cut: self.cut,
            })
        });
        self.plane = 0;
        self.isolate(ids);
        self.previous = Some(previous);
    }
    fn back(&mut self) {
        let Some(scene) = self.previous.take() else {
            self.restore();
            return;
        };
        self.fly(0.);
        self.only = scene.only;
        self.hidden = scene.hidden;
        self.tree = scene.tree;
        self.selected = None;
        self.hover = None;
        self.landmarks = false;
        self.plane = scene.plane;
        self.cut = scene.cut;
        let [x, y, z, half, yaw, pitch, px, py] = scene.pose;
        self.pivot = [x, y, z];
        self.half = half;
        self.angles = [yaw, pitch];
        self.pan = [px, py];
    }
    fn mask(&self) -> u32 {
        self.only.as_ref().map_or(self.mask, |list| {
            list.iter()
                .fold(0, |m, &i| m | (1 << catalog().parts[i].layer))
        })
    }
    fn visible(&self) -> Vec<usize> {
        if self.overview && self.only.is_none() {
            let mask = self.atlas_mask();
            let mut ids: Vec<_> = catalog()
                .parts
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    (p.primary() && p.fits(self.variant) && mask & (1 << p.layer) != 0 && !self.hidden.contains(&i))
                        .then_some(i)
                })
                .collect();
            if self.variant == 1 && self.atlas_system.is_none() && self.atlas_hidden_layers & (1 << 9) == 0 {
                // Her bladder and urethra are on the layer of the female pelvis.
                ids.extend(material::group("urinary:female").iter().copied().filter(|i| !self.hidden.contains(i)));
                ids.sort_unstable();
            }
            if let Some(view) = self.system_view() {
                ids.extend(view.additions().filter(|&i| {
                    catalog().parts[i].fits(self.variant) && self.atlas_hidden_layers & (1 << catalog().parts[i].layer) == 0
                        && !self.hidden.contains(&i)
                }));
                for id in view.hide.iter().filter_map(|id| part_index(id)) {
                    if !self.spotlight.as_ref().is_some_and(|(group, _)| group.contains(&id)) {
                        ids.retain(|&i| i != id);
                    }
                }
                ids.sort_unstable();
                ids.dedup();
            }
            return ids;
        }
        let mut ids = self.only.clone().unwrap_or_else(|| {
            catalog()
                .parts
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    (p.primary()
                        && self.mask & (1 << p.layer) != 0
                        && !self.hidden.contains(&i)
                        && !(self.system == 1
                            && p.name.contains("aponeurosis of external abdominal"))
                        && !(self.system == 6 && p.name == "Greater omentum")
                        && !(self.system == 3 && p.name.ends_with(" lens")))
                    .then_some(i)
                })
                .collect()
        });
        if self.overview && self.atlas_hidden_layers != 0 {
            // Body layers switched off in the sheet also apply inside a structure.
            ids.retain(|&i| self.atlas_hidden_layers & (1 << catalog().parts[i].layer) == 0);
        }
        if self.previous.is_none() {
            add::extend(self, &mut ids);
        }
        ids.retain(|&i| catalog().parts[i].fits(self.variant));
        ids
    }
    fn restore(&mut self) {
        self.muscle = Default::default();
        self.landmarks = false;
        self.compare_mode = false;
        self.adding = false;
        self.hidden.clear();
        self.only = None;
        self.selected = None;
        self.compare = None;
        self.hover = None;
        self.region(self.region);
    }
    fn hide(&mut self, i: usize) {
        if !self.hidden.contains(&i) {
            self.hidden.push(i);
        }
        self.selected = None;
        self.hover = None;
        if let Some(group) = &mut self.only {
            group.retain(|&x| x != i);
        }
    }
    fn view_key(&self) -> u64 {
        use std::hash::{Hash,Hasher};
        let mut hash=std::collections::hash_map::DefaultHasher::new();
        (self.overview,self.atlas_system,self.variant,self.system,self.mask,self.atlas_hidden_layers,
            self.plane,self.compare_mode,self.compare,&self.hidden,&self.only,
            self.preview().map(|(ids,_)|ids)).hash(&mut hash);
        self.focused.as_ref().map(|f| &f.station.key).hash(&mut hash);
        self.exposed_eye.hash(&mut hash);
        hash.finish()
    }

    /// The stage has shown something: the worker, or before it the CPU preview. (Neither a film
    /// nor the preview has ids.)
    fn on_stage(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        if link::any_picture() || first::ready() {
            return true;
        }
        !self.ids.is_empty()
    }
    /// The open view is not on the stage yet.
    fn awaits_picture(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return !first::ready() && link::waits().is_some_and(|(_, ms)| ms > 250.);
        #[cfg(not(target_arch = "wasm32"))]
        !self.current_frame()
    }
    fn current_frame(&self)->bool {
        !self.ids.is_empty() && self.presented_view == self.view_key()
    }

    /// Pictures made at build time that can stand in for this view: the whole body and each
    /// system, from several sides (see `film`).
    #[cfg(target_arch = "wasm32")]
    fn film(&self, yaw: f32, pitch: f32) -> Option<film::Look> {
        if !self.overview || self.only.is_some() || self.plane != 0 || self.atlas_hidden_layers != 0 || self.compare_mode {
            return None;
        }
        let view = match self.atlas_system {
            Some(i) => ATLAS_SYSTEMS.get(i)?.key.clone(),
            None => "home".into(),
        };
        Some(film::Look {
            set: "packs/atlas/film/manifest.json".into(),
            step: if self.variant == 0 { view.to_string() } else { format!("{view}-female") },
            yaw: yaw.to_degrees(),
            pitch: pitch.to_degrees(),
            // The manifest says what a picture shows, and the worker finds its place.
            at: [0.5; 2],
            height: 1.,
            next: Vec::new(),
        })
    }
    /// The camera the renderer gets for a stage of this size.
    fn camera(&self, w: f32, h: f32) -> [f32; 8] {
        let [x, y, z, half, yaw, pitch, px, py] = self.preview().map_or_else(|| self.pose(), |(_, pose)| pose);
        let [sx, sy] = self.shift(w, h);
        [x, y, z, self.view_half(half, w, h), yaw, pitch, px + sx, py + sy]
    }
    fn hit(&self, x: f32, y: f32, w: f32, h: f32) -> Option<usize> {
        if !self.current_frame() || self.flight.is_some() {return None;}
        let [a, b] = self.size;
        if x < 0.0 || y < 0.0 || x >= w || y >= h {
            return None;
        }
        let pos = (y / h * b as f32) as usize * a as usize + (x / w * a as f32) as usize;
        usize::from(*self.ids.get(pos)?).checked_sub(1).filter(|i| *i < catalog().parts.len())
    }
}
const FLIGHT_SECONDS: f32 = 0.52;
struct Flight {
    from: [f32; 8],
    elapsed: f32,
    pull: f32,
    exit: Option<zoom::Exit>,
}
struct Scene {
    tree: tree::Tree,
    only: Option<Vec<usize>>,
    hidden: Vec<usize>,
    pose: [f32; 8],
    plane: i32,
    cut: f32,
}

pub fn key(b: &mut Body, k: &Key, tx: &mut Tx) -> bool {
    if b.imaging_ui.active {
        return imaging::key(b, k);
    }
    match k {
        Key::Escape if b.adding => b.adding = false,
        Key::Escape if b.micro.active => b.micro.active = false,
        _ if b.micro.active => return false,
        Key::Escape if b.focused.is_some() && !b.micro.active => {station::back(b);}
        Key::Escape if b.zoom.active => zoom::step_up(b),
        _ if b.zoom.active => return false,
        Key::Escape if b.offline => b.offline = false,
        _ if b.offline => return false,
        Key::Escape if b.volumes.active => b.volumes.active = false,
        Key::Escape if b.scans.active => b.scans.active = false,
        Key::Escape if b.voxels.active => b.voxels.active = false,
        Key::Escape if b.practice.active => b.practice.active = false,
        Key::Escape if b.radiograph.active => b.radiograph.active = false,
        Key::Escape if b.archive.active => b.archive.active = false,
        _ if b.archive.active
            || b.volumes.active
            || b.scans.active
            || b.voxels.active
            || b.practice.active
            || b.radiograph.active =>
        {
            return false;
        }
        Key::Text(t) if t == "/" && !b.library.active && !b.volumes.active && !b.plates.active => {
            b.left = true;
            b.phone = phone::Sheet::Systems;
            b.question = None;
            b.page = 0;
            tx.focus_when_shown("body-search", true);
        }
        Key::Up if b.plane != 0 => slice::step(b, 3.),
        Key::Down if b.plane != 0 => slice::step(b, -3.),
        Key::Escape if b.library.active => b.library.active = false,
        Key::Escape if b.plates.active => b.plates.active = false,
        Key::Escape if b.other => b.other = false,
        Key::Escape if b.compare_mode => compare::toggle(b),
        Key::Escape if b.tools => b.tools = false,
        Key::Escape if b.resources || b.listing => {
            b.resources = false;
            b.listing = false;
            tx.instant();
        }
        Key::Escape if b.plane != 0 => slice::set(b, 0),
        Key::Escape if b.previous.is_some() => b.back(),
        Key::Escape if b.overview && b.selected.is_none() && b.only.is_none() && b.atlas_system.is_none() => {
            return false;
        }
        Key::Escape if b.overview && (b.only.is_some() || b.atlas_system.is_some()) => {
            // One step up: structure -> the system it was opened from -> whole body.
            match (b.only.is_some(), b.atlas_parent) {
                (true, Some(system)) => b.open_atlas_system(system),
                _ => b.home_overview(),
            }
        }
        Key::Escape if b.selected.is_some() && b.question.is_none() => {
            b.selected = None;
            b.landmarks = false;
        }
        Key::Text(t) if t == " " && b.muscle.motion.is_some() => {
            b.muscle.playing = !b.muscle.playing
        }
        Key::Text(t) if t == " " && b.muscle.motion.is_none() && b.plane == 0 => {
            b.motion_paused = !b.motion_paused;
            if !b.motion_paused {
                tx.wake_after(std::time::Duration::from_millis(33));
            }
        }
        Key::Escape => {
            b.question = None;
            b.resources = false;
            b.restore();
        }
        Key::Delete if b.question.is_none() => {
            if let Some(i) = b.selected {
                b.hide(i)
            }
        }
        Key::Text(t) if t == "+" => b.zoom_step(1.2),
        Key::Text(t) if t == "-" => b.zoom_step(1. / 1.2),
        _ => return false,
    }
    true
}
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
/// Base colour of a part in the anatomy studio (low 24 bits RGB), shared by the main frame
/// and rail thumbnails. `shell`: the overview's cool translucent body shell replaces skin.
fn part_color(p: &Part, shell: bool) -> u32 {
    if p.specimen() && let Some(rgb) = part_index(&p.id).and_then(material::swatch) {
        return rgb;
    }
    if p.pack() == 25 {
        return crate::eye::mri::TISSUES[(p.id.as_bytes().last().unwrap() - b'0') as usize].1;
    }
    // Reference overview: cool blue-slate body shell over the warm organ composite.
    if shell && p.layer == 14 {
        return 0x5b7c95;
    }
    let name = p.name.to_ascii_lowercase();
    match p.layer {
        0 | 2
            if ["cartilage", "disc", "disk", "meniscus", "labrum", "cricoid"].iter().any(|k| name.contains(k))
                && !name.contains("ligament") =>
        {
            0xb9cbd5
        }
        0 if name.contains("tooth") || name.contains("molar") || name.contains("incisor") => {
            0xffefd1
        }
        2 if name.contains("fat pad") => 0xf0cb74,
        1 if [
            "tendon",
            "aponeurosis",
            "retinaculum",
            "fascia of",
            "expansion",
            "ligament",
            "linea alba",
            "iliotibial",
        ]
        .iter()
        .any(|k| name.contains(k)) =>
        {
            0xe7d8c5
        }
        14 if p.attachment() && name.starts_with("origin") => 0xf33932,
        14 if p.attachment() => 0x397fea,
        6 if name.ends_with(" lens") => 0xdbdeca,
        6 if name.contains("ventricle") => 0x87b7cd,
        6 if name.contains("nerve") => 0xf2c85b,
        6 => 0xd79c89,
        7 if name.contains("bronch") || name.contains("trachea") => 0xe5cdb2,
        7 => 0xd98b86,
        8 if name.contains("liver") => 0x983f38,
        8 if name.contains("duct") || name.contains("gallbladder") => 0x93aa50,
        8 if name.contains("pancrea") => 0xf2b671,
        8 if name.contains("colon") => 0xc3856a,
        9 if name.contains("bladder") => 0xd69582,
        9 if !name.contains("kidney") => 0xe7bd9e,
        10 if name.contains("parathyroid") => 0xe2b574,
        10 if name.contains("thyroid") => 0xb35c48,
        10 => 0xda9862,
        11 if name.contains("spleen") => 0x954659,
        12 if name.contains("sclera") => 0xf2eee6,
        12 if name.contains("cornea") => 0x9caeb3,
        12 if name.contains("nerve") => 0xf2c85b,
        12 if name.contains("auditory") || name.contains("tympanic") => 0xe3baa0,
        12 if name.contains("lacrimal") => 0xe4a694,
        12 if name.contains("iris") => 0x916337,
        12 if name.contains("retina") => 0xcb6940,
        16 | 17 => {
            let territory = name
                .trim_start_matches("left ")
                .trim_start_matches("right ");
            let palette = [
                0xe39c8b, 0x78b5c9, 0xc3ca84, 0xb09ecd, 0xf2bd72, 0x76c4aa, 0xe587a6, 0x93a8dd,
            ];
            let index = territory
                .bytes()
                .fold(0usize, |x, c| x.wrapping_mul(31).wrapping_add(c as usize));
            palette[index % palette.len()]
        }
        // The female pelvis is one model of many tissues: each as in its own system.
        18 => {
            let is = |terms: &[&str]| terms.iter().any(|t| name.contains(t));
            match () {
                () if is(&["hip bone", "sacrum", "coccyx"]) => LAYERS[0].2,
                () if is(&["levator", "sphincter"]) => 0xc75f4e,
                () if is(&["artery", "arteries"]) => LAYERS[3].2,
                () if is(&["vein"]) => LAYERS[4].2,
                () if is(&["ligament", "pouch"]) => 0xeddace,
                () if is(&["ovary"]) => 0xf2cda1,
                () if is(&["uterine tube"]) => 0xe0938a,
                () if is(&["uterus"]) => 0xbb5a60,
                () if is(&["vagina"]) => 0xcf7480,
                () if is(&["bladder"]) => 0xd69582,
                () if is(&["ureter", "urethra"]) => 0xe7bd9e,
                () if is(&["colon", "rectum"]) => 0xc3856a,
                () => LAYERS[18].2,
            }
        }
        _ => LAYERS[p.layer].2,
    }
}
/// Use the small shared bundle for isolated diaphragm and airway views. In a
/// complete circulation or muscle view the same ids use the original pack.
fn mesh_mask(ids:&[usize], respiratory:bool)->u64 {
    let context=material::group("lung:context");
    let bundle=respiratory || (!ids.is_empty() && ids.iter().all(|i|context.binary_search(i).is_ok()));
    ids.iter().fold(0u64,|m,&i|{
        let slot=if bundle && context.binary_search(&i).is_ok() {oculum_mesh::RESPIRATORY_CONTEXT} else {catalog().parts[i].pack()};
        m | (1<<slot)
    })
}
/// Seconds of one quiet breath. Five heartbeats fit into it, so the living body repeats exactly.
const BREATH: f32 = oculum_physiology::LOOP_SECONDS as f32;
/// The value of a breath at which the chest has its modelled shape.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const BREATH_REST: f32 = 0.32;
/// Seconds of one walking cycle.
const STRIDE: f32 = 1.2;
/// How far the chest is filled at `t` seconds (see `idle.y` in model.wgsl).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn breath_at(t: f64) -> f32 {
    let air = oculum_physiology::Breath::RESTING.at(t).inspired_ml as f32;
    1.28125 * air / (450.0 + air)
}

/// What a view of the atlas was: enough to use the news about it.
#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
struct Framing {
    view_key: u64,
    /// Hash of the visible ID geometry/motion (no style or clock phase).
    geometry: u64,
    camera: [f32; 8],
    stage: [f32; 2],
}

/// Tells the worker what the atlas stage shows.
#[cfg(target_arch = "wasm32")]
fn render(s: &AppState, cx: &mut Cx<AppState>, w: f32, h: f32) {
    use std::hash::{Hash, Hasher};
    let b = &s.body;
    if b.error.is_some() {
        // The last picture stays until Retry.
        return link::keep();
    }
    let now = cx.unix_ms();
    let mode = b.mode(now);
    let moving = mode.moving;
    let handheld = crate::web::handheld();
    let preview = b.preview();
    let mut visible = preview.map_or_else(||b.visible(),|(group,_)|group.to_vec());
    if b.compare_mode {
        visible.extend(compare::ids(b));
        visible.sort_unstable();
        visible.dedup();
    }
    // An open organ sits in a faint body and its neighbours, drawn as context.
    let organ = b.overview && !b.compare_mode && (b.plane == 0 || b.zoom.active);
    if organ && !b.exposed_eye && preview.is_none() && b.spotlight.is_none()
        && let Some(view) = b.only.as_deref().and_then(material::eye)
    {
        // The lacrimal gland and ducts belong behind the lids. Keep their
        // original registration for the exposed globe and drainage views.
        visible.retain(|&i| !catalog().parts[i].name.to_ascii_lowercase().contains("lacrimal"));
        visible.extend(view.additions().filter(|&i| b.atlas_hidden_layers & (1 << catalog().parts[i].layer) == 0));
    }
    if b.zoom.active && b.plane!=0 && b.zoom.chain().key=="heart" {
        // The large vessels are separate open-ended parts above the chamber
        // section. At this cut their end caps float over the atrial cavities.
        let roots = material::group("heart:roots");
        let upper = material::group("heart:superior");
        visible.retain(|i| roots.binary_search(i).is_err() && upper.binary_search(i).is_err());
    }
    let lungs = organ && preview.is_none() && (b.respiratory() || b.paired_lungs());
    if lungs {
        // The segment and pleural surfaces duplicate the outer lobar envelope.
        // Keep them selectable in isolation; a stack of them hides the airway tree.
        visible.retain(|&i| {
            let p=&catalog().parts[i];
            p.layer!=7 || (!p.name.contains(" segment of ") && !p.name.eq_ignore_ascii_case("pleura"))
                || b.spotlight.as_ref().is_some_and(|(ids, _)| ids.contains(&i))
        });
        visible.extend(b.lung_context().filter(|&i| {
            !b.hidden.contains(&i) && b.atlas_hidden_layers & (1 << catalog().parts[i].layer) == 0
        }));
        visible.sort_unstable();
        visible.dedup();
    }
    let surround = if organ && (b.system_shell() || lungs) && preview.is_none() {
        catalog().parts.iter().enumerate()
            .filter_map(|(i,p)| (p.primary() && p.fits(b.variant) && p.layer == 14 && b.atlas_hidden_layers & (1<<14)==0 && !b.hidden.contains(&i)).then_some(i))
            .collect()
    } else if organ && b.plane == 0 && preview.is_none() {
        let mut context = b.only.as_deref().map(|g| organ_context(g, b.variant)).unwrap_or_default();
        context.retain(|&i| !b.hidden.contains(&i) && b.atlas_hidden_layers & (1 << catalog().parts[i].layer) == 0);
        context
    } else { Vec::new() };
    if !surround.is_empty() {
        visible.extend(surround.iter().copied());
        visible.sort_unstable();
        visible.dedup();
    }
    material::resolve_overlaps(&mut visible, |i| {
        b.spotlight.as_ref().map(|(ids, _)| ids.as_slice()).or(b.only.as_deref())
            .is_some_and(|group| group.contains(&i)) || b.selected == Some(i)
    });
    let context = b.system == 0
        && b.tree.scene.is_some()
        && b.plane == 0
        && b.mask() & 1 != 0
        && !b.landmarks;
    let mask = mesh_mask(&visible,lungs);
    let home = b.overview && b.atlas_system.is_none() && b.only.is_none();
    // Seen from near, the home view needs its full models like any other.
    gpu::request(mask, home && b.half > 0.6, handheld);
    first::draw(b, w, h, cx.env().scale, b.dragging || b.flight.is_some(), &visible);
    let axis = b.plane.unsigned_abs().saturating_sub(1) as usize;
    let mut motion = b.muscle.uniform();
    let walking = organ && preview.is_none() && b.specimen_view().is_some_and(|v| v.walk);
    if walking {
        // The worker moves the leg.
        motion = [1., 0., 0., 0.];
    }
    let camera = b.camera(w, h);
    let [x, y, z, half, yaw, pitch, px, py] = camera;
    let breathing = if (b.plane == 0 || b.zoom.active) && !b.micro.active && !cfg!(feature = "review") && !zoom::calm() {
        1.0
    } else {
        0.0
    };
    let (render_plane, render_at) = b.flight.as_ref()
        .and_then(|f| Some(f.exit.as_ref()?.section(f.elapsed / FLIGHT_SECONDS)))
        .unwrap_or((b.plane,b.pivot[axis]+b.cut/1000.+zoom::plane_offset(&b.zoom)));
    let view = [
        x,
        y,
        z,
        half,
        yaw,
        pitch,
        w / h,
        render_at,
        render_plane as f32,
        b.hover.map_or(0, |i| i + 1) as f32,
        if b.compare_mode
            || (b.overview && b.only.is_some())
            || b.only.as_ref().is_some_and(|v| v.len() == 1)
        {
            0.0
        } else {
            b.selected.map_or(0, |i| i + 1) as f32
        },
        b.style as f32,
        px,
        py,
        1.0,
        b.bone_opacity,
        motion[0],
        motion[1],
        motion[2],
        if b.compare_mode { 1. } else { motion[3] },
        0.0, // seconds and breath: the worker's clock
        0.0,
        b.variant as f32,
        breathing,
    ];
    let contrast = atlas::contrast_area(s, w, h);
    if moving && !b.dragging && b.flight.is_none() {
        // A wheel or pinch burst just ended: come back for the sharp frame.
        cx.wake_at_unix(b.moving_until + 8);
    }
    // Rail previews are drawn when nothing else is.
    if !moving && b.current_frame() && link::idle(jobs::Slot::Thumb)
        && let Some((tag, job)) = thumbs::next(b, cx.env().scale)
    {
        link::thumb(tag, job);
    }
    // GPU upload appends the material ids. Keep colour and opacity together for previews too.
    let stride = catalog().parts.len() + 1;
    let mut colors = vec![0; stride * 2];
    let mut dimmed = Vec::new();
    let shell = b.overview && b.only.is_none() && preview.is_none();
    let paint = |p: &Part| part_color(p, shell);
    if context {
        for (i, p) in catalog().parts.iter().enumerate() {
            if p.layer == 0 && p.detailed() && !b.hidden.contains(&i) {
                colors[i + 1] = 0x8000_0000 | paint(p);
            }
        }
    }
    let geometry = {
        let mut g = std::collections::hash_map::DefaultHasher::new();
        mask.hash(&mut g);
        gpu::resident_bits().hash(&mut g);
        (&visible, b.compare_mode, b.compare, b.selected, b.variant).hash(&mut g);
        (b.atlas_hidden_layers, b.exposed_eye).hash(&mut g);
        (view[7].to_bits(), view[8].to_bits()).hash(&mut g);
        view[16..20].iter().map(|v| v.to_bits()).collect::<Vec<_>>().hash(&mut g);
        g.finish()
    };
    let prime = b.muscle.motion.is_some().then(|| muscles::prime(b)).unwrap_or_default();
    for i in visible {
        let p = &catalog().parts[i];
        colors[stride + i + 1] = if lungs && material::group("lung:lobes").binary_search(&i).is_ok() {
            b.opacity[p.layer]*0.75
        } else if p.layer == 0 {
            b.bone_opacity
        } else {
            b.opacity[p.layer]
        }
        .to_bits();
        let segment = if b.muscle.motion.is_some() || walking {
            muscles::segment(p)
        } else {
            0
        };
        let ghost = if (shell && p.layer == 14) || surround.binary_search(&i).is_ok() {
            0x8000_0000
        } else if b.compare_mode && b.compare != Some(i) && b.selected != Some(i) {
            0x8000_0000
        } else {
            0
        };
        let outside = b.overview
            && !b.compare_mode
            && ghost == 0
            && b.spotlight.as_ref().map(|(g,_)|g).or_else(||b.focused.as_ref().map(|f|&f.ids))
                .is_some_and(|g|g.binary_search(&i).is_err());
        // Inside an organ the rest of it turns to context, so hidden parts (valves inside the
        // heart) show through; on the whole body and in a system it only darkens.
        let ghost = if outside && b.only.is_some() && b.plane==0 { 0x8000_0000 } else { ghost };
        let dim = outside && ghost == 0;
        if dim {dimmed.push(i+1);}
        colors[i + 1] = ghost
            | (segment << 24)
            | if dim {
                // Outside the spotlight: the same hue, much darker and greyer.
                let c = paint(p);
                let (r, g, bl) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
                let grey = (r + g + bl) / 3;
                let f = |v: u32| ((v + grey) / 2) * 34 / 100;
                ((f(r) << 16) | (f(g) << 8) | f(bl)).max(0x010101)
            } else if b.compare_mode && b.compare == Some(i) {
                0xf6c868
            } else if b.compare_mode && b.selected == Some(i) {
                0x71d6ff
            } else if prime.binary_search(&i).is_ok() {
                muscles::PRIME
            } else if p.layer == 14 && p.primary() && !surround.is_empty() {
                // Marks the body shell for the context shading.
                0x5b7c95
            } else if organ && p.layer == 5 && is_valve_tissue(&p.name) {
                // Leaflets, cusps and tendon cords: pale, glossy fibrous tissue.
                0xe9d3c4
            } else if organ && (p.layer == 3 || p.layer == 4) && material::group("heart:roots").binary_search(&i).is_ok() {
                // On the heart the great-vessel roots read as vessel wall, not as the
                // coronary branches beside them.
                if p.layer == 3 { 0xb4554c } else { 0x6d3a52 }
            } else {
                paint(p)
            };
    }
    let studio = b.style == 0 && !b.compare_mode;
    let mood = match preview.map(|(group,_)|group).or(b.only.as_deref()) {
        Some(group) if organ => organ_mood(group),
        _ => [0.0; 4],
    };
    // A grid cell is about two points at rest, enough for a fingertip or a mouse; six while
    // moving, where only the label leaders use it. The clock does not move structures by a cell.
    let cell = if moving { 6. } else { 2. };
    let grid = [w / cell, h / cell].map(|v| v.ceil().clamp(1., 1024.) as u32);
    let job = wire::BodyJob {
        width: 0,
        height: 0,
        scale: 1.,
        ids: Some(grid),
        walk: walking,
        preview: false,
        vignette: if studio { 0.15 } else { 0.0 },
        contrast,
        dither: studio,
        cutout: false,
        // A close-up of soft tissue reads as a photograph of the specimen: a little grain.
        grain: if studio && mood[3] >= 0.99 { 0.55 } else { 0.0 },
        view,
        mood,
        mask,
        colors,
        dimmed,
    };
    // A heart by itself only beats; everywhere else the body breathes as well.
    let heart = job.heart().map(|_| (60. / oculum_physiology::HEART_RATE_BPM) as f32);
    let rate = if handheld { 0.5 } else { 1. };
    let cycle = (!walking).then(|| heart.map_or(phases::Cycle { period: BREATH, rate: 6. * rate }, |period| phases::Cycle { period, rate: 30. * rate }));
    let framing = Framing { view_key: b.view_key(), geometry, camera, stage: [w, h] };
    let subject = {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        framing.view_key.hash(&mut hash);
        hash.finish()
    };
    link::show(
        link::Note::Body(framing),
        wire::Show {
            id: 0,
            scene: wire::Scene::Body(Box::new(job)),
            size: quality::stage_size([w, h], cx.env().scale, handheld, detail::current()),
            handheld,
            points: [w as u32, h as u32],
            detail: detail::current(),
            auto: detail::chosen().is_none(),
            hand: moving && b.flight.is_none(),
            clock: plan::Clock {
                t: b.anim_t,
                at: crate::web::wall(),
                playing: mode.clock && breathing > 0. && !reading(s),
                end: None,
            },
            cycle: if breathing > 0. { cycle } else { None },
            // What a device shows that is too slow for the breathing.
            still: Some(0.),
            slow: false,
            busy: quality::busy(moving),
            labels: true,
            calm: zoom::calm(),
            subject,
            joins: false,
            space: Some(0),
            film: b.film(yaw, pitch),
        },
    );
}
/// A sheet is open over the stage: movement behind text only distracts.
fn reading(s: &AppState) -> bool {
    s.ui.sheet.is_some()
}
/// The atlas is not on screen: the worker stops drawing for it.
#[cfg(target_arch="wasm32")]
pub(crate) fn rest() {
    link::hide();
}

/// Uses the answers of the worker. Returns whether anything on screen changed.
#[cfg(target_arch = "wasm32")]
fn receive(b: &mut Body, t: f64, tx: &mut Tx) -> bool {
    link::watch();
    let changed = link::changed();
    for event in link::events() {
        match event {
            link::Event::Thumb(tag, Some((rgba, [w, h]))) => thumbs::store(tag, w, h, rgba),
            link::Event::Thumb(tag, None) => thumbs::abandon(tag),
            // Without a GPU and without a film the CPU preview goes on showing the whole body.
            link::Event::Failed(_) if crate::web::no_gpu() && !b.zoom.active && b.only.is_none() => {}
            link::Event::Failed(message) => b.error = Some(message),
            link::Event::Slow => zoom::scene::offer(),
            link::Event::Shown { note: link::Note::Body(framing), news, ids } => shown(b, &framing, &news, ids),
            link::Event::Shown { note: link::Note::Scene(shot), news, ids } => zoom::scene::shown(shot, news, ids),
        }
    }
    let _ = (t, tx);
    changed
}
/// The worker has put a picture of the atlas on the stage.
#[cfg(target_arch = "wasm32")]
fn shown(b: &mut Body, framing: &Framing, news: &wire::News, ids: Option<Vec<u16>>) {
    let first = b.ids.is_empty();
    crate::perf::mark("body-frame-worker", f64::from(news.gpu_ms.unwrap_or(0.)));
    crate::perf::mark("body-frame-kpx", f64::from(news.pixels) / 1e3);
    let (Some(ids), Some(size)) = (ids, news.ids) else { return };
    if first {
        crate::perf::mark("first-body", crate::perf::now());
    }
    b.presented_view = framing.view_key;
    b.presented_geometry = framing.geometry;
    b.presented_camera = Some(framing.camera);
    b.stage = framing.stage;
    // The renderer without a GPU knows no depths yet: then the points are estimated.
    let same = b.spots_view == framing.view_key;
    let before = if same { std::mem::take(&mut b.spots) } else { vec![] };
    b.spots = news.anchors.clone().unwrap_or_else(|| atlas::annotations::estimate(&ids, size, framing.camera, framing.stage, &before));
    b.spots_view = framing.view_key;
    b.spots_news += 1;
    (b.ids, b.size) = (ids, size);
    #[cfg(feature = "review")]
    if framing.view_key == b.view_key() {
        review::ready(b);
    }
}

/// The open view still waits for models, or for its first frame.
#[cfg(target_arch = "wasm32")]
pub(crate) fn downloading() -> bool {
    gpu::downloading() || link::waits().is_some()
}

pub fn poll(b: &mut Body, t: f64, tx: &mut Tx, reading:bool) -> bool {
    #[cfg(target_arch="wasm32")]
    if !b.zoom.active || b.micro.active || zoom::uses_mesh(&b.zoom) { zoom::scene::clear(); }
    #[cfg(all(target_arch="wasm32",not(feature="review")))]
    if b.overview && !reading && b.on_stage() && !b.dragging && !b.zoom.dragging && crate::web::page_revealed() {
        thread_local! { static PREPARED: std::cell::Cell<bool> = const {std::cell::Cell::new(false)}; }
        if !PREPARED.replace(true) {
            tx.prewarm_shader(rune::ShaderSpec::new(include_str!("eye/resample.wgsl")));
        }
    }
    #[cfg(target_arch="wasm32")]
    let received = receive(b, t, tx);
    #[cfg(not(target_arch="wasm32"))]
    let received = false;
    // Look in on the worker while something is awaited; its messages wake the page earlier.
    #[cfg(target_arch="wasm32")]
    if link::waits().is_some() || link::state() == 1 {
        tx.wake_after(std::time::Duration::from_millis(250));
    }
    let mut idle_changed = received;
    if b.micro.active {
        return micro::advance(b, t, tx) | received;
    }
    if b.zoom.active {
        let changed = zoom::advance(b, t, tx,reading) | idle_changed | atlas::annotations::advance(tx);
        if !zoom::uses_mesh(&b.zoom) {
            let flying = fly_on(b, t, tx);
            b.last_frame = t;
            return changed || flying;
        }
        // A section level: the body stage below keeps its own frames and flights.
        idle_changed = changed;
    }
    // The worker's clock runs by itself. This copy says where a view starts that is opened next;
    // it looks in now and then, because a long gap would count as a hidden tab.
    let dt = elapsed(b.last_frame, t);
    if !reading && b.mode(0).clock && b.error.is_none() && b.on_stage() {
        b.anim_t += dt;
        tx.wake_after(std::time::Duration::from_millis(500));
    }
    idle_changed |= atlas::annotations::advance(tx);
    let mut changed = b.muscle.advance(t, tx) || idle_changed;
    #[cfg(all(feature = "review", target_arch = "wasm32"))]
    {
        changed |= review::poll(b, tx);
    }
    changed |= fly_on(b, t, tx);
    b.last_frame = t;
    #[cfg(target_arch = "wasm32")]
    {
        changed |= first::poll(b, tx);
    }
    changed
}

/// Real time since the last frame. A long gap means a hidden tab, where time stands still.
fn elapsed(last: f64, now: f64) -> f64 {
    let dt = now - last;
    if last > 0. && (0. ..=1.5).contains(&dt) { dt } else { 0. }
}

/// Moves the camera on its flight. The stage follows it with every display frame.
fn fly_on(b: &mut Body, t: f64, tx: &mut Tx) -> bool {
    let Some(f) = &mut b.flight else { return false };
    // The first poll can follow a long idle interval. Subsequent
    // frames use real elapsed time, including on throttled browsers.
    let delta = (t - b.last_frame).max(0.) as f32;
    f.elapsed += if f.elapsed == 0. { delta.min(0.04) } else { delta };
    #[cfg(target_arch="wasm32")]
    crate::perf::mark("mesh-flight",f64::from((f.elapsed/FLIGHT_SECONDS).min(1.)));
    if f.elapsed >= FLIGHT_SECONDS {
        b.flight = None;
    }
    tx.wake_after(std::time::Duration::from_millis(16));
    true
}

fn chip(title: impl Into<String>, active: bool, action: impl Fn(&mut AppState) + 'static) -> El {
    el().role("button")
        .focusable(true)
        .h(32.0)
        .px(12.0)
        .center()
        .radius(16.0)
        .fill(if active { TEXT } else { CARD })
        .border(1.0, if active { TEXT } else { BORDER })
        .hover_fill(if active { TEXT } else { CARD_HI })
        .child(txt(
            title,
            10.8,
            600.0,
            if active { BG } else { PANEL_TEXT },
        ))
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            action(s);
            tx.instant();
        })
}
fn sheet(x: f32, y: f32, w: f32, h: f32, contents: El) -> El {
    col()
        .on_background_press(|_:&mut AppState|{})
        .absolute(x, y)
        .w(w)
        .h(h)
        .radius(22.0)
        .fill(PANEL.alpha(0.94))
        .backdrop_blur(quality::blur(26.0))
        .border(1.0, BORDER)
        .shadow(3.0, 20.0, Color::BLACK.alpha(0.38))
        .clip_rounded(22.0)
        .child(scrollable(
            format!("sheet-{}", if x < 30. { "left" } else { "right" }),
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .on_background_press(|_:&mut AppState|{})
                .padding(13.0)
                .gap(12.0)
                .child(contents),
        ))
}
fn heading(title: &str, close: impl Fn(&mut AppState) + 'static) -> El {
    row()
        .w_full()
        .justify_between()
        .center_y()
        .child(eyebrow(title.to_owned()))
        .child(
            el().key("close-panel")
                .role("button")
                .label("Close panel")
                .focusable(true)
                .size(32., 32.)
                .center()
                .radius(16.)
                .fill(CARD)
                .hover_fill(CARD_HI)
                .child(txt("×", 14., 600., TEXT))
                .on_press(move |s: &mut AppState, tx: &mut Tx| {
                    close(s);
                    tx.instant();
                }),
        )
}
/// The same phone tab bar used by the body atlas, reused by the mobile Eye workspace.
pub(crate) fn phone_nav(s: &AppState, w: f32, height: f32) -> El {
    phone::nav_bar(s, w, height)
}

pub(crate) fn open_eye(s: &mut AppState) {
    s.mri = None;
    s.body.orbit = false;
    s.body.active = false;
    s.body.hover = None;
    s.body.question = None;
    s.dissect = false;
    s.set_mode(Mode::Atlas);
    s.set_micro(false);
    s.left_open = true;
    s.isolate = false;
    s.hidden.clear();
    s.set_all_systems(true);
    s.set_slicer_3d(false);
    s.set_cutaway(0.0);
    s.set_explode(0.0);
    s.set_scenario(oculum_vision::ScenarioId::Healthy);
    s.right_open = false;
}

pub(crate) fn show_body(s: &mut AppState) {
    imaging::close(&mut s.body);
    crate::picking::leave(s);
    s.dissect = false;
    s.auto_rotate = false;
    s.scenario_playing = false;
    s.cell_playing = false;
    s.exit_tour();
    s.body.active = true;
    // Leave every study sub-workspace so the brand/Body tab always returns to the atlas rather
    // than keeping Library, Quiz, Voxels, Plates, Offline or an illustrated section mounted.
    s.body.micro.active = false;
    s.body.spotlight = None;
    if s.body.zoom.active {
        zoom::leave(&mut s.body);
    }
    s.body.zoom = Default::default();
    s.body.offline = false;
    s.body.library.active = false;
    s.body.voxels.active = false;
    s.body.practice.active = false;
    s.body.archive.active = false;
    s.body.plates.active = false;
    s.body.other = false;
    s.body.question = None;
    s.body.adding = false;
    if s.body.compare_mode {
        compare::toggle(&mut s.body);
    }
    s.body.tools = false;
    s.body.layers = false;
    s.body.phone = phone::Sheet::None;
    s.body.orbit = false;
    s.mri = None;
    s.body.left = true;
    s.body.listing = false;
    s.body.resources = false;
    s.body.search = TextEdit::new("");
    s.body.page = 0;
    s.body.home_overview();
}

/// The procedural eye is a peer of the mesh systems. Keep the last body scene
/// intact so the atlas brand can also return to it without reloading geometry.
pub(crate) fn system_picker(b: &Body) -> El {
    let mut systems = row().w_full().flex_wrap().gap(6.0);
    for (i, (title, _, _)) in SYSTEMS.iter().enumerate() {
        let current = b.active && !b.orbit && i == b.system;
        systems = systems.child(
            chip(
                format!("{title}  {}", if current { "⌃" } else { "⌄" }),
                current,
                move |s| {
                    show_body(s);
                    s.body.load_system(i);
                },
            )
            .px(10.0)
            .label(*title),
        );
    }
    systems = systems.child(
        chip(
            if b.active && !b.orbit {
                "Eye  ⌄"
            } else {
                "Eye  ⌃"
            },
            !b.active || b.orbit,
            open_eye,
        )
        .px(10.0)
        .label("Eye"),
    );
    col()
        .w_full()
        .gap(10.0)
        .child(block_title(caption("classic.system")))
        .child(systems)
}

pub(crate) fn atlas_brand() -> El {
    row()
        .gap(8.0)
        .center_y()
        .role("button")
        .focusable(true)
        .label("OCULUM · Full body atlas")
        .child(
            el().size(19.0, 19.0)
                .radius(9.5)
                .border(2.0, TEXT)
                .center()
                .child(el().size(7.0, 7.0).radius(3.5).fill(GOLD)),
        )
        .child(txt("OCULUM", 16.0, 750.0, TEXT))
        .on_press(|s: &mut AppState| {
            if s.body.active {
                s.body.load_system(0);
            }
            show_body(s);
        })
}

pub(crate) fn connections(s: &mut AppState, group: usize) {
    show_body(s);
    let b = &mut s.body;
    b.load_system(0);
    b.orbit = true;
    b.plane = 0;
    b.subsection = group;
    let mut ids = Vec::new();
    for (i, p) in catalog().parts.iter().enumerate() {
        if !p.detailed() {
            continue;
        }
        let n = p.name.to_lowercase();
        if group != 3 && n.starts_with("left ") {
            continue;
        }
        let contains = |terms: &[&str]| terms.iter().any(|t| n.contains(t));
        let show = match p.layer {
            12 => !contains(&[
                "segment of eyeball",
                "anterior chamber",
                "cornea",
                "vitreous body",
                "suspensory",
                "zonular",
            ]),
            1 => {
                group == 0
                    && contains(&[
                        "rectus muscle",
                        "oblique muscle",
                        "levator palpebrae",
                        "tendinous ring",
                        "trochlea",
                    ])
                    && p.bounds[0][1] > 1.54
            }
            3 | 4 => {
                group == 1
                    && contains(&[
                        "ophthalmic",
                        "retinal",
                        "posterior ciliary",
                        "lacrimal",
                        "supraorbital",
                        "supratrochlear",
                    ])
            }
            6 => n.ends_with(" lens") || (group == 3 && n.contains("geniculate")),
            15 => {
                (group == 3 && contains(&["optic tract", "optic chiasm"]))
                    || n.contains("optic nerve")
                    || (group == 2
                        && contains(&[
                            "oculomotor",
                            "trochlear nerve",
                            "abducens",
                            "ophthalmic nerve",
                            "ciliary",
                            "lacrimal nerve",
                            "nasociliary",
                            "frontal nerve",
                        ]))
            }
            _ => false,
        };
        if show {
            ids.push(i);
        }
    }
    b.isolate(ids);
    if let Some(view) = catalogue::<content::OrbitDef>().items().get(group) {
        b.angles = view.angles;
        b.pivot = view.pivot.unwrap_or(b.pivot);
        b.half = view.half.unwrap_or(b.half);
    }
}
pub(crate) fn mri_model(s: &mut AppState, female: bool) {
    show_body(s);
    let b = &mut s.body;
    b.load_system(0);
    b.orbit = true;
    b.subsection = if female { 5 } else { 4 };
    b.plane = 0;
    let prefix = if female { "MR-female" } else { "MR-male" };
    let ids = catalog()
        .parts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (p.id.starts_with(prefix) && !p.name.ends_with("fat")).then_some(i))
        .collect();
    b.isolate(ids);
    b.angles = [-0.8, 0.54];
}
fn system_tree(b: &Body) -> El {
    if b.orbit {
        let mut menu = col().w_full().gap(8.);
        let mut links = row().w_full().gap(5.).flex_wrap();
        for (i, view) in catalogue::<content::OrbitDef>().iter().enumerate() {
            let name = tr(&view.title);
            links = links.child(tree::node(name, b.subsection == i, true, move |s| {
                connections(s, i)
            }));
        }
        links = links
            .child(tree::node(
                caption("orbit.mri"),
                false,
                false,
                crate::eye::mri::open,
            ))
            .child(tree::node(caption("orbit.whole"), false, false, open_eye));
        menu = menu
            .child(system_picker(b))
            .child(tree::level(2, caption("orbit.connections"), links));
        if b.subsection >= 4 {
            let female = b.subsection == 5;
            let prefix = if female { "MR-female" } else { "MR-male" };
            let mut tissues = row().w_full().gap(5.).flex_wrap();
            for (i, p) in catalog()
                .parts
                .iter()
                .enumerate()
                .filter(|(_, p)| p.id.starts_with(prefix))
            {
                let active = b.only.as_ref().is_some_and(|ids| ids.contains(&i));
                tissues = tissues.child(tree::node(&p.name, active, true, move |s| {
                    let group = s.body.only.get_or_insert_with(Vec::new);
                    if active {
                        group.retain(|&id| id != i);
                    } else {
                        group.push(i);
                    }
                    s.body.selected = None;
                }));
            }
            return menu.child(tree::level(3,if female{caption("orbit.female")}else{caption("orbit.male")},tissues))
                .child(para(caption("orbit.mri-note"),10.2,MUTED))
                .child(button(caption("orbit.slices"), false, move |s| {
                    crate::eye::mri::open_group(s, female)
                }));
        }
        return menu
            .child(para(caption("orbit.note"),10.0,MUTED));
    }
    tree::panel(
        b,
        match b.system {
            0 => tree::skeleton(b),
            1 => muscles::tree(b),
            _ => systems::menu(b),
        },
    )
}

pub(crate) fn systems_panel(s:&AppState,w:f32,h:f32,contents:El,content_h:Option<f32>)->El {
    let b=&s.body;
    if w<860. {
        return phone::systems_drawer(b,w,h,contents);
    }
    if !b.active {
        let height=(h-76.-FOOTER_H-8.).max(0.);
        return sheet(20.,76.-TOPBAR_H,system_width(w),height,contents).key("systems-panel");
    }
    // Let wrapped rows and expanded branches determine the natural height.
    let bottom = if b.plane == 0 && w < 980. { 106. } else { 20. };
    let available = (h - 76. - bottom).max(0.);
    // Include the sheet's 13px inset and 1px border on both sides.
    let height = content_h.map_or(available, |v| (v + 28.).ceil().min(available));
    sheet(20., 76., system_width(w), height, contents).key("systems-panel")
}
pub(crate) fn system_browser(s:&AppState)->El {
    let search=if s.body.active {&s.body.search}else{&s.search};
    col().key("system-browser").w_full().gap(12.).child(
        row().key("system-search")
            .w_full()
            .center_y()
            .gap(6.0)
            .child(
                text_input(search, style(11.5, 450.0))
                    .key("body-search")
                    .label("Search anatomy")
                    .placeholder("Search for a scene", MUTED)
                    .single_line()
                    .grow(1.0)
                    .min_w(0.0)
                    .h(36.0)
                    .padding(9.0)
                    .radius(10.0)
                    .fill(INSET)
                    .border(1.0, BORDER)
                    .color(TEXT)
                    .on_edit(|s: &mut AppState| if s.body.active {&mut s.body.search}else{&mut s.search}),
            )
            .child(chip("«", false, |s| {
                if s.body.active {s.body.left=false;}else{s.toggle_left_panel();}
            }).label("Close left panel").radius(9.0)),
    )
}
fn explore(s: &AppState) -> El {
    let b = &s.body;
    let mut list = system_browser(s);
    let q = b.search.text.trim().to_lowercase();
    if !q.is_empty() {
        if ["eye", "eyes", "ocular", "ophthalmology"]
            .iter()
            .any(|term| term.starts_with(&q))
        {
            list = list.child(chip(caption("orbit.search"), false, open_eye));
        }
        let mut results = vec![];
        for (i, p) in catalog().parts.iter().enumerate() {
            if p.pack() == 25 || !p.fits(b.variant) {
                continue;
            }
            let name = p.name.to_lowercase();
            if name.contains(&q) || p.concept_id.to_lowercase() == q || p.id.to_lowercase() == q {
                results.push((name != q, name.len(), false, i));
            }
        }
        for (i, c) in catalog().concepts.iter().enumerate() {
            let name = c.name.to_lowercase();
            if c.elements.iter().any(|&i| catalog().parts[i].fits(b.variant)) && (name.contains(&q) || c.id.to_lowercase() == q) {
                results.push((name != q, name.len(), true, i));
            }
        }
        results.sort_unstable();
        let pages = results.len().div_ceil(24).max(1);
        let page = b.page.min(pages - 1);
        list = list.child(
            row()
                .gap(6.0)
                .center_y()
                .child(button("‹", false, move |s| {
                    s.body.page = page.saturating_sub(1)
                }))
                .child(txt(
                    format!("{} matches · {}/{}", results.len(), page + 1, pages),
                    9.2,
                    550.0,
                    MUTED,
                ))
                .child(button("›", false, move |s| {
                    s.body.page = (page + 1).min(pages - 1)
                }))
                .child(button("Clear", false, |s| {
                    s.body.search = TextEdit::new("");
                    s.body.page = 0;
                })),
        );
        for (_, _, group, i) in results.into_iter().skip(page * 24).take(24) {
            let (title, context) = if group {
                let c = &catalog().concepts[i];
                (&c.name, format!("{} · {} meshes", c.id, c.elements.len()))
            } else {
                let p = &catalog().parts[i];
                (&p.name, format!("{} · {}", LAYERS[p.layer].1, p.concept_id))
            };
            list = list.child(
                col()
                    .w_full()
                    .gap(3.0)
                    .padding(6.0)
                    .radius(8.0)
                    .hover_fill(CARD_HI)
                    .role("button")
                    .focusable(true)
                    .child(txt(title.as_str(), 11.2, 600.0, TEXT).w_full().wrap())
                    .child(txt(context, 9.0, 500.0, MUTED))
                    .on_press(move |s: &mut AppState| {
                        s.body.resources = false;
                        let ids = if group {
                            catalog().concepts[i].elements.clone()
                        } else {
                            vec![i]
                        };
                        s.body.isolate(ids);
                        if s.sound {
                            crate::picking::tick();
                        }
                    }),
            );
        }
        return list;
    }
    list = list.child(system_tree(b));
    if !b.layers && b.hidden.is_empty() && !s.dissect {
        return list;
    }
    if b.layers {
        list = list.child(tree::layers(b)).child(rule_line());
    }
    list = list.child(
        row()
            .gap(5.0)
            .child(chip(caption("classic.regions"), !b.scenes, |s| s.body.scenes = false))
            .child(chip(caption("classic.scenes"), b.scenes, |s| s.body.scenes = true)),
    );
    if b.scenes {
        return list.child(scene_list());
    }
    let mut regions = row().w_full().flex_wrap().gap(5.0);
    for (i, r) in REGIONS.iter().enumerate() {
        regions = regions.child(chip(r.0, b.region == i, move |s| {
            s.body.only = None;
            s.body.selected = None;
            s.body.region(i);
        }));
    }
    list = list
        .child(block_title(caption("classic.region")))
        .child(regions)
        .child(rule_line())
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(block_title(caption("classic.systems")))
                .child(button("Reset", false, |s| {
                    s.body.mask = 1;
                    s.body.restore();
                    s.body.plane = 0;
                })),
        );
    list = list.child(rule_line()).child(
        row()
            .w_full()
            .gap(6.0)
            .flex_wrap()
            .child(chip("Dissect", s.dissect, |s| s.dissect = !s.dissect))
            .child(chip(
                if s.sound { "Sound on" } else { "Muted" },
                false,
                |s| {
                    s.sound = !s.sound;
                    if s.sound {
                        crate::picking::tick();
                    }
                },
            )),
    );
    if s.dissect {
        list = list.child(para(caption("hint.dissect"), 10.2, GOLD));
    }
    if !b.hidden.is_empty() {
        list = list.child(
            row()
                .gap(5.0)
                .child(button(format!("Undo · {}", b.hidden.len()), false, |s| {
                    if let Some(i) = s.body.hidden.pop() {
                        if let Some(group) = &mut s.body.only {
                            group.push(i);
                        }
                    }
                }))
                .child(button("Restore all", false, |s| s.body.restore())),
        );
        for &i in b.hidden.iter().rev() {
            list = list.child(
                txt(
                    format!("+ {}", catalog().parts[i].name),
                    10.0,
                    500.0,
                    PANEL_TEXT,
                )
                .w_full()
                .wrap()
                .role("button")
                .on_press(move |s: &mut AppState| {
                    s.body.hidden.retain(|&x| x != i);
                    if let Some(group) = &mut s.body.only {
                        group.push(i);
                    }
                }),
            );
        }
    }
    list
}
fn scene_groups() -> impl Iterator<Item = (&'static str, &'static [String])> {
    catalogue::<content::SceneGroupDef>()
        .iter()
        .map(|g| (tr(&g.heading), g.concepts.as_slice()))
}
fn scene_list() -> El {
    let mut list = col().w_full().gap(10.0);
    for (heading, names) in scene_groups() {
        list = list.child(block_title(heading));
        for name in names {
            let Some(group) = catalog()
                .concepts
                .iter()
                .find(|c| c.name == *name && !c.elements.is_empty())
            else {
                continue;
            };
            let title = title_case(name);
            list = list.child(
                row()
                    .w_full()
                    .role("button")
                    .focusable(true)
                    .padding(6.0)
                    .gap(6.0)
                    .radius(9.0)
                    .fill(CARD)
                    .hover_fill(CARD_HI)
                    .center_y()
                    .child(txt(title, 10.8, 550.0, TEXT).grow(1.0).min_w(0.0).wrap())
                    .child(txt(group.elements.len().to_string(), 9.2, 550.0, GOLD))
                    .on_press(move |s: &mut AppState| {
                        s.body.angles = [0.0; 2];
                        s.body.isolate(group.elements.clone());
                        s.dissect = false;
                        s.body.resources = false;
                    }),
            );
        }
    }
    list
}

fn study_note(name: &str) -> Option<&'static str> {
    tables().note(name).map(|n| tr(&n.text))
}
fn scene_bar(b: &Body, w: f32) -> El {
    let scene = if b.orbit {
        caption("orbit.title")
    } else {
        b.tree
            .scene
            .or(b.muscle.scene)
            .unwrap_or(SYSTEMS[b.system].0)
    };
    let title_w = (scene.chars().count() as f32 * 7. + 24.).clamp(
        if b.system == 0 && b.tree.scene.is_some() {
            132.
        } else {
            90.
        },
        (w - 244.).clamp(134., 228.),
    );
    let mut bar = row()
        .key("scene-toolbar")
        .max_w(w)
        .gap(7.0)
        .center_y()
        .padding(6.0)
        .radius(26.0)
        .fill(glass())
        .border(1.0, BORDER)
        .shadow(4.0, 16.0, BG.alpha(0.55))
        .child(
            col()
                .key("scene-name")
                .px(7.0)
                .w(title_w)
                .min_w(title_w)
                .child(eyebrow(if b.system == 0 && b.tree.scene.is_some() {
                    caption("classic.bones")
                } else {
                    caption("classic.scene")
                }))
                .child(txt(scene, 10.8, 650.0, TEXT).w_full().wrap()),
        );
    let compact = w < 1000.;
    // Reserve room for the title and all actions before placing optional
    // layer shortcuts. The complete layer list remains in the left drawer.
    let mut remaining = w - title_w - 264.;
    let order: &[usize] = if b.orbit {
        &[12, 1, 15, 3, 4, 0]
    } else if b.system == 1 {
        &[1, 0, 2, 15, 3, 4]
    } else if b.system == 0 && b.tree.scene.is_some() {
        &[0, 2, 1, 15, 3, 4]
    } else {
        &[3, 4, 15, 11, 0]
    };
    for (idx, &i) in order.iter().enumerate() {
        if compact && idx == 3 && b.tree.scene.is_none() {
            continue;
        }
        let color = LAYERS[i].2;
        let title = tables().layer_shorts[i];
        let active = b.mask() & (1 << i) != 0;
        let cost = if compact { 54. } else { 65. }
            + (title.chars().count() as f32 + if active { 0. } else { 2. })
                * if compact { 6.5 } else { 8. };
        if cost > remaining {
            continue;
        }
        remaining -= cost;
        bar = bar.child(
            row()
                .h(36.0)
                .px(if compact { 7.0 } else { 10.0 })
                .gap(5.0)
                .center_y()
                .radius(19.0)
                .role("button")
                .label(title)
                .focusable(true)
                .fill(if active { Color::srgb(0x413b30) } else { PANEL })
                .border(1.0, if active { GOLD.alpha(0.55) } else { BORDER })
                .hover_fill(CARD_HI)
                .child(
                    el().size(9.0, 9.0)
                        .radius(4.5)
                        .fill(Color::srgb(color).alpha(if active { 1.0 } else { 0.65 })),
                )
                .child(txt(
                    if active {
                        title.into()
                    } else {
                        format!("+ {title}")
                    },
                    if compact { 10.0 } else { 13.5 },
                    500.0,
                    if active { TEXT } else { MUTED },
                ))
                .on_press(move |s: &mut AppState| s.body.toggle(i)),
        );
    }
    bar.child(
        el().role("button")
            .key("scene-add")
            .focusable(true)
            .h(32.0)
            .px(13.0)
            .center()
            .radius(16.0)
            .fill(if b.adding { ACCENT_DIM } else { CARD })
            .hover_fill(if b.adding { ACCENT_DIM } else { CARD_HI })
            .border(1.0, if b.adding { GOLD.alpha(0.55) } else { BORDER })
            .label("Add")
            .child(txt(
                "+  Add",
                10.7,
                600.0,
                if b.adding { ACCENT_INK } else { PANEL_TEXT },
            ))
            .on_press(|s: &mut AppState, tx: &mut Tx| {
                tx.instant();
                if s.body.adding {
                    s.body.adding = false;
                    return;
                }
                add::open(s);
                tx.focus_when_shown("add-search", true);
                tx.instant();
            }),
    )
    .child(chip("Compare", b.compare_mode, |s| {
        s.body.adding = false;
        compare::toggle(&mut s.body)
    }))
    .child(
        chip(
            if b.only.is_some() {
                format!("☰  {}", b.visible().len())
            } else {
                "☰".into()
            },
            b.listing,
            |s| {
                s.body.adding = false;
                s.body.listing = !s.body.listing;
                s.body.resources = false;
            },
        )
        .label("Structures in the scene"),
    )
}
fn structure_list(b: &Body) -> El {
    let mut parts = b.visible();
    parts.sort_unstable_by_key(|&i| &catalog().parts[i].name);
    let pages = parts.len().div_ceil(28).max(1);
    let page = b.page.min(pages - 1);
    let mut list = col()
        .gap(8.0)
        .w_full()
        .child(heading(&format!("STRUCTURES · {}", parts.len()), |s| {
            s.body.listing = false
        }))
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(button("‹", false, move |s| {
                    s.body.page = page.saturating_sub(1)
                }))
                .child(txt(format!("{} / {}", page + 1, pages), 11.0, 550.0, MUTED))
                .child(button("›", false, move |s| {
                    s.body.page = (page + 1).min(pages - 1)
                })),
        );
    for i in parts.into_iter().skip(page * 28).take(28) {
        let p = &catalog().parts[i];
        list = list.child(
            row()
                .w_full()
                .gap(7.0)
                .center_y()
                .child(
                    el().size(8.0, 8.0)
                        .radius(4.0)
                        .fill(Color::srgb(LAYERS[p.layer].2)),
                )
                .child(
                    txt(&p.name, 10.6, 550.0, TEXT)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .role("button")
                        .on_press(move |s: &mut AppState| {
                            s.body.listing = false;
                            s.body.selected = Some(i);
                            s.body.phone = phone::Sheet::Detail;
                            s.body.focus(&[i]);
                        }),
                )
                .child(button("−", false, move |s| s.body.hide(i))),
        );
    }
    list
}
fn disclosure(b: &Body, bit: u8, title: &'static str, content: El) -> El {
    let open = b.disclosure & bit != 0;
    let mut block = col().w_full().gap(6.0).child(
        row()
            .w_full()
            .h(31.0)
            .center_y()
            .gap(9.0)
            .role("button")
            .focusable(true)
            .border_sides([1.0, 0.0, 0.0, 0.0], BORDER)
            .hover_fill(CARD_HI)
            .child(txt(if open { "−" } else { "›" }, 12.0, 700.0, GOLD))
            .child(txt(title, 10.6, 650.0, PANEL_TEXT))
            .on_press(move |s: &mut AppState| s.body.disclosure ^= bit),
    );
    if open {
        block = block.child(content);
    }
    block
}
fn detail_layer(key: &str) -> Option<content::LayerRow> {
    tables().detail_layers.get(key).copied()
}

fn femur_clinical() -> impl Iterator<Item = (&'static str, &'static str)> {
    tables()
        .note("femur")
        .into_iter()
        .flat_map(|n| &n.clinical)
        .map(|s| (tr(&s.title), tr(&s.text)))
}

fn femur_landmarks() -> impl Iterator<Item = (&'static str, f32, f32, f32, bool)> {
    tables()
        .note("femur")
        .into_iter()
        .flat_map(|n| &n.landmarks)
        .map(|m| {
            let [x, y, z] = m.at_mm;
            (tr(&m.name), x, y, z, m.medial)
        })
}

fn details(b: &Body, i: usize) -> El {
    let p = &catalog().parts[i];
    let layer = if p.pack() == 25 {
        detail_layer("mr-eye").unwrap_or(LAYERS[p.layer])
    } else if p.attachment() {
        detail_layer("attachments").unwrap_or(LAYERS[p.layer])
    } else {
        LAYERS[p.layer]
    };
    let femur = p.name.ends_with(" femur");
    let location = if femur {
        caption("location.limb")
    } else if p.name.starts_with("Vertebra L") {
        caption("location.lumbar")
    } else if p.name.starts_with("Vertebra T") {
        caption("location.thoracic")
    } else if p.name.starts_with("Vertebra C")
        || matches!(p.name.as_str(), "Atlas (C1)" | "Axis (C2)")
    {
        caption("location.cervical")
    } else if p.pack() == 35 {
        caption("location.ear")
    } else {
        layer.1
    };
    let title = p
        .name
        .strip_prefix("Vertebra ")
        .map(|level| content::fill(caption("details.vertebra"), level));
    let mut info = col()
        .key(format!("part-{i}"))
        .w_full()
        .gap(8.0)
        .padding(9.0)
        .child(heading(location, |s| {
            s.body.selected = None;
            s.body.landmarks = false;
        }))
        .child(
            txt(title.as_deref().unwrap_or(&p.name), 20.0, 700.0, TEXT)
                .w_full()
                .wrap(),
        )
        .child(
            row()
                .gap(6.0)
                .flex_wrap()
                .child(
                    chip(
                        if p.layer == 0 {
                            "Isolate the bone"
                        } else {
                            "Isolate"
                        },
                        true,
                        move |s| s.body.inspect(vec![i]),
                    )
                    .grow(1.0)
                    .h(42.0)
                    .radius(21.0),
                )
                .child(
                    chip("Delete", false, move |s| s.body.hide(i))
                        .h(42.0)
                        .radius(10.0),
                ),
        );
    if landmarks::available(i) {
        info = info.child(landmarks::controls(b, i));
    } else if femur {
        info = info
            .child(
                button(
                    if b.landmarks {
                        "Hide landmarks"
                    } else {
                        "○  Show landmarks   7"
                    },
                    b.landmarks,
                    move |s| {
                        s.body.landmarks = !s.body.landmarks;
                        if s.body.landmarks {
                            s.body.isolate(vec![i]);
                            s.body.angles = [0.0; 2];
                        }
                    },
                )
                .w_full()
                .h(41.0)
                .border(1.0, GOLD.alpha(0.7))
                .radius(9.0),
            )
            .child(
                button("Landmarks in colour", b.colored, move |s| {
                    s.body.colored = !s.body.colored;
                    if !s.body.landmarks {
                        s.body.landmarks = true;
                        s.body.isolate(vec![i]);
                    }
                })
                .w_full()
                .h(40.0)
                .radius(20.0)
                .border(1.0, GOLD.alpha(0.7)),
            );
    } else {
        info = info.child(
            button("Focus on structure", true, move |s| s.body.focus(&[i]))
                .w_full()
                .h(39.0),
        );
    }
    if p.pack() == 25 {
        let female = p.id.starts_with("MR-female");
        let id = (p.id.as_bytes().last().unwrap() - b'0') as usize;
        info = info.child(chip("Locate on T1 MRI", false, move |s| {
            crate::eye::mri::open_tissue(s, female, id)
        }));
    }
    if (p.layer == 12 && p.pack() != 35 && !p.name.contains("external ear"))
        || p.name.to_lowercase().contains("optic nerve")
    {
        info = info.child(chip("Explore Eye", false, open_eye));
    }
    if let Some(sections) = notes::sections(b, i) {
        info = info.child(sections);
    } else if femur {
        for (k, (title, text)) in femur_clinical().take(5).enumerate() {
            info = info.child(disclosure(b, 8 << k, title, lead(text)));
        }
    } else if let Some(text) = study_note(&p.name) {
        info = info.child(disclosure(b, 1, caption("details.applied"), lead(text)));
    }
    info = info.child(button("Compare with another structure", false, |s| {
        compare::toggle(&mut s.body);
        s.body.phone = phone::Sheet::Compare;
    }));
    info = info.child(disclosure(b, 2, caption("details.system"), lead(layer.3)));
    let dims = [0, 1, 2].map(|k| (p.bounds[1][k] - p.bounds[0][k]) * 1000.0);
    let size = format!("{:.1} × {:.1} × {:.1}", dims[0], dims[1], dims[2]);
    let bounds = content::fill(caption("details.dimensions"), &size);
    info = info.child(disclosure(b, 4, caption("details.mesh"),
        para(format!("{}  ·  {}\n{bounds}", p.concept_id, p.id), 10.4, MUTED)))
        .child(rule_line());
    let mut groups: Vec<_> = catalog()
        .concepts
        .iter()
        .filter(|c| c.elements.len() > 1 && c.elements.contains(&i) && c.elements.iter().any(|&e| catalog().parts[e].fits(b.variant)))
        .collect();
    groups.sort_by_key(|c| c.elements.len());
    if !groups.is_empty() {
        info = info.child(block_title(caption("details.related")));
    }
    for c in groups.into_iter().take(7) {
        info = info.child(
            txt(
                format!("{}  ·  {}", c.name, c.elements.len()),
                10.8,
                550.0,
                ACCENT_INK,
            )
            .w_full()
            .wrap()
            .role("button")
            .on_press(move |s: &mut AppState| s.body.isolate(c.elements.clone())),
        );
    }
    info
}
fn femur_labels(b: &Body, w: f32, h: f32) -> El {
    let Some(i) = b.selected else { return el() };
    let part = &catalog().parts[i];
    if !part.name.ends_with(" femur") || !b.landmarks || b.plane != 0 {
        return el();
    }
    let sign = if part.name.starts_with("Right") {
        -1.0
    } else {
        1.0
    };
    let (sy, cy) = b.angles[0].sin_cos();
    let (sp, cp) = b.angles[1].sin_cos();
    let k = h * 0.5 / b.half;
    let mut layer = el().absolute(0.0, 0.0).size(w, h);
    let mut lines = rune::Shape::new();
    let mut prev = [-30.0; 2];
    let mut marks = vec![];
    for (name, x, y, z, medial) in femur_landmarks() {
        let (y, z) = if part.detailed() {
            (
                430.0 + (y - 446.) * 0.975,
                z + if y > 800. { 14. } else { 0. },
            )
        } else {
            (y, z)
        };
        let dx = sign * x / 1000. - b.pivot[0];
        let dy = y / 1000. - b.pivot[1];
        let dz = z / 1000. - b.pivot[2];
        let px = w * 0.5 * (1. + b.pan[0]) + k * (dx * cy - dz * sy);
        let py = h * 0.5 * (1. - b.pan[1]) - k * (dy * cp - (dx * sy + dz * cy) * sp);
        if px > 0. && px < w && py > 110. && py < h - 80. {
            marks.push((py, px, name, medial == (sign * cy < 0.)));
        }
    }
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (n, (py, px, name, right)) in marks.into_iter().enumerate() {
        let end = if right {
            (px + 112.).min(w - 165.)
        } else {
            (px - 112.).max(165.)
        };
        let y = py.max(prev[right as usize] + 25.);
        prev[right as usize] = y;
        let color = if b.colored {
            [BLUE, GREEN, GOLD, RED, PURPLE][n % 5]
        } else {
            GOLD
        };
        lines = lines
            .line([px, py], [end, y], 1.0, rune::LineCap::Round, PANEL_TEXT)
            .rounded_rect([px - 3., py - 3., 6., 6.], 3., color);
        layer = layer.child(
            txt(name, 10.6, 550., color)
                .absolute(if right { end + 6. } else { end - 148. }, y - 8.)
                .w(142.)
                .align(if right {
                    rune::Align::Start
                } else {
                    rune::Align::End
                }),
        );
    }
    layer.child(rune::canvas(lines).absolute(0., 0.).size(w, h))
}
fn credits() -> El {
    let mut content = col()
        .w_full()
        .gap(14.0)
        .child(heading(caption("credits.title"), |s| s.body.resources = false))
        .child(section_title(caption("credits.source")));
    for (i, credit) in catalogue::<content::CreditDef>().iter().enumerate() {
        let name = tr(&credit.text);
        let row = match credit.url.as_deref() {
            Some(url) if url.starts_with("https://") => txt(name, 10.8, 600.0, GOLD)
                .role("button")
                .focusable(true)
                .on_press(move |_: &mut AppState, tx: &mut Tx| {
                    let _ = tx.open_url(url);
                }),
            _ if i == 0 => para(name, 10.8, PANEL_TEXT),
            _ => para(name, 10.4, MUTED),
        };
        content = content.child(row);
    }
    content
}
/// True once the atlas has been still for a moment. Background preparation
/// (eye shaders, offline files) then never competes with the first gestures.
#[cfg(all(target_arch = "wasm32", not(feature = "review")))]
fn at_rest(still: bool, cx: &mut Cx<AppState>) -> bool {
    thread_local! {
        static SINCE: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    }
    let now = cx.unix_ms() as f64;
    if !still {
        crate::eye::tiles::release_background();
        SINCE.set(None);
        return false;
    }
    // Phones and tablets get a longer quiet spell: an eye warm-up starts only
    // after the initial skeleton and its entrance rotation are clearly over.
    let delay = if crate::web::handheld() { 3500. } else { 1500. };
    let since = SINCE.get().unwrap_or(now);
    SINCE.set(Some(since));
    if now - since < delay {
        cx.wake_at_unix((since + delay) as _);
        return false;
    }
    true
}
/// A part of the interface through which the stage behind it is seen. Native builds have no
/// stage and paint `color`.
fn hole(area: El, color: Color) -> El {
    if cfg!(target_arch = "wasm32") { area } else { area.fill(color) }
}
pub fn view(s: &AppState, cx: &mut Cx<AppState>, w: f32, h: f32) -> El {
    #[cfg(target_arch = "wasm32")]
    link::begin_view();
    let mut root = body_view(s, cx, w, h);
    #[cfg(target_arch = "wasm32")]
    link::end_view();
    // Append the shared atlas sheets/HUD to every body workspace surface
    // (main atlas, phone, imaging, library, voxels, micro, archive, offline…).
    if let Some(ov) = crate::shell::overlay(s, w, h) {
        root = root.child(ov);
    }
    if !s.ui.clean {
        #[cfg(target_arch="wasm32")]
        if s.body.on_stage() && !s.body.subworkspace() && !s.body.zoom.active
            && !s.ui.atlas_tray && s.ui.sheet.is_none() && let Some(fraction)=gpu::progress() {
            let width=(w*0.19).clamp(72.,196.);
            root=root.child(crate::shell::cards::progress_line(fraction,width,2.,GOLD)
                .absolute((w-width)*0.5,h-5.).inert());
        }
        if s.ui.show_live {
            root = root.child(crate::shell::chrome::live_chip(s, w, h));
        }
        if s.ui.show_frame {
            root = root.child(crate::shell::chrome::frame_view(s, w, h));
        }
        if s.ui.show_locator {
            root = root.child(crate::shell::chrome::locator_chip(s, w));
        }
    }
    crate::gesture::guard(root)
}
fn body_view(s: &AppState, cx: &mut Cx<AppState>, w: f32, h: f32) -> El {
    let b = &s.body;
    #[cfg(all(target_arch = "wasm32", not(feature = "review")))]
    if b.overview && b.on_stage() {
        if crate::web::page_revealed() {
            preload::update(b);
        } else {
            cx.wake_at_unix(cx.unix_ms() + 50);
        }
    }
    // Keep the measured root mounted in every workspace. Without it the
    // next layout pass falls back to desktop dimensions on narrow screens.
    let workspace = |content: El| {
        el().key("app-root")
            .w_full()
            .h_full()
            .fill(BG)
            .child(content)
    };
    if b.micro.active {
        return workspace(micro::view(b, w, h));
    }
    if b.zoom.active {
        #[cfg(target_arch = "wasm32")]
        if zoom::uses_mesh(&b.zoom) {
            render(s, cx, w, h);
        }
        let view = atlas::ladder(s, cx, w, h);
        atlas::annotations::wake(cx);
        return view;
    }
    if b.offline {
        return workspace(offline::panel(w, h, cx));
    }
    if b.library.active {
        return workspace(library::view(s, w, h));
    }
    if b.imaging_ui.active {
        return workspace(imaging::view(s, cx, w, h));
    }
    if b.voxels.active {
        return workspace(voxels::view(s, cx, w, h));
    }
    if b.practice.active {
        return workspace(practice::view(s, w, h));
    }
    if b.archive.active {
        return workspace(archive::view(s, w, h));
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::publish_shader_state(link::any_picture() || crate::web::no_gpu(), b.error.is_some());
        #[cfg(not(feature = "review"))]
        {
            let resting = at_rest(
                link::any_picture() && b.flight.is_none() && !b.dragging && !b.muscle.playing,
                cx,
            );
            if resting {
                if !crate::web::handheld() && !crate::web::cpu_interface() {
                    crate::eye::tiles::prepare();
                    crate::eye::tiles::warm(s, cx, w, h);
                }
            }
        }
        render(s, cx, w, h);
    }
    let small = w < 980.0;
    let stage = hole(el().key("body-stage").w_full().h_full(), BG);
    let stage = stage
        .on_pointer_move_local(|s: &mut AppState, p, tx| {
            let b = &mut s.body;
            if !p.pressing && !b.dragging && b.question.is_none() {
                b.pointer = [p.x, p.y];
                let i = b.hit(p.x, p.y, p.w, p.h);
                if i != b.hover {
                    b.hover = i;
                    tx.instant();
                }
            }
        })
        .on_hover_change(|s: &mut AppState, inside, _| {
            if !inside {
                s.body.hover = None
            }
        })
        .on_wheel(move |s: &mut AppState, e: WheelEvent, tx: &mut Tx| {
            #[cfg(target_arch = "wasm32")]
            crate::eye::tiles::release_background();
            let b = &mut s.body;
            b.interrupt();
            b.moving_until = tx.unix_ms() + 180;
            if e.touch {
                // Two fingers moving together pan. Their spread arrives as magnify.
                b.pan_by(e.dx, e.dy, w, h);
                b.hover = None;
                b.dragging = e.phase != GesturePhase::Ended;
            } else {
                b.zoom_at(wheel::factor(&e), e.x, e.y, w, h);
            }
            tx.instant();
            true
        })
        .on_magnify(move |s: &mut AppState, e: rune::MagnifyEvent, tx: &mut Tx| {
            #[cfg(target_arch = "wasm32")]
            crate::eye::tiles::release_background();
            let b = &mut s.body;
            b.interrupt();
            b.moving_until = tx.unix_ms() + 180;
            b.zoom_at(1.0 + e.delta, e.x, e.y, w, h);
            if !e.wheel {
                b.hover = None;
                b.dragging = e.phase != GesturePhase::Ended;
            }
            tx.instant();
            true
        })
        .on_drag(|s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
            let b = &mut s.body;
            match d.phase {
                Phase::Down => {
                    #[cfg(target_arch = "wasm32")]
                    crate::eye::tiles::release_background();
                    d.data = if d.press_mods().shift || d.press_mods().alt || d.press_mods().ctrl {
                        1.0
                    } else {
                        0.0
                    };
                }
                Phase::Move => {
                    if d.dx.abs() + d.dy.abs() > 3.0 {
                        if !b.dragging {
                            // Only a real drag stops a flight; a click leaves it alone.
                            b.interrupt();
                            b.start = if d.data > 0.0 { b.pan } else { b.angles };
                        }
                        b.dragging = true;
                        b.hover = None;
                        if d.data > 0.0 {
                            b.pan = [b.start[0] + 2.0 * d.dx / d.w, b.start[1] - 2.0 * d.dy / d.h];
                        } else {
                            let rate = (std::f32::consts::PI / (d.w * 0.86).max(1.0)).max(0.0054);
                            b.angles = [
                                b.start[0] - d.dx * rate,
                                (b.start[1] + d.dy * rate).clamp(-1.52, 1.52),
                            ];
                        }
                    }
                }
                Phase::Up => {
                    // A second finger cancels the first finger's press: that is
                    // the start of a pinch or two-finger pan, never a tap.
                    if !b.dragging && d.data == 0.0 && !d.cancelled() {
                        let hit = b.hit(d.x, d.y, d.w, d.h);
                        if b.overview {
                            b.dragging = false;
                            if let Some(i) = hit {
                                if s.sound {
                                    crate::picking::tick();
                                }
                                if s.dissect {
                                    b.hide(i);
                                } else {
                                    crate::body::atlas_open_part(s, i, None, true);
                                }
                            }
                            return;
                        }
                        if let Some(i) = hit {
                            if s.sound {
                                crate::picking::tick();
                            }
                            if b.question.is_some() {
                                learning::pick(b, i);
                            } else if s.dissect {
                                b.hide(i);
                            } else {
                                if b.compare_mode {
                                    compare::choose(b, i);
                                    b.dragging = false;
                                    tx.instant();
                                    return;
                                }
                                b.selected = Some(i);
                                b.phone = phone::Sheet::Detail;
                                b.resources = false;
                                b.listing = false;
                                b.landmarks = false;
                                b.disclosure = if landmarks::available(i) {
                                    0
                                } else if study_note(&catalog().parts[i].name).is_some() {
                                    1
                                } else {
                                    2
                                };
                                if !b.compare_mode && b.muscle.motion.is_none() && b.plane == 0 {
                                    let old = b.half;
                                    b.focus(&[i]);
                                    let zoom_limit = if b.tree.scene == Some("Spine") {
                                        0.16
                                    } else {
                                        0.32
                                    };
                                    b.half = b.half.clamp(old * zoom_limit, old);
                                    b.hover = None;
                                }
                            }
                        } else if !b.compare_mode && b.question.is_none() {
                            b.selected = None;
                        }
                    }
                    b.dragging = false;
                }
            }
            tx.instant();
        });
    let mut root = hole(el().key("app-root").w_full().h_full(), BG).child(stage);
    if s.ui.clean {
        // Clean mode: full-bleed stage only; the shell overlay provides the restore pill.
        return root;
    }
    if b.plates.active {
        return root.child(plates::overlay(s, w, h));
    }
    if b.overview {
        if let Some(wait) = atlas::intro_tick(cx.unix_ms()) {
            cx.wake_at_unix(cx.unix_ms() + wait);
        }
        if s.ui.clean {
            return root;
        }
        let view = atlas::render(s, w, h, root);
        atlas::annotations::wake(cx);
        return view;
    }
    if b.landmarks && b.flight.is_none() {
        root = root.child(if b.selected.is_some_and(landmarks::available) {
            landmarks::overlay(b, w, h)
        } else {
            femur_labels(b, w, h)
        });
    }
    if b.system == 1 && b.flight.is_none() {
        root = root.child(muscles::labels(b, w, h));
    }
    if w < 860. {
        return phone::view(root, s, w, h, cx);
    }
    let bar = segmented()
        .key("view-switch")
        .child(chip("3D view", b.plane == 0 && b.question.is_none(), |s| {
            slice::set(&mut s.body, 0);
        }))
        .child(chip("Slice view", b.plane != 0, |s| {
            slice::set(&mut s.body, 2);
        }));
    let nav = segmented()
        .child(
            chip("Explore", false, |s| {
                s.body.left = true;
                s.body.question = None;
                s.body.resources = false;
                s.body.listing = false;
            })
            .fill(CARD_HI),
        )
        .child(chip("Imaging", false, imaging::open))
        .child(chip("Library", false, library::open))
        .child(chip("Other", b.other, |s| s.body.other = !s.body.other))
        .child(if w >= 1140. {
            chip("Offline", false, offline::open)
        } else {
            el()
        });
    let side = system_width(w);
    // atlas masthead: brand, reference/workflow tabs, search pill, help and More.
    // The legacy view/study controls remain as compact glass pills on a second floating row.
    let mast = crate::shell::chrome::masthead(s, w)
        .absolute(0.0, 0.0)
        .key("atlas-header");
    let sound_chip = chip(if s.sound { "♫" } else { "×" }, false, |s| {
        s.sound = !s.sound;
        if s.sound {
            crate::picking::tick();
        }
    })
    .label("Toggle sound");
    let secondary = row()
        .key("atlas-secondary")
        .absolute(side + 26.0, 52.0)
        .w((w - side - 46.0).max(240.0))
        .h(40.0)
        .gap(6.0)
        .center_y()
        .justify_end()
        .child(bar)
        .child(nav)
        .child(sound_chip);
    root = root.child(mast).child(secondary);
    let panel_h = (h - if small { 182.0 } else { 102.0 }).max(140.0);
    if b.question.is_some() {
        root = root.child(sheet(
            16.0,
            70.0,
            side.max(304.),
            panel_h.min(680.),
            learning::view(b),
        ));
    } else if b.left && (!small || b.selected.is_none()) {
        let content_h = cx.layout_size("system-browser").map(|size| size[1]);
        root = root.child(systems_panel(s, w, h, explore(s), content_h));
    } else {
        root = root.child(
            row()
                .absolute(14.0, 70.0)
                .child(chip("Explore", false, |s| {
                    s.body.left = true;
                    s.body.selected = None;
                })),
        );
    }
    let rw = if b.adding {
        360.
    } else if b.compare_mode {
        340.
    } else if small {
        260.0
    } else if w < 1320.0 {
        318.0
    } else {
        390.0
    };
    let right_panel = b.compare_mode
        || b.adding
        || b.listing
        || b.resources
        || b.selected.is_some()
        || b.muscle.motion.is_some();
    if !b.compare_mode
        && b.question.is_none()
        && b.muscle.motion.is_none()
        && !(b.orbit && b.subsection >= 4)
    {
        let start = if b.left { side + 30.0 } else { 30.0 };
        // Add opens below this bar. Do not recenter the user's target or
        // change the available shortcuts when its panel appears.
        let end = if right_panel && !b.adding { rw + 30.0 } else { 0.0 };
        if w - start - end > 440.0 {
            root = root.child(
                row()
                    .key("scene-toolbar-anchor")
                    .absolute(start, if b.plane == 0 { 102. } else { 154. })
                    .w(w - start - end)
                    .justify_center()
                    .child(scene_bar(b, w - start - end)),
            );
        }
    }
    if b.adding {
        let top=if b.plane==0{122.}else{170.};
        root = root.child(
            sheet(
                w - rw - 20.,
                top,
                rw,
                (h-top-26.).clamp(180.,690.),
                add::panel(b),
            )
            .key("add-panel"),
        );
    } else if b.listing {
        root = root.child(sheet(
            w - rw - 20.0,
            96.0,
            rw,
            panel_h.min(710.0),
            structure_list(b),
        ));
    } else if b.resources {
        root = root.child(
            sheet(w - rw - 20.0, 84.0, rw, panel_h.min(530.0), credits()).key("credits-panel"),
        );
    } else if b.compare_mode {
        root = root.child(
            sheet(
                w - rw - 20.,
                84.,
                rw,
                panel_h.min(compare::height(b)),
                compare::panel(b),
            )
            .key("compare-panel"),
        );
    } else if let Some(i) = b.selected.filter(|_| b.question.is_none()) {
        root = root.child(sheet(
            w - rw - 20.0,
            96.0,
            rw,
            panel_h.min(580.0),
            details(b, i),
        ));
    }
    if b.muscle.motion.is_some()
        && !b.adding
        && !b.listing
        && !b.resources
        && !b.compare_mode
        && b.selected.is_none()
    {
        root = root.child(sheet(
            w - rw - 20.,
            96.,
            rw,
            // Keep the last muscle row clear of the floating scene tools.
            panel_h.min((h - 84. - 90.).clamp(140., 780.)),
            muscles::controller(b),
        ));
    }
    let mut tools = row()
        .center_y()
        .gap(5.0)
        .padding(5.0)
        .radius(22.0)
        .fill(glass())
        .border(1.0, BORDER);
    if b.plane == 0 {
        for (i, name) in [caption("view.front"), caption("view.side"), caption("view.back")].into_iter().enumerate() {
            tools = tools.child(chip(
                name,
                (b.angles[0] - i as f32 * std::f32::consts::FRAC_PI_2).abs() < 0.01,
                move |s| {
                    s.body.fly(0.);
                    s.body.angles = [i as f32 * std::f32::consts::FRAC_PI_2, 0.0];
                },
            ));
        }
        tools = tools.child(chip(
            [caption("style.realistic"), caption("style.textbook"), caption("style.ivory")][b.style],
            false,
            |s| s.body.style = (s.body.style + 1) % 3,
        ));
    }
    tools = tools
        .child(chip("−", false, |s| {
            s.body.half = (s.body.half * 1.3).min(3.0)
        }))
        .child(chip("+", false, |s| {
            s.body.half = (s.body.half / 1.3).max(0.002)
        }))
        .child(chip(
            if b.orbit {
                "Reframe"
            } else if b.only.is_some() {
                "Exit isolation"
            } else {
                "Fit"
            },
            false,
            |s| {
                if s.body.previous.is_some() {
                    s.body.back();
                    return;
                }
                if s.body.orbit {
                    let scene = s.body.subsection;
                    if scene >= 4 {
                        mri_model(s, scene == 5);
                    } else {
                        connections(s, scene);
                    }
                    return;
                }
                let b = &mut s.body;
                b.muscle = Default::default();
                b.only = None;
                b.selected = None;
                b.region(b.region);
            },
        ));
    if let Some(i) = b.hover {
        let name = &catalog().parts[i].name;
        root = root.child(
            row()
                .absolute(
                    (b.pointer[0] + 17.0).min(w - 255.0),
                    (b.pointer[1] + 16.0).min(h - 76.0),
                )
                .padding(7.0)
                .radius(7.0)
                .fill(BG.alpha(0.95))
                .child(txt(name, 10.8, 600.0, TEXT).max_w(230.0).wrap()),
        );
    }
    let compact_slice = b.plane != 0 && b.left && w < 1100.;
    let caption = if compact_slice {
        caption("hint.slice").into()
    } else if b.plane != 0 {
        caption("hint.next").into()
    } else if b.compare_mode {
        caption("hint.compare").into()
    } else if let Some(group) = b
        .only
        .as_ref()
        .filter(|_| b.tree.scene.is_none() && b.question.is_none())
    {
        let name = catalog()
            .concepts
            .iter()
            .find(|c| &c.elements == group)
            .map_or(caption("classic.isolated"), |c| &c.name);
        format!(
            "{} · {} {}",
            name,
            group.len(),
            if group.len() == 1 {
                "structure"
            } else {
                "structures"
            }
        )
    } else if b.mask == 0 {
        caption("hint.system").into()
    } else if b.question.is_some() {
        caption("hint.lesson").into()
    } else {
        caption("hint.drag").into()
    };
    if b.plane != 0 && !b.compare_mode {
        root = root.child(slice::controls(
            b,
            w,
            h,
            if right_panel { rw + 18. } else { 0. },
        ));
    }
    if b.plane == 0
        && (b.tools || (b.only.is_some() && b.tree.scene.is_none() && b.muscle.motion.is_none()))
    {
        root = root.child(
            row()
                .absolute(0.0, h - 110.)
                .w_full()
                .justify_center()
                .child(tools),
        );
    }
    if b.tools {
        root = root.child(menu::tools(s, w, h));
    }
    let ink = if b.tools { BG } else { TEXT };
    let mut grid = rune::Shape::new();
    for x in [0., 11.] {
        for y in [0., 11.] {
            grid = grid.rounded_rect([x, y, 8., 8.], 2.2, ink).rounded_rect(
                [x + 1.6, y + 1.6, 4.8, 4.8],
                1.,
                if b.tools { TEXT } else { CARD },
            );
        }
    }
    root = root
        .child(
            row()
                .key("scene-tools-anchor")
                .absolute(w - 63.0, h - 82.0)
                .child(
                    el().role("button")
                        .focusable(true)
                        .label("Scene tools")
                        .size(42., 42.)
                        .radius(21.)
                        .center()
                        .fill(if b.tools { TEXT } else { CARD })
                        .border(1., BORDER_HI)
                        .hover_fill(if b.tools { TEXT } else { CARD_HI })
                        .child(rune::canvas(grid).size(19., 19.))
                        .on_press(|s: &mut AppState| s.body.tools = !s.body.tools),
                ),
        )
        .child(
            row()
                .key("scene-gesture-hint")
                .absolute(0.0, h - 62.0)
                .w_full()
                .pl(if compact_slice { side + 30. } else { 0. })
                .pr(if compact_slice { 80. } else { 0. })
                .justify_center()
                .child(
                    row()
                        .key("scene-gesture-pill")
                        .px(15.)
                        .h(32.)
                        .center_y()
                        .radius(16.)
                        .fill(BG.alpha(0.72))
                        .child(
                            txt(caption, 11.4, 550., PANEL_TEXT)
                                .key("scene-gesture-text")
                                .max_w(w - 180.)
                                .single_line(),
                        ),
                ),
        );
    if b.other {
        root = root.child(menu::other(w, h).key("other-menu"));
    }
    if let Some(message) = b.problem() {
        root = root.child(
            row()
                .absolute(0.0, h * 0.45)
                .w_full()
                .justify_center()
                .gap(8.0)
                .child(txt(message, 12.0, 600.0, RED))
                .child(chip("Retry", true, |s| s.body.retry_models())),
        );
    } else if !b.on_stage() {
        root = root.child(
            row()
                .absolute(0.0, h * 0.45)
                .w_full()
                .justify_center()
                .child(txt("Preparing the anatomy…", 13.0, 600.0, GOLD)),
        );
    }
    root
}

/* -------------------------------------------------------------------------- */
/* Shell integration helpers (masthead, search, modes, blocks, saved moments)  */
/* -------------------------------------------------------------------------- */

/// Reference-atlas actions used by the body atlas shell, search, and phone sheets.
pub(crate) fn atlas_open_system(s: &mut AppState, index: usize) {
    let from = s.body.pose();
    show_body(s);
    s.ui.atlas_rail_folded = false;
    s.body.open_atlas_system(index);
    s.body.fly_from(from);
    s.ui.atlas_tray = false;
}

pub(crate) fn atlas_set_variant(s: &mut AppState, variant: u8) {
    let v = variant.min(1);
    if s.body.variant == v {
        return;
    }
    s.body.set_variant(v);
    // Reset the scene cache key so the female/male layer set renders immediately.
    let elsewhere = |i: usize| catalog().parts.get(i).is_some_and(|p| !p.fits(v));
    let b = &mut s.body;
    let ladder = b.zoom.active;
    let group = match b.zoom.saved.as_mut().filter(|_| ladder) {
        Some(saved) => &mut saved.only,
        None => &mut b.only,
    };
    let Some(group) = group else { return };
    if !group.iter().any(|&i| elsewhere(i)) {
        return;
    }
    group.retain(|&i| !elsewhere(i));
    if !group.is_empty() {
        b.selected = b.selected.filter(|&i| !elsewhere(i));
        return;
    }
    // Nothing of the open organ exists in this body: show its counterpart instead.
    if let Some(i) = atlas_system_index("reproductive") {
        atlas_open_system(s, i);
    }
    s.push_toast(
        crate::state::ToastKind::Info,
        if v == 1 {
            "That organ is not in the female body. Showing the female reproductive organs."
        } else {
            "That organ is not in the male body. Showing the male reproductive organs."
        },
        None,
        None,
    );
}

/// Swaps the reproductive layer for the body variant (13 male, 18 female).
pub(crate) fn atlas_layers(mask: u32, variant: u8) -> u32 {
    if variant == 1 {
        if mask & (1 << 13) != 0 { (mask & !(1 << 13)) | (1 << 18) } else { mask }
    } else {
        mask & !(1 << 18)
    }
}

/// State an inside view keeps from where it was opened: variant, parent system, camera.
struct AtlasOrigin {
    variant: u8,
    parent: Option<usize>,
    pose: [f32; 8],
}
impl AtlasOrigin {
    fn capture(b: &Body) -> Self {
        let parent = if b.overview {
            b.atlas_system.or(if b.only.is_some() { b.atlas_parent } else { None })
        } else {
            None
        };
        Self { variant: b.variant, parent, pose: b.pose() }
    }
}

/// Context drawn faintly around an open organ: the body outline and the organs nearby.
/// Sorted, for lookups while colouring.
fn organ_context(group: &[usize], variant: u8) -> Vec<usize> {
    let parts = &catalog().parts;
    if material::eye(group).is_some() || group.iter().any(|&i| parts[i].specimen()) {
        return Vec::new();
    }
    if group.is_empty() || group.iter().any(|&i| matches!(parts[i].layer, 0 | 1 | 2 | 14)) {
        return Vec::new();
    }
    // The heart is shown as a specimen against its warm surround, with nothing ghosted
    // around it: the pale outlines of lungs and ribs pull the eye away from the wet surface.
    if group.iter().filter(|&&i| parts[i].layer == 5).count() >= 3 {
        return Vec::new();
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for &i in group {
        let [a, z] = parts[i].bounds;
        for k in 0..3 {
            lo[k] = lo[k].min(a[k]);
            hi[k] = hi[k].max(z[k]);
        }
    }
    let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max);
    let pad = (size * 0.6).max(0.03);
    let near = |p: &Part| (0..3).all(|k| p.bounds[0][k] < hi[k] + pad && p.bounds[1][k] > lo[k] - pad);
    let mut out: Vec<usize> = parts
        .iter()
        .enumerate()
        .filter(|&(i, p)| {
            p.primary()
                && p.fits(variant)
                && !group.contains(&i)
                && (p.layer == 14 || (matches!(p.layer, 5 | 7 | 8 | 9 | 10) && near(p)))
        })
        .map(|(i, _)| i)
        .collect();
    out.sort_unstable();
    out
}

fn dominant_layer(group:&[usize])->Option<usize> {
    if group.is_empty() {return None;}
    let parts = &catalog().parts;
    let mut counts = [0usize; 32];
    for &i in group {
        counts[parts[i].layer.min(31)] += 1;
    }
    (0..32).max_by_key(|&l| counts[l])
}

/// Surround tint and strength for an open organ, by the system most of it belongs to.
fn organ_mood(group: &[usize]) -> [f32; 4] {
    let layer = dominant_layer(group).unwrap_or(0);
    let tint = match layer {
        5 => [0.30, 0.055, 0.04],
        7 => [0.17, 0.075, 0.065],
        8 | 10 => [0.19, 0.085, 0.06],
        9 => [0.19, 0.08, 0.06],
        11 => [0.17, 0.07, 0.08],
        12 | 6 => [0.13, 0.09, 0.075],
        _ => [0.13, 0.085, 0.07],
    };
    let specimen = group.iter().any(|&i| catalog().parts[i].specimen());
    let strength = if !specimen && matches!(layer, 0 | 1 | 2 | 14) { 0.6 } else { 1.0 };
    [tint[0], tint[1], tint[2], strength]
}

fn is_valve_tissue(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["leaflet", "cusp", "chorda", "tendinea", "valve"].iter().any(|k| n.contains(k))
}

/// The heart is shown dressed: its own coronary arteries and cardiac veins on the surface
/// and the roots of the great vessels, as it sits in the chest.
fn with_heart_vessels(mut group: Vec<usize>) -> Vec<usize> {
    let parts = &catalog().parts;
    if group.iter().filter(|&&i| parts[i].layer == 5).count() < 3 {
        return group;
    }
    if let Some(view) = material::view("heart") {
        for &i in view.include.iter().flat_map(|key| material::group(key)) {
            if !group.contains(&i) { group.push(i); }
        }
    }
    group
}

/// Resets the stage to the atlas and isolates `group` (camera flies from `origin`).
fn atlas_enter(s: &mut AppState, origin: &AtlasOrigin, group: Vec<usize>, selected: Option<usize>, title: String) {
    show_body(s);
    s.ui.atlas_sections = 0;
    let mut group = with_heart_vessels(group);
    let b = &mut s.body;
    b.variant = origin.variant;
    b.one_body(&mut group);
    let selected = selected.filter(|&i| catalog().parts[i].fits(b.variant)).or(group.first().copied());
    b.overview = true;
    b.atlas_system = None;
    b.atlas_parent = origin.parent;
    b.plane = 0;
    b.angles = [0.0; 2];
    b.pan = [0.0; 2];
    b.layers = false;
    b.tools = false;
    b.resources = false;
    b.listing = false;
    b.question = None;
    b.phone = phone::Sheet::None;
    b.hidden.clear();
    b.hover = None;
    b.focus(&group);
    b.only = Some(group);
    b.frame_specimen();
    b.half = b.half.clamp(ATLAS_ZOOM.0, 0.95);
    b.cut = 0.0;
    b.fly_from(origin.pose);
    b.selected = selected;
    b.atlas_title = Some(title);
}

/// Open an explicit group of primary parts with a reading-card title.
pub(crate) fn atlas_open_group(s: &mut AppState, group: Vec<usize>, title: String, selected: Option<usize>) {
    if group.is_empty() {
        return;
    }
    if let Some((c, i)) = atlas::related::study(&group).filter(|e| e.title() == title).and_then(|e| e.destination()) {
        s.ui.atlas_tray = false;
        s.body.spotlight = None;
        zoom::jump(s, c, i);
        return;
    }
    let origin = AtlasOrigin::capture(&s.body);
    let selected = selected.or_else(|| group.first().copied());
    atlas_enter(s, &origin, group, selected, title);
}

/// Open a structure in the reference inside view. `from_overview` collapses small picked meshes to
/// their organ-level title/group; concept/system list selections keep their own title.
pub(crate) fn atlas_open_part(s: &mut AppState, index: usize, title: Option<String>, from_overview: bool) {
    let Some(part) = catalog().parts.get(index) else {
        return;
    };
    let origin = AtlasOrigin::capture(&s.body);
    let (group, selected, organ) = if part.specimen() {
        (vec![index], index, capitalized(&part.name))
    } else {
        organs::open(index, s.body.variant)
    };
    let title = match title {
        Some(t) => t,
        None if from_overview => organ,
        None => capitalized(&part.name),
    };
    atlas_enter(s, &origin, group, Some(selected), title);
}

/// First letter in upper case (catalogue names are lower case).
pub(crate) fn capitalized(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut chars = name.chars();
    if let Some(first) = chars.next() {
        out.extend(first.to_uppercase());
        out.push_str(chars.as_str());
    }
    out
}

/// The structure after `current` in a stable (name) order, preferring `layer`; every member
/// is reached by repeated presses.
fn next_in_group(group: &[usize], current: Option<usize>, layer: usize) -> Option<usize> {
    let parts = &catalog().parts;
    let mut order: Vec<usize> = group.iter().copied().filter(|&i| parts[i].layer == layer).collect();
    if order.len() < 2 {
        order = group.to_vec();
    }
    order.sort_by(|&a, &b| parts[a].name.cmp(&parts[b].name).then(a.cmp(&b)));
    order.dedup();
    let at = current.and_then(|c| order.iter().position(|&i| i == c));
    let next = order.get(at.map_or(0, |k| (k + 1) % order.len().max(1))).copied()?;
    (Some(next) != current).then_some(next)
}

pub(crate) fn atlas_close_reading(s: &mut AppState) {
    s.body.selected = None;
    s.body.landmarks = false;
    s.body.hover = None;
}

/// Reading-card CTA: move to a related deeper structure within the current isolated group.
pub(crate) fn atlas_deeper(s: &mut AppState) {
    let b = &mut s.body;
    let Some(group) = b.only.clone().filter(|g| !g.is_empty()) else {
        return;
    };
    let current = b.selected;
    let layer = current
        .and_then(|i| catalog().parts.get(i).map(|p| p.layer))
        .unwrap_or(0);
    let Some(next) = next_in_group(&group, current, layer) else {
        return;
    };
    let from = b.pose();
    b.focus(&[next]);
    b.half = b.half.clamp(ATLAS_ZOOM.0, ATLAS_ZOOM.1);
    b.fly_from(from);
    b.selected = Some(next);
    b.atlas_hidden_layers &= !(1 << catalog().parts[next].layer);
    b.atlas_title = Some(capitalized(&catalog().parts[next].name));
    b.hover = None;
}

pub(crate) fn atlas_home(s: &mut AppState) {
    let from = s.body.pose();
    show_body(s);
    s.body.fly_from(from);
}

/// One step up from a structure: the system it was opened from, else the whole body.
pub(crate) fn atlas_up(s: &mut AppState) {
    if station::back(&mut s.body) {return;}
    if let Some(moment) = s.body.story_back.pop() {
        let history = std::mem::take(&mut s.body.story_back);
        atlas_restore(s, &moment);
        s.body.story_back = history;
        return;
    }
    match (s.body.only.is_some(), s.body.atlas_parent) {
        (true, Some(system)) => atlas_open_system(s, system),
        _ => atlas_home(s),
    }
}

/// Open the classic OCULUM study layout (system picker, slice view, compare/add, layers,
/// structures list, study workspaces) while keeping the reference atlas available via the brand.
pub(crate) fn atlas_open_classic(s: &mut AppState) {
    show_body(s);
    let b = &mut s.body;
    b.overview = false;
    b.atlas_system = None;
    b.system = 0;
    b.mask = 1;
    b.plane = 0;
    b.left = true;
    b.selected = None;
    b.only = None;
    b.previous = None;
    b.hidden.clear();
    b.listing = false;
    b.resources = false;
    b.adding = false;
    b.compare_mode = false;
    b.layers = false;
    b.tools = false;
    b.angles = [0.0; 2];
    b.pan = [0.0; 2];
    b.pivot = [0.0, 0.90, 0.0];
    b.half = 1.15;
}

/// Recenter the current reference view: overview resets framing, inside views refit the group.
pub(crate) fn atlas_recenter(s: &mut AppState) {
    let b = &mut s.body;
    if b.zoom.active {
        zoom::recenter(b);
        return;
    }
    b.flight = None;
    b.pan = [0.0; 2];
    b.angles = [0.0; 2];
    if b.overview && b.only.is_none() {
        b.frame_system();
        b.cut = 0.0;
    } else if let Some(focus) = &b.focused {
        let key = &focus.station.key;
        station::back(b);
        b.flight = None;
        station::open(b, key);
        b.flight = None;
    } else if let Some(group) = b.only.clone().filter(|g| !g.is_empty()) {
        let keep_sel = b.selected;
        b.focus(&group);
        if b.overview && !b.zoom.active {
            b.frame_specimen();
        }
        b.selected = keep_sel;
        b.half = b.half.clamp(ATLAS_ZOOM.0, 0.95);
        b.cut = 0.0;
    }
}

pub(crate) fn atlas_zoom(s: &mut AppState, zoom_in: bool) {
    let b = &mut s.body;
    b.zoom_step(if zoom_in { 1.24 } else { 1.0 / 1.24 });
}

/// The 14 reference body systems for search and atlas navigation.
pub(crate) fn shell_systems() -> &'static [(&'static str, u32, &'static str)] {
    &tables().shell
}

/// Open the whole-body workspace on a system from the shell rail/search.
pub(crate) fn shell_open_system(s: &mut AppState, index: usize) {
    atlas_open_system(s, index);
}

/// Reference-style organ/system label for a body layer.
pub(crate) fn atlas_layer_system(layer: usize) -> &'static str {
    let t = tables();
    t.layer_systems
        .get(layer)
        .copied()
        .unwrap_or(t.rail.unknown_system)
}

fn title_case(name: &str) -> String {
    let mut out = name.to_string();
    if let Some(c) = out.get_mut(0..1) {
        c.make_ascii_uppercase();
    }
    out
}

/// Pure catalogue search across concepts, FMA/detail/MR-Eye/extras parts.
/// Returns (representative part index, display title, subtitle).
/// Lower-case names for search, built once (the catalogue has ~6k parts and ~3k concepts).
struct SearchIndex {
    /// (lower-case concept name, first part)
    concepts: Vec<(String, usize, usize)>,
    /// (lower-case name, lower-case id, lower-case concept id) per part
    parts: Vec<(String, String, String)>,
}
fn search_index() -> &'static SearchIndex {
    static INDEX: OnceLock<SearchIndex> = OnceLock::new();
    INDEX.get_or_init(|| SearchIndex {
        concepts: catalog()
            .concepts
            .iter()
            .enumerate()
            .filter_map(|(k, c)| {
                let first = c.elements.iter().copied().find(|&i| i < catalog().parts.len())?;
                Some((c.name.to_ascii_lowercase(), first, k))
            })
            .collect(),
        parts: catalog()
            .parts
            .iter()
            .map(|p| (p.name.to_ascii_lowercase(), p.id.to_ascii_lowercase(), p.concept_id.to_ascii_lowercase()))
            .collect(),
    })
}

thread_local! {
    /// The last search: the sheet re-renders every frame while it is open.
    static LAST_SEARCH: std::cell::RefCell<Option<(String, (usize, u8), Vec<(usize, String, String)>)>> =
        const { std::cell::RefCell::new(None) };
}

/// Opens a guide at one of its steps, from anywhere.
pub(crate) fn open_guide(s: &mut AppState, chain: usize, level: usize) {
    show_body(s);
    zoom::open_at(s, chain, level);
}

pub(crate) fn search_catalog(query: &str, limit: usize, variant: u8) -> Vec<(usize, String, String)> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    if let Some(hit) = LAST_SEARCH.with_borrow(|last| {
        last.as_ref().filter(|(lq, ll, _)| *lq == q && *ll == (limit, variant)).map(|(_, _, r)| r.clone())
    }) {
        return hit;
    }
    let result = search_catalog_uncached(&q, limit, variant);
    LAST_SEARCH.set(Some((q, (limit, variant), result.clone())));
    result
}

fn search_catalog_uncached(q: &str, limit: usize, variant: u8) -> Vec<(usize, String, String)> {
    let q = q.to_string();
    let index = search_index();
    // Concepts give reference-style organ names (Heart, Lungs, Brain, Liver…).
    let generic = [
        "anatomical entity", "physical anatomical entity", "material anatomical entity",
        "anatomical structure", "organ", "human body", "body", "organ component",
        "cardinal organ part", "tissue", "cell", "system", "region", "segment",
    ];
    let mut ranked: Vec<(u8, usize, String, String)> = Vec::new();
    let layer_system = |i: usize| -> String {
        catalog()
            .parts
            .get(i)
            .map(|p| atlas_layer_system(p.layer).to_string())
            .unwrap_or_else(|| tables().rail.unknown_system.to_string())
    };
    for (name, _, k) in &index.concepts {
        if name.len() > 48 || generic.iter().any(|g| name == *g) {
            continue;
        }
        let Some(idx) = catalog().concepts[*k].elements.iter().find(|&&i| catalog().parts.get(i).is_some_and(|p| p.fits(variant))) else {
            continue;
        };
        if name.contains(&q) {
            let rank = if *name == q { 0 } else if name.starts_with(&q) { 1 } else { 3 };
            ranked.push((rank, *idx, title_case(&catalog().concepts[*k].name), layer_system(*idx)));
        }
    }
    // Direct part matches (detail/FMA/extras), including small structures without concepts.
    for (i, (p, (name, id, concept))) in catalog().parts.iter().zip(&index.parts).enumerate() {
        if p.pack() == 25 || !p.fits(variant) {
            continue;
        }
        if name.contains(&q) || *id == q || *concept == q {
            let rank = if *name == q { 0 } else if name.starts_with(&q) { 1 } else if *id == q { 1 } else { 2 };
            let sub = format!("{} · {}", atlas_layer_system(p.layer), p.concept_id);
            ranked.push((rank, i, title_case(&p.name), sub));
        }
    }
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.2.len().cmp(&b.2.len()))
            .then_with(|| a.2.cmp(&b.2))
    });
    // De-duplicate titles while preserving rank order; cap concept/part rows.
    let mut seen = std::collections::BTreeSet::new();
    ranked
        .into_iter()
        .filter(|(_, _, name, _)| seen.insert(name.to_ascii_lowercase()))
        .take(limit.max(1))
        .map(|(_, i, name, sub)| (i, name, sub))
        .collect()
}

/// Open a catalogue part in the whole-body workspace from search.
pub(crate) fn shell_open_part(s: &mut AppState, index: usize) {
    atlas_open_part(s, index, None, false);
}

/// The atlas view a saved moment returns to. Systems and parts are stored by their stable
/// keys and catalogue ids, not by index, so a moment survives a catalogue rebuild; anything
/// no longer found falls back one step (structure → system → whole body).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AtlasMoment {
    pub exposed_eye: bool,
    #[serde(skip_serializing_if="Option::is_none")]
    ladder: Option<zoom::Bookmark>,
    #[serde(skip_serializing_if="Option::is_none")]
    diagram: Option<[String;2]>,
    #[serde(skip_serializing_if="Option::is_none")]
    station: Option<String>,
    /// The classic study layout (More → Classic) rather than the atlas.
    pub classic: bool,
    pub variant: u8,
    /// Open system (`ATLAS_SYSTEMS[..].key`).
    pub system: Option<String>,
    /// System an open structure was entered from (one step up).
    pub parent: Option<String>,
    /// Catalogue ids of the open structure's parts.
    pub group: Vec<String>,
    pub selected: Option<String>,
    pub title: Option<String>,
    /// Layers switched off in the Body layers sheet.
    pub hidden_layers: u32,
    /// Camera: pivot xyz, half-height, yaw, pitch, pan xy.
    pub pose: Option<[f32; 8]>,
    /// Classic workspace: the system (`SYSTEMS` title), the layers shown and hidden parts.
    #[serde(skip_serializing_if="Option::is_none")]
    pub study: Option<(String, u32, Vec<String>)>,
    /// Section plane (signed axis, 0 for none) and its distance from the pivot in millimetres.
    pub section: (i32, f32),
    /// Time of the breathing and beating body, in seconds.
    pub clock: f64,
}

/// The tables every view of the body needs, one at a time. `false`: there are no more.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn prepare(step: u32) -> bool {
    match step {
        0 => drop(oculum_content::registry()),
        1 => _ = catalog(),
        2 => _ = ATLAS_SYSTEMS.iter().count(),
        3 => material::prepare(),
        _ => return false,
    }
    true
}

pub(crate) fn atlas_system_index(key: &str) -> Option<usize> {
    ATLAS_SYSTEMS.iter().position(|sys| sys.key == key)
}

/// Catalogue index of a part id.
fn part_index(id: &str) -> Option<usize> {
    static INDEX: OnceLock<std::collections::HashMap<&'static str, usize>> = OnceLock::new();
    INDEX
        .get_or_init(|| {
            let mut map = std::collections::HashMap::new();
            for (i, p) in catalog().parts.iter().enumerate() {
                map.entry(p.id.as_str()).or_insert(i);
            }
            map
        })
        .get(id)
        .copied()
}

/// Snapshot of the atlas view for a saved moment.
pub(crate) fn atlas_moment(b: &Body) -> AtlasMoment {
    let parts = &catalog().parts;
    if !b.overview {
        let ids = |list: &[usize]| list.iter().filter_map(|&i| parts.get(i)).map(|p| p.id.clone()).collect();
        return AtlasMoment {
            classic: true,
            variant: b.variant,
            study: SYSTEMS.get(b.system).map(|(name, ..)| ((*name).to_string(), b.mask, ids(&b.hidden))),
            group: ids(b.only.as_deref().unwrap_or_default()),
            selected: b.selected.and_then(|i| parts.get(i)).map(|p| p.id.clone()),
            pose: Some(b.pose()),
            section: (b.plane, b.cut),
            clock: b.anim_t,
            ..AtlasMoment::default()
        };
    }
    let system_key = |i: usize| ATLAS_SYSTEMS.get(i).map(|sys| sys.key.to_string());
    let part_id = |i: usize| parts.get(i).map(|p| p.id.clone());
    let saved=b.zoom.saved.as_ref().filter(|_|b.zoom.active);
    let group=saved.map_or(&b.only,|v|&v.only);
    let inside=group.is_some();
    AtlasMoment {
        exposed_eye:b.exposed_eye,
        ladder:zoom::Bookmark::capture(&b.zoom),
        diagram:micro::bookmark(&b.micro),
        station:b.focused.as_ref().map(|f| f.station.key.clone()),
        classic: false,
        variant: b.variant,
        system: b.atlas_system.and_then(system_key),
        parent: if inside { b.atlas_parent.and_then(system_key) } else { None },
        group: group.iter().flatten().filter_map(|&i| part_id(i)).collect(),
        selected: saved.map_or(b.selected,|v|v.selected).and_then(part_id),
        title: if inside { saved.map_or(&b.atlas_title,|v|&v.title).clone() } else { None },
        hidden_layers: b.atlas_hidden_layers,
        pose: Some(saved.map_or_else(||b.focused.as_ref().map_or_else(||b.pose(),|f|f.origin),zoom::Saved::pose)),
        study: None,
        section: if b.zoom.active { (0, 0.) } else { (b.plane, b.cut) },
        clock: b.anim_t,
    }
}

/// The parts of a saved view. Views saved before the two bodies had parts of their own can name the
/// other one's: then the part of the same name.
fn saved_parts(ids: &[String], variant: u8) -> Vec<usize> {
    let parts = &catalog().parts;
    let own = |i: usize| {
        let name = &parts[i].name;
        let same = |p: &Part| {
            p.primary() && p.fits(variant)
                && (p.name.eq_ignore_ascii_case(name) || p.name.eq_ignore_ascii_case(&format!("female {name}")))
        };
        if parts[i].fits(variant) { i } else { parts.iter().position(same).unwrap_or(i) }
    };
    let mut out = Vec::new();
    for i in ids.iter().filter_map(|id| part_index(id)).map(own) {
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

/// Return to a saved atlas view; the camera flies there from wherever it is.
pub(crate) fn atlas_restore(s: &mut AppState, m: &AtlasMoment) {
    let section = |b: &mut Body| {
        if m.section.0.abs() <= 3 && m.section.1.is_finite() {
            (b.plane, b.cut) = m.section;
        }
        if m.clock.is_finite() && m.clock > 0. {
            b.anim_t = m.clock;
        }
    };
    if m.classic {
        atlas_open_classic(s);
        let b = &mut s.body;
        b.variant = m.variant.min(1);
        let ids = |list: &[String]| list.iter().filter_map(|id| part_index(id)).collect::<Vec<_>>();
        if let Some((system, mask, hidden)) = &m.study {
            if let Some(i) = SYSTEMS.iter().position(|(name, ..)| name == system) {
                b.system = i;
                b.mask = *mask;
            }
            b.hidden = ids(hidden);
        }
        let mut group = ids(&m.group);
        b.one_body(&mut group);
        b.only = Some(group).filter(|g| !g.is_empty());
        b.selected = m.selected.as_deref().and_then(part_index);
        if let Some([x, y, z, half, yaw, pitch, px, py]) = m.pose.filter(|p| p.iter().all(|v| v.is_finite())) {
            b.pivot = [x, y, z];
            b.half = half.clamp(ATLAS_ZOOM.0, ATLAS_ZOOM.1);
            b.angles = [yaw, pitch];
            b.pan = [px, py];
        }
        section(b);
        return;
    }
    let from = s.body.pose();
    let variant = m.variant.min(1);
    let group = saved_parts(&m.group, variant);
    if group.is_empty() {
        match m.system.as_deref().and_then(atlas_system_index) {
            Some(i) => atlas_open_system(s, i),
            None => atlas_home(s),
        }
        atlas_set_variant(s, variant);
    } else {
        let selected = saved_parts(m.selected.as_slice(), variant).first().copied().filter(|i| group.contains(i));
        let title = m
            .title
            .clone()
            .unwrap_or_else(|| capitalized(&catalog().parts[selected.unwrap_or(group[0])].name));
        let parent = m.parent.as_deref().and_then(atlas_system_index);
        atlas_enter(s, &AtlasOrigin { variant, parent, pose: from }, group, selected, title);
    }
    let b = &mut s.body;
    b.atlas_hidden_layers = m.hidden_layers;
    b.exposed_eye = m.exposed_eye;
    if let Some([x, y, z, half, yaw, pitch, px, py]) = m.pose.filter(|p| p.iter().all(|v| v.is_finite())) {
        let (lo, hi) = b.zoom_range();
        b.pivot = [x, y, z];
        b.half = half.clamp(lo, hi);
        b.angles = [yaw, pitch];
        b.pan = [px, py];
        b.fly_from(from);
    }
    section(b);
    if let Some(level)=&m.ladder {level.restore(s);}
    if let Some(key)=&m.station && s.body.only.is_some() {station::open(&mut s.body,key);}
    if let Some(diagram)=&m.diagram {micro::restore(s,diagram);}
}

/// A section through the open view, for tests.
#[cfg(test)]
pub(crate) fn section_example(s: &mut AppState) {
    let b = &mut s.body;
    b.flight = None;
    b.angles = [0.3, -0.2];
    (b.plane, b.cut, b.anim_t) = (2, 14.5, 3.25);
}
/// Ends a camera flight at its target, for tests.
#[cfg(test)]
pub(crate) fn land(s: &mut AppState) {
    s.body.flight = None;
}

/// A classic view with everything a moment has to keep, for tests.
#[cfg(test)]
pub(crate) fn classic_example(s: &mut AppState) {
    let b = &mut s.body;
    b.system = 2;
    b.mask = 1 << 2 | 1;
    b.hidden = vec![5];
    b.selected = Some(3);
    (b.pivot, b.half, b.angles, b.pan) = ([0.1, 1.2, 0.], 0.4, [0.5, -0.1], [0.2, 0.]);
    (b.plane, b.cut, b.anim_t) = (2, 14.5, 3.25);
}

/// Title and context line for a saved moment of the body atlas.
pub(crate) fn atlas_moment_label(s: &AppState) -> (String, String) {
    let b = &s.body;
    if b.micro.active {return (micro::current(&b.micro).1.into(),b.atlas_title.clone().unwrap_or_default());}
    if let Some(f)=&b.focused {return (f.station.title().into(),b.atlas_title.clone().unwrap_or_default());}
    if b.zoom.active {return (b.zoom.current().title.into(),b.zoom.chain().organ.into());}
    if !b.overview {
        let title = shell_selection(s).unwrap_or_else(|| caption("moment.classic").to_string());
        return (title, caption("moment.classic").to_string());
    }
    let body = if b.variant == 1 { caption("moment.female") } else { caption("moment.male") };
    let system_title = |i: Option<usize>| i.and_then(|i| ATLAS_SYSTEMS.get(i)).map(|sys| sys.title);
    if b.only.is_some() {
        let title = b
            .atlas_title
            .clone()
            .or_else(|| b.selected.and_then(|i| catalog().parts.get(i)).map(|p| capitalized(&p.name)))
            .unwrap_or_else(|| caption("moment.structure").to_string());
        let within = system_title(b.atlas_parent).unwrap_or(caption("rail.home"));
        return (title, format!("{body} · {within}"));
    }
    match system_title(b.atlas_system) {
        Some(system) => (system.to_string(), body.to_string()),
        None => (caption("rail.home").to_string(), body.to_string()),
    }
}

/// Name of the body selection (or the active system) for saved moments/reading cards.
pub(crate) fn shell_selection(s: &AppState) -> Option<String> {
    let b = &s.body;
    if let Some(i) = b.selected {
        return catalog().parts.get(i).map(|p| p.name.clone());
    }
    if b.orbit {
        return Some(caption("orbit.connections").to_string());
    }
    SYSTEMS.get(b.system).map(|(name, _, _)| (*name).to_string())
}

/// Open one of the body atlas tools from a shell sheet.
pub(crate) fn shell_panel(s: &mut AppState, which: &str) {
    match which {
        "mri" | "eye_mri" => {
            open_eye(s);
            crate::eye::mri::open(s);
        }
        "female_pelvis" => {
            // The atlas shows the female pelvis as the female body's reproductive system.
            atlas_set_variant(s, 1);
            if let Some(i) = ATLAS_SYSTEMS.iter().position(|sys| sys.key == "reproductive") {
                atlas_open_system(s, i);
            } else {
                show_body(s);
            }
        }
        "plates" => {
            show_body(s);
            plates::open(s);
        }
        "learning" => {
            // Learning rounds live in the classic workspace (the atlas has no quiz overlay).
            atlas_open_classic(s);
            learning::open(s);
        }
        "imaging" => {
            show_body(s);
            imaging::open(s);
        }
        "library" => {
            show_body(s);
            library::open(s);
        }
        "other" => {
            atlas_open_classic(s);
            s.body.other = true;
        }
        "offline" => {
            show_body(s);
            offline::open(s);
        }
        "voxels" => {
            show_body(s);
            voxels::open(s);
        }
        "archive" => {
            show_body(s);
            archive::open(s);
        }
        "micro" => {
            show_body(s);
            micro::open(s, 0, 0);
        }
        _ => show_body(s),
    }
}

#[cfg(test)]
mod atlas_nav_tests {
    use super::*;

    fn system(key: &str) -> usize {
        ATLAS_SYSTEMS.iter().position(|s| s.key == key).unwrap()
    }
    fn part(layer: usize, term: &str) -> usize {
        catalog()
            .parts
            .iter()
            .position(|p| p.layer == layer && p.primary() && p.name.to_ascii_lowercase().contains(term))
            .unwrap_or_else(|| panic!("no {term} on layer {layer}"))
    }

    #[test]
    fn stale_ids_cannot_be_picked_after_navigation() {
        let mut s=AppState::new();
        s.body.ids=vec![1];
        s.body.size=[1,1];
        s.body.presented_view=s.body.view_key();
        assert_eq!(s.body.hit(0.,0.,1.,1.),Some(0));
        atlas_open_system(&mut s,system("respiratory"));
        assert_eq!(s.body.hit(0.,0.,1.,1.),None);
    }

    #[test]
    fn heart_includes_both_left_coronary_branches_and_their_venous_drainage() {
        let mut s = AppState::new();
        atlas_open_system(&mut s,system("cardiovascular"));
        atlas_open_part(&mut s,part(5,"left ventricle"),None,true);
        let group = s.body.only.as_ref().unwrap();
        for key in ["ZA-3-29", "ZA-3-75", "ZA-3-211", "ZA-4-64", "ZA-4-34", "ZA-3-59", "ZA-3-40", "ZA-4-113", "ZA-4-172"] {
            assert!(group.contains(&part_index(key).unwrap()),"missing {key}");
        }
        for &idx in material::group("heart:coronary") {
            assert!(matches!(catalog().parts[idx].layer,3|4),"coronary leaflet isn't a vessel");
        }
        let mut unique = group.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(),group.len());
    }

    #[test]
    fn regional_views_track_their_accessory_layers_and_hide_only_at_rest() {
        let mut s = AppState::new();
        for (key, part) in [("sensory", "ZA-7-24"), ("endocrine", "ZA-8-26"), ("digestive", "ZA-7-12")] {
            atlas_open_system(&mut s, system(key));
            let i = part_index(part).unwrap();
            let layer = catalog().parts[i].layer;
            assert_ne!(s.body.atlas_base_layers() & (1 << layer), 0);
            assert!(s.body.visible().contains(&i));
            s.body.toggle_atlas_layer(layer);
            assert!(!s.body.visible().contains(&i));
            s.body.reset_atlas_layers();
        }
        let omentum = part_index("ZA-8-12").unwrap();
        assert!(!s.body.visible().contains(&omentum));
        s.body.spotlight = Some((vec![omentum], "Greater omentum".into()));
        assert!(s.body.visible().contains(&omentum));
    }

    #[test]
    fn regional_cameras_fit_both_variants_in_portrait_and_landscape() {
        let mut s=AppState::new();
        for key in ["digestive","urinary","sensory","endocrine","reproductive","lymphatic","immune"] {
            atlas_open_system(&mut s,system(key));
            for variant in [0,1] {
                atlas_set_variant(&mut s,variant);
                let b=&s.body;
                assert!(b.half<0.9,"{key} lost its regional framing");
                for (w,h) in [(390.,844.),(1280.,800.)] {
                    let half=b.view_half(b.half,w,h);
                    for i in b.visible() {
                        for p in catalog().parts[i].bounds {
                            assert!((p[1]-b.pivot[1]).abs()<half && (p[0]-b.pivot[0]).abs()<half*w/h,
                                "{key} · {variant} · {w}: {} outside frame",catalog().parts[i].id);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn respiratory_fits_the_airway_on_both_screens_and_recenters() {
        let mut s = AppState::new();
        atlas_open_system(&mut s, system("respiratory"));
        let initial = s.body.pose();
        for (w,h) in [(390.,844.),(1280.,800.)] {
            let half = s.body.view_half(s.body.half,w,h);
            assert!(half < 0.5);
            for id in s.body.visible() {
                for point in catalog().parts[id].bounds {
                    assert!((point[1]-initial[1]).abs() < half);
                    assert!((point[0]-initial[0]).abs() < half*w/h);
                }
            }
        }
        atlas_zoom(&mut s,true);
        atlas_recenter(&mut s);
        assert_eq!(initial,s.body.pose());
    }

    #[test]
    fn reproductive_layer_follows_the_body_variant() {
        let both = (1 << 13) | (1 << 18) | 1;
        assert_eq!(atlas_layers(both, 0), (1 << 13) | 1);
        assert_eq!(atlas_layers(1 << 13, 1), 1 << 18);
        assert_eq!(atlas_layers(1, 1), 1);
    }

    #[test]
    fn a_part_opened_in_a_system_keeps_its_siblings_and_steps_back_up() {
        let mut s = AppState::new();
        let senses = system("sensory");
        atlas_open_system(&mut s, senses);
        let cornea = part(12, "cornea");
        atlas_open_part(&mut s, cornea, None, true);
        let group = s.body.only.clone().unwrap();
        assert!(group.len() > 1, "the eye opens as a group, not one mesh");
        assert!(group.iter().all(|&i| catalog().parts[i].layer == 12 || catalog().parts[i].name.ends_with(" lens")));
        assert_eq!(s.body.atlas_parent, Some(senses));
        assert_eq!(s.body.atlas_title.as_deref(), Some("Eye"));
        atlas_up(&mut s);
        assert_eq!(s.body.atlas_system, Some(senses), "Back returns to the system");
        assert!(s.body.only.is_none());
        atlas_up(&mut s);
        assert_eq!(s.body.atlas_system, None);
    }

    #[test]
    fn a_part_opened_on_the_whole_body_goes_home() {
        let mut s = AppState::new();
        atlas_open_part(&mut s, part(5, "ventricle"), None, true);
        assert_eq!(s.body.atlas_parent, None);
        assert_eq!(s.body.atlas_title.as_deref(), Some("Heart"));
        atlas_up(&mut s);
        assert!(s.body.only.is_none() && s.body.atlas_system.is_none());
    }

    #[test]
    fn the_deeper_button_reaches_every_member() {
        let mut s = AppState::new();
        atlas_open_part(&mut s, part(5, "ventricle"), None, true);
        let group = s.body.only.clone().unwrap();
        let hearts = group.iter().filter(|&&i| catalog().parts[i].layer == 5).count();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..hearts * 2 {
            atlas_deeper(&mut s);
            seen.insert(s.body.selected.unwrap());
        }
        assert_eq!(seen.len(), hearts, "cycles through all {hearts} heart parts");
    }

    #[test]
    fn body_layers_sheet_lists_what_the_view_draws() {
        let mut s = AppState::new();
        atlas_set_variant(&mut s, 1);
        atlas_open_system(&mut s, system("reproductive"));
        assert_eq!(s.body.atlas_base_layers(), (1 << 18) | (1 << 14));
        s.body.toggle_atlas_layer(18);
        assert_eq!(s.body.atlas_mask(), 0);
        s.body.reset_atlas_layers();
        atlas_home(&mut s);
        let base = s.body.atlas_base_layers();
        assert_eq!(base & ((1 << 0) | (1 << 1) | (1 << 13) | (1 << 18)), 0);
        assert_ne!(base & (1 << 14), 0, "skin shell");
    }

    #[test]
    fn hidden_layers_apply_inside_a_structure() {
        let mut s = AppState::new();
        atlas_open_part(&mut s, part(5, "ventricle"), None, true);
        let before = s.body.visible().len();
        s.body.toggle_atlas_layer(5);
        assert!(s.body.visible().len() < before);
    }

    #[test]
    fn system_camera_reverses_the_specimen_flight_and_ignores_stale_picks() {
        let mut s = AppState::new();
        atlas_open_system(&mut s,system("cardiovascular"));
        let overview = s.body.pose();
        s.body.ids=vec![0];
        s.body.size=[1,1];
        let (label,ids)=&atlas::system_entries(0,system("cardiovascular"))[0];
        atlas_open_group(&mut s,ids.clone(),label.clone(),ids.first().copied());
        assert_eq!(s.body.pose(),overview);
        s.body.flight.as_mut().unwrap().elapsed=FLIGHT_SECONDS*0.37;
        let inward=s.body.pose();
        s.body.flight=None;
        let heart=s.body.pose();
        assert!(heart[3]<overview[3]);
        atlas_up(&mut s);
        assert_eq!(s.body.pose(),heart);
        s.body.flight.as_mut().unwrap().elapsed=FLIGHT_SECONDS*0.63;
        let outward=s.body.pose();
        for (x,y) in inward.into_iter().zip(outward) {
            assert!((x-y).abs()<2e-6,"{inward:?} {outward:?}");
        }
        s.body.presented_view=s.body.view_key();
        s.body.ids=vec![1];
        assert_eq!(s.body.hit(0.,0.,1.,1.),None);
        s.body.flight=None;
        assert_eq!(s.body.hit(0.,0.,1.,1.),Some(0));
    }

    #[test]
    fn zoom_limits_are_shared() {
        let mut s = AppState::new();
        for _ in 0..80 {
            atlas_zoom(&mut s, true);
        }
        assert_eq!(s.body.half, ATLAS_ZOOM.0);
        s.body.zoom_at(1.5, 400., 300., 800., 600.);
        assert_eq!(s.body.half, ATLAS_ZOOM.0, "pinch respects the same floor");
        for _ in 0..80 {
            atlas_zoom(&mut s, false);
        }
        assert_eq!(s.body.half, ATLAS_ZOOM.1);
    }

    /// Saves, stores (JSON) and reloads a moment of the current view.
    fn saved(s: &AppState) -> AtlasMoment {
        let json = serde_json::to_string(&atlas_moment(&s.body)).unwrap();
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn a_saved_ladder_keeps_its_level_selection_diagram_and_underlying_organ() {
        let mut s=AppState::new();
        atlas_open_system(&mut s,system("respiratory"));
        atlas_open_part(&mut s,part(7,"lung"),None,true);
        let group=s.body.only.clone();
        zoom::open_at(&mut s,zoom::chain_index("lung").unwrap(),3);
        s.body.zoom.part=Some(1);
        s.body.zoom.yaw=0.4;
        s.body.zoom.paused=true;
        micro::open(&mut s,micro::group_index("lung").unwrap(),2);
        let saved=saved(&s);
        atlas_home(&mut s);
        atlas_restore(&mut s,&saved);
        assert_eq!(micro::bookmark(&s.body.micro),saved.diagram);
        assert_eq!(s.body.zoom.chain().key,"lung");
        assert_eq!((s.body.zoom.level,s.body.zoom.part,s.body.zoom.yaw),(3,Some(1),0.4));
        assert!(s.body.zoom.paused);
        s.body.micro.active=false;
        zoom::leave(&mut s.body);
        assert_eq!(group,s.body.only);
        assert_eq!(s.body.atlas_parent,Some(system("respiratory")));
    }

    #[test]
    fn a_saved_moment_returns_to_the_same_structure() {
        let mut s = AppState::new();
        atlas_set_variant(&mut s, 1);
        let cardio = system("cardiovascular");
        atlas_open_system(&mut s, cardio);
        atlas_open_part(&mut s, part(5, "ventricle"), None, true);
        atlas_deeper(&mut s);
        s.body.toggle_atlas_layer(4);
        s.body.interrupt();
        s.body.angles = [0.6, -0.2];
        s.body.half = 0.3;
        let (only, selected, title) = (s.body.only.clone(), s.body.selected, s.body.atlas_title.clone());
        let moment = saved(&s);
        assert_eq!(moment.parent.as_deref(), Some("cardiovascular"));
        assert_eq!(atlas_moment_label(&s).1, "Female body · Cardiovascular");

        // Wander off: another variant, the whole body, layers reset.
        atlas_set_variant(&mut s, 0);
        atlas_home(&mut s);
        s.body.reset_atlas_layers();
        atlas_restore(&mut s, &moment);
        let b = &s.body;
        assert_eq!((b.variant, b.overview, b.atlas_system), (1, true, None));
        assert_eq!(b.only, only, "same structure group");
        assert_eq!(b.selected, selected, "same selected part");
        assert_eq!(b.atlas_title, title);
        assert_eq!(b.atlas_parent, Some(cardio), "Back still goes to Cardiovascular");
        assert_eq!(b.atlas_hidden_layers, 1 << 4);
        assert_eq!((b.angles, b.half), ([0.6, -0.2], 0.3), "camera target restored");
        atlas_up(&mut s);
        assert_eq!(s.body.atlas_system, Some(cardio));
    }

    #[test]
    fn a_saved_moment_returns_to_a_system_or_the_classic_layout() {
        let mut s = AppState::new();
        let skeletal = system("skeletal");
        atlas_open_system(&mut s, skeletal);
        let moment = saved(&s);
        assert_eq!(atlas_moment_label(&s), ("Skeletal".to_string(), "Male body".to_string()));
        atlas_open_part(&mut s, part(5, "ventricle"), None, true);
        atlas_restore(&mut s, &moment);
        assert_eq!(s.body.atlas_system, Some(skeletal));
        assert!(s.body.only.is_none());

        atlas_open_classic(&mut s);
        let classic = saved(&s);
        atlas_home(&mut s);
        atlas_restore(&mut s, &classic);
        assert!(!s.body.overview, "classic layout restored");
    }

    #[test]
    fn a_stale_saved_moment_falls_back_one_step() {
        let mut s = AppState::new();
        let moment = AtlasMoment {
            system: Some("urinary".into()),
            group: vec!["no-such-part".into()],
            pose: Some([f32::NAN; 8]),
            ..AtlasMoment::default()
        };
        atlas_restore(&mut s, &moment);
        assert_eq!(s.body.atlas_system, Some(system("urinary")), "unknown parts: the system");
        assert!(s.body.half.is_finite(), "a corrupt camera is ignored");
        let old: AtlasMoment = serde_json::from_str("{}").unwrap();
        atlas_restore(&mut s, &old);
        assert!(s.body.atlas_system.is_none() && s.body.only.is_none(), "nothing known: whole body");
    }

    #[test]
    fn legacy_destinations_leave_the_atlas() {
        for which in ["learning", "other"] {
            let mut s = AppState::new();
            shell_panel(&mut s, which);
            assert!(!s.body.overview, "{which} renders in the classic workspace");
        }
        let mut s = AppState::new();
        shell_panel(&mut s, "female_pelvis");
        assert_eq!(s.body.variant, 1);
        assert_eq!(s.body.atlas_system, Some(system("reproductive")));
    }
}
