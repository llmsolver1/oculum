//! The `atlas` content pack (`apps/web/packs/atlas`): what the whole-body atlas names, lists and
//! explains. Code keeps what it branches on (layer numbers, mesh packs, camera presets, diagram
//! and ladder indices); everything a reader sees, and every list an author would extend, is
//! here as typed sections of the pack:
//!
//! | section | item | replaces |
//! |---|---|---|
//! | `atlas_layers` | [`LayerDef`] | `LAYERS`, `atlas_layer_system`, the details panel's MRI/attachment rows |
//! | `atlas_regions` | [`RegionDef`] | `REGIONS` |
//! | `atlas_systems` | [`SystemDef`] | `ATLAS_SYSTEMS`, `entries_for`, `system_icon`, `system_color` |
//! | `atlas_labels` | [`LabelDef`] | the home labels |
//! | `atlas_notes` | [`NoteDef`] | `study_note`, the femur's clinical notes and landmarks |
//! | `atlas_summaries` | [`SummaryDef`] | `organ_summary` |
//! | `atlas_titles` | [`TitleDef`] | `atlas_major_title` |
//! | `atlas_explore` | [`ExploreDef`] | `explore_target` |
//! | `atlas_organ_rails` | [`OrganRailDef`] | `heart_rail` |
//! | `atlas_cut_rails` | [`CutRailDef`] | `section_rail` |
//! | `atlas_rail_text` | [`RailTextDef`] | rail headings |
//! | `atlas_classic_systems` | [`ClassicSystemDef`] | `SYSTEMS`, `load_system` framings, `systems.rs` menus |
//! | `atlas_term_sets` | [`TermSetDef`] | the shared term lists of `systems.rs` |
//! | `atlas_classic_scenes` | [`SceneGroupDef`] | the classic Scenes panel |
//! | `atlas_groups` | [`GroupDef`] | name selectors for picks on the overview |
//! | `atlas_captions` | [`CaptionDef`] | captions, hints and headings |
//! | `atlas_credits` | [`CreditDef`] | attribution paragraphs and links |
//! | `atlas_orbit` | [`OrbitDef`] | orbit titles and camera bookmarks |
//!
//! Layers are referred to by key (`"cardiac"`) and resolved to their catalogue number once per
//! registry version. Nothing here panics on bad content: a missing item falls back to its key
//! or an empty list, and the tests in this module report it.

use std::collections::HashMap;
use std::ops::Deref;

use oculum_content::{Content, Registry, Text, catalogue, derive};
use serde::{Deserialize, Serialize};

use crate::state::CameraPreset;

/* --------------------------------- schema --------------------------------- */

macro_rules! content {
    ($ty:ty, $section:literal) => {
        impl Content for $ty {
            const SECTION: &'static str = $section;
            fn key(&self) -> &str {
                &self.key
            }
        }
    };
}

fn is_false(b: &bool) -> bool {
    !*b
}
fn is_zero(n: &i32) -> bool {
    *n == 0
}

/// A body layer: one switchable mesh layer of the catalogue (`Part::layer`), or a kind of
/// detail mesh the details panel describes like one (no `layer`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct LayerDef {
    pub key: String,
    /// Catalogue layer number; code branches on it (5 is the heart, 14 the skin shell, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<usize>,
    pub title: Text,
    /// Shorter title for the classic scene bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<Text>,
    /// `#rrggbb`. The body shader recognises some tissues by this colour: change with care.
    pub color: String,
    pub description: Text,
    /// The system this layer reads as on reading cards and in search ("Cardiovascular").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<Text>,
}
content!(LayerDef, "atlas_layers");

/// A camera framing of the classic layout's Region chips.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct RegionDef {
    pub key: String,
    pub title: Text,
    /// Pivot height and half-height of the view, in metres.
    pub y: f32,
    pub half: f32,
}
content!(RegionDef, "atlas_regions");

/// The reference body. Code branches on it (which reproductive layer is drawn).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Variant {
    Male,
    Female,
}

impl Variant {
    pub fn index(self) -> u8 {
        self as u8
    }
}

/// The primary surface is skin. Its detail meshes are bony attachment patches,
/// selectable independently without changing which meshes the overview draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PartSource {
    #[default]
    Primary,
    Detail,
}

impl PartSource {
    fn is_primary(&self) -> bool {
        *self == Self::Primary
    }

    pub fn accepts(self, part: &super::Part) -> bool {
        match self {
            Self::Primary => part.primary(),
            Self::Detail => part.detailed(),
        }
    }
}

/// Parts by name terms: on one of `layers`, with every `require` term, at least one
/// `any` term (if given), no `exclude` term, and a centre height within `y` (metres).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct PartQuery {
    #[serde(default, skip_serializing_if = "PartSource::is_primary")]
    pub source: PartSource,
    pub layers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub require: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub any: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<[f32; 2]>,
}

impl PartQuery {
    /// Height range (default: the whole body).
    pub fn y_range(&self) -> (f32, f32) {
        self.y.map_or((0.0, 3.0), |[lo, hi]| (lo, hi))
    }
}

/// A structure a system's rail lists.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct EntryDef {
    pub title: Text,
    /// Only on this reference body (default: both).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<Variant>,
    #[serde(flatten)]
    pub parts: PartQuery,
}

/// A body system of the atlas rail.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SystemDef {
    pub key: String,
    pub title: Text,
    /// Layer keys it shows.
    pub layers: Vec<String>,
    pub description: Text,
    /// `#rrggbb` of its icon.
    pub color: String,
    /// Icon name (see `atlas::organ_icon`).
    pub icon: String,
    /// Omit the supplemental individual meshes even for a short rail.
    #[serde(default, skip_serializing_if = "is_false")]
    pub curated_only: bool,
    #[serde(default)]
    pub entries: Vec<EntryDef>,
}
content!(SystemDef, "atlas_systems");

/// A label on the whole-body home view.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct LabelDef {
    pub key: String,
    pub title: Text,
    /// Pill on the left of the body (desktop).
    #[serde(default, skip_serializing_if = "is_false")]
    pub left: bool,
    #[serde(flatten)]
    pub parts: PartQuery,
}
content!(LabelDef, "atlas_labels");

/// A titled note in a disclosure.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct NoteSectionDef {
    pub title: Text,
    pub text: Text,
}

/// A named landmark on a bone's reference mesh, in its millimetre frame (x for the left side).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct LandmarkDef {
    pub name: Text,
    pub at_mm: [f32; 3],
    /// On the medial side.
    #[serde(default, skip_serializing_if = "is_false")]
    pub medial: bool,
}

/// Applied anatomy for a structure, matched on its part names.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct NoteDef {
    pub key: String,
    /// Part names it applies to, lower case, without a leading "left " or "right ".
    pub names: Vec<String>,
    pub text: Text,
    /// Clinical notes shown in place of the applied-anatomy note (details panel).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clinical: Vec<NoteSectionDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub landmarks: Vec<LandmarkDef>,
}
content!(NoteDef, "atlas_notes");

/// One rule of the reading card's summary: the first rule whose `equals` matches the lower-case
/// title, or one of whose `contains` terms it contains, gives the text (or that system's
/// description).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SummaryDef {
    pub key: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equals: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contains: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Text>,
    /// Key of the [`SystemDef`] whose description to use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
}
content!(SummaryDef, "atlas_summaries");

/// One rule of an organ-level title for a part picked on the whole body: the first rule for
/// the part's layer with no terms, or with a term its lower-case name contains.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct TitleDef {
    pub key: String,
    pub layers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contains: Vec<String>,
    pub title: Text,
}
content!(TitleDef, "atlas_titles");

/// Where a reading card's explore link leads (see `atlas::Explore`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ExploreTo {
    /// A teaching diagram group (`micro` index).
    Diagram(usize),
    /// An explore ladder (`zoom::CHAINS` index).
    Ladder(usize),
    Eye,
    Next,
}

/// One rule of the reading card's explore link, tried in order: it applies on its `layers` (any
/// if empty) when a word of the title or part name is one of `words` or starts with one of
/// `stems` (always, if both are empty) and the open structure has `min_members` parts.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ExploreDef {
    pub key: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stems: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_members: Option<usize>,
    pub to: ExploreTo,
    /// Link text (a ladder defaults to its first level's title).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<Text>,
}
content!(ExploreDef, "atlas_explore");

/// What a rail row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RailTo {
    /// Opens explore ladder `[chain, level]`.
    Ladder([usize; 2]),
    /// Opens diagram `[group, page]`.
    Diagram([usize; 2]),
    /// Selects its parts under its `title` and lights them.
    Select,
    /// Lights its parts.
    Light,
    /// Persistent mesh selection and camera, resolved by the row's stable key.
    Station,
    /// Goes to the ladder level titled like the row, unless it is showing; else lights.
    Level,
}

/// A rail row. Its parts are the open structure's parts named by `terms`; a row with terms
/// lights them while the pointer is over it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct RailItemDef {
    pub key: String,
    pub label: Text,
    /// Structure title when selected (default: the label).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Text>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<String>,
    pub to: RailTo,
}

/// The rail of an open organ: structures that are mostly on `layer` get it in place of the
/// generic parts list.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct OrganRailDef {
    pub key: String,
    pub layer: String,
    /// When specified, replace only the parts section of groups containing these meshes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_group: Option<String>,
    pub title: Text,
    pub items: Vec<RailItemDef>,
}
content!(OrganRailDef, "atlas_organ_rails");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct RailSectionDef {
    /// `{}` is replaced by the ladder's organ in lower case.
    pub title: Text,
    pub items: Vec<RailItemDef>,
}

/// The rail of an explore level that shows the cut organ (a level with a section).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct CutRailDef {
    pub key: String,
    /// `zoom::CHAINS` index.
    pub chain: usize,
    pub sections: Vec<RailSectionDef>,
}
content!(CutRailDef, "atlas_cut_rails");

/// Rail headings. `{}` is replaced as noted.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct RailTextDef {
    pub key: String,
    pub systems_heading: Text,
    /// Folded rail and phone pill.
    pub systems: Text,
    pub all_systems: Text,
    pub closer_views: Text,
    /// `{}`: the open structure.
    pub anatomy_of: Text,
    pub in_this_view: Text,
    /// `{}`: the ladder's organ.
    pub organ_to_molecule: Text,
    /// System title of a layer that has none.
    pub unknown_system: Text,
}
content!(RailTextDef, "atlas_rail_text");

/// The mesh packs the classic menus select from (`Part::pack()`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum MeshPack {
    BaseBone,
    BaseGut,
    Urinary,
    Ear,
    Bone,
    Muscle,
    Artery,
    Vein,
    Heart,
    Cns,
    Air,
    Gut,
    Gland,
    Lymph,
    Sense,
    Genital,
    Nerve,
    Dermatomes,
    Territories,
    Female,
    Hearing,
    RenalPelvis,
}

impl MeshPack {
    /// `Part::pack()` number.
    pub const fn index(self) -> usize {
        match self {
            Self::BaseBone => 0,
            Self::BaseGut => 8,
            Self::Urinary => 9,
            Self::Ear => 12,
            Self::Bone => 16,
            Self::Muscle => 17,
            Self::Artery => 19,
            Self::Vein => 20,
            Self::Heart => 21,
            Self::Cns => 22,
            Self::Air => 23,
            Self::Gut => 24,
            Self::Gland => 26,
            Self::Lymph => 27,
            Self::Sense => 28,
            Self::Genital => 29,
            Self::Nerve => 31,
            Self::Dermatomes => 32,
            Self::Territories => 33,
            Self::Female => 34,
            Self::Hearing => 35,
            Self::RenalPelvis => 36,
        }
    }
}

/// A lower-case substring, a whole catalogue name, or all parts of the chosen pack.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Term {
    Contains(String),
    Exact { exact: String },
    All { all: bool },
}

impl Term {
    pub fn matches(&self, name: &str) -> bool {
        match self {
            Self::Contains(t) => !t.is_empty() && name.contains(t),
            Self::Exact { exact } => name == exact,
            Self::All { all } => *all,
        }
    }
}

/// A named list of name terms shared by several menu rules.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct TermSetDef {
    pub key: String,
    pub terms: Vec<Term>,
}
content!(TermSetDef, "atlas_term_sets");

/// Parts of one mesh pack whose lower-case names match any term in `set` or
/// `terms`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct RuleDef {
    pub pack: MeshPack,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<Term>,
}

impl RuleDef {
    /// The terms of its set, then its own.
    pub fn all_terms(&self) -> impl Iterator<Item = &Term> {
        let set = self.set.as_deref().and_then(|k| catalogue::<TermSetDef>().get(k));
        set.into_iter().flat_map(|s| s.terms.iter()).chain(&self.terms)
    }
}

/// A scene of the classic menus: the parts its rules select, and how it is framed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SceneDef {
    pub scene: Text,
    /// Button text when shorter than the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<Text>,
    pub rules: Vec<RuleDef>,
    /// Camera yaw and pitch (radians).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angles: Option<[f32; 2]>,
    /// Part (catalogue name) the camera frames, keeping the rest in the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    /// Least half-height around the anchor (default 0.065 m).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_half: Option<f32>,
    /// Section plane to open on (0: none).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub slice: i32,
}

/// The eye workspace's camera presets a menu can open on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum EyeView {
    Home,
    Anterior,
    Lateral,
    Cutaway,
    Fundus,
    OpticNerve,
    Orbit,
    Pathway,
    Section,
}

impl EyeView {
    pub fn preset(self) -> CameraPreset {
        match self {
            Self::Home => CameraPreset::Home,
            Self::Anterior => CameraPreset::Anterior,
            Self::Lateral => CameraPreset::Lateral,
            Self::Cutaway => CameraPreset::Cutaway,
            Self::Fundus => CameraPreset::Fundus,
            Self::OpticNerve => CameraPreset::OpticNerve,
            Self::Orbit => CameraPreset::Orbit,
            Self::Pathway => CameraPreset::Pathway,
            Self::Section => CameraPreset::Section,
        }
    }
}

/// An entry of a classic system menu.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum MenuItemDef {
    Group {
        group: Text,
        items: Vec<MenuItemDef>,
    },
    Scene(SceneDef),
    /// Opens the eye workspace on a camera preset.
    Eye {
        eye: Text,
        camera: EyeView,
    },
    /// A diagram page `[group, page]` (titled by the diagram).
    Illustration {
        illustration: [usize; 2],
    },
    Note {
        note: Text,
    },
}

/// A classic-layout framing: pivot height and half-height (metres), and yaw (radians).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct ClassicCamera {
    pub y: f32,
    pub half: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw: Option<f32>,
}

/// A system of the classic study layout. Code addresses them by position.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ClassicSystemDef {
    pub key: String,
    pub title: Text,
    pub layers: Vec<String>,
    /// FMA concept names of the system (review tooling).
    pub concepts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<ClassicCamera>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub menu: Vec<MenuItemDef>,
}
content!(ClassicSystemDef, "atlas_classic_systems");

/// A heading of the classic Scenes panel and the FMA concepts listed under it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SceneGroupDef {
    pub key: String,
    pub heading: Text,
    pub concepts: Vec<String>,
}
content!(SceneGroupDef, "atlas_classic_scenes");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct CaptionDef {
    pub key: String,
    pub text: Text,
}
content!(CaptionDef, "atlas_captions");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct CreditDef {
    pub key: String,
    pub text: Text,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}
content!(CreditDef, "atlas_credits");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct OrbitDef {
    pub key: String,
    pub title: Text,
    pub angles: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub half: Option<f32>,
}
content!(OrbitDef, "atlas_orbit");

/// Organ-level grouping for a pick. The first matching rule on the layer chooses
/// siblings by lower-case catalogue name. Empty `when` is the catch-all for a layer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct GroupDef {
    pub key: String,
    pub layer: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<String>,
    pub include: Vec<String>,
}
content!(GroupDef, "atlas_groups");

/* ------------------------------ derived tables ----------------------------- */

/// `(key, title, colour, description)` of a layer, as the details panel and lists read it.
pub(crate) type LayerRow = (&'static str, &'static str, u32, &'static str);

/// An atlas system with its text resolved.
pub(crate) struct AtlasSystem {
    pub title: &'static str,
    pub key: &'static str,
    pub mask: u32,
    pub description: &'static str,
    pub color: u32,
    pub icon: &'static str,
    pub curated_only: bool,
    pub entries: &'static [EntryDef],
}

/// Rail headings with their text resolved.
pub(crate) struct RailText {
    pub systems_heading: &'static str,
    pub systems: &'static str,
    pub all_systems: &'static str,
    pub closer_views: &'static str,
    pub anatomy_of: &'static str,
    pub in_this_view: &'static str,
    pub organ_to_molecule: &'static str,
    pub unknown_system: &'static str,
}

/// Classic systems code addresses by position (`Body::system`); the table always has them.
pub(crate) const CLASSIC_COUNT: usize = 9;

/// Everything the atlas reads from the pack, resolved once per registry version.
pub(crate) struct Tables {
    pub layers: Vec<LayerRow>,
    /// Per layer: the system title it reads as.
    pub layer_systems: Vec<&'static str>,
    /// Per layer: the scene bar's title.
    pub layer_shorts: Vec<&'static str>,
    pub detail_layers: HashMap<&'static str, LayerRow>,
    layer_index: HashMap<&'static str, usize>,
    pub regions: Vec<(&'static str, f32, f32)>,
    pub systems: Vec<AtlasSystem>,
    /// `(title, layer mask, description)` of each atlas system, for search.
    pub shell: Vec<(&'static str, u32, &'static str)>,
    pub classic: Vec<(&'static str, u32, &'static [String])>,
    pub classic_defs: Vec<&'static ClassicSystemDef>,
    notes: HashMap<&'static str, &'static NoteDef>,
    pub rail: RailText,
}

/// `#rrggbb` → `0xrrggbb` (grey when malformed; the pack tests catch it).
pub(crate) fn rgb(hex: &str) -> u32 {
    hex.strip_prefix('#')
        .filter(|h| h.len() == 6)
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .unwrap_or(0x888888)
}

impl Tables {
    fn build(reg: &'static Registry) -> Self {
        let text = |t: &'static Text| reg.text(t);
        let layer_defs = catalogue::<LayerDef>();
        let row = |d: &'static LayerDef| -> LayerRow {
            (&d.key, text(&d.title), rgb(&d.color), text(&d.description))
        };
        let numbered = |i: usize| layer_defs.iter().find(|d| d.layer == Some(i));
        let layers = (0..super::LAYER_COUNT)
            .map(|i| numbered(i).map_or(("", "", 0x888888, ""), row))
            .collect();
        let rail = rail_text(reg);
        let layer_systems = (0..super::LAYER_COUNT)
            .map(|i| {
                numbered(i)
                    .and_then(|d| d.system.as_ref())
                    .map_or(rail.unknown_system, text)
            })
            .collect();
        let layer_shorts = (0..super::LAYER_COUNT)
            .map(|i| numbered(i).map_or("", |d| text(d.short.as_ref().unwrap_or(&d.title))))
            .collect();
        let detail_layers = layer_defs
            .iter()
            .filter(|d| d.layer.is_none())
            .map(|d| (d.key.as_str(), row(d)))
            .collect();
        let layer_index: HashMap<&'static str, usize> = layer_defs
            .iter()
            .filter_map(|d| Some((d.key.as_str(), d.layer.filter(|&i| i < super::LAYER_COUNT)?)))
            .collect();
        let mask = |keys: &[String]| {
            keys.iter()
                .filter_map(|k| layer_index.get(k.as_str()))
                .fold(0u32, |m, &l| m | 1 << l)
        };
        let regions = catalogue::<RegionDef>()
            .iter()
            .map(|r| (text(&r.title), r.y, r.half))
            .collect();
        let systems: Vec<AtlasSystem> = catalogue::<SystemDef>()
            .iter()
            .map(|s| AtlasSystem {
                title: text(&s.title),
                key: &s.key,
                mask: mask(&s.layers),
                description: text(&s.description),
                color: rgb(&s.color),
                icon: &s.icon,
                curated_only: s.curated_only,
                entries: &s.entries,
            })
            .collect();
        let shell = systems
            .iter()
            .map(|s: &AtlasSystem| (s.title, s.mask, s.description))
            .collect();
        let classic_defs: Vec<&'static ClassicSystemDef> = catalogue::<ClassicSystemDef>().iter().collect();
        let mut classic: Vec<_> = classic_defs
            .iter()
            .map(|c| (text(&c.title), mask(&c.layers), c.concepts.as_slice()))
            .collect();
        if classic.len() < CLASSIC_COUNT {
            classic.resize(CLASSIC_COUNT, ("", 0, &[]));
        }
        let notes = catalogue::<NoteDef>()
            .iter()
            .flat_map(|n| n.names.iter().map(move |name| (name.as_str(), n)))
            .collect();
        Self {
            layers,
            layer_systems,
            layer_shorts,
            detail_layers,
            layer_index,
            regions,
            systems,
            shell,
            classic,
            classic_defs,
            notes,
            rail,
        }
    }

    /// Catalogue layer number of a layer key.
    pub fn layer(&self, key: &str) -> Option<usize> {
        self.layer_index.get(key).copied()
    }

    /// Layer numbers of layer keys (unknown keys are left out).
    pub fn layer_list(&self, keys: &[String]) -> Vec<usize> {
        keys.iter().filter_map(|k| self.layer(k)).collect()
    }

    /// The note for a part name ("Left femur" → the femur's).
    pub fn note(&self, name: &str) -> Option<&'static NoteDef> {
        let n = name.to_ascii_lowercase();
        let part = n
            .strip_prefix("right ")
            .or_else(|| n.strip_prefix("left "))
            .unwrap_or(&n);
        self.notes.get(part).copied()
    }
}

fn rail_text(reg: &'static Registry) -> RailText {
    let text = |t: &'static Text| reg.text(t);
    match catalogue::<RailTextDef>().get("atlas") {
        Some(d) => RailText {
            systems_heading: text(&d.systems_heading),
            systems: text(&d.systems),
            all_systems: text(&d.all_systems),
            closer_views: text(&d.closer_views),
            anatomy_of: text(&d.anatomy_of),
            in_this_view: text(&d.in_this_view),
            organ_to_molecule: text(&d.organ_to_molecule),
            unknown_system: text(&d.unknown_system),
        },
        // No headings in the pack: show their keys, which the pack tests report.
        None => RailText {
            systems_heading: "atlas.rail.systems-heading",
            systems: "atlas.rail.systems",
            all_systems: "atlas.rail.all-systems",
            closer_views: "atlas.rail.closer-views",
            anatomy_of: "atlas.rail.anatomy-of {}",
            in_this_view: "atlas.rail.in-this-view",
            organ_to_molecule: "atlas.rail.organ-to-molecule {}",
            unknown_system: "atlas.rail.unknown-system",
        },
    }
}

/// The atlas tables for the current registry.
pub(crate) fn tables() -> &'static Tables {
    derive(Tables::build)
}

pub(super) fn caption(key: &'static str) -> &'static str {
    catalogue::<CaptionDef>()
        .get(key)
        .map_or(key, |d| oculum_content::tr(&d.text))
}

/// Fills `{}` in a heading.
pub(crate) fn fill(template: &str, value: &str) -> String {
    template.replacen("{}", value, 1)
}

/* ------------------------- views kept for old callers ---------------------- */

/// The 19 body layers `(key, title, colour, description)` by catalogue layer number.
#[derive(Clone, Copy)]
pub(crate) struct Layers;
impl Deref for Layers {
    type Target = [LayerRow];
    fn deref(&self) -> &[LayerRow] {
        &tables().layers
    }
}

/// The classic layout's region framings `(title, pivot height, half-height)`.
#[derive(Clone, Copy)]
pub(crate) struct Regions;
impl Deref for Regions {
    type Target = [(&'static str, f32, f32)];
    fn deref(&self) -> &Self::Target {
        &tables().regions
    }
}

/// The atlas body systems in rail order.
#[derive(Clone, Copy)]
pub(crate) struct AtlasSystems;
impl Deref for AtlasSystems {
    type Target = [AtlasSystem];
    fn deref(&self) -> &[AtlasSystem] {
        &tables().systems
    }
}

/// The classic layout's systems `(title, layer mask, FMA concepts)`, always
/// [`CLASSIC_COUNT`] of them.
#[derive(Clone, Copy)]
pub(crate) struct ClassicSystems;
impl Deref for ClassicSystems {
    type Target = [(&'static str, u32, &'static [String])];
    fn deref(&self) -> &Self::Target {
        &tables().classic
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oculum_content::Registry;

    /// The embedded packs load cleanly and every atlas section parses.
    #[test]
    fn the_atlas_pack_loads_without_errors() {
        assert!(
            Registry::embedded().pack("atlas").is_some(),
            "atlas pack embedded"
        );
        assert_eq!(Registry::embedded().check(), Vec::new());
        let errors: Vec<String> = [
            catalogue::<GroupDef>().errors(),
            catalogue::<CaptionDef>().errors(),
            catalogue::<CreditDef>().errors(),
            catalogue::<OrbitDef>().errors(),
            catalogue::<LayerDef>().errors(),
            catalogue::<RegionDef>().errors(),
            catalogue::<SystemDef>().errors(),
            catalogue::<LabelDef>().errors(),
            catalogue::<NoteDef>().errors(),
            catalogue::<SummaryDef>().errors(),
            catalogue::<TitleDef>().errors(),
            catalogue::<ExploreDef>().errors(),
            catalogue::<OrganRailDef>().errors(),
            catalogue::<CutRailDef>().errors(),
            catalogue::<RailTextDef>().errors(),
            catalogue::<ClassicSystemDef>().errors(),
            catalogue::<TermSetDef>().errors(),
            catalogue::<SceneGroupDef>().errors(),
        ]
        .concat()
        .iter()
        .map(ToString::to_string)
        .collect();
        assert_eq!(errors, Vec::<String>::new());
    }
    #[test]
    fn layers_regions_and_systems_keep_the_catalogue_order() {
        let t = tables();
        let layers = catalogue::<LayerDef>();
        let keys = |s: &'static str| s.split_whitespace().collect::<Vec<_>>();
        assert_eq!(layers.len(), 21);
        assert_eq!(
            t.layers.iter().map(|l| l.0).collect::<Vec<_>>(),
            keys(
                "skeletal muscular connective arterial venous cardiac nervous respiratory digestive urinary endocrine lymphatic sensory reproductive integumentary peripheral dermatomes territories female"
            )
        );
        for (i, &(key, title, color, description)) in t.layers.iter().enumerate() {
            assert_eq!(layers.position(key), Some(i));
            assert_eq!(t.layer(key), Some(i));
            assert!(!title.is_empty() && !description.is_empty());
            assert_eq!(format!("#{color:06x}"), layers.get(key).unwrap().color);
        }
        for key in ["mr-eye", "attachments"] {
            assert!(t.detail_layers.contains_key(key));
        }
        assert_eq!(
            catalogue::<RegionDef>()
                .iter()
                .map(Content::key)
                .collect::<Vec<_>>(),
            keys("whole-body head neck thorax abdomen pelvis upper-limbs lower-limbs")
        );
        assert!(t.regions.iter().all(|(_, y, h)| y.is_finite() && *h > 0.));
        assert_eq!(
            t.systems.iter().map(|s| s.key).collect::<Vec<_>>(),
            keys(
                "cardiovascular respiratory nervous muscular skeletal digestive urinary sensory endocrine lymphatic immune reproductive connective integumentary"
            )
        );
        assert_eq!(
            t.systems.iter().map(|s| s.mask).collect::<Vec<_>>(),
            [
                56, 128, 32832, 2, 1, 256, 512, 4096, 1024, 2048, 2048, 8192, 4, 16384
            ]
        );
        assert_eq!(
            t.systems.iter().map(|s| s.icon).collect::<Vec<_>>(),
            keys("heart lung brain muscle skull stomach kidney eye gland lymph spleen repro connective skin")
        );
        assert_eq!(
            catalogue::<ClassicSystemDef>()
                .iter()
                .map(Content::key)
                .collect::<Vec<_>>(),
            keys("skeleton muscles heart-and-vessels cns pns respiratory digestive urogenital endocrine")
        );
        assert_eq!(
            t.classic.iter().map(|s| s.1).collect::<Vec<_>>(),
            [1, 3, 56, 64, 32768, 128, 256, 8704, 1024]
        );
    }

    #[test]
    fn atlas_lists_and_references_resolve() {
        let t = tables();
        let check_layers = |keys: &[String]| {
            for key in keys {
                assert!(t.layer(key).is_some(), "missing layer {key}");
            }
        };
        let check_concepts = |names: &[String]| {
            for name in names {
                assert!(
                    super::super::catalog()
                        .concepts
                        .iter()
                        .any(|c| &c.name == name && !c.elements.is_empty()),
                    "{name}"
                );
            }
        };
        for system in catalogue::<SystemDef>() {
            check_layers(&system.layers);
            assert_eq!(format!("#{:06x}", rgb(&system.color)), system.color);
            for entry in &system.entries {
                check_layers(&entry.parts.layers);
                assert!(!entry.parts.layers.is_empty());
            }
        }
        for system in catalogue::<ClassicSystemDef>() {
            check_layers(&system.layers);
            check_concepts(&system.concepts);
        }
        for scene in catalogue::<SceneGroupDef>() {
            check_concepts(&scene.concepts);
        }
        for label in catalogue::<LabelDef>() {
            check_layers(&label.parts.layers);
        }
        assert_eq!(catalogue::<GroupDef>().len(), 13);
        for rule in catalogue::<GroupDef>() {
            assert!(t.layer(&rule.layer).is_some());
            assert!(!rule.include.is_empty());
        }
        for title in catalogue::<TitleDef>() {
            check_layers(&title.layers);
        }
        for rule in catalogue::<SummaryDef>() {
            assert_ne!(rule.text.is_some(), rule.system.is_some());
            if let Some(key) = &rule.system {
                assert!(catalogue::<SystemDef>().get(key).is_some());
            }
        }
        for rule in catalogue::<ExploreDef>() {
            check_layers(&rule.layers);
        }
        assert!(catalogue::<RailTextDef>().get("atlas").is_some());
        assert_eq!(catalogue::<LabelDef>().len(), 10);
        assert_eq!(catalogue::<NoteDef>().len(), 38);
        assert!(catalogue::<SummaryDef>().len() >= 44);
        assert_eq!(catalogue::<TitleDef>().len(), 31);
        assert_eq!(catalogue::<ExploreDef>().len(), 9);
        assert_eq!(catalogue::<SceneGroupDef>().len(), 5);
        assert_eq!(catalogue::<OrbitDef>().len(), 4);
        assert_eq!(catalogue::<CreditDef>().len(), 21);
        assert_eq!(catalogue::<CaptionDef>().len(), 62);
        assert_eq!(catalogue::<TermSetDef>().len(), 32);
        let femur = t.note("Right femur").unwrap();
        assert_eq!((femur.clinical.len(), femur.landmarks.len()), (5, 7));
        for note in catalogue::<NoteDef>() {
            for name in &note.names {
                assert_eq!(t.note(name).unwrap().key, note.key);
            }
        }
    }

    #[test]
    fn rail_actions_and_diagram_pages_exist() {
        use super::super::{micro, zoom};
        let diagram = |g: usize, page: usize| {
            assert!(g < 7 && micro::pages(g).get(page).is_some(), "diagram {g}:{page}");
        };
        let ladder = |c: usize, i: usize| {
            assert!(
                zoom::chains()
                    .get(c)
                    .and_then(|chain| chain.levels.get(i))
                    .is_some()
            );
        };
        let items = |rows: &[RailItemDef], chain: Option<usize>| {
            assert!(!rows.is_empty());
            let mut keys = std::collections::HashSet::new();
            for row in rows {
                assert!(keys.insert(&row.key));
                match row.to {
                    RailTo::Ladder([c, i]) => ladder(c, i),
                    RailTo::Diagram([g, i]) => diagram(g, i),
                    RailTo::Level => assert!(
                        zoom::chains()[chain.unwrap()]
                            .levels
                            .iter()
                            .any(|l| l.title == oculum_content::registry().text(&row.label))
                    ),
                    RailTo::Light | RailTo::Select => assert!(!row.terms.is_empty()),
                    RailTo::Station => assert!(crate::body::station::get(&row.key).is_some()),
                }
            }
        };
        assert!(catalogue::<OrganRailDef>().len() >= 2);
        assert_eq!(catalogue::<CutRailDef>().len(), 1);
        for organ in catalogue::<OrganRailDef>() {
            assert!(tables().layer(&organ.layer).is_some());
            if let Some(key) = &organ.requires_group {
                assert!(!crate::body::material::group(key).is_empty());
            }
            items(&organ.items, None);
        }
        for cut in catalogue::<CutRailDef>() {
            ladder(cut.chain, 0);
            assert!((1..=29).contains(&cut.sections.len()));
            for section in &cut.sections {
                items(&section.items, Some(cut.chain));
            }
        }
        for rule in catalogue::<ExploreDef>() {
            match rule.to {
                ExploreTo::Diagram(g) => diagram(g, 0),
                ExploreTo::Ladder(c) => ladder(c, 0),
                _ => {}
            }
            assert!(matches!(rule.to, ExploreTo::Ladder(_)) || rule.label.is_some());
        }
        fn walk(menu: &[MenuItemDef], diagram: &impl Fn(usize, usize)) {
            for item in menu {
                match item {
                    MenuItemDef::Group { items, .. } => walk(items, diagram),
                    MenuItemDef::Illustration { illustration: [g, i] } => diagram(*g, *i),
                    MenuItemDef::Scene(scene) => assert!((0..=3).contains(&scene.slice)),
                    _ => {}
                }
            }
        }
        for system in catalogue::<ClassicSystemDef>() {
            walk(&system.menu, &diagram);
        }
    }
}
