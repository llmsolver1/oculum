//! Differential-diagnosis decision tree and flash-pathophysiology teaching data.
//!
//! This is educational clinical reasoning, not a diagnostic engine: the tree links a small set of
//! simple history questions to mechanistic domain areas (autoimmune, blood/vascular, viral,
//! cancer-associated antibody, bacterial, genetic and cortical/mechanical comparators) and names
//! the tests that would discriminate between them.

use crate::content::texts;
use oculum_content::{Content, Text, catalogue, tr};
use serde::{Deserialize, Serialize};

/// Broad mechanistic domain used to colour the decision tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DdxDomain {
    #[serde(rename = "autoimmune")]
    Autoimmune,
    #[serde(rename = "blood")]
    BloodVascular,
    #[serde(rename = "virus")]
    Virus,
    #[serde(rename = "cancer")]
    CancerAntibody,
    #[serde(rename = "bacteria")]
    Bacteria,
    #[serde(rename = "genetics")]
    Genetics,
    #[serde(rename = "cortical")]
    CorticalMechanical,
}

/// Words and colour for a [`DdxDomain`] (section `case_ddx_domains`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DdxDomainDef {
    pub key: String,
    pub label: Text,
    pub short: Text,
    /// `#rrggbb`.
    pub color: String,
}

impl Content for DdxDomainDef {
    const SECTION: &'static str = "case_ddx_domains";
    fn key(&self) -> &str {
        &self.key
    }
}

/// One branch of the decision tree (section `case_ddx_lanes`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DdxLaneDef {
    pub key: String,
    pub step: Text,
    pub title: Text,
    pub question: Text,
    pub pattern: Text,
    pub summary: Text,
    pub categories: Vec<DdxDomain>,
    /// `#rrggbb`.
    pub color: String,
}

impl Content for DdxLaneDef {
    const SECTION: &'static str = "case_ddx_lanes";
    fn key(&self) -> &str {
        &self.key
    }
}

/// What one set of answers to the three questions means (section `case_ddx_matches`). The key is
/// eye, duration and sign: `"one-eye.brief.positive"`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DdxMatchDef {
    pub key: String,
    /// The branch these answers describe, if one of the branches does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<String>,
    /// Needs urgent assessment even if vision has returned.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub urgent: bool,
    pub title: Text,
    pub text: Text,
}

impl Content for DdxMatchDef {
    const SECTION: &'static str = "case_ddx_matches";
    fn key(&self) -> &str {
        &self.key
    }
}

/// Which eye sees the symptom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeenBy {
    OneEye,
    SameSide,
    Unsure,
}

/// The answers to the three questions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answers {
    pub seen_by: SeenBy,
    /// Under an hour, against lasting.
    pub brief: bool,
    /// Lights or shimmer, against dark or missing.
    pub positive: bool,
}

/// What the answers point to.
#[derive(Clone, Copy, Debug)]
pub struct DdxMatch {
    /// Index into [`ddx_lanes`].
    pub lane: Option<usize>,
    pub urgent: bool,
    pub title: &'static str,
    pub text: &'static str,
}

/// The reading of a set of answers. Every combination has one, and all three answers count.
pub fn ddx_match(answers: Answers) -> Option<DdxMatch> {
    let key = [
        match answers.seen_by {
            SeenBy::OneEye => "one-eye",
            SeenBy::SameSide => "same-side",
            SeenBy::Unsure => "unsure",
        },
        if answers.brief { "brief" } else { "lasting" },
        if answers.positive { "positive" } else { "negative" },
    ]
    .join(".");
    let def = catalogue::<DdxMatchDef>().get(&key)?;
    Some(DdxMatch {
        lane: def.lane.as_deref().and_then(|lane| ddx_lanes().iter().position(|l| l.id == lane)),
        urgent: def.urgent,
        title: tr(&def.title),
        text: tr(&def.text),
    })
}

/// The card for one domain (section `case_ddx_categories`), keyed by its domain.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DdxCategoryDef {
    pub domain: DdxDomain,
    pub title: Text,
    pub tagline: Text,
    pub mechanism: Text,
    pub diseases: Vec<Text>,
    pub ask: Vec<Text>,
    pub tests: Vec<Text>,
    pub patient_fit: Text,
    pub caveat: Text,
    /// Vision scenario key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario: Option<String>,
    /// Eye structure key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atlas_structure: Option<String>,
}

impl Content for DdxCategoryDef {
    const SECTION: &'static str = "case_ddx_categories";
    fn key(&self) -> &str {
        self.domain.id()
    }
}

/// One flash mechanism (section `case_flash_mechanisms`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FlashMechanismDef {
    pub key: String,
    pub title: Text,
    pub short: Text,
    pub domain: DdxDomain,
    pub trigger: Text,
    pub retina_step: Text,
    pub pathway_step: Text,
    pub cortex_step: Text,
    pub perception_step: Text,
    pub pathway: Vec<Text>,
    pub why: Text,
    pub clue: Text,
    pub caveat: Text,
    /// Vision scenario key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario: Option<String>,
    /// Whether the scenario link opens the TIA comparator.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tia: bool,
    /// Eye structure key.
    pub atlas_structure: String,
    /// `#rrggbb`.
    pub color: String,
}

impl Content for FlashMechanismDef {
    const SECTION: &'static str = "case_flash_mechanisms";
    fn key(&self) -> &str {
        &self.key
    }
}

impl DdxDomain {
    pub const ALL: [DdxDomain; 7] = [
        DdxDomain::Autoimmune,
        DdxDomain::BloodVascular,
        DdxDomain::Virus,
        DdxDomain::CancerAntibody,
        DdxDomain::Bacteria,
        DdxDomain::Genetics,
        DdxDomain::CorticalMechanical,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            DdxDomain::Autoimmune => "autoimmune",
            DdxDomain::BloodVascular => "blood",
            DdxDomain::Virus => "virus",
            DdxDomain::CancerAntibody => "cancer",
            DdxDomain::Bacteria => "bacteria",
            DdxDomain::Genetics => "genetics",
            DdxDomain::CorticalMechanical => "cortical",
        }
    }

    pub fn label(self) -> &'static str {
        catalogue::<DdxDomainDef>().get(self.id()).map_or(self.id(), |d| tr(&d.label))
    }

    pub fn short(self) -> &'static str {
        catalogue::<DdxDomainDef>().get(self.id()).map_or(self.id(), |d| tr(&d.short))
    }

    pub fn color(self) -> &'static str {
        catalogue::<DdxDomainDef>().get(self.id()).map_or("#888888", |d| d.color.as_str())
    }
}

/// One branch of the visual decision tree (a simple pattern from the history).
#[derive(Clone, Copy, Debug)]
pub struct DdxLane {
    pub id: &'static str,
    pub step: &'static str,
    pub title: &'static str,
    pub question: &'static str,
    pub pattern: &'static str,
    pub summary: &'static str,
    pub categories: &'static [DdxDomain],
    pub color: &'static str,
}

/// Detailed educational card for one mechanistic domain area.
#[derive(Clone, Copy, Debug)]
pub struct DdxCategory {
    pub domain: DdxDomain,
    pub title: &'static str,
    pub tagline: &'static str,
    pub mechanism: &'static str,
    pub diseases: &'static [&'static str],
    pub ask: &'static [&'static str],
    pub tests: &'static [&'static str],
    pub patient_fit: &'static str,
    pub caveat: &'static str,
    pub scenario: Option<&'static str>,
    pub atlas_structure: Option<&'static str>,
}

/// Mechanism cards for the dedicated flash-pathophysiology simulation tab.
#[derive(Clone, Copy, Debug)]
pub struct FlashMechanism {
    pub id: &'static str,
    pub title: &'static str,
    pub short: &'static str,
    pub domain: DdxDomain,
    pub trigger: &'static str,
    pub retina_step: &'static str,
    pub pathway_step: &'static str,
    pub cortex_step: &'static str,
    pub perception_step: &'static str,
    pub pathway: &'static [&'static str],
    pub why: &'static str,
    pub clue: &'static str,
    pub caveat: &'static str,
    pub scenario: Option<&'static str>,
    pub tia: bool,
    pub atlas_structure: &'static str,
    pub color: &'static str,
}

/// The decision-tree records, built from the `case` pack once per registry version.
struct DdxTables {
    lanes: Vec<DdxLane>,
    categories: Vec<DdxCategory>,
    mechanisms: Vec<FlashMechanism>,
}

fn tables() -> &'static DdxTables {
    oculum_content::derive(|reg| {
        let s = move |t: &'static Text| reg.text(t);
        let list = move |v: &'static [Text]| texts(reg, v);
        let lanes = catalogue::<DdxLaneDef>()
            .iter()
            .map(|l| DdxLane {
                id: &l.key,
                step: s(&l.step),
                title: s(&l.title),
                question: s(&l.question),
                pattern: s(&l.pattern),
                summary: s(&l.summary),
                categories: &l.categories,
                color: &l.color,
            })
            .collect();
        let categories = catalogue::<DdxCategoryDef>()
            .iter()
            .map(|c| DdxCategory {
                domain: c.domain,
                title: s(&c.title),
                tagline: s(&c.tagline),
                mechanism: s(&c.mechanism),
                diseases: list(&c.diseases),
                ask: list(&c.ask),
                tests: list(&c.tests),
                patient_fit: s(&c.patient_fit),
                caveat: s(&c.caveat),
                scenario: c.scenario.as_deref(),
                atlas_structure: c.atlas_structure.as_deref(),
            })
            .collect();
        let mechanisms = catalogue::<FlashMechanismDef>()
            .iter()
            .map(|m| FlashMechanism {
                id: &m.key,
                title: s(&m.title),
                short: s(&m.short),
                domain: m.domain,
                trigger: s(&m.trigger),
                retina_step: s(&m.retina_step),
                pathway_step: s(&m.pathway_step),
                cortex_step: s(&m.cortex_step),
                perception_step: s(&m.perception_step),
                pathway: list(&m.pathway),
                why: s(&m.why),
                clue: s(&m.clue),
                caveat: s(&m.caveat),
                scenario: m.scenario.as_deref(),
                tia: m.tia,
                atlas_structure: &m.atlas_structure,
                color: &m.color,
            })
            .collect();
        DdxTables { lanes, categories, mechanisms }
    })
}

/// The branches of the decision tree, in pack order.
pub fn ddx_lanes() -> &'static [DdxLane] {
    &tables().lanes
}

/// One card per mechanistic domain, in pack order.
pub fn ddx_categories() -> &'static [DdxCategory] {
    &tables().categories
}

/// Mechanism cards for the flash-pathophysiology tab, in pack order.
pub fn flash_mechanisms() -> &'static [FlashMechanism] {
    &tables().mechanisms
}

static NO_MECHANISM: FlashMechanism = FlashMechanism {
    id: "",
    title: "",
    short: "",
    domain: DdxDomain::BloodVascular,
    trigger: "",
    retina_step: "",
    pathway_step: "",
    cortex_step: "",
    perception_step: "",
    pathway: &[],
    why: "",
    clue: "",
    caveat: "",
    scenario: None,
    tia: false,
    atlas_structure: "",
    color: "",
};

static NO_CATEGORY: DdxCategory = DdxCategory {
    domain: DdxDomain::Autoimmune,
    title: "",
    tagline: "",
    mechanism: "",
    diseases: &[],
    ask: &[],
    tests: &[],
    patient_fit: "",
    caveat: "",
    scenario: None,
    atlas_structure: None,
};

/// The mechanism at `index`, clamped to the last one (an empty card if there are none).
pub fn flash_mechanism(index: usize) -> &'static FlashMechanism {
    let all = flash_mechanisms();
    all.get(index.min(all.len().saturating_sub(1))).unwrap_or(&NO_MECHANISM)
}

/// The card for `domain`, else the first card (an empty card if there are none).
pub fn ddx_category(domain: DdxDomain) -> &'static DdxCategory {
    let all = ddx_categories();
    all.iter().find(|c| c.domain == domain).or(all.first()).unwrap_or(&NO_CATEGORY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_tree_matches_the_lane_and_animation_indices() {
        use crate::content::check_section;
        check_section::<DdxDomainDef>(&DdxDomain::ALL.map(DdxDomain::id));
        check_section::<DdxCategoryDef>(&DdxDomain::ALL.map(DdxDomain::id));
        check_section::<DdxLaneDef>(&["episodic-monocular", "stepwise-scotomas", "homonymous-sudden"]);
        check_section::<FlashMechanismDef>(&["vasospasm", "cortical-csd", "vitreoretinal", "occipital-tia"]);
        for c in ddx_categories().iter() {
            assert!(c.scenario.is_none_or(|id| crate::VISION_SCENARIOS.contains(&id)));
            assert!(c.atlas_structure.is_none_or(|id| crate::structure(id).is_some()));
        }
        for m in flash_mechanisms().iter() {
            assert!(m.scenario.is_none_or(|id| crate::VISION_SCENARIOS.contains(&id)));
            assert!(crate::structure(m.atlas_structure).is_some());
        }
    }

    /// MATH-11: the third answer was ignored, so a dark episode matched "positive shimmer".
    #[test]
    fn all_twelve_answers_have_their_own_reading() {
        let mut seen = std::collections::BTreeSet::new();
        for seen_by in [SeenBy::OneEye, SeenBy::SameSide, SeenBy::Unsure] {
            for brief in [true, false] {
                for positive in [true, false] {
                    let answers = Answers { seen_by, brief, positive };
                    let m = ddx_match(answers).unwrap_or_else(|| panic!("no reading for {answers:?}"));
                    assert!(seen.insert(m.title), "{} is used twice", m.title);
                    let lane = m.lane.map(|i| ddx_lanes()[i].id);
                    let expected = match (seen_by, brief, positive) {
                        (SeenBy::OneEye, true, true) => Some("episodic-monocular"),
                        (SeenBy::OneEye, false, false) => Some("stepwise-scotomas"),
                        (SeenBy::SameSide, _, false) => Some("homonymous-sudden"),
                        _ => None,
                    };
                    assert_eq!(lane, expected, "{answers:?}");
                    // A branch that names a sign never matches the opposite answer.
                    if let Some(i) = m.lane {
                        let pattern = ddx_lanes()[i].pattern;
                        assert_eq!(pattern.contains("positive"), positive, "{answers:?}: {pattern}");
                        assert_eq!(pattern.contains("negative"), !positive, "{answers:?}: {pattern}");
                    }
                    // Loss of vision that could be a TIA or stroke is never presented as routine.
                    let ischaemic = !positive && (brief || seen_by != SeenBy::OneEye);
                    assert!(m.urgent || !ischaemic, "{answers:?} must be urgent");
                }
            }
        }
        assert_eq!(catalogue::<DdxMatchDef>().iter().count(), 12);
        let aura = ddx_match(Answers { seen_by: SeenBy::SameSide, brief: true, positive: true }).unwrap();
        assert!(aura.text.contains("migraine aura") && aura.text.contains("stroke") && !aura.urgent);
    }

    #[test]
    fn ddx_domains_cover_the_requested_areas_and_are_unique() {
        let mut ids = std::collections::BTreeSet::new();
        for d in DdxDomain::ALL {
            assert!(ids.insert(d.id()));
            assert!(!d.label().is_empty());
            assert!(d.color().starts_with('#'));
        }
        for need in ["autoimmune", "blood", "virus", "cancer", "bacteria", "genetics"] {
            assert!(ids.contains(need), "missing domain {need}");
        }
        assert_eq!(ddx_categories().len(), 7);
        for c in ddx_categories() {
            assert!(!c.mechanism.is_empty());
            assert!(!c.tests.is_empty());
            assert!(!c.ask.is_empty());
            assert!(!c.diseases.is_empty());
            assert!(!c.caveat.is_empty());
        }
    }

    #[test]
    fn tree_lanes_and_flash_mechanisms_are_complete() {
        assert_eq!(ddx_lanes().len(), 3);
        for lane in ddx_lanes() {
            assert!(!lane.question.is_empty());
            assert!(!lane.categories.is_empty());
        }
        for lane in ddx_lanes() {
            for d in lane.categories {
                assert!(ddx_categories().iter().any(|c| c.domain == *d));
            }
        }
        for (i, m) in flash_mechanisms().iter().enumerate() {
            assert_eq!(flash_mechanism(i).id, m.id);
            assert!(!m.pathway.is_empty());
            assert!(!m.why.is_empty());
            assert!(!m.clue.is_empty());
            assert!(!m.caveat.is_empty());
        }
        let vaso = flash_mechanism(0);
        assert!(vaso.pathway_step.contains("monocular") || vaso.perception_step.contains("one eye"));
        let csd = flash_mechanism(1);
        assert!(csd.pathway_step.contains("homonymous"));
    }

    #[test]
    fn half_field_event_and_flash_geometry_are_consistent() {
        // One canonical fact: duration and recovery of the homonymous event are unknown.
        let lane_c = ddx_lanes().iter().find(|l| l.id == "homonymous-sudden").unwrap();
        assert!(!lane_c.question.contains("stay that way"));
        assert!(lane_c.summary.contains("duration and degree of recovery are unknown"));
        assert!(!lane_c.pattern.contains("persistent"));
        let tia = flash_mechanisms().iter().find(|m| m.id == "occipital-tia").unwrap();
        assert!(tia.perception_step.contains("A TIA resolves"));
        // Vasospasm is a candidate mechanism, not "the" explanation.
        assert!(flash_mechanism(0).title.contains("candidate mechanism"));
        // Traction on NASAL peripheral retina is seen in the TEMPORAL field.
        let traction = flash_mechanisms().iter().find(|m| m.id == "vitreoretinal").unwrap();
        assert!(traction.cortex_step.contains("NASAL peripheral retina"));
        assert!(traction.cortex_step.contains("TEMPORAL visual field"));
        // CSD text describes the accelerating (cortical-magnification) border, not a linear rate.
        assert!(!flash_mechanism(1).cortex_step.contains("2.5°"));
    }
}
