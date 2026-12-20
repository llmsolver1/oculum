//! Data model for the visual-field engine, scenario catalog, overlays and metrics.

use std::fmt;

use oculum_content::{catalogue, tr};
use crate::pack::TierDef;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MonocularEye {
    OD,
    OS,
}

impl MonocularEye {
    pub const fn as_str(self) -> &'static str {
        match self {
            MonocularEye::OD => "OD",
            MonocularEye::OS => "OS",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            MonocularEye::OD => "Right · OD",
            MonocularEye::OS => "Left · OS",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Eye {
    OD,
    OS,
    OU,
}

impl Eye {
    pub const ALL: [Eye; 3] = [Eye::OD, Eye::OS, Eye::OU];

    pub const fn as_str(self) -> &'static str {
        match self {
            Eye::OD => "OD",
            Eye::OS => "OS",
            Eye::OU => "OU",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Eye::OD => "Right · OD",
            Eye::OS => "Left · OS",
            Eye::OU => "Both eyes",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "OD" => Some(Eye::OD),
            "OS" => Some(Eye::OS),
            "OU" => Some(Eye::OU),
            _ => None,
        }
    }
}

impl fmt::Display for Eye {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LesionKind {
    Dead,
    Ischemic,
    Atrophic,
    Inflammatory,
    Exudative,
    Pressure,
}

/// Focal/ellipse scotoma in visual-field degrees (x right, y up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scotoma {
    pub id: &'static str,
    pub center: Vec2,
    pub rx: f64,
    pub ry: f64,
    pub rotation_deg: f64,
    pub depth: f64,
    pub feather: f64,
    pub kind: Option<LesionKind>,
    pub label: Option<&'static str>,
    pub appear_year: Option<f64>,
    pub grow_year: Option<f64>,
    pub grow_to: Option<f64>,
    pub shimmer: Option<f64>,
    pub shimmer_width_deg: Option<f64>,
}

impl Scotoma {
    /// Plain static scotoma (no year gating, no shimmer, no rotation).
    pub const fn simple(id: &'static str, x: f64, y: f64, rx: f64, ry: f64, depth: f64, feather: f64) -> Self {
        Self {
            id,
            center: Vec2::new(x, y),
            rx,
            ry,
            rotation_deg: 0.0,
            depth,
            feather,
            kind: None,
            label: None,
            appear_year: None,
            grow_year: None,
            grow_to: None,
            shimmer: None,
            shimmer_width_deg: None,
        }
    }
}

/// Wedge sector in visual-field degrees; angles use math convention (0 = +x right, 90 = up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectorDefect {
    pub id: &'static str,
    pub apex: Vec2,
    pub start_deg: f64,
    pub end_deg: f64,
    pub radius: f64,
    pub depth: f64,
    pub feather: f64,
    pub kind: Option<LesionKind>,
    pub label: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const fn as_str(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "left" => Some(Side::Left),
            "right" => Some(Side::Right),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HemifieldDefect {
    pub id: &'static str,
    pub side: Side,
    pub depth: f64,
    pub feather: f64,
    pub macular_sparing_deg: Option<f64>,
    pub label: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingDefect {
    pub id: &'static str,
    pub center: Vec2,
    pub inner_radius: f64,
    pub outer_radius: f64,
    pub depth: f64,
    pub feather: f64,
    pub kind: Option<LesionKind>,
    pub label: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VasospasmDynamics {
    pub center: Vec2,
    pub rx: f64,
    pub ry: f64,
    pub duration_sec: f64,
    /// Positive shimmer rim amplitude at peak.
    pub shimmer: f64,
    /// Camera-flash burst amplitude near onset.
    pub flash: f64,
    pub leaves_permanent: bool,
    pub residual_radius_deg: Option<f64>,
    pub residual_depth: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuraMode {
    Aura,
    Tia,
}

impl AuraMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            AuraMode::Aura => "aura",
            AuraMode::Tia => "tia",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "aura" => Some(AuraMode::Aura),
            "tia" => Some(AuraMode::Tia),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuraDynamics {
    pub mode: AuraMode,
    pub side: Side,
    pub start_radius_deg: f64,
    /// Speed of the spreading-depolarisation front across V1 in mm/min (typical ~3, range 2–6).
    /// The field radius follows cortical magnification — see `field::aura_border_radius_deg`.
    pub cortical_speed_mm_per_min: f64,
    pub max_radius_deg: f64,
    pub border_width_deg: f64,
    pub duration_min: Option<f64>,
    pub macular_sparing_deg: Option<f64>,
}

/// One eye's visual-field model for a scenario at a point in time.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldModel {
    pub id: &'static str,
    pub eye: MonocularEye,
    pub year: f64,
    pub scotomas: Vec<Scotoma>,
    pub sectors: Vec<SectorDefect>,
    pub hemifields: Vec<HemifieldDefect>,
    pub rings: Vec<RingDefect>,
    /// Diffuse vitreous/optical haze 0..1.
    pub haze: f64,
    pub include_blind_spot: bool,
    pub vasospasm: Option<VasospasmDynamics>,
    pub aura: Option<AuraDynamics>,
    /// Global metamorphopsia amount 0..1 (grid wobble).
    pub distortion: f64,
    /// Optional global vitreous floaters (count seeded); 0..1.
    pub floaters: f64,
}

impl FieldModel {
    /// Empty model with only the physiological blind spot enabled.
    pub fn empty(id: &'static str, eye: MonocularEye, year: f64) -> Self {
        Self {
            id,
            eye,
            year,
            scotomas: Vec::new(),
            sectors: Vec::new(),
            hemifields: Vec::new(),
            rings: Vec::new(),
            haze: 0.0,
            include_blind_spot: true,
            vasospasm: None,
            aura: None,
            distortion: 0.0,
            floaters: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldSample {
    pub transmission: f64,
    pub glow: f64,
    pub distortion: f64,
    pub in_field: bool,
}

/// Sampled field grid (row 0 = superior field).
#[derive(Clone, Debug, PartialEq)]
pub struct FieldGrid {
    pub width: usize,
    pub height: usize,
    pub x_max: f64,
    pub y_max: f64,
    pub transmission: Vec<f32>,
    pub glow: Vec<f32>,
    pub in_field: Vec<u8>,
    pub distortion: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldMetrics {
    pub central30_loss_pct: f64,
    pub full_field_loss_pct: f64,
    pub lesion_count: usize,
    pub affected_area_deg2: f64,
    pub mean_glow: f64,
    pub peak_glow: f64,
}

pub const FIELD_BOUNDS: (f64, f64) = (100.0, 90.0);
pub const RETINAL_FIELD_DEG_PER_MM: f64 = (180.0 / std::f64::consts::PI) / 17.0;

// ---------------------------------------------------------------------------
// Scenario catalog types
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScenarioId {
    Healthy,
    Baseline,
    Vasospasm,
    MigraineAura,
    Susac,
    Vzv,
    Immune,
    Mitochondrial,
    Infectious,
}

impl ScenarioId {
    pub const ALL: [ScenarioId; 9] = [
        ScenarioId::Healthy,
        ScenarioId::Baseline,
        ScenarioId::Vasospasm,
        ScenarioId::MigraineAura,
        ScenarioId::Susac,
        ScenarioId::Vzv,
        ScenarioId::Immune,
        ScenarioId::Mitochondrial,
        ScenarioId::Infectious,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            ScenarioId::Healthy => "healthy",
            ScenarioId::Baseline => "baseline",
            ScenarioId::Vasospasm => "vasospasm",
            ScenarioId::MigraineAura => "migraine-aura",
            ScenarioId::Susac => "susac",
            ScenarioId::Vzv => "vzv",
            ScenarioId::Immune => "immune",
            ScenarioId::Mitochondrial => "mitochondrial",
            ScenarioId::Infectious => "infectious",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        ScenarioId::ALL.into_iter().find(|id| id.as_str() == s)
    }
}

impl fmt::Display for ScenarioId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScenarioTier {
    Reference,
    Case,
    Plausible,
    Speculative,
    Comparator,
}

impl ScenarioTier {
    pub const ALL: [ScenarioTier; 5] = [
        ScenarioTier::Reference,
        ScenarioTier::Case,
        ScenarioTier::Plausible,
        ScenarioTier::Speculative,
        ScenarioTier::Comparator,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            ScenarioTier::Reference => "reference",
            ScenarioTier::Case => "case",
            ScenarioTier::Plausible => "plausible",
            ScenarioTier::Speculative => "speculative",
            ScenarioTier::Comparator => "comparator",
        }
    }

    /// Label displayed in badges (`case-reported` for case evidence).
    pub fn label(self) -> &'static str {
        catalogue::<TierDef>().get(self.as_str()).map_or(self.as_str(), |d| tr(&d.label))
    }

    pub fn color(self) -> &'static str {
        catalogue::<TierDef>().get(self.as_str()).map_or("#888888", |d| d.color.as_str())
    }

    pub fn title(self) -> &'static str {
        catalogue::<TierDef>().get(self.as_str()).map_or(self.as_str(), |d| tr(&d.title))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeKind {
    Static,
    Year,
    Episode,
    Day,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeModel {
    pub kind: TimeKind,
    /// Years for `year`, seconds for `episode`/`day`, 0..1 for `static`.
    pub min: f64,
    pub max: f64,
    pub default_t: f64,
    pub unit: &'static str,
    /// Model units advanced per real second while playing.
    pub play_speed: f64,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VesselId {
    SuperiorTemporal,
    InferiorTemporal,
    SuperiorNasal,
    InferiorNasal,
    CentralRetinal,
    Choroidal,
}

impl VesselId {
    pub const fn as_str(self) -> &'static str {
        match self {
            VesselId::SuperiorTemporal => "superior-temporal",
            VesselId::InferiorTemporal => "inferior-temporal",
            VesselId::SuperiorNasal => "superior-nasal",
            VesselId::InferiorNasal => "inferior-nasal",
            VesselId::CentralRetinal => "central-retinal",
            VesselId::Choroidal => "choroidal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleSpecies {
    Virus,
    Immune,
    Bacteria,
    Energy,
}

impl ParticleSpecies {
    pub const fn as_str(self) -> &'static str {
        match self {
            ParticleSpecies::Virus => "virus",
            ParticleSpecies::Immune => "immune",
            ParticleSpecies::Bacteria => "bacteria",
            ParticleSpecies::Energy => "energy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleRegion {
    Vitreous,
    Retina,
    Vessel,
    Cortex,
}

impl ParticleRegion {
    pub const fn as_str(self) -> &'static str {
        match self {
            ParticleRegion::Vitreous => "vitreous",
            ParticleRegion::Retina => "retina",
            ParticleRegion::Vessel => "vessel",
            ParticleRegion::Cortex => "cortex",
        }
    }
}

/// Retinal / mechanism overlay requested by a scenario frame for the 3D atlas.
#[derive(Clone, Debug, PartialEq)]
pub enum OverlaySpec {
    RetinalPat {
        eye: MonocularEye,
        x: f64,
        y: f64,
        rx_deg: f64,
        ry_deg: f64,
        color: &'static str,
        intensity: f64,
        pulse: bool,
    },
    VesselSpasm {
        eye: MonocularEye,
        vessel: VesselId,
        intensity: f64,
    },
    VesselOcclusion {
        eye: MonocularEye,
        vessel: VesselId,
        intensity: f64,
    },
    Particles {
        species: ParticleSpecies,
        region: ParticleRegion,
        count: u16,
        color: &'static str,
        intensity: f64,
    },
    CorticalWave {
        side: Side,
        radius: f64,
        intensity: f64,
        mode: AuraMode,
    },
    Haze {
        density: f64,
    },
    Shimmer {
        eye: MonocularEye,
        x: f64,
        y: f64,
        rx_deg: f64,
        ry_deg: f64,
        color: &'static str,
        intensity: f64,
    },
}

impl OverlaySpec {
    pub const fn kind_str(&self) -> &'static str {
        match self {
            OverlaySpec::RetinalPat { .. } => "retinal-pat",
            OverlaySpec::VesselSpasm { .. } => "vessel-spasm",
            OverlaySpec::VesselOcclusion { .. } => "vessel-occlusion",
            OverlaySpec::Particles { .. } => "particles",
            OverlaySpec::CorticalWave { .. } => "cortical-wave",
            OverlaySpec::Haze { .. } => "haze",
            OverlaySpec::Shimmer { .. } => "shimmer",
        }
    }
}
