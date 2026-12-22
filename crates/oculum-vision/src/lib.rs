//! Deterministic visual-field engine and pathology scenario programs for OCULUM.
//!
//! The same field equations drive perimetry-style maps, first-person scene compositing, retinal
//! overlays and the numeric metrics. Everything here is pure safe Rust (no DOM / fonts / GPU) so
//! it compiles natively and to wasm32 unchanged.

#![forbid(unsafe_code)]

pub mod baseline;
pub mod field;
pub mod math;
pub mod overlay;
pub mod pack;
pub mod programs;
pub mod scenarios;
pub mod types;

pub use baseline::{
    BASELINE_OD, BASELINE_OS, BASELINE_YEAR_MAX, BASELINE_YEAR_MIN, baseline_lesions,
    make_baseline_model,
};
pub use field::{
    APPEAR_YEARS, AURA_BAND_MM, AURA_RECOVER_MM, AURA_RECOVERY_LAG_MIN, AURA_RISE_MM, AURA_SPEED_MM_PER_MIN,
    BLIND_SPOT_FEATHER, BLIND_SPOT_RX, BLIND_SPOT_RY, CORTICAL_MAGNIFICATION_E2_DEG, CORTICAL_MAGNIFICATION_K_MM,
    aura_border_radius_deg, aura_depression, aura_front_mm, aura_front_visibility, binocular_metrics,
    blind_spot_attenuation, blind_spot_for, cortical_eccentricity_deg, cortical_mm, evaluate_binocular, evaluate_eye,
    evaluate_field, field_metrics, field_metrics_at, field_to_fundus, fundus_to_field, inside_normal_field,
    natural_limit_deg, sample_binocular, sample_field, sample_field_bounds, vasospasm_envelope, vasospasm_residual,
};
pub use math::{SHIMMER_HZ, clamp, hash1, make_rng, shimmer, smoothstep, wrap_deg, Rng};
pub use overlay::{
    CorticalMark, EyeOverlay, MarkShape, MarkTone, OVERLAY_WORDS, RetinalArtery, RetinalMark, VesselMark, VesselState,
    retinal_marks,
};
pub use programs::{
    ScenarioFrame, ScenarioFrameOptions, clamp_scenario_t, compute_scenario_frame, format_time_label,
    frame_for_scenario, try_compute_scenario_frame,
};
pub use scenarios::{
    scenarios, SCENARIO_IDS, Scenario, scenario_by_id, scenario_by_str, scenario_index,
};
pub use types::{
    AuraDynamics, AuraMode, Eye, FIELD_BOUNDS, FieldGrid, FieldMetrics, FieldModel, FieldSample,
    HemifieldDefect, LesionKind, MonocularEye,
    RETINAL_FIELD_DEG_PER_MM, RingDefect, ScenarioId, ScenarioTier, Scotoma, SectorDefect, Side,
    TimeKind, TimeModel, VasospasmDynamics, Vec2,
};
