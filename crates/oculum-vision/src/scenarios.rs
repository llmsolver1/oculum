//! Scenario catalog: nine teaching scenarios across evidence tiers.
//!
//! What a reader sees about a scenario (titles, summaries, caveats, legend, captions, tier words)
//! lives in the `vision` pack (`apps/web/packs/vision`). What its program needs (the time model's
//! range and speed, the aura/TIA toggle) stays here, keyed by [`ScenarioId`].

use oculum_content::{Registry, Text, catalogue, tr};

use crate::baseline::{BASELINE_YEAR_MAX, BASELINE_YEAR_MIN};
use crate::pack::ScenarioDef;
use crate::types::*;

#[derive(Clone, Copy, Debug)]
pub struct LegendItem {
    pub color: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct Scenario {
    pub id: ScenarioId,
    pub title: &'static str,
    pub short_title: &'static str,
    pub tier: ScenarioTier,
    pub summary: &'static str,
    pub mechanism: &'static str,
    pub anatomy: &'static [&'static str],
    pub time: TimeModel,
    pub caveats: &'static [&'static str],
    pub next_tests: &'static [&'static str],
    pub supports_aura_toggle: bool,
    pub active_eye_default: Eye,
    pub legend: &'static [LegendItem],
}

pub const SCENARIO_IDS: [&str; 9] = [
    "healthy",
    "baseline",
    "vasospasm",
    "migraine-aura",
    "susac",
    "vzv",
    "immune",
    "mitochondrial",
    "infectious",
];

/// The time model a scenario's program runs on (its `label` comes from the pack) and whether
/// the program implements the aura / TIA toggle.
const fn program(id: ScenarioId) -> (TimeModel, bool) {
    const fn time(kind: TimeKind, min: f64, max: f64, default_t: f64, play_speed: f64) -> TimeModel {
        TimeModel { kind, min, max, default_t, unit: "", play_speed, label: "" }
    }
    let still = time(TimeKind::Static, 0.0, 1.0, 0.0, 0.0);
    let years = time(TimeKind::Year, BASELINE_YEAR_MIN, BASELINE_YEAR_MAX, BASELINE_YEAR_MAX, 0.55);
    match id {
        ScenarioId::Healthy => (still, false),
        ScenarioId::Baseline => (years, false),
        ScenarioId::Vasospasm => (time(TimeKind::Episode, 0.0, 600.0, 180.0, 20.0), false),
        ScenarioId::MigraineAura => (time(TimeKind::Episode, 0.0, 2400.0, 1080.0, 60.0), true),
        ScenarioId::Susac => (still, false),
        ScenarioId::Vzv => (still, false),
        ScenarioId::Immune => (years, false),
        ScenarioId::Mitochondrial => (time(TimeKind::Day, 0.0, 86400.0, 28800.0, 4800.0), false),
        ScenarioId::Infectious => (still, false),
    }
}

/// One scenario's record: its program's settings plus the pack's words (or its id as a
/// placeholder title if the pack does not describe it).
fn build(reg: &'static Registry, id: ScenarioId, def: Option<&'static ScenarioDef>) -> Scenario {
    let (time, supports_aura_toggle) = program(id);
    let s = move |t: &'static Text| reg.text(t);
    let list =
        move |v: &'static [Text]| -> &'static [&'static str] { v.iter().map(s).collect::<Vec<_>>().leak() };
    match def {
        Some(d) => Scenario {
            id,
            title: s(&d.title),
            short_title: s(&d.short_title),
            tier: d.tier,
            summary: s(&d.summary),
            mechanism: s(&d.mechanism),
            anatomy: d.anatomy.iter().map(String::as_str).collect::<Vec<_>>().leak(),
            time: TimeModel { label: s(&d.time_label), unit: s(&d.time_unit), ..time },
            caveats: list(&d.caveats),
            next_tests: list(&d.next_tests),
            supports_aura_toggle,
            active_eye_default: d.active_eye_default,
            legend: d
                .legend
                .iter()
                .map(|l| LegendItem { color: &l.color, label: s(&l.label) })
                .collect::<Vec<_>>()
                .leak(),
        },
        None => Scenario {
            id,
            title: id.as_str(),
            short_title: id.as_str(),
            tier: ScenarioTier::Reference,
            summary: "",
            mechanism: "",
            anatomy: &[],
            time,
            caveats: &[],
            next_tests: &[],
            supports_aura_toggle,
            active_eye_default: Eye::OD,
            legend: &[],
        },
    }
}

/// Every scenario, one per [`ScenarioId`] in [`ScenarioId::ALL`] order, built once per
/// registry version.
struct ScenarioTables([Scenario; ScenarioId::ALL.len()]);

pub fn scenarios() -> &'static [Scenario] {
    &oculum_content::derive(|reg| {
        let defs = catalogue::<ScenarioDef>();
        ScenarioTables(ScenarioId::ALL.map(|id| build(reg, id, defs.get(id.as_str()))))
    })
    .0
}

pub fn scenario_by_id(id: ScenarioId) -> &'static Scenario {
    // `scenarios()` holds every id in declaration order.
    &scenarios()[id as usize]
}

pub fn scenario_index(id: ScenarioId) -> usize {
    id as usize
}

pub fn scenario_by_str(id: &str) -> Option<&'static Scenario> {
    ScenarioId::parse(id).map(scenario_by_id)
}

/// The caption a scenario's program shows at phase `key` (`"onset"`, `"peak"`…); the key itself
/// if the pack lacks it.
pub fn caption(id: ScenarioId, key: &'static str) -> &'static str {
    catalogue::<ScenarioDef>()
        .get(id.as_str())
        .and_then(|d| d.captions.iter().find(|c| c.key == key))
        .map_or(key, |c| tr(&c.text))
}
