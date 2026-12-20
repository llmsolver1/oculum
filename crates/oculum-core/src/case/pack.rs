//! The `case` pack's dossier types (`apps/web/packs/case/pack.json`, section `case_dossiers`).
//! Prose is `Text` (`"@case.…"` keys into `text/en.json`); ids and sort keys are literal.

use oculum_content::{Content, Text};
use serde::{Deserialize, Serialize};

use super::{EvidenceKind, EvidenceTier, InvestigationStatus, TimelineCategory};

/// Words and colour for an [`EvidenceTier`] (section `case_evidence_tiers`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvidenceTierDef {
    pub key: String,
    pub label: Text,
    /// `#rrggbb`.
    pub color: String,
}

impl Content for EvidenceTierDef {
    const SECTION: &'static str = "case_evidence_tiers";
    fn key(&self) -> &str {
        &self.key
    }
}

/// Words for an [`EvidenceKind`] (section `case_evidence_kinds`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvidenceKindDef {
    pub key: String,
    pub label: Text,
}

impl Content for EvidenceKindDef {
    const SECTION: &'static str = "case_evidence_kinds";
    fn key(&self) -> &str {
        &self.key
    }
}

/// Words for an [`InvestigationStatus`] (section `case_investigation_statuses`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InvestigationStatusDef {
    pub key: String,
    pub label: Text,
}

impl Content for InvestigationStatusDef {
    const SECTION: &'static str = "case_investigation_statuses";
    fn key(&self) -> &str {
        &self.key
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PatientDef {
    pub identifier: Text,
    pub age_years: u8,
    pub sex: Text,
    pub ethnicity: Text,
    pub context: Text,
    pub demographics_note: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapshotChipDef {
    pub label: Text,
    pub value: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimelineEventDef {
    pub id: String,
    /// ISO-like key the timeline is sorted by.
    pub sort_key: String,
    pub date_label: Text,
    pub title: Text,
    pub detail: Text,
    pub evidence: EvidenceKind,
    pub category: TimelineCategory,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub highlight: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HypothesisDef {
    pub id: String,
    pub title: Text,
    pub short_title: Text,
    pub tier: EvidenceTier,
    pub summary: Text,
    pub fit: Vec<Text>,
    pub gaps: Vec<Text>,
    pub tests: Vec<Text>,
    /// Vision scenario key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_id: Option<String>,
    pub tags: Vec<Text>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InvestigationDef {
    pub name: Text,
    pub status: InvestigationStatus,
    pub note: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RedFlagDef {
    pub sign: Text,
    pub action: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenQuestionDef {
    pub id: String,
    pub category: Text,
    pub question: Text,
    pub why: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SymptomClusterDef {
    pub title: Text,
    pub items: Vec<Text>,
    pub interpretation: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnalysisCardDef {
    pub label: Text,
    pub detail: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExposureAnalysisDef {
    pub intro: Text,
    pub scenarios: Vec<AnalysisCardDef>,
    pub unknowns: Vec<Text>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VzvAnalysisDef {
    pub intro: Text,
    pub possibilities: Vec<AnalysisCardDef>,
    pub unknowns: Vec<Text>,
    pub bottom_line: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Oct2026Def {
    pub summary: Text,
    pub considerations: Vec<Text>,
}

/// A complete case dossier (section `case_dossiers`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CaseDossierDef {
    pub key: String,
    pub patient: PatientDef,
    pub summary: Text,
    pub disclaimer: Text,
    pub snapshot_chips: Vec<SnapshotChipDef>,
    pub timeline: Vec<TimelineEventDef>,
    pub hypotheses: Vec<HypothesisDef>,
    pub investigations: Vec<InvestigationDef>,
    pub red_flags: Vec<RedFlagDef>,
    pub open_questions: Vec<OpenQuestionDef>,
    pub symptom_clusters: Vec<SymptomClusterDef>,
    pub exposure_analysis: ExposureAnalysisDef,
    pub vzv_analysis: VzvAnalysisDef,
    pub oct_2026: Oct2026Def,
}

impl Content for CaseDossierDef {
    const SECTION: &'static str = "case_dossiers";
    fn key(&self) -> &str {
        &self.key
    }
}
