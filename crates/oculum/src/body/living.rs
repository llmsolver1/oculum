//! Where a point of the atlas is while the body lives: the female figure, breathing, swaying, the
//! heartbeat and the step of a leg. `atlas_shape` and `pose` of `model.wgsl` move every vertex like
//! this. Names on the picture need the same for their points: the renderers send points at rest,
//! and the page moves them to the moment of the picture that is shown.
type V = [f32; 3];

/// What moves the body at one moment: the values that the shader gets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Motion {
    pub female: f32,
    /// 0 still, 1 breathes and sways, 2 a period that repeats: no swaying.
    pub breathing: f32,
    pub t: f32,
    /// How far the chest is filled (`idle.y`).
    pub breath: f32,
    /// Heartbeats a second of a heart shown by itself, or 0.
    pub beat: f32,
    /// How far through its step the left leg is, 0..1.
    pub stride: Option<f32>,
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn sum(a: V, b: V, k: f32) -> V {
    std::array::from_fn(|i| a[i] + b[i] * k)
}

/// `atlas_shape` without the eyelids, which carry no names. `leaflet`: a valve of the heart.
fn shape(src: V, m: &Motion, leaflet: bool) -> V {
    let mut q = src;
    let fem = m.female;
    if fem > 0.001 {
        let shoulder = step(1.24, 1.36, q[1]) * (1. - step(1.46, 1.56, q[1]));
        let hips = step(0.72, 0.84, q[1]) * (1. - step(0.90, 1.00, q[1]));
        let waist = step(0.98, 1.06, q[1]) * (1. - step(1.12, 1.20, q[1]));
        let chest = step(1.18, 1.27, q[1]) * (1. - step(1.34, 1.42, q[1]));
        q[0] *= 1. + fem * (-0.075 * shoulder + 0.09 * hips - 0.055 * waist + 0.012 * chest);
        q[2] *= 1. + fem * (0.035 * hips - 0.02 * waist);
        let bx = (-(q[0] * q[0]) / 0.0056).exp();
        let by = (-((q[1] - 1.255) * (q[1] - 1.255)) / 0.0032).exp();
        q[2] += fem * 0.018 * bx * by * step(0.015, 0.11, q[2]);
    }
    if m.breathing <= 0.5 {
        return q;
    }
    let (t, fill) = (m.t, m.breath - super::BREATH_REST);
    let sway = if m.breathing > 1.5 { 0. } else { 1. };
    let chest = step(1.08, 1.24, q[1]) * (1. - step(1.42, 1.56, q[1]));
    let upper = step(1.38, 1.52, q[1]) * (1. - step(1.60, 1.72, q[1]));
    let torso = step(0.53, 0.92, q[1]) * (1. - step(1.08, 1.36, q[1]));
    let wide = fill * 0.052 * chest;
    q[0] *= 1. + wide;
    q[2] *= 1. + wide * 1.15;
    q[1] += fill * 0.0045 * chest + fill * 0.0032 * upper;
    let dome = step(1.075, 1.19, src[1]) * (1. - step(1.235, 1.325, src[1]));
    let central = 1. - step(0.07, 0.137, src[0].abs());
    q[1] -= fill * 0.014 * dome * central;
    q[0] += sway * torso * (0.00235 * (0.69 * t + 0.17).sin() + 0.00154 * (0.34 * t + 2.2).cos());
    q[2] += sway * 0.00215 * torso * (0.53 * t + 4.1).sin();
    let (dy, dz) = (q[1] - 1.36, q[2] + 0.02);
    let (s, c) = (chest * (sway * (0.009 * (0.92 * t - 0.92).sin() + 0.004 * (0.37 * t + 1.2).cos()) + 0.018 * fill)).sin_cos();
    q[1] = 1.36 + dy * c - dz * s;
    q[2] = -0.02 + dy * s + dz * c;
    if m.beat > 0. {
        let phase = (t * m.beat).rem_euclid(1.);
        let squeeze = step(0.03, 0.34, phase) * (1. - 0.75 * step(0.51, 0.73, phase) - 0.25 * step(0.87, 1., phase));
        let atrial = step(0.87, 0.97, phase) + 1. - step(0., 0.10, phase);
        let axis = {
            let a = [0.52f32, -0.74, 0.43];
            let l = dot(a, a).sqrt();
            a.map(|v| v / l)
        };
        let d = sum(src, [0.019, 1.302, 0.020], -1.);
        let long = dot(d, axis);
        let vent = step(-0.02, 0.023, long);
        let anchored = 1. - step(1.315, 1.365, src[1]);
        let radial = sum(d, axis, -long);
        let beat = (0.055 * atrial * (1. - vent) + 0.097 * squeeze * vent) * anchored;
        let turn = cross(axis, radial);
        q = std::array::from_fn(|i| q[i] + beat * (-radial[i] - 0.60 * long * axis[i] + 0.38 * turn[i]));
        if leaflet && src[1] < 1.304 {
            q = sum(q, axis, -0.0038 * squeeze * (1. - step(1.258, 1.298, src[1])));
        }
    } else {
        let d = sum(q, [0.036, 1.359, -0.012], -1.);
        let near = (1. - step(0.03, 0.18, dot(d, d).sqrt())) * chest;
        q = sum(q, d, (t * std::f32::consts::TAU * 1.25).sin().max(0.).powi(6) * near * 0.035);
    }
    q
}

/// Turns `p` about the x axis through `centre`.
fn joint(p: V, centre: V, a: f32) -> V {
    let (s, c) = a.sin_cos();
    let (y, z) = (p[1] - centre[1], p[2] - centre[2]);
    [p[0], centre[1] + y * c - z * s, centre[2] + y * s + z * c]
}
/// `pose` of the shader for a walk (`motion.x` 1), which is all that the atlas shows by itself.
fn walk(src: V, segment: u32, phase: f32) -> V {
    let t = phase * std::f32::consts::TAU;
    let side = if src[0] > 0. { 1. } else { -1. };
    let (x, y) = (src[0].abs(), src[1]);
    let is = |segments: std::ops::RangeInclusive<u32>| if segments.contains(&segment) { 1. } else { 0. };
    let (mut arm, mut forearm) = (is(1..=3), is(2..=3));
    let (mut leg, mut shin) = (is(4..=6), is(5..=6));
    if segment == 7 {
        arm = step(0.123, 0.188, x) * (1. - step(1.37, 1.48, y));
        forearm = arm * (1. - step(1.066, 1.128, y));
    }
    if segment == 8 {
        leg = 1. - step(0.81, 0.92, y);
        shin = 1. - step(0.40, 0.47, y);
    }
    let stride = t.sin() * side;
    let mut p = joint(src, [side * 0.077, 0.435, -0.028], shin * (0.14 + 0.98 * (t.cos() * side).max(0.)));
    p = joint(p, [side * 0.081, 0.859, -0.002], -leg * (0.12 + stride * 0.45));
    p = joint(p, [side * 0.221, 1.098, -0.026], -forearm * 0.53);
    p = joint(p, [side * 0.17, 1.373, -0.027], arm * stride * 0.48);
    p[1] += 0.025 * (2. * t).sin();
    p
}

/// The segment of a part, and whether it is a valve of the heart.
pub(crate) fn kind(part: usize) -> (u32, bool) {
    super::catalog().parts.get(part).map_or((0, false), |p| (super::muscles::segment(p), p.layer == 5 && super::is_valve_tissue(&p.name)))
}
/// Where a point at rest is at this moment. `segment`: of its part (`muscles::segment`).
pub(crate) fn place(rest: V, segment: u32, leaflet: bool, m: &Motion) -> V {
    let q = shape(rest, m, leaflet);
    m.stride.map_or(q, |phase| walk(q, segment, phase))
}
/// Where a point that is at `now` would be at rest.
pub(crate) fn rest(now: V, segment: u32, leaflet: bool, m: &Motion) -> V {
    // Newton's method: a leg turns by more than 60°, where simply taking off what is missing would
    // never end. A rigid segment is there after one step.
    const H: f32 = 2e-3;
    let miss = |p: V| sum(now, place(p, segment, leaflet, m), -1.);
    let (mut at, mut left) = (now, miss(now));
    for _ in 0..12 {
        if dot(left, left) < 1e-11 {
            break;
        }
        let slope: [V; 3] = std::array::from_fn(|k| {
            let by = |d: f32| {
                let mut p = at;
                p[k] += d;
                place(p, segment, leaflet, m)
            };
            sum(by(H), by(-H), -1.).map(|v| v / (2. * H))
        });
        let [a, b, c] = slope;
        let det = dot(a, cross(b, c));
        if det.abs() < 1e-3 {
            break;
        }
        let by = [dot(left, cross(b, c)) / det, dot(a, cross(left, c)) / det, dot(a, cross(b, left)) / det];
        // Where tissue bends, a whole step can lead too far.
        let Some(next) = [1., 0.5, 0.25, 0.1].map(|k| sum(at, by, k)).into_iter().find(|&p| dot(miss(p), miss(p)) < dot(left, left)) else { break };
        (at, left) = (next, miss(next));
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn far(a: V, b: V) -> f32 {
        let d = sum(a, b, -1.);
        dot(d, d).sqrt()
    }
    fn motions() -> Vec<Motion> {
        let still = Motion { breath: super::super::BREATH_REST, ..Default::default() };
        let mut all = vec![still, Motion { female: 1., ..still }];
        for i in 0..12 {
            let t = i as f32 * 0.37;
            let breath = 0.1 + 0.05 * i as f32;
            all.push(Motion { breathing: 1., t, breath, ..still });
            all.push(Motion { female: 1., breathing: 2., t, breath, ..still });
            all.push(Motion { breathing: 2., t, beat: 1.25, ..still });
            all.push(Motion { t, stride: Some(i as f32 / 12.), ..still });
        }
        all
    }

    /// Back to rest and forth again ends within a tenth of a millimetre, for every movement.
    #[test]
    fn a_visible_point_finds_its_place_at_rest() {
        let points = [([0.03, 1.29, 0.03], 7), ([0.05, 1.33, 0.0], 7), ([0.12, 1.2, 0.05], 7), ([-0.08, 0.6, 0.04], 8), ([0.08, 0.3, 0.02], 5), ([-0.08, 0.06, 0.05], 6), ([0., 1.6, 0.08], 0)];
        for m in motions() {
            for (p, segment) in points {
                let now = place(p, segment, false, &m);
                let back = place(rest(now, segment, false, &m), segment, false, &m);
                assert!(far(back, now) < 1e-4, "{m:?} {p:?}: {} m", far(back, now));
            }
        }
    }

    /// The movements are as large as they look, and a heart beats in a circle.
    #[test]
    fn the_heart_and_the_leg_move_as_far_as_they_should() {
        let still = Motion { breath: super::super::BREATH_REST, ..Default::default() };
        let p = [0.05, 1.27, 0.05];
        assert_eq!(place(p, 7, false, &still), p);
        let beat = |t: f32| place(p, 7, false, &Motion { breathing: 2., t, beat: 1.25, ..still });
        let most = (0..40).map(|i| far(beat(i as f32 * 0.02), beat(0.))).fold(0., f32::max);
        assert!((0.001..0.012).contains(&most), "{most} m");
        assert!(far(beat(0.1), beat(0.9)) < 1e-5);
        let foot = |phase: f32| place([0.08, 0.05, 0.03], 6, false, &Motion { stride: Some(phase), ..still });
        let far_step = (0..12).map(|i| far(foot(i as f32 / 12.), foot(0.))).fold(0., f32::max);
        assert!((0.3..1.2).contains(&far_step), "{far_step} m");
    }
}
