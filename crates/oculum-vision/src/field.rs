//! Deterministic visual-field geometry, evaluation, sampling and metrics.

use crate::math::{DEG2RAD, RAD2DEG, clamp, hash1, smoothstep, sparkle, wrap_deg};
use crate::types::*;

/* -------------------------------------------------------------------------- */
/* Normal visual field & blind spot                                           */
/* -------------------------------------------------------------------------- */

/// Extents at cardinal angles [0 (right), 90 (up), 180 (left), 270 (down)].
const EXTENTS_OD: [f64; 4] = [100.0, 58.0, 60.0, 72.0];
const EXTENTS_OS: [f64; 4] = [60.0, 58.0, 100.0, 72.0];

/// Normal monocular field boundary radius in degrees for a ray at angle_rad.
pub fn natural_limit_deg(eye: MonocularEye, angle_rad: f64) -> f64 {
    let two_pi = std::f64::consts::TAU;
    let mut a = angle_rad % two_pi;
    if a < 0.0 {
        a += two_pi;
    }
    let half_pi = std::f64::consts::FRAC_PI_2;
    let quad = (a / half_pi).floor() as usize % 4;
    let f = a / half_pi - quad as f64;
    let ext = match eye {
        MonocularEye::OD => EXTENTS_OD,
        MonocularEye::OS => EXTENTS_OS,
    };
    let e0 = ext[quad];
    let e1 = ext[(quad + 1) % 4];
    let blend = (1.0 - (f * std::f64::consts::PI).cos()) / 2.0;
    e0 + (e1 - e0) * blend
}

pub fn inside_normal_field(eye: MonocularEye, x: f64, y: f64) -> bool {
    let d = x.hypot(y);
    if d < 1e-6 {
        return true;
    }
    d <= natural_limit_deg(eye, y.atan2(x))
}

pub fn blind_spot_for(eye: MonocularEye) -> Vec2 {
    Vec2::new(
        match eye {
            MonocularEye::OD => 15.0,
            MonocularEye::OS => -15.0,
        },
        -1.5,
    )
}

pub const BLIND_SPOT_RX: f64 = 2.7;
pub const BLIND_SPOT_RY: f64 = 3.7;
pub const BLIND_SPOT_FEATHER: f64 = 0.6;

struct EllipseDistance {
    distance: f64,
    q: f64,
}

fn ellipse_boundary_distance(
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    rotation_deg: f64,
) -> EllipseDistance {
    let dx = x - cx;
    let dy = y - cy;
    let th = -(rotation_deg * std::f64::consts::PI) / 180.0;
    let (s, c) = th.sin_cos();
    let u = dx * c - dy * s;
    let v = dx * s + dy * c;
    let q = (u / rx).hypot(v / ry);
    let mean_r = (rx * ry).sqrt();
    EllipseDistance {
        distance: (q - 1.0) * mean_r,
        q,
    }
}

pub fn blind_spot_attenuation(eye: MonocularEye, x: f64, y: f64) -> f64 {
    let centre = blind_spot_for(eye);
    let e = ellipse_boundary_distance(
        x,
        y,
        centre.x,
        centre.y,
        BLIND_SPOT_RX,
        BLIND_SPOT_RY,
        0.0,
    );
    let shape = 1.0 - smoothstep(clamp(e.distance / BLIND_SPOT_FEATHER, 0.0, 1.0));
    shape
}

/* -------------------------------------------------------------------------- */
/* Static primitives                                                          */
/* -------------------------------------------------------------------------- */

fn appear_factor(sc: &Scotoma, year: f64) -> f64 {
    match sc.appear_year {
        None => 1.0,
        Some(ay) => smoothstep(clamp((year - ay) / 0.1, 0.0, 1.0)),
    }
}

fn growth_factor(sc: &Scotoma, year: f64) -> f64 {
    match (sc.grow_year, sc.grow_to) {
        (Some(gy), Some(gt)) => 1.0 + (gt - 1.0) * clamp((year - gy) / 1.0, 0.0, 1.0),
        _ => 1.0,
    }
}

struct DefectEval {
    attenuation: f64,
    glow: f64,
}

fn evaluate_scotoma(sc: &Scotoma, x: f64, y: f64, year: f64, t_sec: f64) -> DefectEval {
    let appear = appear_factor(sc, year);
    if appear <= 0.0 {
        return DefectEval {
            attenuation: 0.0,
            glow: 0.0,
        };
    }
    let grow = growth_factor(sc, year);
    let rx = sc.rx * grow;
    let ry = sc.ry * grow;
    if rx <= 0.0 || ry <= 0.0 {
        return DefectEval {
            attenuation: 0.0,
            glow: 0.0,
        };
    }
    let e = ellipse_boundary_distance(
        x,
        y,
        sc.center.x,
        sc.center.y,
        rx,
        ry,
        sc.rotation_deg,
    );
    let feather = sc.feather.max(1e-4);
    let shape = 1.0 - smoothstep(clamp(e.distance / feather, 0.0, 1.0));
    let attenuation = clamp(sc.depth * shape * appear, 0.0, 1.0);
    let mut glow = 0.0;
    if let Some(shimmer) = sc.shimmer.filter(|&s| s > 0.0) {
        let width = sc.shimmer_width_deg.unwrap_or((0.7_f64).max(feather * 2.0));
        let t = e.distance / width;
        let rim = (-(t * t)).exp();
        let angle = (y - sc.center.y).atan2(x - sc.center.x);
        glow = shimmer * rim * appear * (0.55 + 0.45 * sparkle(angle + e.q, t_sec * 0.8));
    }
    DefectEval { attenuation, glow }
}

fn evaluate_sector(sec: &SectorDefect, x: f64, y: f64) -> DefectEval {
    let dx = x - sec.apex.x;
    let dy = y - sec.apex.y;
    let dist = dx.hypot(dy);
    let angle = wrap_deg(dy.atan2(dx) * 180.0 / std::f64::consts::PI);
    let start = wrap_deg(sec.start_deg);
    let span_raw = wrap_deg(sec.end_deg - sec.start_deg);
    let span = if span_raw == 0.0 { 360.0 } else { span_raw };
    let delta = wrap_deg(angle - start);
    let inside_angle = delta <= span;
    let radial_margin = sec.radius - dist;
    let angular_margin = if inside_angle {
        delta.min(span - delta) * DEG2RAD * dist.max(0.5)
    } else {
        -1.0
    };
    let inside = radial_margin.min(angular_margin);
    let feather = sec.feather.max(1e-4);
    let shape = smoothstep(clamp(inside / feather, 0.0, 1.0));
    DefectEval {
        attenuation: clamp(sec.depth * shape, 0.0, 1.0),
        glow: 0.0,
    }
}

fn evaluate_hemifield(hem: &HemifieldDefect, x: f64, y: f64) -> DefectEval {
    let sign = match hem.side {
        Side::Right => 1.0,
        Side::Left => -1.0,
    };
    let edge = x * sign;
    let feather = hem.feather.max(1e-4);
    let mut shape = smoothstep(clamp(edge / feather, 0.0, 1.0));
    if let Some(r) = hem.macular_sparing_deg.filter(|&r| r > 0.0) {
        let d = x.hypot(y);
        let spare = 1.0 - smoothstep(clamp((d - (r - 1.5)) / 1.5, 0.0, 1.0));
        shape *= 1.0 - 0.88 * spare;
    }
    DefectEval {
        attenuation: clamp(hem.depth * shape, 0.0, 1.0),
        glow: 0.0,
    }
}

fn evaluate_ring(ring: &RingDefect, x: f64, y: f64) -> DefectEval {
    let d = (x - ring.center.x).hypot(y - ring.center.y);
    let feather = ring.feather.max(1e-4);
    let outer = 1.0 - smoothstep(clamp((d - ring.outer_radius) / feather, 0.0, 1.0));
    let inner = smoothstep(clamp((d - ring.inner_radius) / feather, 0.0, 1.0));
    DefectEval {
        attenuation: clamp(ring.depth * outer * inner, 0.0, 1.0),
        glow: 0.0,
    }
}

/* -------------------------------------------------------------------------- */
/* Dynamic phenomena: vasospasm, aura / TIA                                   */
/* -------------------------------------------------------------------------- */

fn vasospasm_at(v: &VasospasmDynamics, x: f64, y: f64, t_sec: f64) -> DefectEval {
    let duration = v.duration_sec.max(1.0);
    let t = clamp(t_sec, 0.0, duration);
    let onset_end = 0.08 * duration;
    let peak_end = 0.55 * duration;
    let end = 0.86 * duration;
    let onset = smoothstep(clamp(t / onset_end, 0.0, 1.0));
    let decay = 1.0 - smoothstep(clamp(
        (t - peak_end) / (end - peak_end).max(1e-3),
        0.0,
        1.0,
    ));
    let env = onset * decay;

    let dx = x - v.center.x;
    let dy = y - v.center.y;
    let q = (dx / v.rx).hypot(dy / v.ry);
    let mean_r = (v.rx * v.ry).sqrt();
    let signed = (q - 1.0) * mean_r;
    let feather = 1.0;
    let shape = 1.0 - smoothstep(clamp(signed / feather, 0.0, 1.0));
    let attenuation = clamp(0.94 * env * shape, 0.0, 1.0);

    let theta = dy.atan2(dx);
    let rim_width = 1.35;
    let rim_t = signed / rim_width;
    let rim = (-(rim_t * rim_t)).exp();
    let rim_noise = 0.55 + 0.45 * sparkle(theta * 3.1, t_sec * 0.5);
    let shimmer_glow = v.shimmer * env * rim * rim_noise;

    // "Camera flash": a bright burst at onset, slightly larger than the scotoma.
    let flash_env = (-(((t - 16.0) / 17.0).powi(2))).exp();
    let flash_radius = mean_r * 2.1;
    let flash_t = signed / flash_radius;
    let flash_glow = v.flash * flash_env * (0.9 * (-(flash_t * flash_t)).exp() + 0.18);
    let glow = shimmer_glow + flash_glow;

    // Rare permanent residual defect after resolution.
    let mut residual = 0.0;
    if v.leaves_permanent {
        let rr = v.residual_radius_deg.unwrap_or(0.75);
        let rd = v.residual_depth.unwrap_or(0.88);
        let res_env = smoothstep(clamp((t - end) / (duration - end).max(1e-3), 0.0, 1.0));
        let qr = (dx / rr).hypot(dy / rr);
        let rshape = 1.0 - smoothstep(clamp((qr - 1.0) * rr / 0.5, 0.0, 1.0));
        residual = rd * res_env * rshape;
    }
    DefectEval {
        attenuation: clamp(attenuation.max(residual), 0.0, 1.0),
        glow,
    }
}

/// Eccentricity constant E2 (deg) of the V1 cortical-magnification model M(E) = K / (E + E2).
pub const CORTICAL_MAGNIFICATION_E2_DEG: f64 = 0.75;
/// Scaling constant K (mm) of the V1 cortical-magnification model M(E) = K / (E + E2).
pub const CORTICAL_MAGNIFICATION_K_MM: f64 = 17.3;
/// Minutes after the front passes before a cortical location recovers (trailing scotoma edge).
pub const AURA_RECOVERY_LAG_MIN: f64 = 8.0;

/// Unclamped field eccentricity (deg) of a spreading-depolarisation front that started at
/// `start_radius_deg` and has travelled across V1 at a constant cortical speed for `t_min`.
fn aura_front_raw_deg(a: &AuraDynamics, t_min: f64) -> f64 {
    let e2 = CORTICAL_MAGNIFICATION_E2_DEG;
    let k = a.cortical_speed_mm_per_min.max(0.0) / CORTICAL_MAGNIFICATION_K_MM;
    (a.start_radius_deg.max(0.0) + e2) * (k * t_min.max(0.0)).exp() - e2
}

/// Field eccentricity (deg) of the advancing scintillating border at `t_min` minutes.
///
/// Cortical distance from the foveal representation is d(E) = K·ln(E + E2) (cortical
/// magnification M(E) = K / (E + E2), K ≈ 17.3 mm, E2 ≈ 0.75°), so a constant cortical speed v
/// gives E(t) = (E0 + E2)·e^{k t} − E2 with k = v / K. With v ≈ 3 mm/min the front starts slowly
/// near fixation (~0.65°/min at 3°) and accelerates/enlarges toward the periphery, reaching the
/// edge of the field after roughly 18 minutes. Capped at `max_radius_deg`.
pub fn aura_border_radius_deg(a: &AuraDynamics, t_min: f64) -> f64 {
    aura_front_raw_deg(a, t_min).min(a.max_radius_deg)
}

/// Field eccentricity (deg) of the trailing (recovering) edge of the negative scotoma, i.e. where
/// the front was `AURA_RECOVERY_LAG_MIN` minutes earlier; `None` before any location has
/// recovered.
pub fn aura_trailing_radius_deg(a: &AuraDynamics, t_min: f64) -> Option<f64> {
    (t_min > AURA_RECOVERY_LAG_MIN).then(|| aura_front_raw_deg(a, t_min - AURA_RECOVERY_LAG_MIN))
}

/// 0..1 visibility of the scintillating front: fades in over ~2.5 min, fades out as the front
/// leaves the edge of the field, and is cut by the `duration_min` safety limit.
pub fn aura_front_visibility(a: &AuraDynamics, t_min: f64) -> f64 {
    let duration_min = a.duration_min.unwrap_or(40.0);
    let t = clamp(t_min, 0.0, duration_min);
    let resolve = 1.0 - smoothstep(clamp((t - (duration_min - 8.0)) / 8.0, 0.0, 1.0));
    let max_r = a.max_radius_deg.max(1.0);
    let exit = 1.0 - smoothstep(clamp((aura_front_raw_deg(a, t) - max_r) / (0.25 * max_r), 0.0, 1.0));
    smoothstep(clamp(t / 2.5, 0.0, 1.0)) * exit * resolve
}

fn aura_at(a: &AuraDynamics, x: f64, y: f64, t_sec: f64) -> DefectEval {
    let sign = match a.side {
        Side::Right => 1.0,
        Side::Left => -1.0,
    };
    let side_coord = x * sign;
    if a.mode == AuraMode::Tia {
        let feather = 0.8;
        let mut shape = smoothstep(clamp(side_coord / feather, 0.0, 1.0));
        if let Some(r) = a.macular_sparing_deg.filter(|&r| r > 0.0) {
            let d = x.hypot(y);
            let spare = 1.0 - smoothstep(clamp((d - (r - 1.5)) / 1.5, 0.0, 1.0));
            shape *= 1.0 - 0.88 * spare;
        }
        return DefectEval {
            attenuation: clamp(0.97 * shape, 0.0, 1.0),
            glow: 0.0,
        };
    }

    let duration_min = a.duration_min.unwrap_or(40.0);
    let t_min = clamp(t_sec / 60.0, 0.0, duration_min);
    if side_coord <= 0.0 {
        return DefectEval {
            attenuation: 0.0,
            glow: 0.0,
        };
    }

    // Resolve by duration_min (default 40 min) as a safety limit.
    let resolve = 1.0 - smoothstep(clamp((t_min - (duration_min - 8.0)) / 8.0, 0.0, 1.0));
    let r_base = aura_border_radius_deg(a, t_min);
    let theta = y.atan2(x);
    let zig = 0.045 * (theta * 9.0 + t_min * 0.35).sin()
        + 0.022 * (theta * 21.0 - t_min * 0.8).sin();
    let r_border = (r_base * (1.0 + zig)).max(0.5);
    let d = x.hypot(y);

    // Negative scotoma behind the advancing border; cortex recovers `AURA_RECOVERY_LAG_MIN`
    // minutes after the front has passed, so vision returns from fixation outward.
    let core_env = smoothstep(clamp(t_min / 3.0, 0.0, 1.0)) * resolve;
    let behind_front = r_border - d;
    let inside = match aura_trailing_radius_deg(a, t_min) {
        Some(r_trail) => behind_front.min(d - r_trail),
        None => behind_front,
    };
    let core_shape = smoothstep(clamp(inside / 1.5, 0.0, 1.0));
    let attenuation = clamp(0.93 * core_env * core_shape, 0.0, 1.0);

    // Positive scintillating (zig-zag) border.
    let env = aura_front_visibility(a, t_min);
    // The border also widens as it moves peripherally (inverse cortical magnification; damped
    // with a square root so the band stays legible).
    let e2 = CORTICAL_MAGNIFICATION_E2_DEG;
    let widen = ((r_base + e2) / (a.start_radius_deg.max(0.5) + e2)).max(1.0).sqrt();
    let width = a.border_width_deg.max(0.5) * widen;
    let band = (-((d - r_border) / width).powi(2) * 2.2).exp();
    let ziggle = 0.58 + 0.42 * (0.5 + 0.5 * (theta * 22.0 + t_min * 5.5).sin());
    let glow = 1.35 * env * band * ziggle;
    DefectEval { attenuation, glow }
}

/* -------------------------------------------------------------------------- */
/* Public evaluation                                                          */
/* -------------------------------------------------------------------------- */

pub fn evaluate_field(model: &FieldModel, x: f64, y: f64, t_sec: f64) -> FieldSample {
    let year = model.year;
    let in_field = inside_normal_field(model.eye, x, y);
    let mut remaining = 1.0;
    let mut glow = 0.0;

    for sc in &model.scotomas {
        let r = evaluate_scotoma(sc, x, y, year, t_sec);
        remaining *= 1.0 - r.attenuation;
        glow += r.glow;
    }
    for sec in &model.sectors {
        let r = evaluate_sector(sec, x, y);
        remaining *= 1.0 - r.attenuation;
        glow += r.glow;
    }
    for hem in &model.hemifields {
        let r = evaluate_hemifield(hem, x, y);
        remaining *= 1.0 - r.attenuation;
        glow += r.glow;
    }
    for ring in &model.rings {
        let r = evaluate_ring(ring, x, y);
        remaining *= 1.0 - r.attenuation;
        glow += r.glow;
    }
    if model.include_blind_spot {
        remaining *= 1.0 - blind_spot_attenuation(model.eye, x, y);
    }
    if let Some(v) = &model.vasospasm {
        let r = vasospasm_at(v, x, y, t_sec);
        remaining *= 1.0 - r.attenuation;
        glow += r.glow;
    }
    if let Some(a) = &model.aura {
        let r = aura_at(a, x, y, t_sec);
        remaining *= 1.0 - r.attenuation;
        glow += r.glow;
    }
    if model.haze > 0.0 {
        remaining *= 1.0 - clamp(model.haze, 0.0, 1.0) * 0.55;
    }
    let mut transmission = clamp(remaining, 0.0, 1.0);
    // Floaters: deterministic speckle veil.
    if model.floaters > 0.0 {
        let h = hash1((x * 1.7).floor() * 13.1 + (y * 1.7).floor() * 7.7);
        if h > 0.985 {
            transmission *= 1.0 - 0.35 * clamp(model.floaters, 0.0, 1.0);
        }
    }
    FieldSample {
        transmission,
        glow: clamp(glow, 0.0, 3.0),
        distortion: clamp(model.distortion, 0.0, 1.0),
        in_field,
    }
}

pub fn evaluate_binocular(od: &FieldModel, os: &FieldModel, x: f64, y: f64, t_sec: f64) -> FieldSample {
    let a = evaluate_field(od, x, y, t_sec);
    let b = evaluate_field(os, x, y, t_sec);
    // Outside its normal field an eye contributes nothing — not a clear view. In the monocular
    // temporal crescent (OD far temporal, OS far temporal) visual loss in the only eye that can
    // see that point must survive binocular fusion.
    let transmission = match (a.in_field, b.in_field) {
        (true, true) => a.transmission.max(b.transmission),
        (true, false) => a.transmission,
        (false, true) => b.transmission,
        (false, false) => a.transmission.max(b.transmission),
    };
    let glow = (if a.in_field { a.glow } else { 0.0 }) + (if b.in_field { b.glow } else { 0.0 });
    FieldSample {
        transmission,
        glow: clamp(glow, 0.0, 3.0),
        distortion: a.distortion.max(b.distortion),
        in_field: a.in_field || b.in_field,
    }
}

pub fn evaluate_eye(eye: Eye, od: &FieldModel, os: &FieldModel, x: f64, y: f64, t_sec: f64) -> FieldSample {
    match eye {
        Eye::OU => evaluate_binocular(od, os, x, y, t_sec),
        Eye::OD => evaluate_field(od, x, y, t_sec),
        Eye::OS => evaluate_field(os, x, y, t_sec),
    }
}

/* -------------------------------------------------------------------------- */
/* Sampling                                                                   */
/* -------------------------------------------------------------------------- */

fn fill_grid(
    width: usize,
    height: usize,
    x_max: f64,
    y_max: f64,
    mut sample: impl FnMut(f64, f64) -> FieldSample,
) -> FieldGrid {
    let n = width * height;
    let mut transmission = vec![0.0_f32; n];
    let mut glow = vec![0.0_f32; n];
    let mut in_field = vec![0_u8; n];
    let mut distortion = vec![0.0_f32; n];
    for py in 0..height {
        let fy = 1.0 - (py as f64 + 0.5) / height as f64;
        let y = -y_max + 2.0 * y_max * fy;
        for px in 0..width {
            let fx = (px as f64 + 0.5) / width as f64;
            let x = -x_max + 2.0 * x_max * fx;
            let s = sample(x, y);
            let i = py * width + px;
            transmission[i] = s.transmission as f32;
            glow[i] = s.glow as f32;
            in_field[i] = u8::from(s.in_field);
            distortion[i] = s.distortion as f32;
        }
    }
    FieldGrid {
        width,
        height,
        x_max,
        y_max,
        transmission,
        glow,
        in_field,
        distortion,
    }
}

pub fn sample_field(model: &FieldModel, t_sec: f64, width: usize, height: usize) -> FieldGrid {
    sample_field_bounds(model, t_sec, width, height, FIELD_BOUNDS.0, FIELD_BOUNDS.1)
}

pub fn sample_field_bounds(
    model: &FieldModel,
    t_sec: f64,
    width: usize,
    height: usize,
    x_max: f64,
    y_max: f64,
) -> FieldGrid {
    fill_grid(width, height, x_max, y_max, |x, y| evaluate_field(model, x, y, t_sec))
}

pub fn sample_binocular(
    od: &FieldModel,
    os: &FieldModel,
    t_sec: f64,
    width: usize,
    height: usize,
) -> FieldGrid {
    sample_binocular_bounds(od, os, t_sec, width, height, FIELD_BOUNDS.0, FIELD_BOUNDS.1)
}

pub fn sample_binocular_bounds(
    od: &FieldModel,
    os: &FieldModel,
    t_sec: f64,
    width: usize,
    height: usize,
    x_max: f64,
    y_max: f64,
) -> FieldGrid {
    fill_grid(width, height, x_max, y_max, |x, y| evaluate_binocular(od, os, x, y, t_sec))
}

/* -------------------------------------------------------------------------- */
/* Metrics                                                                    */
/* -------------------------------------------------------------------------- */

fn count_active_lesions(model: &FieldModel) -> usize {
    let year = model.year;
    let scotomas = model
        .scotomas
        .iter()
        .filter(|sc| sc.appear_year.is_none_or(|ay| year >= ay))
        .count();
    scotomas + model.sectors.len() + model.hemifields.len() + model.rings.len()
}

pub const METRIC_N: usize = 121;

pub fn field_metrics(model: &FieldModel, t_sec: f64) -> FieldMetrics {
    let x_max = 100.0;
    let y_max = 90.0;
    let x_blind = match model.eye {
        MonocularEye::OD => 15.0,
        MonocularEye::OS => -15.0,
    };
    let y_blind = -1.5;
    let n = METRIC_N as f64;
    let cell_area = ((2.0 * x_max) / n) * ((2.0 * y_max) / n);
    let (mut full_weighted, mut full_loss) = (0.0, 0.0);
    let (mut central_weighted, mut central_loss) = (0.0, 0.0);
    let (mut affected, mut glow_sum, mut glow_peak, mut glow_samples) = (0.0, 0.0, 0.0_f64, 0_usize);

    for iy in 0..METRIC_N {
        let y = -y_max + ((iy as f64 + 0.5) / n) * 2.0 * y_max;
        for ix in 0..METRIC_N {
            let x = -x_max + ((ix as f64 + 0.5) / n) * 2.0 * x_max;
            if !inside_normal_field(model.eye, x, y) {
                continue;
            }
            // Exclude the physiological blind spot from both numerator and denominator.
            let qb = ((x - x_blind) / (BLIND_SPOT_RX + 0.6)).hypot((y - y_blind) / (BLIND_SPOT_RY + 0.6));
            if model.include_blind_spot && qb < 1.0 {
                continue;
            }
            let s = evaluate_field(model, x, y, t_sec);
            let loss = 1.0 - s.transmission;
            full_weighted += cell_area;
            full_loss += loss * cell_area;
            if loss > 0.5 {
                affected += cell_area;
            }
            if x.hypot(y) <= 30.0 {
                central_weighted += cell_area;
                central_loss += loss * cell_area;
            }
            if s.glow > 0.02 {
                glow_sum += s.glow;
                if s.glow > glow_peak {
                    glow_peak = s.glow;
                }
                glow_samples += 1;
            }
        }
    }
    FieldMetrics {
        central30_loss_pct: if central_weighted > 0.0 { 100.0 * central_loss / central_weighted } else { 0.0 },
        full_field_loss_pct: if full_weighted > 0.0 { 100.0 * full_loss / full_weighted } else { 0.0 },
        lesion_count: count_active_lesions(model),
        affected_area_deg2: affected,
        mean_glow: if glow_samples > 0 { glow_sum / glow_samples as f64 } else { 0.0 },
        peak_glow: glow_peak,
    }
}

pub fn binocular_metrics(od: &FieldModel, os: &FieldModel, t_sec: f64) -> FieldMetrics {
    let x_max = 100.0;
    let y_max = 90.0;
    let n = METRIC_N as f64;
    let cell_area = ((2.0 * x_max) / n) * ((2.0 * y_max) / n);
    let (mut full_weighted, mut full_loss) = (0.0, 0.0);
    let (mut central_weighted, mut central_loss) = (0.0, 0.0);
    let (mut affected, mut glow_sum, mut glow_peak, mut glow_samples) = (0.0, 0.0, 0.0_f64, 0_usize);

    for iy in 0..METRIC_N {
        let y = -y_max + ((iy as f64 + 0.5) / n) * 2.0 * y_max;
        for ix in 0..METRIC_N {
            let x = -x_max + ((ix as f64 + 0.5) / n) * 2.0 * x_max;
            let in_od = inside_normal_field(MonocularEye::OD, x, y);
            let in_os = inside_normal_field(MonocularEye::OS, x, y);
            if !in_od && !in_os {
                continue;
            }
            // Exclude the two monocular blind spots where they are the only excluded region.
            let q_od = ((x - 15.0) / (BLIND_SPOT_RX + 0.6)).hypot((y + 1.5) / (BLIND_SPOT_RY + 0.6));
            let q_os = ((x + 15.0) / (BLIND_SPOT_RX + 0.6)).hypot((y + 1.5) / (BLIND_SPOT_RY + 0.6));
            if in_od && !in_os && q_od < 1.0 {
                continue;
            }
            if in_os && !in_od && q_os < 1.0 {
                continue;
            }
            let s = evaluate_binocular(od, os, x, y, t_sec);
            let loss = 1.0 - s.transmission;
            full_weighted += cell_area;
            full_loss += loss * cell_area;
            if loss > 0.5 {
                affected += cell_area;
            }
            if x.hypot(y) <= 30.0 {
                central_weighted += cell_area;
                central_loss += loss * cell_area;
            }
            if s.glow > 0.02 {
                glow_sum += s.glow;
                if s.glow > glow_peak {
                    glow_peak = s.glow;
                }
                glow_samples += 1;
            }
        }
    }
    FieldMetrics {
        central30_loss_pct: if central_weighted > 0.0 { 100.0 * central_loss / central_weighted } else { 0.0 },
        full_field_loss_pct: if full_weighted > 0.0 { 100.0 * full_loss / full_weighted } else { 0.0 },
        lesion_count: count_active_lesions(od) + count_active_lesions(os),
        affected_area_deg2: affected,
        mean_glow: if glow_samples > 0 { glow_sum / glow_samples as f64 } else { 0.0 },
        peak_glow: glow_peak,
    }
}

/* -------------------------------------------------------------------------- */
/* Retinal ↔ visual-field transforms                                          */
/* -------------------------------------------------------------------------- */

/// Fundus coordinates (mm; u temporal+, v superior+) → visual field degrees.
/// The retinal image is inverted (superior retina → inferior field) and reversed
/// (temporal retina → nasal field).
pub fn retinal_to_field(u_mm: f64, v_mm: f64) -> Vec2 {
    Vec2::new(
        -u_mm * RETINAL_FIELD_DEG_PER_MM,
        -v_mm * RETINAL_FIELD_DEG_PER_MM,
    )
}

pub fn field_to_retinal(x_deg: f64, y_deg: f64) -> Vec2 {
    Vec2::new(
        -x_deg / RETINAL_FIELD_DEG_PER_MM,
        -y_deg / RETINAL_FIELD_DEG_PER_MM,
    )
}

/// Convert field degrees along a meridian to retinal mm arc.
pub fn field_to_retinal_arc_mm(x_deg: f64, y_deg: f64) -> f64 {
    x_deg.hypot(y_deg) / RETINAL_FIELD_DEG_PER_MM
}

/// Convert degrees to radians (re-exported for UI geometry consumers).
pub fn deg_to_rad(deg: f64) -> f64 {
    deg * DEG2RAD
}

/// Convert radians to degrees.
pub fn rad_to_deg(rad: f64) -> f64 {
    rad * RAD2DEG
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseline::make_baseline_model;

    fn raw_model(eye: MonocularEye) -> FieldModel {
        let mut m = FieldModel::empty("test", eye, 2026.0);
        m.include_blind_spot = false;
        m
    }

    #[test]
    fn normal_field_limits_at_cardinal_angles() {
        assert!((natural_limit_deg(MonocularEye::OD, 0.0) - 100.0).abs() < 1e-5);
        assert!((natural_limit_deg(MonocularEye::OD, -std::f64::consts::PI) - 60.0).abs() < 1e-9);
        assert!((natural_limit_deg(MonocularEye::OD, std::f64::consts::FRAC_PI_2) - 58.0).abs() < 1e-9);
        assert!((natural_limit_deg(MonocularEye::OD, -std::f64::consts::FRAC_PI_2) - 72.0).abs() < 1e-9);
        assert!((natural_limit_deg(MonocularEye::OS, 0.0) - 60.0).abs() < 1e-9);
        assert!((natural_limit_deg(MonocularEye::OS, std::f64::consts::PI) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn blind_spot_is_temporal_in_each_eye() {
        assert!((blind_spot_attenuation(MonocularEye::OD, 15.0, -1.5) - 1.0).abs() < 1e-3);
        assert!((blind_spot_attenuation(MonocularEye::OS, -15.0, -1.5) - 1.0).abs() < 1e-3);
        assert!(blind_spot_attenuation(MonocularEye::OD, -15.0, -1.5) < 0.05);
        assert!(blind_spot_attenuation(MonocularEye::OS, 15.0, -1.5) < 0.05);
        let od = make_baseline_model(MonocularEye::OD, 2026.0);
        assert!(evaluate_field(&od, 15.0, -1.5, 0.0).transmission < 0.02);
        assert!(evaluate_field(&od, 0.0, 0.0, 0.0).in_field);
        assert!(!evaluate_field(&od, 0.0, 89.0, 0.0).in_field);
    }

    #[test]
    fn retina_field_round_trip_and_inversion() {
        let f = retinal_to_field(2.6087, 3.0);
        assert!(f.x < 0.0);
        assert!(f.y < 0.0);
        let back = field_to_retinal(f.x, f.y);
        assert!((back.x - 2.6087).abs() < 1e-6);
        assert!((back.y - 3.0).abs() < 1e-6);
    }

    #[test]
    fn scotoma_depth_feather_and_deterministic_sampling() {
        let mut m = raw_model(MonocularEye::OD);
        m.scotomas.push(Scotoma::simple("s", 10.0, 5.0, 2.0, 1.5, 0.9, 1.0));
        assert!((evaluate_field(&m, 10.0, 5.0, 0.0).transmission - 0.1).abs() < 1e-5);
        assert!((evaluate_field(&m, 50.0, 50.0, 0.0).transmission - 1.0).abs() < 1e-12);
        let edge_in = evaluate_field(&m, 12.5, 5.0, 0.0).transmission;
        let edge_out = evaluate_field(&m, 14.5, 5.0, 0.0).transmission;
        assert!(edge_in < 1.0 && edge_in > 0.1);
        assert!((edge_out - 1.0).abs() < 1e-5);
        let g1 = sample_field(&m, 0.0, 32, 24);
        let g2 = sample_field(&m, 0.0, 32, 24);
        assert_eq!(g1.transmission, g2.transmission);
        assert_eq!(g1.transmission.len(), 32 * 24);
    }

    #[test]
    fn sector_hemifield_ring_haze_behave() {
        let mut m = raw_model(MonocularEye::OD);
        m.sectors.push(SectorDefect {
            id: "sec",
            apex: Vec2::new(15.87, -6.5),
            start_deg: 0.7,
            end_deg: 90.0,
            radius: 40.0,
            depth: 905.0,
            feather: 1.0,
            kind: None,
            label: None,
        });
        // Correct numeric values for a clean analytic check.
        m.sectors[0].apex = Vec2::new(15.0, -1.5);
        m.sectors[0].start_deg = 0.0;
        m.sectors[0].depth = 0.9;
        m.hemifields.push(HemifieldDefect {
            id: "hem",
            side: Side::Left,
            depth: 0.8,
            feather: 1.0,
            macular_sparing_deg: Some(5.0),
            label: None,
        });
        m.rings.push(RingDefect {
            id: "ring",
            center: Vec2::new(0.0, 0.0),
            inner_radius: 5.0,
            outer_radius: 8.0,
            depth: 0.9,
            feather: 0.5,
            kind: None,
            label: None,
        });
        m.haze = 0.4;
        // sector × haze at 35° right on the axis of the apex (apex y = -1.5 → y = 0 is inside the sector)
        let v = evaluate_field(&m, 35.0, 0.0, 0.0).transmission;
        assert!((v - 0.078).abs() < 0.03, "sector×haze={v}");
        assert!(evaluate_field(&m, -20.0, 5.0, 0.0).transmission < 0.3);
        assert!(
            evaluate_field(&m, -1.0, 0.0, 0.0).transmission
                > evaluate_field(&m, -20.0, 5.0, 0.0).transmission
        );
        assert!(
            evaluate_field(&m, 6.5, 0.0, 0.0).transmission
                < evaluate_field(&m, 2.0, 0.0, 0.0).transmission
        );
        assert!(evaluate_field(&m, 60.0, 40.0, 0.0).transmission < 0.8);
    }

    #[test]
    fn binocular_fusion_and_metrics_are_bounded() {
        let od = make_baseline_model(MonocularEye::OD, 2026.0);
        let os = make_baseline_model(MonocularEye::OS, 2026.0);
        for (x, y) in [(0.0, 0.0), (6.5, 4.0), (-9.0, -6.0), (15.0, -1.5), (40.0, 20.0)] {
            let a = evaluate_field(&od, x, y, 0.0);
            let b = evaluate_field(&os, x, y, 0.0);
            let both = evaluate_binocular(&od, &os, x, y, 0.0);
            assert!(both.transmission >= a.transmission.max(b.transmission) - 1e-9);
        }
        let m = binocular_metrics(&od, &os, 0.0);
        assert!((0.0..=100.0).contains(&m.central30_loss_pct));
        assert!((0.0..=100.0).contains(&m.full_field_loss_pct));
        let healthy = raw_model(MonocularEye::OD);
        let mut healthy = healthy;
        healthy.include_blind_spot = true;
        let hm = field_metrics(&healthy, 0.0);
        assert!(hm.central30_loss_pct < 0.01);
        assert!(hm.full_field_loss_pct < 0.01);
    }
}
