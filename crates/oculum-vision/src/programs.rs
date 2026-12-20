//! Scenario programs: turn a scenario id + time into two field models, overlay descriptors,
//! captions and a formatted time label. All outputs are deterministic.

use crate::baseline::make_baseline_model;
use crate::field::{aura_border_radius_deg, aura_front_visibility, blind_spot_for};
use crate::math::{clamp, smoothstep};
use crate::scenarios::{caption, scenario_by_id};
use crate::types::*;

/* -------------------------------------------------------------------------- */
/* Time helpers                                                               */
/* -------------------------------------------------------------------------- */

pub fn clamp_scenario_t(time: &TimeModel, t: f64) -> f64 {
    if !t.is_finite() {
        return time.default_t;
    }
    t.clamp(time.min, time.max)
}

pub fn format_time_label(time: &TimeModel, t: f64) -> String {
    match time.kind {
        TimeKind::Static => "Static".to_string(),
        TimeKind::Year => {
            let rounded = if (t - t.round()).abs() < 0.05 {
                format!("{}", t.round() as i64)
            } else {
                format!("{t:.1}")
            };
            format!("Year {rounded}")
        }
        TimeKind::Episode => format!("{} / {}", fmt_min_sec(t), fmt_min_sec(time.max)),
        TimeKind::Day => format!("{} / {}", fmt_hours(t), fmt_hours(time.max)),
    }
}

fn fmt_min_sec(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn fmt_hours(seconds: f64) -> String {
    let total_min = (seconds / 60.0).max(0.0).round() as i64;
    format!("{:02}:{:02}", total_min / 60, total_min % 60)
}

pub fn vasospasm_envelope(t_sec: f64, duration_sec: f64) -> f64 {
    let t = clamp(t_sec, 0.0, duration_sec);
    let onset_end = 0.08 * duration_sec;
    let peak_end = 0.55 * duration_sec;
    let end = 0.86 * duration_sec;
    let onset = smoothstep(clamp(t / onset_end, 0.0, 1.0));
    let decay = 1.0 - smoothstep(clamp(
        (t - peak_end) / (end - peak_end).max(1e-3),
        0.0,
        1.0,
    ));
    onset * decay
}

pub fn vasospasm_residual(t_sec: f64, duration_sec: f64) -> f64 {
    let end = 0.86 * duration_sec;
    smoothstep(clamp((t_sec - end) / (duration_sec - end).max(1e-3), 0.0, 1.0))
}

/* -------------------------------------------------------------------------- */
/* Reusable field/overlay building blocks                                     */
/* -------------------------------------------------------------------------- */

struct PatSpec {
    eye: MonocularEye,
    x: f64,
    y: f64,
    rx_deg: f64,
    ry_deg: f64,
    color: &'static str,
    intensity: f64,
    pulse: bool,
}

fn pat(spec: PatSpec) -> OverlaySpec {
    OverlaySpec::RetinalPat {
        eye: spec.eye,
        x: spec.x,
        y: spec.y,
        rx_deg: spec.rx_deg,
        ry_deg: spec.ry_deg,
        color: spec.color,
        intensity: spec.intensity,
        pulse: spec.pulse,
    }
}

fn baseline_pats(eye: MonocularEye, year: f64, color: &'static str, intensity: f64) -> Vec<OverlaySpec> {
    let base = make_baseline_model(eye, year);
    base.scotomas
        .iter()
        .filter(|s| s.appear_year.is_none_or(|ay| ay <= year))
        .map(|s| {
            let color = if s.id.contains("2025") {
                "#ff6b6b"
            } else if s.id.contains("2026") {
                "#67e8f9"
            } else {
                color
            };
            pat(PatSpec {
                eye,
                x: s.center.x,
                y: s.center.y,
                rx_deg: s.rx,
                ry_deg: s.ry,
                color,
                intensity,
                pulse: false,
            })
        })
        .collect()
}

fn pats_from_scotomas(
    eye: MonocularEye,
    scotomas: &[Scotoma],
    year: f64,
    color: &'static str,
    intensity: f64,
    pulse: bool,
) -> Vec<OverlaySpec> {
    scotomas
        .iter()
        .filter(|s| s.appear_year.unwrap_or(2014.0) <= year)
        .take(10)
        .map(|s| {
            pat(PatSpec {
                eye,
                x: s.center.x,
                y: s.center.y,
                rx_deg: s.rx,
                ry_deg: s.ry,
                color,
                intensity,
                pulse,
            })
        })
        .collect()
}

/* -------------------------------------------------------------------------- */
/* Scenario-specific defect tables                                            */
/* -------------------------------------------------------------------------- */

/// Right-eye inferonasal BRAO. Inferonasal retina maps to the SUPEROTEMPORAL field (+x is temporal
/// for OD); the wedge fans up and to the right from the blind spot (20°–78°).
const SUSAC_OD_SECTOR: SectorDefect = SectorDefect {
    id: "susac-od-sector",
    apex: Vec2::new(15.0, -1.5),
    start_deg: 20.0,
    end_deg: 78.0,
    radius: 62.0,
    depth: 0.9,
    feather: 2.5,
    kind: Some(LesionKind::Ischemic),
    label: Some("Superotemporal field sector (inferonasal retinal artery)"),
};

/// Left-eye superotemporal BRAO. Superotemporal retina maps to the INFERONASAL field (inverted and
/// reversed image; for OS the nasal field is +x). The wedge therefore fans from the blind spot
/// down and to the right (275°–358°), with its upper edge along the horizontal (raphe) line just
/// below fixation so it never crosses into the superior field.
const SUSAC_OS_SECTOR: SectorDefect = SectorDefect {
    id: "susac-os-sector",
    apex: Vec2::new(-15.0, -1.5),
    start_deg: 275.0,
    end_deg: 358.0,
    radius: 50.0,
    depth: 0.86,
    feather: 2.5,
    kind: Some(LesionKind::Ischemic),
    label: Some("Inferonasal field sector (superotemporal retinal artery)"),
};

const SUSAC_OD_SPOTS: [Scotoma; 3] = [
    Scotoma::simple("susac-od-1", 6.0, -2.0, 1.3, 1.1, 0.9, 0.6),
    Scotoma::simple("susac-od-2", -10.0, 8.0, 1.5, 1.2, 0.88, 0.6),
    Scotoma::simple("susac-od-3", 4.0, 12.0, 1.1, 1.0, 0.85, 0.55),
];

const SUSAC_OS_SPOTS: [Scotoma; 2] = [
    Scotoma::simple("susac-os-1", 4.0, 6.0, 1.2, 1.0, 0.88, 0.6),
    Scotoma::simple("susac-os-2", -6.0, -10.0, 1.4, 1.1, 0.86, 0.6),
];

const VZV_OD_SPOTS: [Scotoma; 3] = [
    vzv_spot("vzv-od-1", 22.0, 10.0, 6.5, 5.2, 15.0, 0.78, 2.2),
    vzv_spot("vzv-od-2", -16.0, -12.0, 5.2, 4.3, -20.0, 0.82, 2.0),
    vzv_spot("vzv-od-3", 2.0, -1.0, 2.4, 2.2, 0.0, 0.88, 1.0),
];

const VZV_OS_SPOTS: [Scotoma; 2] = [
    vzv_spot("vzv-os-1", -20.0, -8.0, 4.2, 3.4, 0.0, 0.62, 1.8),
    vzv_spot("vzv-os-2", 10.0, 14.0, 3.2, 2.6, 0.0, 0.58, 1.6),
];

const fn vzv_spot(
    id: &'static str,
    x: f64,
    y: f64,
    rx: f64,
    ry: f64,
    rot: f64,
    depth: f64,
    feather: f64,
) -> Scotoma {
    Scotoma {
        id,
        center: Vec2::new(x, y),
        rx,
        ry,
        rotation_deg: rot,
        depth,
        feather,
        kind: Some(LesionKind::Inflammatory),
        label: None,
        appear_year: None,
        grow_year: None,
        grow_to: None,
        shimmer: None,
        shimmer_width_deg: None,
    }
}

const INFECTIOUS_OD_SPOTS: [Scotoma; 3] = [
    inf_spot("inf-od-1", 0.0, 0.0, 5.8, 5.2, 0.0, 0.92, 1.4),
    inf_spot("inf-od-2", 20.0, -8.0, 5.4, 4.2, 25.0, 0.62, 2.4),
    inf_spot("inf-od-3", -14.0, 12.0, 4.4, 4.0, -15.0, 0.7, 2.2),
];

const INFECTIOUS_OS_SPOTS: [Scotoma; 2] = [
    inf_spot("inf-os-1", -16.0, 6.0, 3.2, 2.6, 0.0, 0.52, 1.8),
    inf_spot("inf-os-2", 10.0, -10.0, 2.6, 2.3, 0.0, 0.48, 1.6),
];

const fn inf_spot(
    id: &'static str,
    x: f64,
    y: f64,
    rx: f64,
    ry: f64,
    rot: f64,
    depth: f64,
    feather: f64,
) -> Scotoma {
    Scotoma {
        id,
        center: Vec2::new(x, y),
        rx,
        ry,
        rotation_deg: rot,
        depth,
        feather,
        kind: Some(LesionKind::Exudative),
        label: None,
        appear_year: None,
        grow_year: None,
        grow_to: None,
        shimmer: None,
        shimmer_width_deg: None,
    }
}

/// Deterministic immune-hypothesis micro-scotomas. The lesion table is fixed at first use
/// (generated deterministically) rather than cached with randomness.
fn build_immune_table(eye: MonocularEye, seed: u32) -> Vec<Scotoma> {
    let mut rng = crate::math::make_rng(seed);
    let mut out: Vec<Scotoma> = Vec::new();
    let count = match eye {
        MonocularEye::OD => 15,
        MonocularEye::OS => 8,
    };
    let blind = blind_spot_for(eye);
    let ids: &'static [&'static str] = match eye {
        MonocularEye::OD => &[
            "od-immune-1", "od-immune-2", "od-immune-3", "od-immune-4", "od-immune-5",
            "od-immune-6", "od-immune-7", "od-immune-8", "od-immune-9", "od-immune-10",
            "od-immune-11", "od-immune-12", "od-immune-13", "od-immune-14", "od-immune-15",
        ],
        MonocularEye::OS => &[
            "os-immune-1", "os-immune-2", "os-immune-3", "os-immune-4", "os-immune-5",
            "os-immune-6", "os-immune-7", "os-immune-8",
        ],
    };
    let mut attempts = 0;
    while out.len() < count && attempts < 400 {
        attempts += 1;
        let ecc = 3.8 + rng.next_f64() * 23.0;
        let ang = rng.next_f64() * std::f64::consts::TAU;
        let cx = ang.cos() * ecc;
        let cy = ang.sin() * ecc;
        if (cx - blind.x).hypot(cy - blind.y) < 7.5 {
            continue;
        }
        if cx.hypot(cy) < 3.6 {
            continue;
        }
        let rx = 0.8 + rng.next_f64() * 1.25;
        let ry = 0.7 + rng.next_f64() * 1.1;
        let appear_year = 2014.4 + rng.next_f64() * 10.6;
        let rot = rng.next_f64() * 180.0;
        let depth = 0.72 + rng.next_f64() * 0.22;
        let feather = 0.5 + rng.next_f64() * 0.3;
        let shimmer = 0.06 + rng.next_f64() * 0.14;
        let idx = out.len();
        out.push(Scotoma {
            id: ids[idx],
            center: Vec2::new(cx, cy),
            rx,
            ry,
            rotation_deg: rot,
            depth,
            feather,
            kind: Some(LesionKind::Inflammatory),
            label: Some("Immune lesion"),
            appear_year: Some(appear_year),
            grow_year: Some((appear_year + 1.5).min(2025.5)),
            grow_to: Some(1.35),
            shimmer: Some(shimmer),
            shimmer_width_deg: Some(0.9),
        });
    }
    out
}

fn immune_table(eye: MonocularEye) -> Vec<Scotoma> {
    match eye {
        MonocularEye::OD => build_immune_table(eye, 0x0d1e4),
        MonocularEye::OS => build_immune_table(eye, 0x05e2a),
    }
}

const IMMUNE_RING: RingDefect = RingDefect {
    id: "immune-ring",
    center: Vec2::new(0.4, 0.2),
    inner_radius: 3.4,
    outer_radius: 5.6,
    depth: 0.48,
    feather: 1.3,
    kind: Some(LesionKind::Inflammatory),
    label: Some("Perifoveal immune ring"),
};

fn immune_ring(id: &'static str, depth: f64) -> RingDefect {
    RingDefect {
        id,
        depth,
        ..IMMUNE_RING
    }
}

const MITO_OD_PARA_1: Scotoma = scotoma_shimmer(
    "mito-od-para-1",
    6.5,
    3.5,
    1.5,
    1.3,
    0.55,
    0.9,
    0.16,
    1.2,
);
const MITO_OD_PARA_2: Scotoma = scotoma_shimmer(
    "mito-od-para-2",
    -5.5,
    -6.0,
    1.2,
    1.4,
    0.5,
    0.9,
    0.12,
    1.1,
);
const MITO_OS_PARA_1: Scotoma = scotoma_shimmer(
    "mito-os-para-1",
    5.0,
    -4.5,
    1.3,
    1.2,
    0.5,
    0.9,
    0.14,
    1.2,
);

const fn scotoma_shimmer(
    id: &'static str,
    x: f64,
    y: f64,
    rx: f64,
    ry: f64,
    depth: f64,
    feather: f64,
    shimmer: f64,
    shimmer_width: f64,
) -> Scotoma {
    Scotoma {
        id,
        center: Vec2::new(x, y),
        rx,
        ry,
        rotation_deg: 0.0,
        depth,
        feather,
        kind: Some(LesionKind::Pressure),
        label: None,
        appear_year: None,
        grow_year: None,
        grow_to: None,
        shimmer: Some(shimmer),
        shimmer_width_deg: Some(shimmer_width),
    }
}

/* -------------------------------------------------------------------------- */
/* Scenario programs                                                          */
/* -------------------------------------------------------------------------- */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScenarioFrameOptions {
    pub aura_mode: AuraMode,
    pub side: Side,
    /// For monocular scenarios such as vasospasm; `None` defaults to OD.
    pub eye: Option<MonocularEye>,
}

impl Default for ScenarioFrameOptions {
    fn default() -> Self {
        Self {
            aura_mode: AuraMode::Aura,
            side: Side::Right,
            eye: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScenarioFrame {
    pub scenario_id: ScenarioId,
    pub tier: ScenarioTier,
    pub t: f64,
    pub t_clamped: f64,
    pub od: FieldModel,
    pub os: FieldModel,
    pub overlays: Vec<OverlaySpec>,
    pub caption: String,
    pub time_label: String,
    pub time_progress: f64,
    pub aura_mode: AuraMode,
}

/// Compute a frame for an already-validated scenario id.
pub fn compute_scenario_frame(
    id: ScenarioId,
    raw_t: f64,
    time: &TimeModel,
    options: &ScenarioFrameOptions,
) -> ScenarioFrame {
    let t = clamp_scenario_t(time, raw_t);
    let t_clamped = t;
    let eye = options.eye.unwrap_or(MonocularEye::OD);
    let aura_mode = options.aura_mode;
    let side = options.side;
    let progress = if time.max > time.min {
        (t - time.min) / (time.max - time.min)
    } else {
        0.0
    };
    let time_label = format_time_label(time, t);
    let scenario = scenario_by_id(id);
    let tier = scenario.tier;
    let base = BaseFrame {
        scenario_id: id,
        tier,
        t,
        t_clamped,
        time_label,
        time_progress: clamp(progress, 0.0, 1.0),
        aura_mode,
    };

    match id {
        ScenarioId::Healthy => {
            let od = FieldModel::empty("healthy-OD", MonocularEye::OD, 2026.0);
            let os = FieldModel::empty("healthy-OS", MonocularEye::OS, 2026.0);
            ScenarioFrame {
                od,
                os,
                overlays: Vec::new(),
                caption: caption(id, "frame").to_string(),
                ..base.into_frame(tier)
            }
        }
        ScenarioId::Baseline => {
            let year = t;
            let od = make_baseline_model(MonocularEye::OD, year);
            let os = make_baseline_model(MonocularEye::OS, year);
            let mut overlays: Vec<OverlaySpec> =
                baseline_pats(MonocularEye::OD, year, "#ffb866", 0.62);
            overlays.extend(baseline_pats(MonocularEye::OS, year, "#ffb866", 0.45));
            let recent = year >= 2025.3;
            let caption = if recent {
                if year >= 2025.92 {
                    caption(id, "new-scotoma-2026").to_string()
                } else {
                    caption(id, "new-blind-spot-2025").to_string()
                }
            } else {
                caption(id, "accumulating").to_string()
            };
            ScenarioFrame {
                od,
                os,
                overlays,
                caption,
                ..base.into_frame(tier)
            }
        }
        ScenarioId::Vasospasm => {
            let year = 2026.0;
            let duration = 600.0;
            let env = vasospasm_envelope(t, duration);
            let residual = vasospasm_residual(t, duration);
            // Field location: paracentral SUPERIOR field (+7.5°, +3°). The retinal image is
            // inverted, so this patch lies in the INFERIOR retina just temporal to the disc
            // (OD: between disc and fovea; OS: temporal to the fovea) — the territory of the
            // INFEROTEMPORAL arteriole (macular branch). Field, vessel and captions must agree.
            let vaso_centre = Vec2::new(7.5, 3.0);
            let affected = eye;
            let od_base = make_baseline_model(MonocularEye::OD, year);
            let os_base = make_baseline_model(MonocularEye::OS, year);
            let vaso = VasospasmDynamics {
                center: vaso_centre,
                rx: 3.2,
                ry: 2.6,
                duration_sec: duration,
                shimmer: 1.05,
                flash: 0.8,
                leaves_permanent: true,
                residual_radius_deg: Some(0.8),
                residual_depth: Some(0.88),
            };
            let mut od = od_base;
            let mut os = os_base;
            match affected {
                MonocularEye::OD => {
                    od.id = "vasospasm-OD";
                    od.vasospasm = Some(vaso);
                }
                MonocularEye::OS => {
                    os.id = "vasospasm-OS";
                    os.vasospasm = Some(vaso);
                }
            }
            let mut overlays: Vec<OverlaySpec> =
                baseline_pats(MonocularEye::OD, year, "#ff8a5c", 0.45);
            overlays.push(pat(PatSpec {
                eye: affected,
                x: vaso_centre.x,
                y: vaso_centre.y,
                rx_deg: 3.2,
                ry_deg: 2.6,
                color: "#ffd27a",
                intensity: (env * 0.9_f64).max(residual * 0.7),
                pulse: env > 0.05,
            }));
            overlays.push(OverlaySpec::Shimmer {
                eye: affected,
                x: vaso_centre.x,
                y: vaso_centre.y,
                rx_deg: 3.2,
                ry_deg: 2.6,
                color: "#ffe6a8",
                intensity: env,
            });
            overlays.push(OverlaySpec::VesselSpasm {
                eye: affected,
                vessel: VesselId::InferiorTemporal,
                intensity: env,
            });
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Energy,
                region: ParticleRegion::Retina,
                count: 36,
                color: "#67e8f9",
                intensity: env * 0.7,
            });
            let caption = if t < 48.0 {
                caption(id, "onset")
            } else if t < 330.0 {
                caption(id, "peak")
            } else if t < 516.0 {
                caption(id, "resolution")
            } else if residual > 0.5 {
                caption(id, "residual")
            } else {
                caption(id, "resolving")
            };
            ScenarioFrame {
                od,
                os,
                overlays,
                caption: caption.to_string(),
                ..base.into_frame(tier)
            }
        }
        ScenarioId::MigraineAura => {
            let year = 2026.0;
            let t_min = t / 60.0;
            let od_base = make_baseline_model(MonocularEye::OD, year);
            let os_base = make_baseline_model(MonocularEye::OS, year);
            let dynamics = match aura_mode {
                AuraMode::Tia => AuraDynamics {
                    mode: AuraMode::Tia,
                    side,
                    start_radius_deg: 0.0,
                    cortical_speed_mm_per_min: 0.0,
                    max_radius_deg: 90.0,
                    border_width_deg: 1.5,
                    duration_min: None,
                    macular_sparing_deg: None,
                },
                AuraMode::Aura => AuraDynamics {
                    mode: AuraMode::Aura,
                    side,
                    start_radius_deg: 3.0,
                    cortical_speed_mm_per_min: 3.0,
                    max_radius_deg: 88.0,
                    border_width_deg: 1.5,
                    duration_min: Some(40.0),
                    macular_sparing_deg: None,
                },
            };
            let mut od = od_base;
            let mut os = os_base;
            od.id = "aura-OD";
            os.id = "aura-OS";
            od.aura = Some(dynamics);
            os.aura = Some(dynamics);
            let wave_env = match aura_mode {
                AuraMode::Tia => 1.0,
                AuraMode::Aura => aura_front_visibility(&dynamics, t_min),
            };
            let wave_radius = match aura_mode {
                AuraMode::Tia => 70.0,
                AuraMode::Aura => aura_border_radius_deg(&dynamics, t_min),
            };
            let overlays = vec![
                OverlaySpec::CorticalWave {
                    side: match side {
                        Side::Right => Side::Left,
                        Side::Left => Side::Right,
                    },
                    radius: wave_radius,
                    intensity: wave_env,
                    mode: aura_mode,
                },
                OverlaySpec::Particles {
                    species: ParticleSpecies::Energy,
                    region: ParticleRegion::Cortex,
                    count: 28,
                    color: if aura_mode == AuraMode::Tia { "#ff6b6b" } else { "#c4a1ff" },
                    intensity: wave_env * 0.6,
                },
            ];
            let caption = if aura_mode == AuraMode::Tia {
                caption(id, "tia").to_string()
            } else if t_min < 3.0 {
                caption(id, "onset").to_string()
            } else if t_min < 18.0 {
                caption(id, "spreading").to_string()
            } else if t_min < 27.0 {
                caption(id, "recovery").to_string()
            } else {
                caption(id, "resolved").to_string()
            };
            ScenarioFrame {
                od,
                os,
                overlays,
                caption,
                ..base.into_frame(tier)
            }
        }
        ScenarioId::Susac => {
            let mut od = FieldModel::empty("susac-OD", MonocularEye::OD, 2026.0);
            od.scotomas = SUSAC_OD_SPOTS.to_vec();
            od.sectors = vec![SUSAC_OD_SECTOR];
            od.haze = 0.04;
            let mut os = FieldModel::empty("susac-OS", MonocularEye::OS, 2026.0);
            os.scotomas = SUSAC_OS_SPOTS.to_vec();
            os.sectors = vec![SUSAC_OS_SECTOR];
            os.haze = 0.03;
            let mut overlays: Vec<OverlaySpec> = Vec::new();
            overlays.extend(pats_from_scotomas(
                MonocularEye::OD,
                &SUSAC_OD_SPOTS,
                2026.0,
                "#94a3b8",
                0.6,
                false,
            ));
            overlays.extend(pats_from_scotomas(
                MonocularEye::OS,
                &SUSAC_OS_SPOTS,
                2026.0,
                "#94a3b8",
                0.55,
                false,
            ));
            overlays.push(OverlaySpec::VesselOcclusion {
                eye: MonocularEye::OD,
                vessel: VesselId::InferiorNasal,
                intensity: 0.95,
            });
            overlays.push(OverlaySpec::VesselOcclusion {
                eye: MonocularEye::OS,
                vessel: VesselId::SuperiorTemporal,
                intensity: 0.85,
            });
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Immune,
                region: ParticleRegion::Vessel,
                count: 78,
                color: "#67e8f9",
                intensity: 0.95,
            });
            ScenarioFrame {
                od,
                os,
                overlays,
                caption: caption(id, "frame").to_string(),
                ..base.into_frame(tier)
            }
        }
        ScenarioId::Vzv => {
            let mut od = FieldModel::empty("vzv-OD", MonocularEye::OD, 2026.0);
            od.scotomas = VZV_OD_SPOTS.to_vec();
            od.sectors = vec![SectorDefect {
                id: "vzv-od-sector",
                apex: Vec2::new(0.0, 0.0),
                start_deg: 250.0,
                end_deg: 340.0,
                radius: 65.0,
                depth: 0.55,
                feather: 4.0,
                kind: Some(LesionKind::Inflammatory),
                label: None,
            }];
            od.haze = 0.42;
            od.floaters = 0.8;
            let mut os = FieldModel::empty("vzv-OS", MonocularEye::OS, 2026.0);
            os.scotomas = VZV_OS_SPOTS.to_vec();
            os.haze = 0.2;
            os.floaters = 0.4;
            let mut overlays: Vec<OverlaySpec> = Vec::new();
            overlays.extend(pats_from_scotomas(
                MonocularEye::OD,
                &VZV_OD_SPOTS,
                2026.0,
                "#ff8a5c",
                0.75,
                false,
            ));
            overlays.extend(pats_from_scotomas(
                MonocularEye::OS,
                &VZV_OS_SPOTS,
                2026.0,
                "#ff8a5c",
                0.55,
                false,
            ));
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Virus,
                region: ParticleRegion::Vitreous,
                count: 84,
                color: "#b48cff",
                intensity: 0.95,
            });
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Immune,
                region: ParticleRegion::Retina,
                count: 38,
                color: "#ffb29c",
                intensity: 0.6,
            });
            overlays.push(OverlaySpec::VesselOcclusion {
                eye: MonocularEye::OD,
                vessel: VesselId::SuperiorTemporal,
                intensity: 0.7,
            });
            overlays.push(OverlaySpec::Haze { density: 0.42 });
            ScenarioFrame {
                od,
                os,
                overlays,
                caption: caption(id, "frame").to_string(),
                ..base.into_frame(tier)
            }
        }
        ScenarioId::Immune => {
            let year = t;
            let immune_od = immune_table(MonocularEye::OD);
            let immune_os = immune_table(MonocularEye::OS);
            let od_ring = if year >= 2021.0 {
                vec![immune_ring("immune-ring", 0.35 + 0.13 * clamp((year - 2021.0) / 5.0, 0.0, 1.0))]
            } else {
                Vec::new()
            };
            let os_ring = if year >= 2022.0 {
                vec![immune_ring("immune-ring-os", 0.28 + 0.1 * clamp((year - 2022.0) / 4.0, 0.0, 1.0))]
            } else {
                Vec::new()
            };
            let active_od: Vec<Scotoma> = immune_od
                .iter()
                .copied()
                .filter(|s| s.appear_year.unwrap_or(0.0) <= year)
                .collect();
            let active_os: Vec<Scotoma> = immune_os
                .iter()
                .copied()
                .filter(|s| s.appear_year.unwrap_or(0.0) <= year)
                .collect();
            let mut od = FieldModel::empty("immune-OD", MonocularEye::OD, year);
            od.scotomas = immune_od;
            od.rings = od_ring;
            od.distortion = 0.12;
            let mut os = FieldModel::empty("immune-OS", MonocularEye::OS, year);
            os.scotomas = immune_os;
            os.rings = os_ring;
            os.distortion = 0.08;
            let mut overlays = pats_from_scotomas(
                MonocularEye::OD,
                &active_od,
                year,
                "#ffb866",
                0.65,
                true,
            );
            overlays.extend(pats_from_scotomas(
                MonocularEye::OS,
                &active_os,
                year,
                "#ffb866",
                0.5,
                true,
            ));
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Immune,
                region: ParticleRegion::Retina,
                count: 62,
                color: "#f6b45b",
                intensity: 0.85,
            });
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Virus,
                region: ParticleRegion::Retina,
                count: 26,
                color: "#b48cff",
                intensity: 0.5,
            });
            ScenarioFrame {
                od,
                os,
                overlays,
                caption: caption(id, "frame").to_string(),
                ..base.into_frame(tier)
            }
        }
        ScenarioId::Mitochondrial => {
            let hours = t / 3600.0;
            let fatigue = clamp(0.35 + 0.5 * smoothstep(clamp((hours - 6.0) / 14.0, 0.0, 1.0)), 0.0, 1.0);
            // MIDD / m.3243A>G-type maculopathy: perifoveal RPE/outer-retinal atrophy gives a
            // RING of paracentral scotoma around a spared fovea (not the cecocentral scotoma of a
            // mitochondrial optic neuropathy such as LHON). Depth is modulated through the day to
            // illustrate the speculative "energy reserve" idea.
            let ring_depth = 0.38 + 0.42 * fatigue;
            let od_ring = RingDefect {
                id: "mito-od-perifoveal-ring",
                center: Vec2::new(0.3, 0.2),
                inner_radius: 2.4,
                outer_radius: 6.2,
                depth: ring_depth,
                feather: 1.2,
                kind: Some(LesionKind::Pressure),
                label: Some("Perifoveal (MIDD-type) ring scotoma"),
            };
            let os_ring = RingDefect {
                id: "mito-os-perifoveal-ring",
                center: Vec2::new(-0.2, 0.2),
                inner_radius: 2.6,
                outer_radius: 5.8,
                depth: ring_depth * 0.9,
                feather: 1.2,
                kind: Some(LesionKind::Pressure),
                label: Some("Perifoveal (MIDD-type) ring scotoma"),
            };
            let mut od = FieldModel::empty("mito-OD", MonocularEye::OD, 2026.0);
            od.scotomas = vec![MITO_OD_PARA_1, MITO_OD_PARA_2];
            od.rings = vec![od_ring];
            od.distortion = 0.1;
            let mut os = FieldModel::empty("mito-OS", MonocularEye::OS, 2026.0);
            os.scotomas = vec![MITO_OS_PARA_1];
            os.rings = vec![os_ring];
            os.distortion = 0.08;
            // Four small retinal patches around each fovea sketch the perifoveal ring on the fundus.
            let mut overlays: Vec<OverlaySpec> = Vec::new();
            for (eye, c, r, base_i) in [
                (MonocularEye::OD, Vec2::new(0.3, 0.2), 4.3, 0.35),
                (MonocularEye::OS, Vec2::new(-0.2, 0.2), 4.2, 0.3),
            ] {
                for k in 0..4 {
                    let a = k as f64 * std::f64::consts::FRAC_PI_2 + std::f64::consts::FRAC_PI_4;
                    overlays.push(pat(PatSpec {
                        eye,
                        x: c.x + r * a.cos(),
                        y: c.y + r * a.sin(),
                        rx_deg: 1.9,
                        ry_deg: 1.9,
                        color: "#4fd1c5",
                        intensity: base_i + 0.42 * fatigue,
                        pulse: true,
                    }));
                }
            }
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Energy,
                region: ParticleRegion::Retina,
                count: 46,
                color: "#4fd1c5",
                intensity: 0.35 + 0.55 * fatigue,
            });
            ScenarioFrame {
                od,
                os,
                overlays,
                caption: caption(id, "frame").to_string(),
                ..base.into_frame(tier)
            }
        }
        ScenarioId::Infectious => {
            let mut od = FieldModel::empty("infectious-OD", MonocularEye::OD, 2026.0);
            od.scotomas = INFECTIOUS_OD_SPOTS.to_vec();
            od.sectors = vec![SectorDefect {
                id: "inf-od-sector",
                apex: Vec2::new(0.0, 0.0),
                start_deg: 20.0,
                end_deg: 140.0,
                radius: 70.0,
                depth: 0.5,
                feather: 5.0,
                kind: Some(LesionKind::Exudative),
                label: None,
            }];
            od.haze = 0.72;
            od.floaters = 1.0;
            od.distortion = 0.35;
            let mut os = FieldModel::empty("infectious-OS", MonocularEye::OS, 2026.0);
            os.scotomas = INFECTIOUS_OS_SPOTS.to_vec();
            os.haze = 0.3;
            os.floaters = 0.55;
            os.distortion = 0.15;
            let mut overlays: Vec<OverlaySpec> = Vec::new();
            overlays.extend(pats_from_scotomas(
                MonocularEye::OD,
                &INFECTIOUS_OD_SPOTS,
                2026.0,
                "#ff9d7a",
                0.8,
                false,
            ));
            overlays.extend(pats_from_scotomas(
                MonocularEye::OS,
                &INFECTIOUS_OS_SPOTS,
                2026.0,
                "#ff9d7a",
                0.55,
                false,
            ));
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Bacteria,
                region: ParticleRegion::Vitreous,
                count: 92,
                color: "#ff8f6b",
                intensity: 1.0,
            });
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Immune,
                region: ParticleRegion::Vitreous,
                count: 64,
                color: "#ffe0cf",
                intensity: 0.9,
            });
            overlays.push(OverlaySpec::Particles {
                species: ParticleSpecies::Virus,
                region: ParticleRegion::Retina,
                count: 30,
                color: "#b48cff",
                intensity: 0.6,
            });
            overlays.push(OverlaySpec::Haze { density: 0.72 });
            ScenarioFrame {
                od,
                os,
                overlays,
                caption: caption(id, "frame").to_string(),
                ..base.into_frame(tier)
            }
        }
    }
}

struct BaseFrame {
    scenario_id: ScenarioId,
    tier: ScenarioTier,
    t: f64,
    t_clamped: f64,
    time_label: String,
    time_progress: f64,
    aura_mode: AuraMode,
}

impl BaseFrame {
    fn into_frame(self, _tier: ScenarioTier) -> ScenarioFrame {
        ScenarioFrame {
            scenario_id: self.scenario_id,
            tier: self.tier,
            t: self.t,
            t_clamped: self.t_clamped,
            od: FieldModel::empty("placeholder-OD", MonocularEye::OD, 2026.0),
            os: FieldModel::empty("placeholder-OS", MonocularEye::OS, 2026.0),
            overlays: Vec::new(),
            caption: String::new(),
            time_label: self.time_label,
            time_progress: self.time_progress,
            aura_mode: self.aura_mode,
        }
    }
}

/// Look up a scenario by string id and build its frame, if the id is known.
pub fn try_compute_scenario_frame(
    id: &str,
    raw_t: f64,
    options: &ScenarioFrameOptions,
) -> Option<ScenarioFrame> {
    let scenario = scenario_by_id(ScenarioId::parse(id)?);
    Some(compute_scenario_frame(
        scenario.id,
        raw_t,
        &scenario.time,
        options,
    ))
}

/// Build a frame for a scenario id using that scenario's own time model.
pub fn frame_for_scenario(scenario: ScenarioId, raw_t: f64, options: &ScenarioFrameOptions) -> ScenarioFrame {
    let sc = scenario_by_id(scenario);
    compute_scenario_frame(sc.id, raw_t, &sc.time, options)
}
