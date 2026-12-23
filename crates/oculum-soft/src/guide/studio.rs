//! The studio around a guide: `studio.wgsl` of `oculum-scene`, in small tables.
use super::math::*;
use oculum_scene::{V3, math::v3};

const EW: usize = 192;
const EH: usize = 96;
const ROUGH: [f32; 4] = [0.05, 0.22, 0.42, 0.75];
/// What surfaces reflect: soft boxes on a dark room, blurred for four roughnesses, and the light a
/// matt surface receives. Directions: x right, y up, z towards the camera.
pub struct Studio {
    mirror: Vec<Vec<C>>,
    glow: Vec<C>,
}
fn lit_box(d: V3, z: V3, half: [f32; 2], turn: f32, edge: f32) -> f32 {
    let z = z.unit();
    let depth = d.dot(z);
    if depth <= 0.02 {
        return 0.;
    }
    let x = v3(0., 1., 0.001).cross(z).unit();
    let y = z.cross(x);
    let (s, c) = turn.sin_cos();
    let p = [d.dot(x * c + y * s) / depth, d.dot(y * c - x * s) / depth];
    let q = [p[0].abs() - half[0], p[1].abs() - half[1]];
    let out = (q[0].max(0.).powi(2) + q[1].max(0.).powi(2)).sqrt() + q[0].max(q[1]).min(0.);
    let middle = 1. - 0.35 * sat(((p[0] / half[0]).powi(2) + (p[1] / half[1]).powi(2)) * 0.5);
    // A wide edge spreads the same light over more room.
    let share = (half[0] / (half[0] + edge)) * (half[1] / (half[1] + edge));
    (1. - step(-edge, edge, out)) * middle * if edge > 0.08 { share.sqrt() } else { 1. }
}
fn studio(d: V3, r: f32) -> C {
    let up = d.y * 0.5 + 0.5;
    let mut c = mix3([0.034, 0.027, 0.027], [0.13, 0.142, 0.165], step(0.15, 1., up));
    let mut add = |k: C, v: f32| {
        for i in 0..3 {
            c[i] += k[i] * v
        }
    };
    add([0.07, 0.07, 0.075], (-(d.y * 3.5).powi(2)).exp() * step(-0.4, 0.8, d.z));
    let e = |v: f32| v + r * r * 1.1;
    add([2.3, 2.24, 2.12], lit_box(d, v3(0.15, 1., 0.30), [0.46, 0.26], 0.1, e(0.04)));
    add(
        [6.4, 6.1, 5.6],
        lit_box(d, v3(-0.95, 0.35, 0.62), [0.085, 0.62], -0.12, e(0.02)),
    );
    add(
        [1.05, 1.25, 1.55],
        lit_box(d, v3(1., 0.12, 0.42), [0.26, 0.55], 0.08, e(0.06)),
    );
    add(
        [6.0, 6.3, 6.8],
        lit_box(d, v3(-0.72, 0.42, -0.85), [0.12, 0.80], 0.15, e(0.04)),
    );
    add(
        [5.2, 5.6, 6.4],
        lit_box(d, v3(0.85, 0.30, -0.75), [0.10, 0.75], -0.15, e(0.04)),
    );
    add([0.24, 0.21, 0.20], lit_box(d, v3(0.1, -1., 0.35), [0.9, 0.7], 0., 0.3));
    if r < 0.3 {
        for l in [
            v3(0.35, 0.80, 0.75),
            v3(0.92, 0.25, 0.80),
            v3(0.55, -0.10, 1.),
            v3(-0.25, 0.42, 1.),
            v3(-0.70, -0.15, 0.90),
            v3(0.10, -0.55, 0.90),
            v3(0.95, -0.35, 0.35),
        ] {
            let (a, b, k) = if r < 0.1 {
                (0.9975, 0.9993, 13.)
            } else {
                (0.985, 0.9995, 2.2)
            };
            add([k, k * 0.985, k * 0.95], step(a, b, d.dot(l.unit())));
        }
    }
    c
}
impl Studio {
    fn dir(x: usize, y: usize) -> V3 {
        let (s, c) = ((y as f32 + 0.5) / EH as f32 * std::f32::consts::PI).sin_cos();
        let (u, w) = ((x as f32 + 0.5) / EW as f32 * std::f32::consts::TAU).sin_cos();
        v3(s * u, c, s * w)
    }
    pub(super) fn new() -> Self {
        let mirror: Vec<Vec<C>> = ROUGH
            .iter()
            .map(|&r| (0..EW * EH).map(|i| studio(Self::dir(i % EW, i / EW), r)).collect())
            .collect();
        // Light on a matt surface: every sixth direction is enough.
        let wide: Vec<(V3, C)> = (0..EH)
            .step_by(6)
            .flat_map(|y| (0..EW).step_by(6).map(move |x| (x, y)))
            .map(|(x, y)| {
                let d = Self::dir(x, y);
                (d, mul(mirror[3][y * EW + x], (1. - d.y * d.y).max(0.).sqrt()))
            })
            .collect();
        let small: Vec<C> = (0..48 * 24)
            .map(|i| {
                let n = Self::dir((i % 48) * 4 + 2, (i / 48) * 4 + 2);
                let (mut sum, mut w) = ([0.; 3], 0.);
                for (d, c) in &wide {
                    let k = n.dot(*d).max(0.);
                    for a in 0..3 {
                        sum[a] += c[a] * k;
                    }
                    w += k * (1. - d.y * d.y).max(0.).sqrt();
                }
                let fill = sat(0.5 + 0.5 * n.z).powi(2);
                [
                    sum[0] / w + 0.150 * fill,
                    sum[1] / w + 0.128 * fill,
                    sum[2] / w + 0.108 * fill,
                ]
            })
            .collect();
        Studio { mirror, glow: small }
    }
    fn look(map: &[C], w: usize, h: usize, d: V3) -> C {
        let a = d.x.abs().max(d.z.abs()).max(1e-6);
        let b = d.x.abs().min(d.z.abs()) / a;
        let mut t = b * (0.97239 - 0.19195 * b * b);
        if d.x.abs() > d.z.abs() {
            t = std::f32::consts::FRAC_PI_2 - t;
        }
        if d.z < 0. {
            t = std::f32::consts::PI - t;
        }
        if d.x < 0. {
            t = std::f32::consts::TAU - t;
        }
        let u = t / std::f32::consts::TAU * w as f32 - 0.5 + w as f32;
        // acos, near enough for a studio.
        let y = d.y.abs().min(1.);
        let e = (1. - y).sqrt() * (1.5707288 + y * (-0.2121144 + y * (0.0742610 - y * 0.0187293)));
        let v = ((if d.y < 0. { std::f32::consts::PI - e } else { e }) / std::f32::consts::PI * h as f32 - 0.5)
            .clamp(0., h as f32 - 1.001);
        let (i, j) = (u as usize, v as usize);
        let (fu, fv) = (u - i as f32, v - j as f32);
        let at = |x: usize, y: usize| map[y * w + x % w];
        mix3(mix3(at(i, j), at(i + 1, j), fu), mix3(at(i, j + 1), at(i + 1, j + 1), fu), fv)
    }
    pub fn mirror(&self, d: V3, r: f32) -> C {
        let i = ROUGH.iter().rposition(|&v| v <= r).unwrap_or(0).min(2);
        let k = sat((r - ROUGH[i]) / (ROUGH[i + 1] - ROUGH[i]));
        mix3(
            Self::look(&self.mirror[i], EW, EH, d),
            Self::look(&self.mirror[i + 1], EW, EH, d),
            k,
        )
    }
    pub fn glow(&self, d: V3) -> C {
        Self::look(&self.glow, 48, 24, d)
    }
}
