//! Structured case dossier for the patient eye narrative.
//!
//! The dossier deliberately separates what is documented, what the patient reports, what is
//! inferred and what is speculative. Nothing here is a diagnosis or medical advice.

#![allow(clippy::struct_excessive_bools)]

mod pack;
use crate::content::{slice, texts};
use oculum_content::{Registry, Text, catalogue, tr};
pub use pack::*;

use serde::{Deserialize, Serialize};

/// Evidence tier used for hypotheses and scenario badges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EvidenceTier {
    Case,
    Plausible,
    Speculative,
    Comparator,
}

impl EvidenceTier {
    pub const ALL: [EvidenceTier; 4] =
        [EvidenceTier::Case, EvidenceTier::Plausible, EvidenceTier::Speculative, EvidenceTier::Comparator];

    pub const fn id(self) -> &'static str {
        match self {
            EvidenceTier::Case => "case",
            EvidenceTier::Plausible => "plausible",
            EvidenceTier::Speculative => "speculative",
            EvidenceTier::Comparator => "comparator",
        }
    }

    /// Human label used on dossier badges (`case-reported` for narrative evidence).
    pub fn label(self) -> &'static str {
        catalogue::<EvidenceTierDef>().get(self.id()).map_or(self.id(), |d| tr(&d.label))
    }

    pub fn color(self) -> &'static str {
        catalogue::<EvidenceTierDef>().get(self.id()).map_or("#888888", |d| d.color.as_str())
    }
}

/// How a timeline item is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EvidenceKind {
    Documented,
    Reported,
    Inference,
    Model,
    Unknown,
}

impl EvidenceKind {
    pub const fn id(self) -> &'static str {
        match self {
            EvidenceKind::Documented => "documented",
            EvidenceKind::Reported => "reported",
            EvidenceKind::Inference => "inference",
            EvidenceKind::Model => "model",
            EvidenceKind::Unknown => "unknown",
        }
    }

    pub fn label(self) -> &'static str {
        catalogue::<EvidenceKindDef>().get(self.id()).map_or(self.id(), |d| tr(&d.label))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TimelineCategory {
    Exposure,
    Eye,
    Surgery,
    Infection,
    PostCovid,
    Acute,
    Context,
}

impl TimelineCategory {
    pub const fn id(self) -> &'static str {
        match self {
            TimelineCategory::Exposure => "exposure",
            TimelineCategory::Eye => "eye",
            TimelineCategory::Surgery => "surgery",
            TimelineCategory::Infection => "infection",
            TimelineCategory::PostCovid => "post-covid",
            TimelineCategory::Acute => "acute",
            TimelineCategory::Context => "context",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InvestigationStatus {
    ReportedNormal,
    Unknown,
    NotDone,
    ReportedPositive,
}

impl InvestigationStatus {
    pub const fn id(self) -> &'static str {
        match self {
            InvestigationStatus::ReportedNormal => "reported-normal",
            InvestigationStatus::Unknown => "unknown",
            InvestigationStatus::NotDone => "not-done",
            InvestigationStatus::ReportedPositive => "reported-positive",
        }
    }

    pub fn label(self) -> &'static str {
        catalogue::<InvestigationStatusDef>().get(self.id()).map_or(self.id(), |d| tr(&d.label))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Patient {
    pub identifier: &'static str,
    pub age_years: u8,
    pub sex: &'static str,
    pub ethnicity: &'static str,
    pub context: &'static str,
    pub demographics_note: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct SnapshotChip {
    pub label: &'static str,
    pub value: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct TimelineEvent {
    pub id: &'static str,
    pub sort_key: &'static str,
    pub date_label: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    pub evidence: EvidenceKind,
    pub category: TimelineCategory,
    pub highlight: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Hypothesis {
    pub id: &'static str,
    pub title: &'static str,
    pub short_title: &'static str,
    pub tier: EvidenceTier,
    pub summary: &'static str,
    pub fit: &'static [&'static str],
    pub gaps: &'static [&'static str],
    pub tests: &'static [&'static str],
    pub scenario_id: Option<&'static str>,
    pub tags: &'static [&'static str],
}

#[derive(Clone, Copy, Debug)]
pub struct Investigation {
    pub name: &'static str,
    pub status: InvestigationStatus,
    pub note: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct RedFlag {
    pub sign: &'static str,
    pub action: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct OpenQuestion {
    pub id: &'static str,
    pub category: &'static str,
    pub question: &'static str,
    pub why: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct SymptomCluster {
    pub title: &'static str,
    pub items: &'static [&'static str],
    pub interpretation: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct AnalysisCard {
    pub label: &'static str,
    pub detail: &'static str,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ExposureAnalysis {
    pub intro: &'static str,
    pub scenarios: &'static [AnalysisCard],
    pub unknowns: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct VzvAnalysis {
    pub intro: &'static str,
    pub possibilities: &'static [AnalysisCard],
    pub unknowns: &'static [&'static str],
    pub bottom_line: &'static str,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Oct2026 {
    pub summary: &'static str,
    pub considerations: &'static [&'static str],
}

/// Complete structured dossier rendered in the Case tab.
#[derive(Clone, Copy, Debug, Default)]
pub struct CaseDossier {
    pub patient: Patient,
    pub summary: &'static str,
    pub disclaimer: &'static str,
    pub snapshot_chips: &'static [SnapshotChip],
    pub timeline: &'static [TimelineEvent],
    pub hypotheses: &'static [Hypothesis],
    pub investigations: &'static [Investigation],
    pub red_flags: &'static [RedFlag],
    pub open_questions: &'static [OpenQuestion],
    pub symptom_clusters: &'static [SymptomCluster],
    pub exposure_analysis: ExposureAnalysis,
    pub vzv_analysis: VzvAnalysis,
    pub oct_2026: Oct2026,
}

/// The dossier record for one pack item.
fn build(reg: &'static Registry, d: &'static CaseDossierDef) -> CaseDossier {
    let s = move |t: &'static Text| reg.text(t);
    let list = move |v: &'static [Text]| texts(reg, v);
    let cards = move |v: &'static [AnalysisCardDef]| {
        slice(v.iter().map(|c| AnalysisCard { label: s(&c.label), detail: s(&c.detail) }))
    };
    let p = &d.patient;
    CaseDossier {
        patient: Patient {
            identifier: s(&p.identifier),
            age_years: p.age_years,
            sex: s(&p.sex),
            ethnicity: s(&p.ethnicity),
            context: s(&p.context),
            demographics_note: s(&p.demographics_note),
        },
        summary: s(&d.summary),
        disclaimer: s(&d.disclaimer),
        snapshot_chips: slice(
            d.snapshot_chips.iter().map(|c| SnapshotChip { label: s(&c.label), value: s(&c.value) }),
        ),
        timeline: slice(d.timeline.iter().map(|e| TimelineEvent {
            id: &e.id,
            sort_key: &e.sort_key,
            date_label: s(&e.date_label),
            title: s(&e.title),
            detail: s(&e.detail),
            evidence: e.evidence,
            category: e.category,
            highlight: e.highlight,
        })),
        hypotheses: slice(d.hypotheses.iter().map(|h| Hypothesis {
            id: &h.id,
            title: s(&h.title),
            short_title: s(&h.short_title),
            tier: h.tier,
            summary: s(&h.summary),
            fit: list(&h.fit),
            gaps: list(&h.gaps),
            tests: list(&h.tests),
            scenario_id: h.scenario_id.as_deref(),
            tags: list(&h.tags),
        })),
        investigations: slice(d.investigations.iter().map(|i| Investigation {
            name: s(&i.name),
            status: i.status,
            note: s(&i.note),
        })),
        red_flags: slice(d.red_flags.iter().map(|r| RedFlag { sign: s(&r.sign), action: s(&r.action) })),
        open_questions: slice(d.open_questions.iter().map(|q| OpenQuestion {
            id: &q.id,
            category: s(&q.category),
            question: s(&q.question),
            why: s(&q.why),
        })),
        symptom_clusters: slice(d.symptom_clusters.iter().map(|c| SymptomCluster {
            title: s(&c.title),
            items: list(&c.items),
            interpretation: s(&c.interpretation),
        })),
        exposure_analysis: ExposureAnalysis {
            intro: s(&d.exposure_analysis.intro),
            scenarios: cards(&d.exposure_analysis.scenarios),
            unknowns: list(&d.exposure_analysis.unknowns),
        },
        vzv_analysis: VzvAnalysis {
            intro: s(&d.vzv_analysis.intro),
            possibilities: cards(&d.vzv_analysis.possibilities),
            unknowns: list(&d.vzv_analysis.unknowns),
            bottom_line: s(&d.vzv_analysis.bottom_line),
        },
        oct_2026: Oct2026 {
            summary: s(&d.oct_2026.summary),
            considerations: list(&d.oct_2026.considerations),
        },
    }
}

/// The patient dossier, resolved once per registry version. Missing content leaves empty lists.
#[must_use]
pub fn dossier() -> &'static CaseDossier {
    oculum_content::derive(|reg| {
        catalogue::<CaseDossierDef>().get("patient").map(|d| build(reg, d)).unwrap_or_default()
    })
}

/// Hypotheses matching a tier, or all hypotheses for `None`.
#[must_use]
pub fn hypotheses_by_tier(tier: Option<EvidenceTier>) -> Vec<&'static Hypothesis> {
    dossier().hypotheses.iter().filter(|h| tier.is_none_or(|t| h.tier == t)).collect()
}

/// Look up a hypothesis by identifier (e.g. `"H1"`).
#[must_use]
pub fn hypothesis_by_id(id: &str) -> Option<&'static Hypothesis> {
    dossier().hypotheses.iter().find(|h| h.id == id)
}

/// Timeline sorted lexicographically by its ISO-like `sort_key`.
#[must_use]
pub fn sorted_timeline() -> Vec<&'static TimelineEvent> {
    let mut items: Vec<_> = dossier().timeline.iter().collect();
    items.sort_by(|a, b| a.sort_key.cmp(b.sort_key));
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_case_sections_and_references() {
        use crate::content::check_section;
        let errors = oculum_content::Registry::embedded().check();
        assert!(errors.is_empty(), "{errors:?}");
        check_section::<EvidenceTierDef>(&EvidenceTier::ALL.map(EvidenceTier::id));
        check_section::<EvidenceKindDef>(&["documented", "reported", "inference", "model", "unknown"]);
        check_section::<InvestigationStatusDef>(&[
            "reported-normal",
            "unknown",
            "not-done",
            "reported-positive",
        ]);
        check_section::<CaseDossierDef>(&["patient"]);
        let d = dossier();
        assert_eq!(d.timeline.len(), 10);
        assert_eq!(d.hypotheses.len(), 12);
        assert_eq!(d.investigations.len(), 17);
        assert_eq!(d.open_questions.len(), 9);
        assert!(d.timeline.windows(2).all(|p| p[0].sort_key <= p[1].sort_key));
        let mut ids = std::collections::BTreeSet::new();
        for event in d.timeline {
            assert!(ids.insert(event.id));
            assert!(oculum_content::catalogue::<EvidenceKindDef>().get(event.evidence.id()).is_some());
        }
        for (i, h) in d.hypotheses.iter().enumerate() {
            assert_eq!(h.id, format!("H{}", i + 1));
            if let Some(id) = h.scenario_id {
                assert!(crate::VISION_SCENARIOS.contains(&id), "{id}");
            }
        }
        for item in d.investigations {
            assert!(oculum_content::catalogue::<InvestigationStatusDef>().get(item.status.id()).is_some());
        }
        for (i, q) in d.open_questions.iter().enumerate() {
            assert_eq!(q.id, format!("Q{}", i + 1));
        }
    }

    #[test]
    fn dossier_counts_and_timeline_order_are_consistent() {
        let d = dossier();
        assert_eq!(d.patient.identifier, "Patient");
        assert_eq!(d.patient.age_years, 30);
        assert!(d.timeline.len() >= 10);
        let sorted = sorted_timeline();
        for pair in sorted.windows(2) {
            assert!(pair[0].sort_key <= pair[1].sort_key);
        }
        assert!(d.hypotheses.len() >= 12);
        assert!(hypotheses_by_tier(Some(EvidenceTier::Plausible)).len() >= 3);
        assert!(hypotheses_by_tier(Some(EvidenceTier::Speculative)).len() >= 2);
        assert_eq!(d.hypotheses.len(), hypotheses_by_tier(None).len());
        for h in d.hypotheses {
            assert!(EvidenceTier::ALL.iter().any(|t| t.id() == h.tier.id()));
            assert!(!h.fit.is_empty(), "{} lacks fit", h.id);
            assert!(!h.gaps.is_empty(), "{} lacks gaps", h.id);
            assert!(!h.tests.is_empty(), "{} lacks tests", h.id);
        }
        assert_eq!(hypothesis_by_id("H1").unwrap().scenario_id, Some("vasospasm"));
        assert!(hypothesis_by_id("H99").is_none());
        assert!(d.red_flags.len() >= 5);
        assert!(!d.disclaimer.is_empty());
    }
}
