//! Skinning, bounds, camera and light set-up on the CPU. `scene.wgsl` repeats `blend` exactly.
use crate::format::{Scene, VERTEX_BYTES};
use crate::math::{Affine, Quat, Rigid, Stretch, V3, oct_decode, v3};

/// Rotation, then the dual part that carries the translation: `[x, y, z, w]` each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DualQuat {
    pub real: [f32; 4],
    pub dual: [f32; 4],
}
fn dot(a: [f32; 4], b: [f32; 4]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
impl DualQuat {
    fn new(r: Rigid) -> Self {
        let t = Quat { v: r.p * 0.5, w: 0. } * r.q;
        DualQuat { real: r.q.into(), dual: [t.v.x, t.v.y, t.v.z, t.w] }
    }
    fn flipped(self) -> Self {
        DualQuat { real: self.real.map(|v| -v), dual: self.dual.map(|v| -v) }
    }
}
/// A quaternion and its negative are the same rotation. Each joint takes the sign closest to its
/// parent, so tissue between them never blends the long way round, even past 180° in total.
pub fn dual_quats(joints: &[Affine], parents: &[Option<u8>]) -> Vec<DualQuat> {
    let mut out: Vec<DualQuat> = Vec::with_capacity(joints.len());
    for (i, joint) in joints.iter().enumerate() {
        let own = DualQuat::new(Rigid { q: joint.q, p: joint.p });
        let flip = match parents.get(i).copied().flatten() {
            Some(p) => dot(own.real, out[p as usize].real) < 0.,
            None => own.real[3] < 0.,
        };
        out.push(if flip { own.flipped() } else { own });
    }
    out
}
/// One joint as `scene.wgsl` reads it.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct JointRow {
    real: [f32; 4],
    dual: [f32; 4],
    /// xx, yy, zz, and 1 when there is any stretch.
    diagonal: [f32; 4],
    /// xy, xz, yz.
    off: [f32; 4],
}
pub fn rows_of(joints: &[Affine], parents: &[Option<u8>]) -> Vec<JointRow> {
    let row = |(q, j): (DualQuat, &Affine)| {
        let (d, o) = (j.s.diagonal, j.s.off);
        let any = if j.s == Stretch::NONE { 0. } else { 1. };
        JointRow { real: q.real, dual: q.dual, diagonal: [d.x, d.y, d.z, any], off: [o.x, o.y, o.z, 0.] }
    };
    dual_quats(joints, parents).into_iter().zip(joints).map(row).collect()
}
/// The movement of a vertex: normalised sum of dual quaternions, which keeps volume at a bend.
/// The shader does this for drawing; the tests check the maths here.
#[cfg(test)]
pub fn blend(pose: &[DualQuat], stretch: &[Stretch], joints: [u8; 4], weights: [f32; 4]) -> Affine {
    let lead = pose[joints[0] as usize].real;
    let (mut real, mut dual) = ([0f32; 4], [0f32; 4]);
    for (j, w) in joints.into_iter().zip(weights) {
        let q = pose[j as usize];
        let w = if dot(q.real, lead) < 0. { -w } else { w };
        for k in 0..4 {
            real[k] += q.real[k] * w;
            dual[k] += q.dual[k] * w;
        }
    }
    let l = dot(real, real).sqrt().max(1e-9);
    let (r, d) = (real.map(|v| v / l), dual.map(|v| v / l));
    let (rv, dv) = (v3(r[0], r[1], r[2]), v3(d[0], d[1], d[2]));
    // The stretch comes first, so it blends on its own.
    let mut s = Stretch { diagonal: V3::ZERO, off: V3::ZERO };
    for (j, w) in joints.into_iter().zip(weights) {
        let one = stretch[j as usize];
        s = Stretch { diagonal: s.diagonal + one.diagonal * w, off: s.off + one.off * w };
    }
    Affine { q: Quat { v: rv, w: r[3] }, s, p: (dv * r[3] - rv * d[3] + rv.cross(dv)) * 2. }
}

/// Which joints move a part, and the rest-pose box of the vertices each one moves.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Reach {
    pub joints: Vec<(u8, V3, V3)>,
    /// The four joints with the most weight in the part, heaviest first. Repeats when there are
    /// fewer.
    pub top: [u8; 4],
    /// The direction most fibres of the part share; zero when they turn too much to have one.
    pub axis: V3,
}
pub fn reach(scene: &Scene, part: usize) -> Reach {
    let part = &scene.parts[part];
    let mut boxes = vec![(v3(f32::MAX, f32::MAX, f32::MAX), v3(f32::MIN, f32::MIN, f32::MIN)); scene.joints.len()];
    let mut weight = vec![0u64; scene.joints.len()];
    let size = part.max - part.min;
    let bytes = &scene.vertices[part.first_vertex as usize * VERTEX_BYTES..][..part.vertices as usize * VERTEX_BYTES];
    for v in bytes.as_chunks::<VERTEX_BYTES>().0 {
        let at = |o: usize| u16::from_le_bytes([v[o], v[o + 1]]) as f32 / 65535.;
        let p = part.min + v3(size.x * at(0), size.y * at(2), size.z * at(4));
        for k in 0..4 {
            if v[20 + k] > 0 {
                let j = v[16 + k] as usize;
                boxes[j] = (boxes[j].0.min(p), boxes[j].1.max(p));
                weight[j] += u64::from(v[20 + k]);
            }
        }
    }
    let mut order: Vec<usize> = (0..weight.len()).filter(|&j| weight[j] > 0).collect();
    order.sort_by_key(|&j| std::cmp::Reverse(weight[j]));
    let top = std::array::from_fn(|i| order.get(i).or(order.first()).copied().unwrap_or(0) as u8);
    let joints = (0..boxes.len()).filter(|&j| weight[j] > 0).map(|j| (j as u8, boxes[j].0, boxes[j].1)).collect();
    Reach { joints, top, axis: fibre_axis(bytes) }
}
/// Main direction of the tangents, whichever way each one points: the strongest eigenvector of the
/// sum of their squares.
fn fibre_axis(bytes: &[u8]) -> V3 {
    let mut sum = [V3::ZERO; 3];
    let vertices = bytes.as_chunks::<VERTEX_BYTES>().0;
    for v in vertices {
        let at = |o: usize| i16::from_le_bytes([v[o], v[o + 1]]);
        let t = oct_decode([at(12), at(14)]);
        for (row, c) in sum.iter_mut().zip(t.arr()) {
            *row = *row + t * c;
        }
    }
    let through = |a: V3| v3(sum[0].dot(a), sum[1].dot(a), sum[2].dot(a));
    let mut axis = sum.into_iter().max_by(|a, b| a.len().total_cmp(&b.len())).unwrap_or(V3::Y).unit();
    for _ in 0..24 {
        axis = through(axis).unit();
    }
    // Mean squared cosine between fibre and axis.
    let shared = through(axis).dot(axis) / vertices.len().max(1) as f32;
    if shared > 0.72 { axis } else { V3::ZERO }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: V3,
    pub max: V3,
}
impl Bounds {
    pub const NONE: Bounds =
        Bounds { min: v3(f32::MAX, f32::MAX, f32::MAX), max: v3(f32::MIN, f32::MIN, f32::MIN) };
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x
    }
    pub fn add(self, p: V3) -> Bounds {
        Bounds { min: self.min.min(p), max: self.max.max(p) }
    }
    pub fn union(self, o: Bounds) -> Bounds {
        Bounds { min: self.min.min(o.min), max: self.max.max(o.max) }
    }
    pub fn corners(self) -> [V3; 8] {
        std::array::from_fn(|i| {
            let pick = |bit: usize, a: f32, b: f32| if i >> bit & 1 == 0 { a } else { b };
            v3(
                pick(0, self.min.x, self.max.x),
                pick(1, self.min.y, self.max.y),
                pick(2, self.min.z, self.max.z),
            )
        })
    }
    pub fn centre(self) -> V3 {
        (self.min + self.max) * 0.5
    }
    pub fn radius(self) -> f32 {
        (self.max - self.min).len() * 0.5
    }
}
impl Reach {
    pub fn bounds(&self, joints: &[Affine]) -> Bounds {
        let mut out = Bounds::NONE;
        for (j, min, max) in &self.joints {
            for c in (Bounds { min: *min, max: *max }).corners() {
                out = out.add(joints[*j as usize].apply(c));
            }
        }
        out
    }
}

pub type Mat4 = [[f32; 4]; 4];
/// Column-major matrix from rows of (direction, offset).
fn rows(r: [(V3, f32); 4]) -> Mat4 {
    let row = r.map(|(v, w)| [v.x, v.y, v.z, w]);
    std::array::from_fn(|c| std::array::from_fn(|r| row[r][c]))
}
/// Perspective with depth 1 at `near` falling to 0 at infinity, which keeps depth precise far away.
pub fn view_projection(eye: V3, [right, up, back]: [V3; 3], tan: [f32; 2], near: f32, jitter: [f32; 2]) -> Mat4 {
    let row = |v: V3, scale: f32, shift: f32| {
        let v = v * scale - back * shift;
        (v, -v.dot(eye))
    };
    rows([
        row(right, 1. / tan[0], jitter[0]),
        row(up, 1. / tan[1], jitter[1]),
        (V3::ZERO, near),
        (-back, back.dot(eye)),
    ])
}

/// The square area the shadow map covers, seen from the light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub matrix: Mat4,
    /// Half the width covered, in mm.
    pub half: f32,
    /// Depth covered, in mm.
    pub range: f32,
}
/// `toward`: direction to the light. Covers the part of `scene` inside the sphere `focus`, with
/// everything between it and the light.
pub fn fit_light(toward: V3, scene: Bounds, focus: (V3, f32), texels: f32) -> Light {
    let z = toward.unit();
    let x = (if z.y.abs() < 0.95 { V3::Y } else { V3::X }).cross(z).unit();
    let y = z.cross(x);
    let see = |p: V3| v3(p.dot(x), p.dot(y), p.dot(z));
    let mut area = Bounds::NONE;
    for c in scene.corners() {
        area = area.add(see(c));
    }
    let f = see(focus.0);
    let lo = area.min.max(f - v3(focus.1, focus.1, f32::MAX));
    let hi = area.max.min(f + v3(focus.1, focus.1, f32::MAX));
    let (cx, cy) = ((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5);
    let half = ((hi.x - lo.x).max(hi.y - lo.y) * 0.5).max(1.);
    // Whole steps in size and position keep the texel grid still while things move.
    let half = 1.12f32.powf((half * 1.03).ln().div_euclid(1.12f32.ln()) + 1.);
    let texel = 2. * half / texels;
    let (cx, cy) = ((cx / texel).round() * texel, (cy / texel).round() * texel);
    let (near, far) = (area.max.z + 1., area.min.z - 1.);
    let range = near - far;
    let matrix = rows([
        (x * (1. / half), -cx / half),
        (y * (1. / half), -cy / half),
        (z * (-1. / range), near / range),
        (V3::ZERO, 1.),
    ]);
    Light { matrix, half, range }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{Joint, Vertex};
    const NONE: [Stretch; 4] = [Stretch::NONE; 4];
    fn apply(m: Mat4, p: V3) -> [f32; 4] {
        std::array::from_fn(|r| m[0][r] * p.x + m[1][r] * p.y + m[2][r] * p.z + m[3][r])
    }
    #[test]
    fn one_joint_moves_rigidly_and_a_double_turn_is_no_turn() {
        let r = Rigid::about(v3(3., 40., -5.), Quat::axis_deg(v3(1., 0.2, 0.), 130.), v3(1., 2., 3.));
        let q = dual_quats(&[r.into()], &[None]);
        let b = blend(&q, &NONE, [0; 4], [1., 0., 0., 0.]);
        let p = v3(10., 20., 30.);
        assert!((b.apply(p) - r.apply(p)).len() < 1e-3);
        // The same pose written with the opposite sign must blend to the same place.
        let minus = Rigid { q: Quat { v: -r.q.v, w: -r.q.w }, p: r.p };
        let two = dual_quats(&[r.into(), minus.into()], &[None, Some(0)]);
        let b = blend(&two, &NONE, [0, 1, 0, 0], [0.5, 0.5, 0., 0.]);
        assert!((b.apply(p) - r.apply(p)).len() < 1e-3);
    }
    /// Cross-section area of a tube at a 90° bend, compared with the straight tube.
    #[test]
    fn a_right_angle_bend_keeps_its_volume() {
        let bend = Rigid::about(V3::ZERO, Quat::axis_deg(V3::X, 90.), V3::ZERO);
        let pose = dual_quats(&[Affine::ID, bend.into()], &[None, Some(0)]);
        let radius = 20.;
        let ring = |skin: &dyn Fn(V3) -> V3| -> f32 {
            let p: Vec<V3> = (0..64)
                .map(|i| {
                    let (s, c) = (i as f32 / 64. * std::f32::consts::TAU).sin_cos();
                    skin(v3(radius * c, 0., radius * s))
                })
                .collect();
            let centre = p.iter().fold(V3::ZERO, |a, b| a + *b) * (1. / 64.);
            (0..64).map(|i| (p[i] - centre).cross(p[(i + 1) % 64] - centre).len() * 0.5).sum()
        };
        let straight = ring(&|p| p);
        let dual = ring(&|p| blend(&pose, &NONE, [0, 1, 0, 0], [0.5, 0.5, 0., 0.]).apply(p));
        let linear = ring(&|p| p.lerp(bend.apply(p), 0.5));
        assert!(dual / straight > 0.99, "{}", dual / straight);
        assert!(linear / straight < 0.75, "linear blending would collapse: {}", linear / straight);
    }
    #[test]
    fn a_stretched_joint_moves_its_vertices_exactly() {
        let j = Affine::about(v3(5., 6., 7.), Quat::axis_deg(V3::X, 35.), Stretch::along(Quat::axis_deg(V3::Y, 20.), v3(0.7, 1.2, 0.9)), v3(0., 3., 0.));
        let pose = dual_quats(&[Affine::ID, j], &[None, Some(0)]);
        let s = [Stretch::NONE, j.s];
        let p = v3(12., -4., 30.);
        assert!((blend(&pose, &s, [1, 0, 0, 0], [1., 0., 0., 0.]).apply(p) - j.apply(p)).len() < 1e-3);
        // Between a still and a squeezing joint without rotation, the middle moves half as far.
        let squeeze = Affine::about(v3(5., 6., 7.), Quat::ID, Stretch::along(Quat::ID, v3(0.6, 1., 1.)), V3::ZERO);
        let pose = dual_quats(&[Affine::ID, squeeze], &[None, Some(0)]);
        let half = blend(&pose, &[Stretch::NONE, squeeze.s], [0, 1, 0, 0], [0.5, 0.5, 0., 0.]);
        assert!((half.apply(p) - p.lerp(squeeze.apply(p), 0.5)).len() < 1e-3);
    }
    #[test]
    fn neighbours_past_half_a_turn_blend_the_short_way() {
        // Hip 120°, then knee 130°: 250° in total, but only 130° between neighbours.
        let hip = Rigid { q: Quat::axis_deg(V3::X, 120.), p: V3::ZERO };
        let knee = hip.then_inner(Rigid { q: Quat::axis_deg(V3::X, 130.), p: V3::ZERO });
        let pose = dual_quats(&[Affine::ID, hip.into(), knee.into()], &[None, Some(0), Some(1)]);
        let half = blend(&pose, &NONE, [1, 2, 0, 0], [0.5, 0.5, 0., 0.]);
        let want = Quat::axis_deg(V3::X, 185.);
        assert!((half.q.rotate(V3::Y) - want.rotate(V3::Y)).len() < 1e-3);
    }
    #[test]
    fn projection_maps_near_to_one_and_far_to_zero() {
        let eye = v3(10., 20., 300.);
        let basis = [V3::X, V3::Y, V3::Z];
        let m = view_projection(eye, basis, [0.4, 0.2], 5., [0.; 2]);
        let near = apply(m, eye - V3::Z * 5.);
        assert!((near[2] / near[3] - 1.).abs() < 1e-3);
        let far = apply(m, eye - V3::Z * 5000.);
        assert!((far[2] / far[3] - 0.001).abs() < 1e-5);
        let corner = apply(m, eye + v3(0.4 * 100., -0.2 * 100., -100.));
        assert!((corner[0] / corner[3] - 1.).abs() < 1e-3 && (corner[1] / corner[3] + 1.).abs() < 1e-3);
        let shifted = view_projection(eye, basis, [0.4, 0.2], 5., [0.01, -0.02]);
        for depth in [50., 900.] {
            let (a, b) = (apply(m, eye - V3::Z * depth), apply(shifted, eye - V3::Z * depth));
            assert!((b[0] / b[3] - a[0] / a[3] - 0.01).abs() < 1e-4, "jitter is the same at any depth");
        }
    }
    #[test]
    fn the_light_covers_what_is_seen_and_everything_that_shades_it() {
        let scene = Bounds { min: v3(-60., -200., -50.), max: v3(60., 200., 70.) };
        let toward = v3(-0.4, 0.7, 0.6).unit();
        let all = fit_light(toward, scene, (V3::ZERO, 1000.), 2048.);
        for c in scene.corners() {
            let p = apply(all.matrix, c);
            assert!(p[0].abs() <= 1. && p[1].abs() <= 1. && (0. ..=1.).contains(&p[2]), "{p:?}");
        }
        let close = fit_light(toward, scene, (v3(0., 10., 0.), 40.), 2048.);
        assert!(close.half < all.half * 0.3, "zooming in sharpens the shadow");
        let nearer = apply(close.matrix, toward * 20.)[2];
        assert!(nearer < apply(close.matrix, V3::ZERO)[2], "depth grows away from the light");
    }
    #[test]
    fn a_part_knows_the_way_its_fibres_run() {
        let with = |tangent: &dyn Fn(f32) -> V3| {
            let mut s = Scene::new("t");
            s.joints.push(Joint::default());
            let v: Vec<Vertex> = (0..90)
                .map(|i| Vertex { pos: v3(i as f32, 0., 0.), tangent: tangent(i as f32 / 90.), ..Default::default() })
                .collect();
            s.push("p", 0, "modelled", &v, &(0..90).collect::<Vec<u32>>());
            reach(&s, 0).axis
        };
        // A fan of 60° around y, with every other fibre pointing the other way.
        let fan = with(&|u| {
            let a = (u - 0.5) * 60f32.to_radians();
            v3(a.sin(), a.cos(), 0.) * if (u * 90.) as i32 % 2 == 0 { 1. } else { -1. }
        });
        assert!(fan.dot(V3::Y).abs() > 0.999, "{fan:?}");
        let ring = with(&|u| v3((u * std::f32::consts::TAU).cos(), (u * std::f32::consts::TAU).sin(), 0.));
        assert_eq!(ring, V3::ZERO);
    }
    #[test]
    fn a_part_knows_which_joints_move_it() {
        let mut s = Scene::new("t");
        for (key, parent) in [("a", None), ("b", Some(0))] {
            s.joints.push(Joint { key: key.into(), parent, ..Default::default() });
        }
        let v = |y: f32, w: f32| Vertex { pos: v3(1., y, 0.), weights: [1. - w, w, 0., 0.], joints: [0, 1, 0, 0], ..Default::default() };
        s.push("p", 0, "modelled", &[v(0., 0.), v(5., 1.), v(9., 1.)], &[0, 1, 2]);
        let r = reach(&s, 0);
        assert_eq!((r.top, r.joints.len()), ([1, 0, 1, 1], 2));
        let up = Rigid { q: Quat::ID, p: v3(0., 100., 0.) };
        let b = r.bounds(&[Affine::ID, up.into()]);
        assert!((b.min.y - 0.).abs() < 0.01 && (b.max.y - 109.).abs() < 0.01, "{b:?}");
    }
}
