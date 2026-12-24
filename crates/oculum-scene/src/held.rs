//! Points that are held by the tissue of a scene: they move, stretch, fade and go with it exactly as
//! `scene.wgsl` moves its vertices.
use crate::{Affine, Quat, Rigid, Scene, Stretch, V3, math::v3, script::Frame};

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
/// The movement of a vertex: normalised sum of dual quaternions, which keeps volume at a bend.
/// The shader does the same for drawing.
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


/// A point on the surface of a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub part: usize,
    joints: [u8; 4],
    weights: [f32; 4],
    /// Before the joints move it.
    rest: V3,
}
/// So many vertices of a part are looked at: neighbours hang on the same joints.
const LOOK: u32 = 3000;

/// The joints of a frame, ready to move points.
pub struct Moves<'a> {
    frame: &'a Frame,
    pose: Vec<DualQuat>,
    stretch: Vec<Stretch>,
}
impl<'a> Moves<'a> {
    pub fn new(scene: &Scene, frame: &'a Frame) -> Self {
        let parents: Vec<Option<u8>> = scene.joints.iter().map(|j| j.parent).collect();
        Self { frame, pose: dual_quats(&frame.joints, &parents), stretch: frame.joints.iter().map(|j| j.s).collect() }
    }
    fn of(&self, joints: [u8; 4], weights: [f32; 4]) -> Affine {
        blend(&self.pose, &self.stretch, joints, weights)
    }
    /// Holds the part at a point of the world, in the pose of this frame. `vertices`: the bytes of
    /// this part, which a renderer may keep somewhere else than in the scene.
    pub fn hold(&self, scene: &Scene, vertices: &[u8], part: usize, world: V3) -> Option<Held> {
        let p = scene.parts.get(part)?;
        let step = (p.vertices / LOOK).max(1) as usize;
        let nearest = (0..p.vertices).step_by(step).map(|i| p.vertex(vertices, i)).min_by(|a, b| {
            let far = |v: &crate::Vertex| {
                let d = self.of(v.joints, v.weights).apply(v.pos) - world;
                d.dot(d)
            };
            far(a).total_cmp(&far(b))
        })?;
        Some(Held { part, joints: nearest.joints, weights: nearest.weights, rest: self.of(nearest.joints, nearest.weights).undo(world) })
    }
    /// Where a held point is now. `None` when its tissue has faded, or a cut has taken it.
    pub fn place(&self, held: &Held) -> Option<V3> {
        let f = self.frame;
        if f.opacity[held.part] < 0.5 {
            return None;
        }
        // `removed` of the shader.
        if let Some(c) = f.cuts.get(f.cut[held.part] as usize) {
            let off = (c.normal.dot(held.rest) - c.offset).abs();
            if off < c.width * 0.5 && c.toward.dot(held.rest) < c.position {
                return None;
            }
        }
        Some(self.of(held.joints, held.weights).apply(held.rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::Script;
    use std::io::Read;

    fn knee() -> (Scene, Script) {
        let pack = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/web/packs/zoom-knee-surgery/");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(std::fs::File::open(format!("{pack}knee.osc.gz")).unwrap()).read_to_end(&mut bytes).unwrap();
        (Scene::read(&bytes).unwrap(), Script::parse(&std::fs::read_to_string(format!("{pack}guide.json")).unwrap()).unwrap())
    }

    /// Held at the start of a step, a point is on its own tissue all through it, also where that
    /// stretches between two joints. On the main joint alone it is not.
    #[test]
    fn a_held_point_stays_on_its_tissue_while_a_knee_bends() {
        let (scene, script) = knee();
        let (mut worst, mut before, mut count) = (0f32, 0f32, 0);
        for key in ["balance", "check", "trial"] {
            let step = script.step(key).unwrap();
            let first = script.frame(&scene, step, 0., None);
            let start = Moves::new(&scene, &first);
            let chosen: Vec<_> = (0..scene.parts.len())
                .filter(|&p| first.label[p] != 0 && first.opacity[p] > 0.5)
                .flat_map(|p| [0.1, 0.35, 0.6, 0.85].map(|k| (p, (scene.parts[p].vertices as f32 * k) as u32)))
                .collect();
            let held: Vec<_> = chosen
                .iter()
                .map(|&(p, i)| {
                    let v = scene.vertex(&scene.parts[p], i);
                    let at = start.of(v.joints, v.weights).apply(v.pos);
                    (v, start.hold(&scene, &scene.vertices[scene.parts[p].bytes()], p, at).unwrap(), first.joints[v.joints[0] as usize].undo(at))
                })
                .collect();
            for i in 0..=24 {
                let frame = script.frame(&scene, step, script.steps[step].seconds * i as f32 / 24., None);
                let now = Moves::new(&scene, &frame);
                for (v, held, rigid) in &held {
                    let truth = now.of(v.joints, v.weights).apply(v.pos);
                    let d = |p: V3| (p - truth).dot(p - truth).sqrt();
                    before = before.max(d(frame.joints[v.joints[0] as usize].apply(*rigid)));
                    if let Some(p) = now.place(held) {
                        worst = worst.max(d(p));
                        count += 1;
                    }
                }
            }
        }
        println!("held: at most {worst:.2} mm beside its tissue; on one joint: {before:.2} mm; {count} places");
        assert!(count > 500 && worst < 1.5, "{worst} mm");
    }

    #[test]
    fn a_point_goes_with_tissue_that_fades_or_is_cut_away() {
        let (scene, script) = knee();
        let mut frame = script.frame(&scene, 0, 0., None);
        let part = frame.opacity.iter().position(|o| *o > 0.9).unwrap();
        let v = scene.vertex(&scene.parts[part], 0);
        let held = {
            let m = Moves::new(&scene, &frame);
            m.hold(&scene, &scene.vertices[scene.parts[part].bytes()], part, m.of(v.joints, v.weights).apply(v.pos)).unwrap()
        };
        assert!(Moves::new(&scene, &frame).place(&held).is_some());
        frame.cut[part] = frame.cuts.len() as u32;
        frame.cuts.push(crate::script::FrameCut { normal: V3::X, offset: held.rest.x, toward: V3::Y, position: held.rest.y + 1., width: 2. });
        assert!(Moves::new(&scene, &frame).place(&held).is_none(), "cut away");
        frame.cuts.last_mut().unwrap().position = held.rest.y - 1.;
        assert!(Moves::new(&scene, &frame).place(&held).is_some(), "the blade is not there yet");
        frame.opacity[part] = 0.3;
        assert!(Moves::new(&scene, &frame).place(&held).is_none(), "faded");
    }
}
