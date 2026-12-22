//! Application state, actions and the guided tour for OCULUM.

use oculum_core::{AnatomyStructure, DdxDomain, EvidenceTier, structures};
use oculum_optics::{EyeInput, OpticsEvaluation, RayTraceResult, SchematicEye, TraceOptions, evaluate_eye, trace_fan};
use oculum_vision::{
    AuraMode, Eye, MonocularEye, ScenarioId, ScenarioTier, Side, format_time_label, scenario_by_id,
};
use rune::TextEdit;

use crate::raster::{self, Caches};

mod tour;
pub use tour::tour_steps;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Atlas,
    Simulation,
    Vision,
    Decision,
    Flashes,
    Case,
    Optics,
}

impl Mode {
    pub const ALL: [Mode; 7] = [
        Mode::Atlas,
        Mode::Simulation,
        Mode::Vision,
        Mode::Decision,
        Mode::Flashes,
        Mode::Case,
        Mode::Optics,
    ];
    pub const fn id(self) -> &'static str {
        match self {
            Mode::Atlas => "atlas",
            Mode::Simulation => "simulation",
            Mode::Vision => "vision",
            Mode::Decision => "decision",
            Mode::Flashes => "flashes",
            Mode::Case => "case",
            Mode::Optics => "optics",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Mode::Atlas => "Eye",
            Mode::Simulation => "Simulation",
            Mode::Vision => "Vision Lab",
            Mode::Decision => "Differential",
            Mode::Flashes => "Flashes",
            Mode::Case => "Case",
            Mode::Optics => "Optics",
        }
    }
    pub const fn hotkey(self) -> &'static str {
        match self {
            Mode::Atlas => "1",
            Mode::Simulation => "7",
            Mode::Vision => "2",
            Mode::Decision => "3",
            Mode::Flashes => "4",
            Mode::Case => "5",
            Mode::Optics => "6",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VisionScene {
    Amsler,
    Reading,
    Night,
    Snellen,
}

impl VisionScene {
    pub const ALL: [VisionScene; 4] = [
        VisionScene::Amsler,
        VisionScene::Reading,
        VisionScene::Night,
        VisionScene::Snellen,
    ];
    pub const fn label(self) -> &'static str {
        match self {
            VisionScene::Amsler => "Amsler grid",
            VisionScene::Reading => "Reading card",
            VisionScene::Night => "Night street",
            VisionScene::Snellen => "Snellen chart",
        }
    }
    /// Angle from the centre to the edge of the picture. It never changes, so a scotoma covers the
    /// same part of the scene at every field of view.
    pub const fn half_width_deg(self) -> f32 {
        match self {
            // 20 squares of 1° fill 85% of the picture.
            VisionScene::Amsler => 10.0 / 0.85,
            VisionScene::Reading | VisionScene::Snellen => 15.0,
            VisionScene::Night => 60.0,
        }
    }
    /// What lies around the picture, as sRGB.
    pub const fn surround(self) -> [f32; 3] {
        match self {
            VisionScene::Night => [0.03, 0.045, 0.08],
            _ => [0.42, 0.41, 0.39],
        }
    }
    pub const fn size_note(self) -> &'static str {
        match self {
            VisionScene::Amsler => "Each square is 1° wide, like a chart held at 30 cm.",
            VisionScene::Reading => "The card is 30° wide, like a 21 cm page held at 40 cm.",
            VisionScene::Night => "The street fills 120° from side to side.",
            VisionScene::Snellen => "The chart is 30° wide. It is drawn about five times closer than in an eye test, so that it stays legible.",
        }
    }
    /// Field of view that shows the whole picture.
    pub const fn default_fov(self) -> i32 {
        match self {
            VisionScene::Night => 60,
            _ => 15,
        }
    }
    pub const fn idx(self) -> usize {
        match self {
            VisionScene::Amsler => 0,
            VisionScene::Reading => 1,
            VisionScene::Night => 2,
            VisionScene::Snellen => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CameraPreset {
    Home,
    Anterior,
    Lateral,
    Cutaway,
    Fundus,
    OpticNerve,
    Orbit,
    Pathway,
    /// Textbook-style 2D cross-section (horizontal plane through fovea and optic nerve head).
    Section,
}

impl CameraPreset {
    /// 3D view presets shown in the camera bar (the 2D section has its own 2D / 3D switch).
    pub const ALL: [CameraPreset; 8] = [
        CameraPreset::Home,
        CameraPreset::Anterior,
        CameraPreset::Lateral,
        CameraPreset::Cutaway,
        CameraPreset::Fundus,
        CameraPreset::OpticNerve,
        CameraPreset::Orbit,
        CameraPreset::Pathway,
    ];
    pub const fn label(self) -> &'static str {
        match self {
            CameraPreset::Home => "Home",
            CameraPreset::Anterior => "Anterior",
            CameraPreset::Lateral => "Lateral",
            CameraPreset::Cutaway => "Cutaway",
            CameraPreset::Fundus => "Fundus",
            CameraPreset::OpticNerve => "Optic nerve",
            CameraPreset::Orbit => "Orbit",
            CameraPreset::Pathway => "Pathway",
            CameraPreset::Section => "2D section",
        }
    }
}

/// Visual style of the 2D section and 3D views.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderStyle {
    /// Real tissue colours (PBR in 3D, natural tissue colours in 2D).
    Realistic,
    /// Flat textbook atlas colours with ink outlines.
    Textbook,
    /// Early-20th-century engraving plate (ink hatching, red arteries / blue veins).
    Engraving,
}

impl RenderStyle {
    pub const ALL: [RenderStyle; 3] = [RenderStyle::Realistic, RenderStyle::Textbook, RenderStyle::Engraving];
    pub const fn label(self) -> &'static str {
        match self {
            RenderStyle::Realistic => "Realistic",
            RenderStyle::Textbook => "Textbook",
            RenderStyle::Engraving => "Engraving",
        }
    }
    /// Shader code (uniform slot 30): 0 realistic, 1 engraving, 2 textbook.
    pub const fn code(self) -> f32 {
        match self {
            RenderStyle::Realistic => 0.0,
            RenderStyle::Engraving => 1.0,
            RenderStyle::Textbook => 2.0,
        }
    }
}

/// MRI-style cutting plane of the 2D section view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlicePlane {
    /// Horizontal (transverse) plane, viewed from above; screen up = temporal.
    Axial,
    /// Vertical plane parallel to the optic axis, viewed from the temporal side; up = superior.
    Sagittal,
    /// Frontal plane perpendicular to the optic axis, viewed from the front; up = superior.
    Coronal,
}

impl SlicePlane {
    pub const ALL: [SlicePlane; 3] = [SlicePlane::Axial, SlicePlane::Sagittal, SlicePlane::Coronal];
    pub const fn label(self) -> &'static str {
        match self {
            SlicePlane::Axial => "Axial",
            SlicePlane::Sagittal => "Sagittal",
            SlicePlane::Coronal => "Coronal",
        }
    }
    /// Default slice: axial through fovea + optic nerve head, sagittal through the pupil,
    /// coronal through the equator.
    pub const fn default_offset(self) -> f32 {
        match self {
            SlicePlane::Axial => 0.35,
            SlicePlane::Sagittal => 0.0,
            SlicePlane::Coronal => 0.0,
        }
    }
    /// Scroll range (mm) along the plane normal (world y / x / z).
    pub const fn range(self) -> (f32, f32) {
        match self {
            SlicePlane::Axial => (-13.0, 13.0),
            SlicePlane::Sagittal => (-13.0, 13.0),
            SlicePlane::Coronal => (-26.0, 13.0),
        }
    }
    /// Human-readable position of the current slice.
    pub fn describe(self, off: f32) -> String {
        match self {
            SlicePlane::Axial => format!("{:+.2} mm {}", off, if off >= 0.0 { "superior" } else { "inferior" }),
            SlicePlane::Sagittal => format!("{:+.2} mm {}", off, if off >= 0.0 { "temporal" } else { "nasal" }),
            SlicePlane::Coronal => format!("{:+.2} mm {}", off, if off >= 0.0 { "anterior" } else { "posterior" }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Performance,
    Balanced,
    Cinematic,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Performance, Quality::Balanced, Quality::Cinematic];
    pub const fn label(self) -> &'static str {
        match self {
            Quality::Performance => "Performance",
            Quality::Balanced => "Balanced",
            Quality::Cinematic => "Cinematic",
        }
    }
    pub const fn value(self) -> f32 {
        match self {
            Quality::Performance => 0.0,
            Quality::Balanced => 1.0,
            Quality::Cinematic => 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastAction {
    DisableRay,
}

pub struct Toast {
    pub id: u32,
    pub kind: ToastKind,
    pub message: String,
    pub action_label: Option<&'static str>,
    pub action: Option<ToastAction>,
    pub expires_at: f64,
}

/// Mean amplitude at age 30 (Hofstetter), reached at the end of the accommodation slider.
pub const MAX_ACCOMMODATION_D: f64 = 9.5;

pub struct AppState {
    /// atlas shell state (sheets, clean mode, saved moments, search).
    pub ui: crate::shell::UiState,
    /// Sharded, content-addressed block scheduler + cache accounting.
    pub blocks: crate::blocks::Scheduler,
    pub phone_sheet: u8,
    pub body: crate::body::Body,
    pub simulation: crate::simulation::Player,
    pub mri: Option<crate::eye::mri::Study>,
    pub mode: Mode,
    // Atlas
    pub selected: Option<&'static str>,
    pub hovered: Option<&'static str>,
    pub search: TextEdit,
    pub system_visible: [bool; 6],
    pub hidden: Vec<&'static str>,
    pub labels: bool,
    pub sound: bool,
    pub dissect: bool,
    pub show_guides: bool,
    pub quiz: Option<usize>,
    pub quiz_score: usize,
    pub quiz_answer: Option<&'static str>,
    pub cutaway: f32,
    pub explode: f32,
    pub camera: CameraPreset,
    pub orbit_yaw: f32,
    pub orbit_pitch: f32,
    pub drag_yaw: f32,
    pub drag_pitch: f32,
    /// Optical magnification: 1.0 = preset framing, >1 zoomed in; wheel / pinch / buttons.
    pub zoom: f32,
    /// Pan offset: 3D = mm along the camera's right / up axes; 2D = screen q-units.
    pub pan: [f32; 2],
    /// Drag pans instead of orbiting (also: Shift / Ctrl / Alt + drag).
    pub pan_mode: bool,
    /// Pan at the start of the current drag gesture.
    pub drag_pan: [f32; 2],
    /// True while the pointer is held on the 3D stage (draft-resolution orbit).
    pub pointer_drag: bool,
    /// Clock deadline (seconds) until which the stage renders an interactive draft; after this
    /// time the full-quality image is rendered again. `f64::INFINITY` = "input just happened";
    /// `poll` converts it into `clock + 0.15` (event handlers have no fresh clock).
    pub interact_until: f64,
    /// The current draft was triggered by a slider (keep the full geometry while it moves).
    pub slider_active: bool,
    pub isolate: bool,
    pub auto_rotate: bool,
    pub light: f32,
    pub accommodation: f32,
    pub flow: f32,
    pub quality: Quality,
    pub ray_tracing: bool,
    /// Rendering style for 2D and 3D (Realistic is the default).
    pub style: RenderStyle,
    /// Legacy flag (kept in sync with `style`): 3D rendering style: false = photoreal PBR, true = anatomical engraving (ink hatching on
    /// paper with red arteries / blue veins, like classic anatomy atlases).
    pub engraving: bool,
    /// 2D section style: true = atlas engraving (default), false = colour textbook plate.
    pub engraving_2d: bool,
    /// Last 3D preset, restored by the 2D / 3D switch.
    pub last_camera_3d: CameraPreset,
    /// 2D section: cutting plane and its position (mm along the plane normal, world axis).
    pub slice_plane: SlicePlane,
    pub slice_offset: f32,
    /// Cellular scale (rods/cones, mitochondria, capillaries) instead of the whole eye.
    pub micro: bool,
    /// Cellular view: index into `cells::STRESS_KEYS`, its severity / progression (0..1),
    /// O2 + ROS overlay, progression playback and selected / hovered cell type.
    pub cell_stress: usize,
    pub cell_sev: f32,
    pub cell_o2: bool,
    /// Cells 2D: H&E histology instead of the (default) cell illustration.
    pub cell_histo: bool,
    /// Cells scale: 2D (illustration / H&E) instead of the 3D diorama (independent of the eye camera).
    pub cell_2d: bool,
    /// Eye view: show the anatomy sliders (cutaway, explode, light, ...) instead of the
    /// guided progression bar.
    pub show_adjust: bool,
    /// Clock time of the last Vision Lab raster refresh (playback throttling).
    pub last_vision_refresh: f64,
    pub cell_playing: bool,
    pub circulation: crate::cells::Circulation,
    pub cell_selected: Option<i32>,
    pub cell_hovered: Option<i32>,
    /// 3D slicer: clip the 3D scene at the same plane / offset as the 2D section.
    pub slicer_3d: bool,
    /// Keep the other half (superior / temporal / anterior) instead.
    pub slicer_flip: bool,
    // Scenario
    pub scenario_id: ScenarioId,
    pub scenario_t: f64,
    pub scenario_playing: bool,
    pub aura_mode: AuraMode,
    pub aura_side: Side,
    pub scenario_eye: MonocularEye,
    pub play_mult: f32,
    // Vision lab
    pub eye: Eye,
    pub vision_scene: VisionScene,
    pub scene_fov: i32,
    /// Real seconds of playback that drive shimmer and floaters; 0 holds them still.
    pub shimmer_clock: f64,
    shimmer_still: bool,
    // Optics
    pub axial_length_mm: f64,
    // Case
    pub hypothesis_filter: Option<EvidenceTier>,
    // Differential decision tree
    pub ddx_domain: DdxDomain,
    pub ddx_eye: u8,
    pub ddx_time: u8,
    pub ddx_sign: u8,
    // Flash-pathophysiology simulation
    pub flash_mech: usize,
    pub flash_t: f32,
    pub flash_playing: bool,
    pub flash_dirty: bool,
    // Tour
    pub tour_step: Option<usize>,
    pub tour_playing: bool,
    pub tour_elapsed: f64,
    // UI
    pub left_open: bool,
    pub right_open: bool,
    pub help_open: bool,
    pub toasts: Vec<Toast>,
    pub next_toast_id: u32,
    // clock / animation
    pub clock: f64,
    pub shader_time: f32,
    pub last_clock: f64,
    pub play_accum: f64,
    // derived caches
    pub vision_dirty: bool,
    pub optics_dirty: bool,
    pub vision: crate::vision::Lab,
    pub caches: Caches,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            ui: crate::shell::UiState::new(),
            blocks: crate::blocks::Scheduler::new(),
            body: crate::body::Body::new(),
            phone_sheet: 0,
            simulation: Default::default(),
            mri: None,
            mode: Mode::Atlas,
            selected: None,
            hovered: None,
            search: TextEdit::new(""),
            system_visible: [true; 6],
            hidden: Vec::new(),
            labels: false,
            sound: true,
            dissect: false,
            show_guides: false,
            quiz: None,
            quiz_score: 0,
            quiz_answer: None,
            cutaway: 0.0,
            explode: 0.0,
            camera: CameraPreset::Home,
            orbit_yaw: 0.0,
            orbit_pitch: 0.0,
            drag_yaw: 0.0,
            drag_pitch: 0.0,
            zoom: 1.0,
            pan: [0.0, 0.0],
            pan_mode: false,
            drag_pan: [0.0, 0.0],
            pointer_drag: false,
            interact_until: 0.0,
            slider_active: false,
            isolate: false,
            auto_rotate: false,
            light: 0.68,
            accommodation: 0.0,
            flow: 0.7,
            quality: Quality::Balanced,
            ray_tracing: false,
            style: RenderStyle::Realistic,
            engraving: false,
            engraving_2d: false,
            last_camera_3d: CameraPreset::Home,
            slice_plane: SlicePlane::Axial,
            slice_offset: SlicePlane::Axial.default_offset(),
            micro: false,
            cell_stress: 0,
            cell_sev: 0.0,
            cell_o2: false,
            cell_histo: false,
            cell_2d: false,
            show_adjust: false,
            last_vision_refresh: -1.0,
            cell_playing: false,
            circulation: Default::default(),
            cell_selected: None,
            cell_hovered: None,
            slicer_3d: false,
            slicer_flip: false,
            scenario_id: ScenarioId::Healthy,
            scenario_t: 0.0,
            scenario_playing: false,
            aura_mode: AuraMode::Aura,
            aura_side: Side::Right,
            scenario_eye: MonocularEye::OD,
            play_mult: 1.0,
            eye: Eye::OD,
            vision_scene: VisionScene::Amsler,
            scene_fov: VisionScene::Amsler.default_fov(),
            shimmer_clock: 0.0,
            shimmer_still: false,
            axial_length_mm: 24.0,
            hypothesis_filter: None,
            ddx_domain: DdxDomain::BloodVascular,
            ddx_eye: 0,
            ddx_time: 0,
            ddx_sign: 0,
            flash_mech: 0,
            flash_t: 0.0,
            flash_playing: true,
            flash_dirty: true,
            tour_step: None,
            tour_playing: false,
            tour_elapsed: 0.0,
            left_open: true,
            right_open: false,
            help_open: false,
            toasts: Vec::new(),
            next_toast_id: 1,
            clock: 0.0,
            shader_time: 0.0,
            last_clock: 0.0,
            play_accum: 0.0,
            vision_dirty: true,
            optics_dirty: true,
            vision: Default::default(),
            caches: Caches::new(),
        }
    }

    /* ---------------------------- scenario helpers --------------------------- */

    pub fn scenario(&self) -> &'static oculum_vision::Scenario {
        scenario_by_id(self.scenario_id)
    }

    pub fn time_label(&self) -> String {
        format_time_label(&self.scenario().time, self.scenario_t)
    }

    pub fn mark_vision_dirty(&mut self) {
        self.vision.new_sequence();
        self.vision_dirty = true;
    }

    pub fn refresh_derived_if_needed(&mut self) {
        if self.vision_dirty && self.mode == Mode::Vision {
            self.refresh_vision_caches();
        }
        if self.optics_dirty && self.mode == Mode::Optics {
            self.refresh_optics_if_needed();
        }
        if self.mode == Mode::Flashes && self.flash_dirty {
            self.refresh_flash_caches();
        }
    }

    pub fn refresh_flash_caches(&mut self) {
        raster::render_flash_circuit(self.flash_mech, self.flash_t).write_to(&self.caches.flash_circuit);
        raster::render_flash_view(self.flash_mech, self.flash_t).write_to(&self.caches.flash_view);
        self.flash_dirty = false;
    }

    pub fn set_flash_mech(&mut self, idx: usize) {
        let idx = idx.min(oculum_core::flash_mechanisms().len().saturating_sub(1));
        if self.flash_mech != idx || self.flash_t > 0.99 {
            self.flash_mech = idx;
            self.flash_t = 0.0;
            self.flash_dirty = true;
        }
    }

    pub fn set_flash_t(&mut self, t: f32) {
        self.flash_t = t.clamp(0.0, 1.0);
        self.flash_dirty = true;
    }

    pub fn toggle_flash_play(&mut self) {
        self.flash_playing = !self.flash_playing;
    }

    pub fn set_ddx_domain(&mut self, d: DdxDomain) {
        self.ddx_domain = d;
    }

    pub fn refresh_vision_caches(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        crate::vision::refresh_native(self);
        #[cfg(target_arch = "wasm32")]
        { self.vision_dirty = true; }
    }

    pub fn refresh_optics_if_needed(&mut self) {
        if !self.optics_dirty {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        let t_perf = crate::perf::now();
        let trace = self.optics_trace();
        let ev = self.optics_eval();
        raster::render_optics_diagram(&trace, &ev).write_to(&self.caches.optics_diagram);
        raster::render_blur_preview(&self.caches.optics_snellen, &ev).write_to(&self.caches.optics_blur);
        self.optics_dirty = false;
        #[cfg(target_arch = "wasm32")]
        crate::perf::mark("optics-refresh", crate::perf::now() - t_perf);
    }

    /// The eye of the Optics Lab. The ray trace and the readouts both start from it.
    fn optics_input(&self) -> EyeInput {
        EyeInput {
            axial_length_mm: self.axial_length_mm,
            accommodation_d: f64::from(self.accommodation) * MAX_ACCOMMODATION_D,
            pupil_mm: 2.0 * f64::from(pupil_radius_for_light(self.light)),
            age: 30.0,
        }
    }

    pub fn optics_trace(&self) -> RayTraceResult {
        let input = self.optics_input();
        let eye = SchematicEye::new(input.axial_length_mm, input.accommodation_d);
        trace_fan(&TraceOptions { ray_count: 17, ..TraceOptions::new(eye, input.pupil_mm / 2.0) })
    }

    pub fn optics_eval(&self) -> OpticsEvaluation {
        evaluate_eye(&self.optics_input())
    }

    /* --------------------------------- modes -------------------------------- */

    pub fn set_mode(&mut self, mode: Mode) {
        self.phone_sheet=0;
        if self.mode == mode {
            return;
        }
        let leaving_atlas = self.mode == Mode::Atlas && mode != Mode::Atlas;
        let stop = matches!(mode, Mode::Case | Mode::Optics | Mode::Decision | Mode::Simulation);
        self.mode = mode;
        self.mri = None;
        self.quiz = None;
        self.dissect = false;
        self.right_open = mode != Mode::Atlas || self.selected.is_some();
        if mode == Mode::Simulation {
            self.exit_tour();
            self.left_open = true;
            self.simulation.enter();
        }
        if leaving_atlas {
            self.ray_tracing = false;
        }
        // Manual navigation pauses an auto-playing tour (tour steps assign `mode` directly).
        self.tour_playing = false;
        if stop {
            self.scenario_playing = false;
        }
        if mode == Mode::Vision {
            self.mark_vision_dirty();
        }
        if mode == Mode::Optics {
            self.optics_dirty = true;
        }
        if mode == Mode::Flashes {
            self.flash_dirty = true;
            self.flash_playing = true;
            self.refresh_flash_caches();
        }
        if mode == Mode::Flashes || mode == Mode::Decision {
            self.scenario_playing = false;
        }
        if mode != Mode::Atlas {
            self.cell_playing = false;
            self.pointer_drag = false;
            self.interact_until = 0.0;
            self.auto_rotate = false;
        }
        self.hovered = None;
    }

    /* --------------------------------- atlas -------------------------------- */

    pub fn select_structure(&mut self, id: Option<&'static str>) {
        if id.is_some() && self.quiz.is_none() && !self.dissect {self.phone_sheet=2;}
        // Eye structures live at the eye scale (cross-links from other tabs land here).
        if let Some(key) = id {
            if self.sound { crate::picking::tick(); }
            if let Some(i) = self.quiz {
                if self.quiz_answer.is_none() {
                    self.quiz_answer = Some(key);
                    self.quiz_score += usize::from(key == ATLAS_QUIZ[i].0);
                }
                return;
            }
            if self.dissect {
                self.toggle_structure_visibility(key);
                self.hovered = None;
                self.selected = None;
                return;
            }
            self.right_open = true;
            self.micro = false;
        } else {
            self.isolate = false;
        }
        self.selected = id;
    }

    pub fn quiz_step(&mut self, step: usize) {
        if step == 0 { self.quiz_score = 0; }
        self.quiz_answer = None;
        self.quiz = Some(step);
        self.dissect = false;
        self.isolate = false;
        self.selected = None;
        self.labels = false;
        self.slicer_3d = false;
        self.auto_rotate = false;
        self.set_explode(0.0);
        self.set_cutaway(0.0);
        self.hidden.clear();
        self.set_all_systems(true);
        if let Some((_, camera, _)) = ATLAS_QUIZ.get(step) {
            self.set_camera(*camera);
        }
    }

    pub fn select_cell(&mut self, kind: Option<i32>) {
        if kind.is_some(){self.phone_sheet=2;}
        if kind.is_some() {
            if self.sound { crate::picking::tick(); }
            self.right_open = true;
        }
        self.cell_selected = kind;
    }

    pub fn toggle_system(&mut self, idx: usize) {
        if let Some(v) = self.system_visible.get_mut(idx) {
            *v = !*v;
        }
    }

    pub fn set_all_systems(&mut self, on: bool) {
        self.system_visible = [on; 6];
    }

    pub fn toggle_structure_visibility(&mut self, id: &'static str) {
        if let Some(pos) = self.hidden.iter().position(|x| *x == id) {
            self.hidden.remove(pos);
        } else {
            self.hidden.push(id);
        }
    }

    /// Isolate only applies while a structure is selected (otherwise the viewport would be empty).
    pub fn isolate_active(&self) -> bool {
        self.isolate && self.selected.is_some()
    }

    pub fn structure_visible(&self, id: &'static str) -> bool {
        // "visual-pathway" is an umbrella entry: its parts follow it.
        let part = matches!(id, "optic-chiasm" | "optic-tract" | "lgn" | "optic-radiation");
        if self.isolate_active() {
            return self.selected == Some(id) || (part && self.selected == Some("visual-pathway"));
        }
        if part && self.hidden.contains(&"visual-pathway") {
            return false;
        }
        let st = structures().iter().find(|s| s.id == id);
        if let Some(s) = st {
            if self.system_visible[s.system as usize] == false {
                return false;
            }
        }
        !self.hidden.contains(&id)
    }

    pub fn set_camera(&mut self, preset: CameraPreset) {
        if self.camera == CameraPreset::Cutaway && preset != CameraPreset::Cutaway {
            self.cutaway = 0.0;
        }
        if preset != CameraPreset::Section {
            self.last_camera_3d = preset;
        }
        self.camera = preset;
        self.pan = [0.0, 0.0];
        // The Cutaway preset opens the globe (a closed globe would hide what it is meant to show).
        if preset == CameraPreset::Cutaway && self.cutaway < 0.1 {
            self.cutaway = 0.55;
        }
        self.orbit_yaw = 0.0;
        self.orbit_pitch = 0.0;
        self.zoom = 1.0;
        self.hovered = None;
    }

    pub fn set_slice_plane(&mut self, plane: SlicePlane) {
        self.slice_plane = plane;
        self.slice_offset = plane.default_offset();
        self.zoom = 1.0;
        if self.slicer_3d && self.camera != CameraPreset::Section {
            self.aim_at_slicer();
        }
    }

    /// 3D slicer on/off. Turning it on turns the camera toward the cut face.
    pub fn set_slicer_3d(&mut self, on: bool) {
        self.slicer_3d = on;
        if on {
            self.aim_at_slicer();
        }
    }

    /// Orbit so the cut face of the 3D slicer faces the viewer (relative to the Home preset).
    pub fn aim_at_slicer(&mut self) {
        if self.camera == CameraPreset::Section || self.camera == CameraPreset::Fundus || self.camera == CameraPreset::Pathway {
            self.camera = CameraPreset::Home;
        }
        let flip = if self.slicer_flip { -1.0 } else { 1.0 };
        // Home preset base: yaw 0.35, pitch 0.10.
        let (yaw, pitch) = match self.slice_plane {
            SlicePlane::Axial => (0.30, 0.95 * flip),
            SlicePlane::Sagittal => (1.05 * flip, 0.18),
            SlicePlane::Coronal => (if flip > 0.0 { 0.10 } else { 2.70 }, 0.25),
        };
        self.orbit_yaw = yaw;
        self.orbit_pitch = pitch;
    }

    pub fn set_slice_offset(&mut self, v: f32) {
        if v.is_finite() {
            let (lo, hi) = self.slice_plane.range();
            self.slice_offset = v.clamp(lo, hi);
        }
    }

    /// Eye / Cells scale switch.
    pub fn set_micro(&mut self, on: bool) {
        self.phone_sheet=0;
        self.quiz = None;
        if self.micro == on {
            return;
        }
        self.micro = on;
        if on {
            self.auto_rotate=false;
            self.slider_active=false;
            self.interact_until=0.;
            if self.cell_stress==0 {self.cell_playing=self.cell_2d;}
        }
        self.pan = [0.0, 0.0];
        self.orbit_yaw = 0.0;
        self.orbit_pitch = 0.0;
        self.zoom = 1.0;
        self.cell_hovered = None;
    }

    pub fn set_cell_stress(&mut self, i: usize) {
        self.cell_stress = i;
        self.cell_sev = if i == 0 { 0.0 } else { 0.6 };
    }

    /// Guided animation for a cell killer: best view (2D illustration or 3D), O2 map, then play
    /// the progression from onset to end stage with narrated stages.
    pub fn guide_cell_stress(&mut self, i: usize) {
        self.phone_sheet=0;
        self.right_open = true;
        let k = crate::cells::stress(i);
        self.cell_stress = i;
        self.cell_sev = 0.0;
        self.cell_o2 = k.guide_o2;
        self.cell_histo = false;
        self.set_dimension_2d(k.guide_2d);
        self.cell_selected=None;
        self.cell_hovered=None;
        self.cell_playing=i!=0 || self.cell_2d;
        self.orbit_yaw=0.;
        self.orbit_pitch=0.;
        self.labels=false;
    }

    pub fn toggle_cell_play(&mut self){
        if self.cell_sev>=1.{self.cell_sev=0.;}
        self.cell_playing=!self.cell_playing;
    }

    pub fn set_cell_sev(&mut self, v: f32) {
        if v.is_finite() {
            self.cell_playing=false;
            self.cell_sev = v.clamp(0.0, 1.0);
        }
    }

    /// 2D / 3D switch: toggles between the textbook cross-section and the last 3D view.
    pub fn set_dimension_2d(&mut self, two_d: bool) {
        // The Cells scale keeps its own 2D flag so the eye camera is never disturbed by it.
        if self.micro {
            self.cell_2d = two_d;
            if self.cell_stress==0 {self.cell_playing=two_d;}
            self.pan = [0.0, 0.0];
            self.zoom = 1.0;
            return;
        }
        if two_d {
            self.set_camera(CameraPreset::Section);
        } else if self.camera == CameraPreset::Section {
            let back = self.last_camera_3d;
            self.set_camera(back);
        }
    }

    /// Note camera input: the stage renders a fast draft until input has been still briefly.
    pub fn mark_interaction(&mut self) {
        self.interact_until = f64::INFINITY;
    }

    /// Note slider input: like `mark_interaction`, but the draft keeps all geometry (lite render).
    pub fn mark_slider(&mut self) {
        self.interact_until = f64::INFINITY;
        self.slider_active = true;
    }

    /// Draft kind for the 3D stage: 0 full, 1 lite (all geometry, cheaper sampling),
    /// 2 hull (analytic outline only — fastest, used for pure camera motion on the intact globe).
    pub fn draft_kind(&self) -> u8 {
        let moving = self.pointer_drag || self.auto_rotate || self.interact_until > 0.0;
        if !moving {
            return 0;
        }
        let modified = self.slider_active
            || self.cutaway > 0.001
            || self.explode > 0.01
            || self.slicer_3d
            || self.isolate_active()
            || self.style != RenderStyle::Realistic
            || self.system_visible.iter().any(|v| !*v)
            || !self.hidden.is_empty();
        if modified { 1 } else { 2 }
    }

    /// Multiply the current magnification, clamped to a useful macro-to-context range.
    pub fn zoom_by(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            let max = if self.micro { 4.0 } else { 2.6 };
            self.zoom = (self.zoom * factor).clamp(0.45, max);
        }
    }

    pub fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        self.pan = [0.0, 0.0];
    }

    pub fn set_zoom(&mut self, zoom: f32) {
        if zoom.is_finite() {
            self.zoom = zoom.clamp(0.45, 2.6);
        }
    }

    pub fn toggle_left_panel(&mut self) {
        self.phone_sheet=0;
        self.left_open = !self.left_open;
    }

    pub fn toggle_right_panel(&mut self) {
        self.phone_sheet=0;
        self.right_open = !self.right_open;
    }

    pub fn set_aura_side(&mut self, side: Side) {
        if self.aura_side != side {
            self.aura_side = side;
            self.mark_vision_dirty();
        }
    }

    pub fn set_cutaway(&mut self, v: f32) {
        if v.is_finite() {
            self.cutaway = v.clamp(0.0, 1.0);
        }
    }

    pub fn set_explode(&mut self, v: f32) {
        if v.is_finite() {
            self.explode = v.clamp(0.0, 1.0);
        }
    }

    pub fn set_light(&mut self, v: f32) {
        if !v.is_finite() {
            return;
        }
        let v = v.clamp(0.0, 1.0);
        if (v - self.light).abs() > 1e-6 {
            self.light = v;
            // Optics diagram + blur preview depend on pupil radius, so invalidate their caches.
            self.optics_dirty = true;
        }
    }

    pub fn set_accommodation(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        if (v - self.accommodation).abs() > 1e-6 {
            self.accommodation = v;
            self.optics_dirty = true;
        }
    }

    pub fn set_flow(&mut self, v: f32) {
        if v.is_finite() {
            self.flow = v.clamp(0.0, 1.0);
        }
    }

    pub fn set_axial_length(&mut self, mm: f64) {
        let v = mm.clamp(21.0, 27.0);
        if (v - self.axial_length_mm).abs() > 1e-9 {
            self.axial_length_mm = v;
            self.optics_dirty = true;
        }
    }

    pub fn apply_optics_preset(&mut self, preset: &str) {
        let mm = match preset {
            "myope" => 25.3,
            "hyperope" => 22.6,
            _ => 24.0,
        };
        self.axial_length_mm = mm;
        self.accommodation = 0.0;
        self.optics_dirty = true;
    }

    pub fn toggle_labels(&mut self) {
        self.labels = !self.labels;
    }

    /// Labels of whatever is on screen: the body atlas has its own overlay, every other
    /// view (eye, classic body workspace) uses `labels`. One switch for menu, help and G.
    pub fn view_labels(&self) -> bool {
        if self.body.active && self.body.overview { self.ui.atlas_labels } else { self.labels }
    }

    pub fn toggle_view_labels(&mut self) {
        if self.body.active && self.body.overview {
            self.ui.atlas_labels = !self.ui.atlas_labels;
            self.ui.annotation_page=0;
        } else {
            self.labels = !self.labels;
        }
    }

    pub fn set_quality(&mut self, q: Quality) {
        self.quality = q;
    }

    pub fn push_toast(&mut self, kind: ToastKind, message: impl Into<String>, action_label: Option<&'static str>, action: Option<ToastAction>) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(Toast {
            id,
            kind,
            message: message.into(),
            action_label,
            action,
            // Counted from the first poll that sees it: the clock stands still while idle.
            expires_at: f64::INFINITY,
        });
    }

    pub fn dismiss_toast(&mut self, id: u32) {
        self.toasts.retain(|t| t.id != id);
    }

    pub fn run_toast_action(&mut self, id: u32) {
        let action = self.toasts.iter().find(|t| t.id == id).and_then(|t| t.action);
        self.dismiss_toast(id);
        if action == Some(ToastAction::DisableRay) {
            self.set_ray_tracing(false);
        }
    }

    pub fn set_ray_tracing(&mut self, on: bool) {
        if self.ray_tracing == on {
            return;
        }
        self.ray_tracing = on;
        if on {
            if self.mode != Mode::Atlas {
                self.set_mode(Mode::Atlas);
            }
            self.auto_rotate = false;
            self.scenario_playing = false;
            self.tour_playing = false;
            self.push_toast(
                ToastKind::Info,
                "Ray-traced mode: heavier real-time reflection + soft-shadow SDF integration. Labels, cutaway and explode still work. Turn it off any time with R if it is slow.",
                Some("Turn ray tracing off"),
                Some(ToastAction::DisableRay),
            );
        }
    }

    /* ------------------------------- scenarios ------------------------------ */

    pub fn set_scenario(&mut self, id: ScenarioId) {
        self.phone_sheet=0;
        self.quiz = None;
        self.right_open = true;
        self.dissect = false;
        let sc = scenario_by_id(id);
        self.scenario_id = id;
        self.scenario_t = sc.time.default_t;
        self.aura_mode = AuraMode::Aura;
        self.scenario_eye = match sc.active_eye_default {
            Eye::OS => MonocularEye::OS,
            _ => MonocularEye::OD,
        };
        self.eye = sc.active_eye_default;
        self.scenario_playing = false;
        self.play_accum = 0.0;
        self.selected = None;
        if self.mode == Mode::Atlas {
            // Guided: jump to the view where this pathophysiology is visible and start playing.
            self.micro = false;
            let cam = match id {
                ScenarioId::MigraineAura => CameraPreset::Pathway,
                ScenarioId::Healthy => CameraPreset::Home,
                _ => CameraPreset::Fundus,
            };
            self.set_camera(cam);
            if sc.time.play_speed > 0.0 {
                self.scenario_t = sc.time.min;
                self.scenario_playing = true;
            }
        }
        self.mark_vision_dirty();
    }

    pub fn set_scenario_t(&mut self, t: f64) {
        let sc = self.scenario();
        self.scenario_t = t.clamp(sc.time.min, sc.time.max);
        self.mark_vision_dirty();
    }

    pub fn set_aura_mode(&mut self, mode: AuraMode) {
        self.aura_mode = mode;
        self.scenario_playing = false;
        self.mark_vision_dirty();
    }

    pub fn set_scenario_eye(&mut self, eye: MonocularEye) {
        self.scenario_eye = eye;
        self.eye = match eye {
            MonocularEye::OD => Eye::OD,
            MonocularEye::OS => Eye::OS,
        };
        self.mark_vision_dirty();
    }

    pub fn toggle_play(&mut self) {
        let sc = self.scenario();
        if sc.time.play_speed <= 0.0 {
            self.push_toast(ToastKind::Info, "This scenario is static — there is no episode clock to play.", None, None);
            return;
        }
        if matches!(self.mode, Mode::Case | Mode::Optics) {
            self.push_toast(ToastKind::Info, "Episode playback lives in Atlas and Vision Lab.", None, None);
            return;
        }
        self.scenario_playing = !self.scenario_playing;
        self.play_accum = 0.0;
        if self.scenario_playing && self.scenario_t >= sc.time.max {
            self.scenario_t = sc.time.min;
            self.mark_vision_dirty();
        }
    }

    pub fn advance_playback(&mut self, dt: f64) {
        if !self.scenario_playing {
            return;
        }
        if !matches!(self.mode, Mode::Atlas | Mode::Vision) {
            return;
        }
        let sc = self.scenario();
        if sc.time.play_speed <= 0.0 {
            self.scenario_playing = false;
            return;
        }
        let span = sc.time.max - sc.time.min;
        let mut next = self.scenario_t + sc.time.play_speed * f64::from(self.play_mult) * dt;
        if next > sc.time.max && span > 0.0 {
            next = sc.time.min + (next - sc.time.min) % span;
            self.vision.new_sequence();
        }
        self.scenario_t = next.clamp(sc.time.min, sc.time.max);
        if !self.shimmer_still() {
            self.shimmer_clock += dt;
        }
        self.vision_dirty = true;
    }

    /* ------------------------------ vision lab ------------------------------ */

    pub fn set_eye(&mut self, eye: Eye) {
        self.eye = eye;
        self.mark_vision_dirty();
    }

    pub fn set_vision_scene(&mut self, scene: VisionScene) {
        self.vision_scene = scene;
        self.scene_fov = scene.default_fov();
        self.mark_vision_dirty();
    }

    /// Shimmer stands still when the reader chose so or the system asks for less motion.
    pub fn shimmer_still(&self) -> bool {
        self.shimmer_still || crate::body::calm()
    }

    pub fn set_shimmer_still(&mut self, still: bool) {
        self.shimmer_still = still;
        if still {
            self.shimmer_clock = 0.0;
        }
        self.mark_vision_dirty();
    }

    pub fn set_scene_fov(&mut self, fov: i32) {
        self.scene_fov = match fov {
            15 | 30 | 60 | 90 => fov,
            _ => 60,
        };
        self.mark_vision_dirty();
    }

    /* -------------------------------- case ---------------------------------- */

    pub fn set_hypothesis_filter(&mut self, f: Option<EvidenceTier>) {
        self.hypothesis_filter = f;
    }

    /* -------------------------------- tour ---------------------------------- */

    pub fn apply_tour_step(&mut self, index: usize, keep_playing: bool) {
        let Some(step) = tour_steps().get(index) else { return };
        let sc = scenario_by_id(step.scenario_id);
        let scenario_t = step.scenario_t.unwrap_or(sc.time.default_t);
        let aura_mode = step.aura_mode.unwrap_or(AuraMode::Aura);
        let scenario_eye = step.scenario_eye.unwrap_or(match sc.active_eye_default {
            Eye::OS => MonocularEye::OS,
            _ => MonocularEye::OD,
        });
        // Tour steps are eye-scale views: leave the Cells scale and stop other animations.
        self.micro = false;
        self.cell_playing = false;
        self.auto_rotate = false;
        self.pointer_drag = false;
        self.interact_until = 0.0;
        self.mode = step.mode;
        self.scenario_id = step.scenario_id;
        self.scenario_t = scenario_t;
        self.scenario_playing = false;
        self.aura_mode = aura_mode;
        self.scenario_eye = scenario_eye;
        self.eye = step.eye.unwrap_or(sc.active_eye_default);
        if let Some(vs) = step.vision_scene {
            self.vision_scene = vs;
        }
        if let Some(fov) = step.scene_fov {
            self.scene_fov = fov;
        }
        if let Some(cp) = step.camera_preset {
            self.set_camera(cp);
        }
        if let Some(c) = step.cutaway {
            self.cutaway = c;
        }
        if let Some(e) = step.explode {
            self.explode = e;
        }
        if let Some(l) = step.light {
            self.light = l;
        }
        if let Some(a) = step.accommodation {
            self.accommodation = a;
            self.optics_dirty = true;
        } else {
            self.optics_dirty = true;
        }
        if let Some(mm) = step.axial_length_mm {
            self.axial_length_mm = mm;
            self.optics_dirty = true;
        }
        self.selected = None;
        self.hovered = None;
        if step.mode != Mode::Atlas {
            self.ray_tracing = false;
        }
        self.tour_step = Some(index);
        self.tour_playing = keep_playing;
        self.tour_elapsed = 0.0;
        self.help_open = false;
        self.mark_vision_dirty();
        #[cfg(not(target_arch = "wasm32"))]
        if step.mode == Mode::Vision {
            self.refresh_vision_caches();
        }
        if step.mode == Mode::Optics {
            self.refresh_optics_if_needed();
        }
    }

    pub fn start_tour(&mut self) {
        let start = self.tour_step.unwrap_or(0);
        self.apply_tour_step(start, true);
    }

    pub fn next_tour(&mut self, keep_playing: bool) {
        let cur = self.tour_step.unwrap_or(0);
        let next = (cur + 1).min(tour_steps().len().saturating_sub(1));
        self.apply_tour_step(next, keep_playing);
    }

    pub fn prev_tour(&mut self) {
        let cur = self.tour_step.unwrap_or(0);
        let prev = cur.saturating_sub(1);
        let playing = self.tour_playing;
        self.apply_tour_step(prev, playing);
    }

    pub fn toggle_tour_playing(&mut self) {
        if self.tour_step.is_none() {
            self.apply_tour_step(0, true);
            return;
        }
        self.tour_playing = !self.tour_playing;
        self.tour_elapsed = 0.0;
    }

    pub fn exit_tour(&mut self) {
        self.tour_step = None;
        self.tour_playing = false;
    }

    pub fn help_toggle(&mut self) {
        self.help_open = !self.help_open;
    }
}

pub fn pupil_radius_for_light(light: f32) -> f32 {
    let t = light.clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    4.0 + (1.25 - 4.0) * s
}

pub fn evidence_color(tier: ScenarioTier) -> rune::Color {
    match tier {
        ScenarioTier::Reference => crate::theme::ACCENT,
        ScenarioTier::Case => crate::theme::GOLD,
        ScenarioTier::Plausible => crate::theme::BLUE,
        ScenarioTier::Speculative => crate::theme::PURPLE,
        ScenarioTier::Comparator => crate::theme::MUTED,
    }
}

pub fn tier_color(tier: EvidenceTier) -> rune::Color {
    match tier {
        EvidenceTier::Case => crate::theme::GOLD,
        EvidenceTier::Plausible => crate::theme::BLUE,
        EvidenceTier::Speculative => crate::theme::PURPLE,
        EvidenceTier::Comparator => crate::theme::MUTED,
    }
}

pub fn visible_structures(search: &str) -> Vec<&'static AnatomyStructure> {
    let q = search.trim().to_lowercase();
    structures()
        .iter()
        .filter(|s| {
            if q.is_empty() {
                return true;
            }
            s.name.to_lowercase().contains(&q)
                || s.id.contains(&q)
                || s.system.id().contains(&q)
                || s.tags.iter().any(|t| t.to_lowercase().contains(&q))
                || s.clinical.to_lowercase().contains(&q)
                || s.description.to_lowercase().contains(&q)
        })
        .collect()
}

pub const ATLAS_QUIZ: &[(&str, CameraPreset, &str)] = &[
    ("iris", CameraPreset::Anterior, "Which coloured diaphragm controls how much light enters the eye?"),
    ("sclera", CameraPreset::Home, "Find the fibrous coat where the rectus muscles insert."),
    ("fovea", CameraPreset::Fundus, "Find the centre of highest visual acuity."),
    ("optic-disc", CameraPreset::Fundus, "Find the retinal landmark responsible for the physiological blind spot."),
    ("lacrimal-gland", CameraPreset::Orbit, "Which gland supplies most of the aqueous tear film?"),
    ("optic-chiasm", CameraPreset::Pathway, "Where do nasal retinal fibres cross?"),
    ("lgn", CameraPreset::Pathway, "Find the thalamic relay between the optic tract and radiations."),
    ("v1", CameraPreset::Pathway, "Where does the primary cortical visual map lie?"),
];
