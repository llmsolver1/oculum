//! Moves the skin of a scene with its joints.
use oculum_scene::{Affine, Quat, Rigid, Scene, Stretch, V3, Vertex, math::v3};

/// A vertex in the world: place, normal and fibre direction.
#[derive(Clone, Copy, Default)]
pub struct Moved {
    pub p: V3,
    pub n: V3,
    pub t: V3,
}
/// The joints of a frame, ready to blend between them as `scene.wgsl` does.
pub(super) struct Pose {
    real: Vec<[f32; 4]>,
    dual: Vec<[f32; 4]>,
    stretch: Vec<Stretch>,
    pub still: Vec<bool>,
}
impl Pose {
    pub fn new(scene: &Scene, joints: &[Affine]) -> Self {
        let dot = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
        let mut out = Pose {
            real: vec![],
            dual: vec![],
            stretch: vec![],
            still: vec![],
        };
        for (i, j) in joints.iter().enumerate() {
            let r: Rigid = Rigid { q: j.q, p: j.p };
            let t = Quat { v: r.p * 0.5, w: 0. } * r.q;
            let (a, b) = ([r.q.v.x, r.q.v.y, r.q.v.z, r.q.w], [t.v.x, t.v.y, t.v.z, t.w]);
            let flip = scene.joints[i]
                .parent
                .map_or(a[3] < 0., |p| dot(a, out.real[p as usize]) < 0.);
            let s = if flip { -1. } else { 1. };
            out.real.push(a.map(|v| v * s));
            out.dual.push(b.map(|v| v * s));
            out.stretch.push(j.s);
            out.still.push(j.s == Stretch::NONE);
        }
        out
    }
    pub fn of(&self, v: &Vertex) -> Affine {
        let lead = self.real[v.joints[0] as usize];
        let (mut real, mut dual, mut s) = (
            [0f32; 4],
            [0f32; 4],
            Stretch {
                diagonal: V3::ZERO,
                off: V3::ZERO,
            },
        );
        for (j, w) in v.joints.into_iter().zip(v.weights) {
            if w == 0. {
                continue;
            }
            let j = j as usize;
            let d: f32 = (0..4).map(|k| self.real[j][k] * lead[k]).sum();
            let k = if d < 0. { -w } else { w };
            for a in 0..4 {
                real[a] += self.real[j][a] * k;
                dual[a] += self.dual[j][a] * k;
            }
            s = Stretch {
                diagonal: s.diagonal + self.stretch[j].diagonal * w,
                off: s.off + self.stretch[j].off * w,
            };
        }
        let l = real.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
        let (r, d) = (real.map(|v| v / l), dual.map(|v| v / l));
        let (rv, dv) = (v3(r[0], r[1], r[2]), v3(d[0], d[1], d[2]));
        Affine {
            q: Quat { v: rv, w: r[3] },
            s,
            p: (dv * r[3] - rv * d[3] + rv.cross(dv)) * 2.,
        }
    }
}
