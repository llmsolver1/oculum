//! Deterministic visual-field geometry, evaluation, sampling and metrics.

use crate::math::{DEG2RAD, clamp, shimmer, smoothstep, wrap_deg};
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

/// Signed distance to an ellipse, negative inside (exact for a circle).
fn ellipse_boundary_distance(
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    rotation_deg: f64,
) -> f64 {
    let dx = x - cx;
    let dy = y - cy;
    let th = -(rotation_deg * std::f64::consts::PI) / 180.0;
    let (s, c) = th.sin_cos();
    let u = dx * c - dy * s;
    let v = dx * s + dy * c;
    let q = (u / rx).hypot(v / ry);
    (q - 1.0) * (rx * ry).sqrt()
}

pub fn blind_spot_attenuation(eye: MonocularEye, x: f64, y: f64) -> f64 {
    let centre = blind_spot_for(eye);
    let distance = ellipse_boundary_distance(
        x,
        y,
        centre.x,
        centre.y,
        BLIND_SPOT_RX,
        BLIND_SPOT_RY,
        0.0,
    );
    1.0 - smoothstep(distance / BLIND_SPOT_FEATHER)
}

/* -------------------------------------------------------------------------- */
/* Static primitives                                                          */
/* -------------------------------------------------------------------------- */

/// Time a lesion takes to reach its full depth on the year timeline (a display ramp, not data).
pub const APPEAR_YEARS: f64 = 0.1;

pub(crate) fn appear_factor(sc: &Scotoma, year: f64) -> f64 {
    match sc.appear_year {
        None => 1.0,
        Some(ay) => smoothstep(clamp((year - ay) / APPEAR_YEARS, 0.0, 1.0)),
    }
}

pub(crate) fn growth_factor(sc: &Scotoma, year: f64) -> f64 {
    match (sc.grow_year, sc.grow_to) {
        (Some(gy), Some(gt)) => 1.0 + (gt - 1.0) * clamp((year - gy) / 1.0, 0.0, 1.0),
        _ => 1.0,
    }
}

struct DefectEval {
    attenuation: f64,
    glow: f64,
}

fn evaluate_scotoma(sc: &Scotoma, x: f64, y: f64, year: f64, shimmer_sec: f64) -> DefectEval {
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
    let distance = ellipse_boundary_distance(
        x,
        y,
        sc.center.x,
        sc.center.y,
        rx,
        ry,
        sc.rotation_deg,
    );
    let feather = sc.feather.max(1e-4);
    let shape = 1.0 - smoothstep(distance / feather);
    let attenuation = clamp(sc.depth * shape * appear, 0.0, 1.0);
    let mut glow = 0.0;
    if let Some(strength) = sc.shimmer.filter(|&s| s > 0.0) {
        let width = sc.shimmer_width_deg.unwrap_or((0.7_f64).max(feather * 2.0));
        let t = distance / width;
        let rim = (-(t * t)).exp();
        let angle = (y - sc.center.y).atan2(x - sc.center.x);
        glow = strength * rim * appear * (0.55 + 0.45 * shimmer(angle, shimmer_sec));
    }
    DefectEval { attenuation, glow }
}

fn evaluate_sector(sec: &SectorDefect, x: f64, y: f64) -> DefectEval {
    let dx = x - sec.apex.x;
    let dy = y - sec.apex.y;
    let dist = dx.hypot(dy);
    let span = sec.span_deg();
    let delta = wrap_deg(dy.atan2(dx).to_degrees() - sec.start_deg);
    let radial_margin = if sec.inner_radius > 0.0 { (sec.radius - dist).min(dist - sec.inner_radius) } else { sec.radius - dist };
    let angular_margin = if span >= 360.0 {
        f64::INFINITY
    } else if delta <= span {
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

/// Strength of an attack, 0..1: onset over 8% of its duration, recovery between 55% and 86%.
pub fn vasospasm_envelope(t_sec: f64, duration_sec: f64) -> f64 {
    let t = clamp(t_sec / duration_sec.max(1.0), 0.0, 1.0);
    smoothstep(t / 0.08) * (1.0 - smoothstep((t - 0.55) / 0.31))
}

/// Growth of the permanent dot an attack leaves behind, 0..1.
pub fn vasospasm_residual(t_sec: f64, duration_sec: f64) -> f64 {
    smoothstep((t_sec / duration_sec.max(1.0) - 0.86) / 0.14)
}

/// Depth of the scotoma at the height of an attack.
pub(crate) const VASOSPASM_DEPTH: f64 = 0.94;

fn vasospasm_at(v: &VasospasmDynamics, x: f64, y: f64, t_sec: f64, shimmer_sec: f64) -> DefectEval {
    let t = clamp(t_sec, 0.0, v.duration_sec.max(1.0));
    let env = vasospasm_envelope(t, v.duration_sec);

    let dx = x - v.center.x;
    let dy = y - v.center.y;
    let q = (dx / v.rx).hypot(dy / v.ry);
    let mean_r = (v.rx * v.ry).sqrt();
    let signed = (q - 1.0) * mean_r;
    let feather = 1.0;
    let shape = 1.0 - smoothstep(clamp(signed / feather, 0.0, 1.0));
    let attenuation = clamp(VASOSPASM_DEPTH * env * shape, 0.0, 1.0);

    let theta = dy.atan2(dx);
    let rim_width = 1.35;
    let rim_t = signed / rim_width;
    let rim = (-(rim_t * rim_t)).exp();
    let rim_noise = 0.55 + 0.45 * shimmer(theta, shimmer_sec);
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
        let res_env = vasospasm_residual(t, v.duration_sec);
        let qr = (dx / rr).hypot(dy / rr);
        let rshape = 1.0 - smoothstep(clamp((qr - 1.0) * rr / 0.5, 0.0, 1.0));
        residual = rd * res_env * rshape;
    }
    DefectEval {
        attenuation: clamp(attenuation.max(residual), 0.0, 1.0),
        glow,
    }
}

/// Cortical magnification of human V1, M(E) = 17.3 mm / (E + 0.75°): Horton & Hoyt 1991,
/// doi:10.1001/archopht.1991.01080060080030, as used in doi:10.7554/eLife.67685.
pub const CORTICAL_MAGNIFICATION_E2_DEG: f64 = 0.75;
pub const CORTICAL_MAGNIFICATION_K_MM: f64 = 17.3;
/// Speed of the aura's front across the cortex, mm/min. Hadjikhani et al. 2001 measured 3.5 ± 1.1 in
/// human visual cortex (doi:10.1073/pnas.071582498).
pub const AURA_SPEED_MM_PER_MIN: f64 = 3.0;
/// Time a place in the cortex stays depressed after the front. The same study reports a scotoma of
/// "a few minutes" and 22–27 min for front and scotoma together to cross the field; 8 min gives 26.
pub const AURA_RECOVERY_LAG_MIN: f64 = 8.0;
/// Cortical distance over which function is lost behind the front, and over which it returns.
pub const AURA_RISE_MM: f64 = 3.0;
pub const AURA_RECOVER_MM: f64 = 6.0;
/// Half-width of the scintillating band on the cortex.
pub const AURA_BAND_MM: f64 = 3.0;

/// Distance on V1 from the foveal representation to eccentricity `e_deg` (the integral of M).
pub fn cortical_mm(e_deg: f64) -> f64 {
    let e2 = CORTICAL_MAGNIFICATION_E2_DEG;
    CORTICAL_MAGNIFICATION_K_MM * ((e_deg.max(0.0) + e2) / e2).ln()
}

/// Eccentricity represented at a distance on V1 (inverse of [`cortical_mm`]).
pub fn cortical_eccentricity_deg(mm: f64) -> f64 {
    let e2 = CORTICAL_MAGNIFICATION_E2_DEG;
    e2 * ((mm / CORTICAL_MAGNIFICATION_K_MM).exp() - 1.0)
}

/// Position of the front on V1, mm from the foveal representation. It moves at constant speed.
pub fn aura_front_mm(a: &AuraDynamics, t_min: f64) -> f64 {
    cortical_mm(a.start_radius_deg) + a.cortical_speed_mm_per_min * t_min.max(0.0)
}

/// Eccentricity of the scintillating border. Constant speed on the cortex makes it start slowly near
/// fixation and accelerate outwards: about 0.65°/min at 3°, and the edge of the field after 18 min.
pub fn aura_border_radius_deg(a: &AuraDynamics, t_min: f64) -> f64 {
    cortical_eccentricity_deg(aura_front_mm(a, t_min)).min(a.max_radius_deg)
}

/// Loss of function, 0..1, at `d_mm` on V1 when the front is at `front_mm`. The model lets the wave
/// run outwards only: cortex on the foveal side of its starting point stays normal.
pub fn aura_depression(a: &AuraDynamics, d_mm: f64, front_mm: f64) -> f64 {
    let lag_mm = AURA_RECOVERY_LAG_MIN * a.cortical_speed_mm_per_min;
    let reached = smoothstep((front_mm - d_mm) / AURA_RISE_MM);
    let recovered = smoothstep((front_mm - lag_mm - d_mm) / AURA_RECOVER_MM);
    aura_start_gate(a, d_mm) * reached * (1.0 - recovered)
}

fn aura_start_gate(a: &AuraDynamics, d_mm: f64) -> f64 {
    smoothstep((d_mm - cortical_mm(a.start_radius_deg)) / 2.0)
}

/// Visibility of the scintillating front, 0..1: it fades in over 2.5 min and out as it leaves the field.
pub fn aura_front_visibility(a: &AuraDynamics, t_min: f64) -> f64 {
    let beyond = aura_front_mm(a, t_min) - cortical_mm(a.max_radius_deg);
    smoothstep(t_min / 2.5) * (1.0 - smoothstep(beyond / (2.0 * AURA_BAND_MM)))
}

fn aura_at(a: &AuraDynamics, x: f64, y: f64, t_sec: f64, shimmer_sec: f64) -> DefectEval {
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

    if side_coord <= 0.0 {
        return DefectEval { attenuation: 0.0, glow: 0.0 };
    }
    let t_min = (t_sec / 60.0).max(0.0);
    let front = aura_front_mm(a, t_min);
    let theta = y.atan2(x);
    // The fortification zig-zag stands on the front; its shape does not move along it.
    let zigzag = 0.8 * (theta * 9.0).sin() + 0.4 * (theta * 21.0).sin();
    let d = cortical_mm(x.hypot(y));
    let attenuation = 0.93 * aura_depression(a, d + zigzag, front);
    let band = (-((d + zigzag - front) / AURA_BAND_MM).powi(2)).exp();
    let strokes = 0.79 + 0.21 * (theta * 22.0).sin();
    let glow = 1.35
        * aura_front_visibility(a, t_min)
        * aura_start_gate(a, d + 1.0)
        * band
        * strokes
        * (0.7 + 0.3 * shimmer(theta, shimmer_sec));
    DefectEval { attenuation, glow }
}

/// Loss of transmission by drifting floaters: a few soft dots that sink and sway slowly.
fn floaters_at(amount: f64, x: f64, y: f64, seconds: f64) -> f64 {
    let dots = (0..9).map(|i| {
        let k = f64::from(i);
        let (cx, cy) = (27.0 * (k * 2.4).cos() * (0.25 + k / 10.0), 24.0 * (k * 2.4).sin() * (0.25 + k / 10.0));
        let (sway, sink) = (4.0 * (0.21 * seconds + k).sin(), 3.0 * (0.13 * seconds + 1.7 * k).sin());
        let r = (x - cx - sway).hypot(y - cy - sink) / (1.0 + 0.12 * k);
        (-r * r).exp()
    });
    0.35 * clamp(amount, 0.0, 1.0) * dots.fold(0.0, f64::max)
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
        let r = evaluate_scotoma(sc, x, y, year, model.shimmer_sec);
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
        let r = vasospasm_at(v, x, y, t_sec, model.shimmer_sec);
        remaining *= 1.0 - r.attenuation;
        glow += r.glow;
    }
    if let Some(a) = &model.aura {
        let r = aura_at(a, x, y, t_sec, model.shimmer_sec);
        remaining *= 1.0 - r.attenuation;
        glow += r.glow;
    }
    if model.haze > 0.0 {
        remaining *= 1.0 - clamp(model.haze, 0.0, 1.0) * 0.55;
    }
    let mut transmission = clamp(remaining, 0.0, 1.0);
    if model.floaters > 0.0 {
        transmission *= 1.0 - floaters_at(model.floaters, x, y, model.shimmer_sec);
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
    // An aura is one event in the cortex: closing an eye does not halve it. Light seen by one eye
    // is not dimmed by the other either, so the brighter view stands for both.
    let glow = (if a.in_field { a.glow } else { 0.0 }).max(if b.in_field { b.glow } else { 0.0 });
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

/// Integration step of the metrics: fine inside 30°, coarse outside.
const CENTRAL_STEP_DEG: f64 = 0.5;
const PERIPHERAL_STEP_DEG: f64 = 1.5;
const CENTRAL_DEG: f64 = 30.0;

/// Visits a polar grid of the whole field with the solid angle of each cell. The unit is the square
/// degree at fixation; a flat map would overweight the periphery by E / sin E.
fn for_each_cell(refine: f64, mut visit: impl FnMut(f64, f64, f64, bool)) {
    let mut rings = |from: f64, to: f64, step: f64, central: bool| {
        let n = ((to - from) / step * refine).round();
        let width = (to - from) / n;
        for i in 0..n as u32 {
            let e = from + (f64::from(i) + 0.5) * width;
            let sectors = (std::f64::consts::TAU * e / width).ceil().max(8.0);
            let area = (e * DEG2RAD).sin() / DEG2RAD * width * std::f64::consts::TAU / sectors;
            for j in 0..sectors as u32 {
                let (sin, cos) = ((f64::from(j) + 0.5) / sectors * std::f64::consts::TAU).sin_cos();
                visit(e * cos, e * sin, area, central);
            }
        }
    };
    rings(0.0, CENTRAL_DEG, CENTRAL_STEP_DEG, true);
    rings(CENTRAL_DEG, FIELD_BOUNDS.0, PERIPHERAL_STEP_DEG, false);
}

fn in_blind_spot_margin(eye: MonocularEye, x: f64, y: f64) -> bool {
    let c = blind_spot_for(eye);
    ((x - c.x) / (BLIND_SPOT_RX + 0.6)).hypot((y - c.y) / (BLIND_SPOT_RY + 0.6)) < 1.0
}

/// Weighted means over the cells where `sample` returns a value.
fn measure(refine: f64, lesion_count: usize, sample: impl Fn(f64, f64) -> Option<FieldSample>) -> FieldMetrics {
    let [mut area, mut loss, mut central, mut central_loss, mut affected] = [0.0; 5];
    let (mut glow, mut glow_area, mut peak_glow) = (0.0, 0.0, 0.0_f64);
    for_each_cell(refine, |x, y, cell, is_central| {
        let Some(s) = sample(x, y) else { return };
        let lost = 1.0 - s.transmission;
        area += cell;
        loss += lost * cell;
        if is_central {
            central += cell;
            central_loss += lost * cell;
        }
        if lost > 0.5 {
            affected += cell;
        }
        if s.glow > 0.02 {
            glow += s.glow * cell;
            glow_area += cell;
            peak_glow = peak_glow.max(s.glow);
        }
    });
    let mean = |sum: f64, over: f64| if over > 0.0 { sum / over } else { 0.0 };
    FieldMetrics {
        central30_loss_pct: 100.0 * mean(central_loss, central),
        full_field_loss_pct: 100.0 * mean(loss, area),
        lesion_count,
        affected_area_deg2: affected,
        mean_glow: mean(glow, glow_area),
        peak_glow,
    }
}

/// The model as the metrics see it: shimmer held still and floaters, which are no field loss, removed.
fn steady(model: &FieldModel) -> FieldModel {
    FieldModel { shimmer_sec: 0.0, floaters: 0.0, ..model.clone() }
}

pub fn field_metrics(model: &FieldModel, t_sec: f64) -> FieldMetrics {
    field_metrics_at(model, t_sec, 1.0)
}

/// [`field_metrics`] on a grid `refine` times finer, to check convergence.
pub fn field_metrics_at(model: &FieldModel, t_sec: f64, refine: f64) -> FieldMetrics {
    let model = steady(model);
    measure(refine, count_active_lesions(&model), |x, y| {
        // The physiological blind spot counts neither as seen nor as lost.
        let blind = model.include_blind_spot && in_blind_spot_margin(model.eye, x, y);
        (!blind && inside_normal_field(model.eye, x, y)).then(|| evaluate_field(&model, x, y, t_sec))
    })
}

pub fn binocular_metrics(od: &FieldModel, os: &FieldModel, t_sec: f64) -> FieldMetrics {
    let (od, os) = (steady(od), steady(os));
    measure(1.0, count_active_lesions(&od) + count_active_lesions(&os), |x, y| {
        let [right, left] = [MonocularEye::OD, MonocularEye::OS].map(|eye| {
            (inside_normal_field(eye, x, y), in_blind_spot_margin(eye, x, y))
        });
        // A blind spot matters only where the other eye does not see.
        let seen = match (right, left) {
            ((true, _), (true, _)) => true,
            ((true, blind), (false, _)) | ((false, _), (true, blind)) => !blind,
            _ => false,
        };
        seen.then(|| evaluate_binocular(&od, &os, x, y, t_sec))
    })
}

/* -------------------------------------------------------------------------- */
/* Retinal ↔ visual-field transforms                                          */
/* -------------------------------------------------------------------------- */

/// Visual-field degrees → retina of `eye`, mm along the retina from the fovea: x temporal, y
/// superior. The image is upside down and reversed left to right, so the temporal field falls on
/// the nasal retina of either eye.
pub fn field_to_fundus(eye: MonocularEye, x_deg: f64, y_deg: f64) -> Vec2 {
    let temporal_field = match eye {
        MonocularEye::OD => x_deg,
        MonocularEye::OS => -x_deg,
    };
    Vec2::new(-temporal_field / RETINAL_FIELD_DEG_PER_MM, -y_deg / RETINAL_FIELD_DEG_PER_MM)
}

/// Inverse of [`field_to_fundus`].
pub fn fundus_to_field(eye: MonocularEye, temporal_mm: f64, superior_mm: f64) -> Vec2 {
    let temporal_field = -temporal_mm * RETINAL_FIELD_DEG_PER_MM;
    Vec2::new(
        match eye {
            MonocularEye::OD => temporal_field,
            MonocularEye::OS => -temporal_field,
        },
        -superior_mm * RETINAL_FIELD_DEG_PER_MM,
    )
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
    fn retina_and_field_are_inverted_and_mirrored_between_the_eyes() {
        for eye in [MonocularEye::OD, MonocularEye::OS] {
            // Temporal superior retina sees the nasal inferior field: left of centre for OD, right for OS.
            let f = fundus_to_field(eye, 3.0, 2.0);
            assert_eq!(f.x < 0.0, eye == MonocularEye::OD);
            assert!(f.y < 0.0 && (f.x.abs() - 3.0 * 3.37).abs() < 0.01 && (f.y + 2.0 * 3.37).abs() < 0.01);
            let back = field_to_fundus(eye, f.x, f.y);
            assert!((back.x - 3.0).abs() < 1e-9 && (back.y - 2.0).abs() < 1e-9);
            // The blind spot is the optic disc: nasal to the fovea and slightly above it.
            let spot = blind_spot_for(eye);
            let disc = field_to_fundus(eye, spot.x, spot.y);
            assert!((disc.x + 4.45).abs() < 0.01 && (disc.y - 0.445).abs() < 0.01, "{disc:?}");
        }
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
            inner_radius: 0.0,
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
