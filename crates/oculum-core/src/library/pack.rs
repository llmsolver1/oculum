//! The `library` pack's item types (`apps/web/packs/library/pack.json`). Prose is `Text`
//! (`"@library.…"` keys into `text/en.json`); ids and colours are literal.

use oculum_content::{Content, Text};
use serde::{Deserialize, Serialize};

use super::{ConditionCategory, Urgency};

/// Words and colour for a [`ConditionCategory`] (section `library_categories`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CategoryDef {
    pub key: String,
    pub label: Text,
    /// `#rrggbb`.
    pub color: String,
}

impl Content for CategoryDef {
    const SECTION: &'static str = "library_categories";
    fn key(&self) -> &str {
        &self.key
    }
}

/// Words and colour for an [`Urgency`] (section `library_urgencies`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UrgencyDef {
    pub key: String,
    pub label: Text,
    /// `#rrggbb`.
    pub color: String,
}

impl Content for UrgencyDef {
    const SECTION: &'static str = "library_urgencies";
    fn key(&self) -> &str {
        &self.key
    }
}

/// One step of a disease-evolution timeline.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StageDef {
    pub t_label: Text,
    pub description: Text,
    /// Eye structure keys to highlight at this step.
    pub structures: Vec<String>,
}

/// A condition card (section `library_conditions`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConditionDef {
    pub key: String,
    pub name: Text,
    pub category: ConditionCategory,
    pub urgency: Urgency,
    pub first_principles: Text,
    pub phenomenology: Text,
    pub time_course: Text,
    pub discriminators: Vec<Text>,
    /// Keys of `library_home_tests`.
    pub home_tests: Vec<String>,
    pub clinic_tests: Vec<Text>,
    pub red_flags: Vec<Text>,
    pub expert_pearls: Vec<Text>,
    /// Eye structure keys.
    pub structures: Vec<String>,
    /// Closest vision scenario key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario: Option<String>,
    pub evolution: Vec<StageDef>,
}

impl Content for ConditionDef {
    const SECTION: &'static str = "library_conditions";
    fn key(&self) -> &str {
        &self.key
    }
}

/// One possible result of a home test.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TestResultDef {
    pub finding: Text,
    pub meaning: Text,
    /// Condition keys this result makes more likely.
    pub points_to: Vec<String>,
}

/// A safe self-check (section `library_home_tests`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HomeTestDef {
    pub key: String,
    pub name: Text,
    pub how_to: Vec<Text>,
    pub what_it_discriminates: Text,
    pub interpretation: Vec<TestResultDef>,
    pub safety_note: Text,
}

impl Content for HomeTestDef {
    const SECTION: &'static str = "library_home_tests";
    fn key(&self) -> &str {
        &self.key
    }
}

/// The disclaimer and emergency red flags shown with the home tests (section `library_notices`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoticeDef {
    pub key: String,
    pub disclaimer: Text,
    pub emergency_red_flags: Vec<Text>,
}

impl Content for NoticeDef {
    const SECTION: &'static str = "library_notices";
    fn key(&self) -> &str {
        &self.key
    }
}

/// Each shift is an ordered pair of condition key and nudge (−3 … +3).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnswerDef {
    pub label: Text,
    pub shifts: Vec<(String, i8)>,
}

/// A structured history question (section `library_questions`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuestionDef {
    pub key: String,
    pub question: Text,
    pub why_it_matters: Text,
    pub answers: Vec<AnswerDef>,
}

impl Content for QuestionDef {
    const SECTION: &'static str = "library_questions";
    fn key(&self) -> &str {
        &self.key
    }
}

/// One ranked root-cause candidate of a case analysis.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RankedCauseDef {
    pub rank: u8,
    pub condition_id: String,
    pub standing: Text,
    pub reasoning: Text,
    pub supports: Vec<Text>,
    pub against: Vec<Text>,
    pub best_next_test: Text,
}

/// One level of the visual signal chain.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SignalLevelDef {
    pub level: Text,
    pub structures: Vec<String>,
    pub normal: Text,
    /// Condition keys whose false signal originates at this level.
    pub injected_by: Vec<String>,
    pub prediction: Text,
}

/// First-principles reasoning about one case (section `library_analyses`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnalysisDef {
    pub key: String,
    pub title: Text,
    pub disclaimer: Text,
    pub key_facts: Vec<Text>,
    pub ranked: Vec<RankedCauseDef>,
    pub generation_narrative: Text,
    pub signal_chain: Vec<SignalLevelDef>,
    pub top_candidate: String,
    pub top_evolution: Vec<StageDef>,
    pub next_steps: Vec<Text>,
}

impl Content for AnalysisDef {
    const SECTION: &'static str = "library_analyses";
    fn key(&self) -> &str {
        &self.key
    }
}
