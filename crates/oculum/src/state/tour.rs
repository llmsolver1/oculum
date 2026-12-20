//! The eye workspace's guided tour. Each step is content in the `learning` pack (section
//! `learning_tour`): its words plus the view it sets up, named by the keys the code switches on
//! (`Mode`, `ScenarioId::as_str`, `CameraPreset`, …).

use oculum_content::{Content, Text, catalogue, derive};
use oculum_vision::{AuraMode, Eye, MonocularEye, ScenarioId};
use serde::{Deserialize, Serialize};

use super::{CameraPreset, Mode, VisionScene};

/// One tour step as the app applies it.
pub struct TourStep {
    pub title: &'static str,
    pub body: &'static str,
    pub mode: Mode,
    pub scenario_id: ScenarioId,
    pub scenario_t: Option<f64>,
    pub aura_mode: Option<AuraMode>,
    pub scenario_eye: Option<MonocularEye>,
    pub camera_preset: Option<CameraPreset>,
    pub cutaway: Option<f32>,
    pub explode: Option<f32>,
    pub light: Option<f32>,
    pub accommodation: Option<f32>,
    pub vision_scene: Option<VisionScene>,
    pub eye: Option<Eye>,
    pub scene_fov: Option<i32>,
    pub axial_length_mm: Option<f64>,
}

/// One tour step as written in the pack. Unset fields leave that part of the view alone
/// (or use the scenario's default).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TourStepDef {
    pub key: String,
    pub title: Text,
    pub body: Text,
    pub mode: Mode,
    /// `ScenarioId::as_str`.
    pub scenario: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_t: Option<f64>,
    /// `AuraMode::as_str`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aura: Option<String>,
    /// `"OD"` or `"OS"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_eye: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutaway: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explode: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accommodation: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vision_scene: Option<VisionScene>,
    /// `"OD"`, `"OS"` or `"OU"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eye: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_fov: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axial_length_mm: Option<f64>,
}

impl Content for TourStepDef {
    const SECTION: &'static str = "learning_tour";
    fn key(&self) -> &str {
        &self.key
    }
}

/// An optional key that must name something when present: `Some(None)` is absent, `None` is invalid.
fn parse<T>(key: &Option<String>, from: impl Fn(&str) -> Option<T>) -> Option<Option<T>> {
    key.as_deref().map_or(Some(None), |k| from(k).map(Some))
}

fn monocular(key: &str) -> Option<MonocularEye> {
    [MonocularEye::OD, MonocularEye::OS]
        .into_iter()
        .find(|e| e.as_str() == key)
}

fn step(d: &'static TourStepDef, text: impl Fn(&'static Text) -> &'static str) -> Option<TourStep> {
    Some(TourStep {
        title: text(&d.title),
        body: text(&d.body),
        mode: d.mode,
        scenario_id: ScenarioId::parse(&d.scenario)?,
        scenario_t: d.scenario_t,
        aura_mode: parse(&d.aura, AuraMode::parse)?,
        scenario_eye: parse(&d.scenario_eye, monocular)?,
        camera_preset: d.camera,
        cutaway: d.cutaway,
        explode: d.explode,
        light: d.light,
        accommodation: d.accommodation,
        vision_scene: d.vision_scene,
        eye: parse(&d.eye, Eye::parse)?,
        scene_fov: d.scene_fov,
        axial_length_mm: d.axial_length_mm,
    })
}

struct Tour(Vec<TourStep>);

/// The tour's steps in pack order. A step with an unknown key is left out (and a test fails).
pub fn tour_steps() -> &'static [TourStep] {
    &derive(|reg| {
        Tour(
            catalogue::<TourStepDef>()
                .iter()
                .filter_map(|d| step(d, |t| reg.text(t)))
                .collect(),
        )
    })
    .0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tour_step_loads_with_its_text() {
        let defs = catalogue::<TourStepDef>();
        assert!(defs.errors().is_empty(), "{:?}", defs.errors());
        assert_eq!(
            defs.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(),
            [
                "a-24-mm-universe",
                "lights-first-surfaces",
                "retina-its-blood-supply",
                "ten-years-of-dead-pixels",
                "when-an-artery-spasms",
                "the-shimmering-border",
                "the-half-vision-morning",
                "vzv-susac-the-suspect-list",
                "a-speculative-immune-attack",
                "how-the-eye-focuses",
                "what-the-patient-sees",
            ]
        );
        assert_eq!(
            tour_steps().len(),
            defs.len(),
            "a tour step names an unknown key"
        );
        for s in tour_steps() {
            assert!(!s.title.is_empty() && !s.body.is_empty());
        }
        assert_eq!(tour_steps()[0].title, "A 24 mm universe");
        assert_eq!(tour_steps()[0].camera_preset, Some(CameraPreset::Home));
    }
}
