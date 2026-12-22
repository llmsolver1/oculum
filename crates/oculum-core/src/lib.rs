//! Core anatomy and case dossier data for OCULUM.
//!
//! For teaching only.

#![forbid(unsafe_code)]

pub mod anatomy;
pub mod case;
mod content;
pub mod ddx;
pub mod library;

pub use anatomy::{
    AnatomyStructure, AnatomySystem, EyeStructureDef, EyeSystemDef, STRUCTURE_IDS, SYSTEM_IDS,
    SystemId, search_structures, structure, structures, structures_in_system, systems,
};
pub use case::{
    CaseDossier, EvidenceKind, EvidenceTier, Hypothesis, Investigation, InvestigationStatus, OpenQuestion,
    RedFlag, TimelineCategory, TimelineEvent, dossier,
};
pub use ddx::{
    Answers, DdxCategory, DdxDomain, DdxLane, DdxMatch, FlashMechanism, SeenBy, ddx_categories, ddx_category,
    ddx_lanes, ddx_match, flash_mechanism, flash_mechanisms,
};
pub use library::{
    Answer, CaseQuestion, Condition, ConditionCategory, HomeTest, PatientCaseAnalysis, RankedCause,
    SignalLevel, Stage, TestResult, Urgency, VISION_SCENARIOS, case_question, case_questions, condition,
    conditions, conditions_in_category, emergency_red_flags, home_test, home_test_disclaimer, home_tests,
    patient_case_analysis, score_answers,
};
