//! Scenario programs: turn a scenario id + time into two field models, a caption and a formatted time
//! label. All outputs are deterministic.

use crate::baseline::{BASELINE_YEAR_MAX, make_baseline_model};
use crate::field::{AURA_SPEED_MM_PER_MIN, APPEAR_YEARS, aura_front_mm, aura_front_visibility, blind_spot_for, vasospasm_envelope, vasospasm_residual};
use crate::math::{clamp, smoothstep};
use crate::overlay::{CorticalMark, EyeOverlay, RetinalArtery, VesselMark, VesselState, retinal_marks};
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
    inner_radius: 0.0,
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
    inner_radius: 0.0,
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

const fn spot(
    id: &'static str,
    [x, y]: [f64; 2],
    [rx, ry]: [f64; 2],
    rotation_deg: f64,
    depth: f64,
    feather: f64,
    kind: LesionKind,
) -> Scotoma {
    Scotoma { rotation_deg, kind: Some(kind), ..Scotoma::simple(id, x, y, rx, ry, depth, feather) }
}

/// Superotemporal artery of the right eye: retina above the raphe and temporal to the disc, so the
/// field below the horizontal and nasal to the blind spot.
const VZV_OD_SECTOR: SectorDefect = SectorDefect {
    id: "vzv-od-sector",
    apex: Vec2::new(15.0, -1.5),
    start_deg: 182.0,
    end_deg: 265.0,
    inner_radius: 0.0,
    radius: 60.0,
    depth: 0.55,
    feather: 4.0,
    kind: Some(LesionKind::Inflammatory),
    label: Some("Inferonasal field sector (superotemporal retinal artery)"),
};

const VZV_OD_SPOTS: [Scotoma; 3] = [
    spot("vzv-od-1", [22.0, 10.0], [6.5, 5.2], 15.0, 0.78, 2.2, LesionKind::Inflammatory),
    spot("vzv-od-2", [-16.0, -12.0], [5.2, 4.3], -20.0, 0.82, 2.0, LesionKind::Inflammatory),
    spot("vzv-od-3", [2.0, -1.0], [2.4, 2.2], 0.0, 0.88, 1.0, LesionKind::Inflammatory),
];

const VZV_OS_SPOTS: [Scotoma; 2] = [
    spot("vzv-os-1", [-20.0, -8.0], [4.2, 3.4], 0.0, 0.62, 1.8, LesionKind::Inflammatory),
    spot("vzv-os-2", [10.0, 14.0], [3.2, 2.6], 0.0, 0.58, 1.6, LesionKind::Inflammatory),
];

const INFECTIOUS_OD_SPOTS: [Scotoma; 3] = [
    spot("inf-od-1", [0.0, 0.0], [5.8, 5.2], 0.0, 0.92, 1.4, LesionKind::Exudative),
    spot("inf-od-2", [20.0, -8.0], [5.4, 4.2], 25.0, 0.62, 2.4, LesionKind::Exudative),
    spot("inf-od-3", [-14.0, 12.0], [4.4, 4.0], -15.0, 0.7, 2.2, LesionKind::Exudative),
];

const INFECTIOUS_OS_SPOTS: [Scotoma; 2] = [
    spot("inf-os-1", [-16.0, 6.0], [3.2, 2.6], 0.0, 0.52, 1.8, LesionKind::Exudative),
    spot("inf-os-2", [10.0, -10.0], [2.6, 2.3], 0.0, 0.48, 1.6, LesionKind::Exudative),
];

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

const MITO_OD_PARA_1: Scotoma = Scotoma {
    shimmer: Some(0.16),
    shimmer_width_deg: Some(1.2),
    ..spot("mito-od-para-1", [6.5, 3.5], [1.5, 1.3], 0.0, 0.55, 0.9, LesionKind::Pressure)
};
const MITO_OD_PARA_2: Scotoma = Scotoma {
    shimmer: Some(0.12),
    shimmer_width_deg: Some(1.1),
    ..spot("mito-od-para-2", [-5.5, -6.0], [1.2, 1.4], 0.0, 0.5, 0.9, LesionKind::Pressure)
};
const MITO_OS_PARA_1: Scotoma = Scotoma {
    shimmer: Some(0.14),
    shimmer_width_deg: Some(1.2),
    ..spot("mito-os-para-1", [5.0, -4.5], [1.3, 1.2], 0.0, 0.5, 0.9, LesionKind::Pressure)
};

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
    /// Episode time, clamped to the scenario's range.
    pub t: f64,
    pub od: FieldModel,
    pub os: FieldModel,
    /// Artery that causes the defect, per eye (OD, OS).
    pub vessels: [Option<VesselMark>; 2],
    pub cortex: Option<CorticalMark>,
    pub caption: String,
    pub time_label: String,
    pub time_progress: f64,
}

impl ScenarioFrame {
    /// What the 3D view draws on the retina of one eye.
    pub fn overlay(&self, eye: MonocularEye) -> EyeOverlay {
        let (model, vessel) = match eye {
            MonocularEye::OD => (&self.od, self.vessels[0]),
            MonocularEye::OS => (&self.os, self.vessels[1]),
        };
        EyeOverlay { marks: retinal_marks(model, self.t), vessel, haze: model.haze }
    }

    /// Set the real-time phase of shimmer and floaters (0 = still).
    pub fn with_shimmer(mut self, seconds: f64) -> Self {
        self.od.shimmer_sec = seconds;
        self.os.shimmer_sec = seconds;
        self
    }
}

/// Centre of the modelled spasm in the right eye's field: paracentral, above fixation, temporal. The
/// left eye uses the mirror image, so both lie on the inferior retina between fovea and disc, in the
/// territory of the inferotemporal artery.
const VASOSPASM_CENTRE: Vec2 = Vec2::new(7.5, 3.0);
const VASOSPASM_SECONDS: f64 = 600.0;

/// Energy deficit over the day, 0..1: it builds up while awake (06:00–22:00) and recovers in sleep.
fn daily_fatigue(hours: f64) -> f64 {
    let awake = (hours - 6.0).rem_euclid(24.0);
    let load = if awake < 16.0 { smoothstep(awake / 16.0) } else { 1.0 - smoothstep((awake - 16.0) / 8.0) };
    0.35 + 0.5 * load
}

/// Compute a frame for an already-validated scenario id.
pub fn compute_scenario_frame(
    id: ScenarioId,
    raw_t: f64,
    time: &TimeModel,
    options: &ScenarioFrameOptions,
) -> ScenarioFrame {
    let t = clamp_scenario_t(time, raw_t);
    let empty = |id, eye, year| FieldModel::empty(id, eye, year);
    let mut od = empty("OD", MonocularEye::OD, BASELINE_YEAR_MAX);
    let mut os = empty("OS", MonocularEye::OS, BASELINE_YEAR_MAX);
    let mut vessels = [None, None];
    let mut cortex = None;
    let phase = match id {
        ScenarioId::Healthy => "frame",
        ScenarioId::Baseline => {
            od = make_baseline_model(MonocularEye::OD, t);
            os = make_baseline_model(MonocularEye::OS, t);
            // Name a lesion once it is half developed.
            let shown = |id: &str| {
                od.scotomas.iter().any(|s| s.id == id && s.appear_year.is_some_and(|y| t >= y + 0.5 * APPEAR_YEARS))
            };
            if shown("od-2026") {
                "new-scotoma-2026"
            } else if shown("od-2025") {
                "new-blind-spot-2025"
            } else {
                "accumulating"
            }
        }
        ScenarioId::Vasospasm => {
            // An otherwise normal field, so that the attack and the dot it leaves can be seen.
            let affected = options.eye.unwrap_or(MonocularEye::OD);
            let (index, model, side) = match affected {
                MonocularEye::OD => (0, &mut od, 1.0),
                MonocularEye::OS => (1, &mut os, -1.0),
            };
            model.vasospasm = Some(VasospasmDynamics {
                center: Vec2::new(side * VASOSPASM_CENTRE.x, VASOSPASM_CENTRE.y),
                rx: 3.2,
                ry: 2.6,
                duration_sec: VASOSPASM_SECONDS,
                shimmer: 1.05,
                flash: 0.8,
                leaves_permanent: true,
                residual_radius_deg: Some(0.8),
                residual_depth: Some(0.88),
            });
            let strength = vasospasm_envelope(t, VASOSPASM_SECONDS);
            vessels[index] = (strength > 0.0).then_some(VesselMark {
                artery: RetinalArtery::InferiorTemporal,
                state: VesselState::Narrowed,
                strength,
            });
            if t < 48.0 {
                "onset"
            } else if t < 330.0 {
                "peak"
            } else if t < 516.0 {
                "resolution"
            } else if vasospasm_residual(t, VASOSPASM_SECONDS) > 0.5 {
                "residual"
            } else {
                "resolving"
            }
        }
        ScenarioId::MigraineAura => {
            let t_min = t / 60.0;
            let mode = options.aura_mode;
            let tia = mode == AuraMode::Tia;
            let dynamics = AuraDynamics {
                mode,
                side: options.side,
                start_radius_deg: if tia { 0.0 } else { 3.0 },
                cortical_speed_mm_per_min: if tia { 0.0 } else { AURA_SPEED_MM_PER_MIN },
                max_radius_deg: 88.0,
                macular_sparing_deg: None,
            };
            od = make_baseline_model(MonocularEye::OD, BASELINE_YEAR_MAX);
            os = make_baseline_model(MonocularEye::OS, BASELINE_YEAR_MAX);
            od.aura = Some(dynamics);
            os.aura = Some(dynamics);
            cortex = Some(CorticalMark {
                hemisphere: match options.side {
                    Side::Right => Side::Left,
                    Side::Left => Side::Right,
                },
                mode,
                front_mm: aura_front_mm(&dynamics, t_min),
                strength: if tia { 1.0 } else { aura_front_visibility(&dynamics, t_min) },
            });
            if tia {
                "tia"
            } else if t_min < 3.0 {
                "onset"
            } else if t_min < 18.0 {
                "spreading"
            } else if t_min < 27.0 {
                "recovery"
            } else {
                "resolved"
            }
        }
        ScenarioId::Susac => {
            od.scotomas = SUSAC_OD_SPOTS.to_vec();
            od.sectors = vec![SUSAC_OD_SECTOR];
            od.haze = 0.04;
            os.scotomas = SUSAC_OS_SPOTS.to_vec();
            os.sectors = vec![SUSAC_OS_SECTOR];
            os.haze = 0.03;
            let blocked = |artery, strength| Some(VesselMark { artery, state: VesselState::Blocked, strength });
            vessels = [blocked(RetinalArtery::InferiorNasal, 0.95), blocked(RetinalArtery::SuperiorTemporal, 0.85)];
            "frame"
        }
        ScenarioId::Vzv => {
            od.scotomas = VZV_OD_SPOTS.to_vec();
            od.sectors = vec![VZV_OD_SECTOR];
            od.haze = 0.42;
            od.floaters = 0.8;
            os.scotomas = VZV_OS_SPOTS.to_vec();
            os.haze = 0.2;
            os.floaters = 0.4;
            vessels[0] = Some(VesselMark {
                artery: RetinalArtery::SuperiorTemporal,
                state: VesselState::Blocked,
                strength: 0.7,
            });
            "frame"
        }
        ScenarioId::Immune => {
            od.year = t;
            od.scotomas = immune_table(MonocularEye::OD);
            if t >= 2021.0 {
                od.rings.push(immune_ring("immune-ring", 0.48 * smoothstep((t - 2021.0) / 5.0)));
            }
            od.distortion = 0.12;
            os.year = t;
            os.scotomas = immune_table(MonocularEye::OS);
            if t >= 2022.0 {
                os.rings.push(immune_ring("immune-ring-os", 0.38 * smoothstep((t - 2022.0) / 4.0)));
            }
            os.distortion = 0.08;
            "frame"
        }
        ScenarioId::Mitochondrial => {
            // MIDD / m.3243A>G-type maculopathy: perifoveal RPE/outer-retinal atrophy gives a
            // RING of paracentral scotoma around a spared fovea (not the cecocentral scotoma of a
            // mitochondrial optic neuropathy such as LHON). Depth is modulated through the day to
            // illustrate the speculative "energy reserve" idea.
            let depth = 0.38 + 0.42 * daily_fatigue(t / 3600.0);
            let ring = |id, x, inner_radius, outer_radius, depth| RingDefect {
                id,
                center: Vec2::new(x, 0.2),
                inner_radius,
                outer_radius,
                depth,
                feather: 1.2,
                kind: Some(LesionKind::Pressure),
                label: Some("Perifoveal (MIDD-type) ring scotoma"),
            };
            od.scotomas = vec![MITO_OD_PARA_1, MITO_OD_PARA_2];
            od.rings = vec![ring("mito-od-perifoveal-ring", 0.3, 2.4, 6.2, depth)];
            od.distortion = 0.1;
            os.scotomas = vec![MITO_OS_PARA_1];
            os.rings = vec![ring("mito-os-perifoveal-ring", -0.2, 2.6, 5.8, depth * 0.9)];
            os.distortion = 0.08;
            "frame"
        }
        ScenarioId::Infectious => {
            od.scotomas = INFECTIOUS_OD_SPOTS.to_vec();
            od.sectors = vec![SectorDefect {
                id: "inf-od-sector",
                apex: Vec2::new(0.0, 0.0),
                start_deg: 20.0,
                end_deg: 140.0,
                inner_radius: 0.0,
                radius: 70.0,
                depth: 0.5,
                feather: 5.0,
                kind: Some(LesionKind::Exudative),
                label: None,
            }];
            od.haze = 0.72;
            od.floaters = 1.0;
            od.distortion = 0.35;
            os.scotomas = INFECTIOUS_OS_SPOTS.to_vec();
            os.haze = 0.3;
            os.floaters = 0.55;
            os.distortion = 0.15;
            "frame"
        }
    };
    let span = time.max - time.min;
    ScenarioFrame {
        scenario_id: id,
        t,
        od,
        os,
        vessels,
        cortex,
        caption: caption(id, phase).to_string(),
        time_label: format_time_label(time, t),
        time_progress: if span > 0.0 { clamp((t - time.min) / span, 0.0, 1.0) } else { 0.0 },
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
