//! The 6 anatomical systems and 37 eye / orbit / visual-pathway structures shown in the atlas.

use oculum_content::{Content, Text, catalogue};
use serde::{Deserialize, Serialize};

/// One of the six teaching systems used to group structures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SystemId {
    Fibrous,
    Vascular,
    Uvea,
    Optical,
    Neural,
    Muscles,
}

impl SystemId {
    pub const ALL: [SystemId; 6] = [
        SystemId::Fibrous,
        SystemId::Vascular,
        SystemId::Uvea,
        SystemId::Optical,
        SystemId::Neural,
        SystemId::Muscles,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            SystemId::Fibrous => "fibrous",
            SystemId::Vascular => "vascular",
            SystemId::Uvea => "uvea",
            SystemId::Optical => "optical",
            SystemId::Neural => "neural",
            SystemId::Muscles => "muscles",
        }
    }

    /// The system with this key (`"neural"`).
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// The system's record, with its text from the `eye` pack.
    pub fn info(self) -> &'static AnatomySystem {
        &systems()[self as usize]
    }

    pub fn name(self) -> &'static str {
        self.info().name
    }

    pub fn short(self) -> &'static str {
        self.info().short
    }

    pub fn color(self) -> &'static str {
        self.info().color
    }

    pub fn description(self) -> &'static str {
        self.info().description
    }
}

/// One eye system as written in the `eye` pack (section `eye_systems`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EyeSystemDef {
    pub key: String,
    pub name: Text,
    pub short: Text,
    pub description: Text,
    /// `#rrggbb`.
    pub color: String,
}

impl Content for EyeSystemDef {
    const SECTION: &'static str = "eye_systems";
    fn key(&self) -> &str {
        &self.key
    }
}

/// One eye structure as written in the `eye` pack (section `eye_structures`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EyeStructureDef {
    pub key: String,
    /// Key of its [`EyeSystemDef`].
    pub system: String,
    pub name: Text,
    pub dimensions: Text,
    pub description: Text,
    pub clinical: Text,
    /// `#rrggbb`.
    pub color: String,
    /// Search terms.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Vision-scenario tags this structure takes part in.
    #[serde(default)]
    pub scenario_tags: Vec<String>,
    pub label_priority: u8,
    /// World-space anchor in millimetres (optical axis +Z, +Y superior, +X temporal).
    pub anchor_mm: [f32; 3],
    #[serde(default = "pickable_default", skip_serializing_if = "Clone::clone")]
    pub pickable: bool,
}

fn pickable_default() -> bool {
    true
}

impl Content for EyeStructureDef {
    const SECTION: &'static str = "eye_structures";
    fn key(&self) -> &str {
        &self.key
    }
}

/// Static metadata for a system.
#[derive(Clone, Copy, Debug)]
pub struct AnatomySystem {
    pub id: SystemId,
    pub name: &'static str,
    pub short: &'static str,
    pub color: &'static str,
    pub description: &'static str,
}

pub const SYSTEM_IDS: [&str; 6] = ["fibrous", "vascular", "uvea", "optical", "neural", "muscles"];

pub const STRUCTURE_IDS: [&str; 37] = [
    "sclera",
    "cornea",
    "tear-film",
    "limbus",
    "anterior-chamber",
    "iris",
    "pupil",
    "lens",
    "ciliary-body",
    "zonules",
    "aqueous",
    "vitreous",
    "retina",
    "macula",
    "fovea",
    "rpe",
    "choroid",
    "optic-disc",
    "optic-nerve",
    "retinal-arteries",
    "retinal-veins",
    "central-retinal-vessels",
    "posterior-ciliary-arteries",
    "vortex-veins",
    "episcleral-vessels",
    "extraocular-muscles",
    "visual-pathway",
    "v1",
    "short-ciliary-nerves",
    "orbital-bones",
    "lacrimal-gland",
    "levator-palpebrae",
    "ophthalmic-veins",
    "optic-chiasm",
    "optic-tract",
    "lgn",
    "optic-radiation",
];

/// Complete atlas record for one anatomical structure.
#[derive(Clone, Copy, Debug)]
pub struct AnatomyStructure {
    pub id: &'static str,
    pub name: &'static str,
    pub system: SystemId,
    pub color: &'static str,
    pub dimensions: &'static str,
    pub description: &'static str,
    pub clinical: &'static str,
    pub tags: &'static [&'static str],
    pub scenario_tags: &'static [&'static str],
    pub label_priority: u8,
    /// Approximate world-space anchor in millimetres (optical axis +Z, +Y superior, +X temporal).
    pub anchor: [f32; 3],
    pub pickable: bool,
}

/// The eye tables built from the `eye` pack, once per registry version.
struct EyeTables {
    systems: Vec<AnatomySystem>,
    structures: Vec<AnatomyStructure>,
}

fn tables() -> &'static EyeTables {
    oculum_content::derive(|reg| {
        let defs = catalogue::<EyeSystemDef>();
        let text = |t: &'static Text| reg.text(t);
        // One record per `SystemId`, in enum order; a system missing from the pack still gets
        // a record (named by its key) so lookups never fail.
        let systems = SystemId::ALL
            .iter()
            .map(|&id| match defs.get(id.id()) {
                Some(d) => AnatomySystem {
                    id,
                    name: text(&d.name),
                    short: text(&d.short),
                    color: &d.color,
                    description: text(&d.description),
                },
                None => AnatomySystem { id, name: id.id(), short: id.id(), color: "#888888", description: "" },
            })
            .collect();
        let structures = catalogue::<EyeStructureDef>()
            .iter()
            .filter_map(|d| {
                Some(AnatomyStructure {
                    id: &d.key,
                    name: text(&d.name),
                    system: SystemId::from_id(&d.system)?,
                    color: &d.color,
                    dimensions: text(&d.dimensions),
                    description: text(&d.description),
                    clinical: text(&d.clinical),
                    tags: d.tags.iter().map(String::as_str).collect::<Vec<_>>().leak(),
                    scenario_tags: d.scenario_tags.iter().map(String::as_str).collect::<Vec<_>>().leak(),
                    label_priority: d.label_priority,
                    anchor: d.anchor_mm,
                    pickable: d.pickable,
                })
            })
            .collect();
        EyeTables { systems, structures }
    })
}

/// The six systems, in [`SystemId`] order.
pub fn systems() -> &'static [AnatomySystem] {
    &tables().systems
}

/// Every eye structure, in the `eye` pack's order (which matches [`STRUCTURE_IDS`]).
pub fn structures() -> &'static [AnatomyStructure] {
    &tables().structures
}

/// Look up a structure by its stable id.
pub fn structure(id: &str) -> Option<&'static AnatomyStructure> {
    structures().iter().find(|s| s.id == id)
}

/// All structures belonging to one system, in catalog order.
pub fn structures_in_system(system: SystemId) -> Vec<&'static AnatomyStructure> {
    structures().iter().filter(|s| s.system == system).collect()
}

/// Case-insensitive substring search over name, id, system, tags and clinical text.
pub fn search_structures(query: &str) -> Vec<&'static AnatomyStructure> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return structures().iter().collect();
    }
    structures()
        .iter()
        .filter(|s| {
            s.name.to_lowercase().contains(&q)
                || s.id.contains(&q)
                || s.system.id().contains(&q)
                || s.tags.iter().any(|t| t.to_lowercase().contains(&q))
                || s.scenario_tags.iter().any(|t| t.to_lowercase().contains(&q))
                || s.clinical.to_lowercase().contains(&q)
                || s.description.to_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dimensions::*;

    #[test]
    fn derived_geometry_is_self_consistent_and_near_the_24_mm_globe() {
        assert!(cornea_apex_y() > limbus_y());
        assert!(cornea_half_angle() > 0.7 && cornea_half_angle() < 0.95);
        assert!(axial_length() > 23.5 && axial_length() < 25.5);
        assert!(lens_thickness() > 3.0 && lens_thickness() < 4.5);
        assert!(D.retina_r < D.choroid_r && D.choroid_r < D.sclera_r);
        assert!(cornea_sag(0.0).abs() < 1e-6);
        assert!(cornea_sag(3.0) > 0.5);
        assert!((axial_length() - AXIAL_LENGTH).abs() < 1e-4);
        assert!((cornea_apex_y() - CORNEA_APEX_Y).abs() < 1e-4);
        assert!((limbus_y() - LIMBUS_Y).abs() < 1e-4);
        assert!((cornea_half_angle() - CORNEA_HALF_ANGLE).abs() < 1e-4);
        assert!((lens_thickness() - LENS_THICKNESS).abs() < 1e-4);
    }

    #[test]
    fn ids_are_unique_and_catalog_is_complete() {
        assert_eq!(structures().len(), STRUCTURE_IDS.len());
        for (i, s) in structures().iter().enumerate() {
            assert_eq!(s.id, STRUCTURE_IDS[i]);
            assert!(!STRUCTURE_IDS[..i].contains(&s.id), "duplicate id {}", s.id);
            assert!(SYSTEM_IDS.contains(&s.system.id()));
            assert!(s.description.len() > 20);
            assert!((1..=30).contains(&s.label_priority));
            assert_eq!(s.anchor.len(), 3);
        }
        for required in [
            "cornea", "iris", "lens", "retina", "fovea", "rpe", "choroid", "optic-nerve",
            "retinal-arteries", "visual-pathway", "v1",
        ] {
            assert!(STRUCTURE_IDS.contains(&required));
        }
    }

    #[test]
    fn queries_and_search_find_structures() {
        assert_eq!(structure("cornea").unwrap().name, "Cornea");
        assert!(structure("nope").is_none());
        assert!(structures_in_system(SystemId::Optical).len() >= 4);
        assert!(search_structures("blind spot").iter().any(|s| s.id == "optic-disc"));
        assert_eq!(search_structures("").len(), structures().len());
        let labels = structures().iter().filter(|s| s.label_priority <= 12).count();
        assert!(labels >= 12 && labels < structures().len());
    }
}
