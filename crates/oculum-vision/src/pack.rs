//! The `vision` pack's item types (`apps/web/packs/vision/pack.json`): what a reader sees about
//! each scenario. The scenario *programs* (field models, overlays, time behaviour) stay in code.

use oculum_content::{Content, Text};
use serde::{Deserialize, Serialize};

use crate::types::{Eye, ScenarioTier};

/// Words and colour for a [`ScenarioTier`] (section `vision_tiers`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TierDef {
    pub key: String,
    /// Badge label (`case-reported`).
    pub label: Text,
    /// Group heading (`Case-reported`).
    pub title: Text,
    /// `#rrggbb`.
    pub color: String,
}

impl Content for TierDef {
    const SECTION: &'static str = "vision_tiers";
    fn key(&self) -> &str {
        &self.key
    }
}

/// One legend swatch.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LegendDef {
    /// `#rrggbb`.
    pub color: String,
    pub label: Text,
}

/// A caption the scenario program shows at one phase (`"onset"`, `"peak"`…).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CaptionDef {
    pub key: String,
    pub text: Text,
}

/// What a reader sees about one scenario (section `vision_scenarios`), keyed by its
/// `ScenarioId` string.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioDef {
    pub key: String,
    pub title: Text,
    pub short_title: Text,
    pub tier: ScenarioTier,
    pub summary: Text,
    pub mechanism: Text,
    /// Eye structure keys.
    pub anatomy: Vec<String>,
    /// Label of the time slider (`"Episode clock (5–10 min)"`).
    pub time_label: Text,
    pub time_unit: Text,
    pub caveats: Vec<Text>,
    pub next_tests: Vec<Text>,
    pub active_eye_default: Eye,
    pub legend: Vec<LegendDef>,
    /// Captions by phase; the program picks the phase.
    pub captions: Vec<CaptionDef>,
}

impl Content for ScenarioDef {
    const SECTION: &'static str = "vision_scenarios";
    fn key(&self) -> &str {
        &self.key
    }
}
