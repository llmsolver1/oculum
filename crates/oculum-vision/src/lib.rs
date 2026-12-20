//! Deterministic visual-field engine and pathology scenario programs for OCULUM.
//!
//! The same field equations drive perimetry-style maps, first-person scene compositing, retinal
//! overlays and the numeric metrics. Everything here is pure safe Rust (no DOM / fonts / GPU) so
//! it compiles natively and to wasm32 unchanged.

#![forbid(unsafe_code)]

pub mod baseline;
pub mod field;
pub mod math;
pub mod pack;
pub mod programs;
pub mod scenarios;
pub mod types;

pub use baseline::{
    BASELINE_OD, BASELINE_OS, BASELINE_YEAR_MAX, BASELINE_YEAR_MIN, baseline_lesions,
    make_baseline_model,
};
pub use field::{
    AURA_RECOVERY_LAG_MIN, CORTICAL_MAGNIFICATION_E2_DEG, CORTICAL_MAGNIFICATION_K_MM,
    aura_border_radius_deg, aura_front_visibility, aura_trailing_radius_deg,
    BLIND_SPOT_FEATHER, BLIND_SPOT_RX, BLIND_SPOT_RY, binocular_metrics, blind_spot_attenuation,
    blind_spot_for, evaluate_binocular, evaluate_eye, evaluate_field, field_metrics,
    field_to_retinal, field_to_retinal_arc_mm, inside_normal_field, natural_limit_deg,
    retinal_to_field, sample_binocular, sample_field, sample_field_bounds,
};
pub use math::{clamp, hash1, make_rng, smoothstep, sparkle, wrap_deg, Rng};
pub use programs::{
    ScenarioFrame, ScenarioFrameOptions, clamp_scenario_t, compute_scenario_frame,
    format_time_label, frame_for_scenario, try_compute_scenario_frame, vasospasm_envelope, vasospasm_residual,
};
pub use scenarios::{
    scenarios, SCENARIO_IDS, Scenario, scenario_by_id, scenario_by_str, scenario_index,
};
pub use types::{
    AuraDynamics, AuraMode, Eye, FIELD_BOUNDS, FieldGrid, FieldMetrics, FieldModel, FieldSample,
    HemifieldDefect, LesionKind, MonocularEye, OverlaySpec, ParticleRegion, ParticleSpecies,
    RETINAL_FIELD_DEG_PER_MM, RingDefect, ScenarioId, ScenarioTier, Scotoma, SectorDefect, Side,
    TimeKind, TimeModel, VasospasmDynamics, Vec2, VesselId,
};
