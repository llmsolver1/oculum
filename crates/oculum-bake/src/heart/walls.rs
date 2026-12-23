//! Checks of the drawn walls. They read only the scene and its script, so they judge any version of
//! the rig alike.
use crate::knee::check::Report;
use oculum_scene::format::Scene;
use oculum_scene::math::{Affine, V3, v3};
use oculum_scene::script::Script;
use rayon::prelude::*;

struct Body {
    v: Vec<V3>,
    f: Vec<[usize; 3]>,
}
fn body(scene: &Scene, keys: &[String], poses: &[Affine]) -> Body {
    let (mut v, mut f) = (vec![], vec![]);
    for part in keys.iter().filter_map(|k| scene.part(k)).map(|i| &scene.parts[i]) {
        let n = v.len();
        v.extend((0..part.vertices).map(|i| scene.vertex(part, i)).map(|x| super::rig::carried(poses, (x.joints, x.weights), x.pos)));
        f.extend(scene.indices[part.first_index as usize..(part.first_index + part.indices) as usize].chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| n + i as usize)));
    }
    Body { v, f }
}
/// A wall with its cut face and its lining: together a closed surface.
fn whole(key: &str) -> [String; 3] {
    [key.to_string(), format!("{key}-cut"), format!("{key}-inside")]
}
impl Body {
    fn volume(&self) -> f32 {
        self.f.iter().map(|t| self.v[t[0]].dot(self.v[t[1]].cross(self.v[t[2]])) / 6000.).sum::<f32>().abs()
    }
    /// Distances to the surface along a ray.
    fn hits(&self, o: V3, d: V3) -> Vec<f32> {
        self.f.iter().filter_map(|t| {
            let (a, b, c) = (self.v[t[0]], self.v[t[1]] - self.v[t[0]], self.v[t[2]] - self.v[t[0]]);
            let p = d.cross(c);
            let det = b.dot(p);
            if det.abs() < 1e-9 {
                return None;
            }
            let u = (o - a).dot(p) / det;
            let q = (o - a).cross(b);
            let w = d.dot(q) / det;
            let far = c.dot(q) / det;
            (u >= 0. && w >= 0. && u + w <= 1. && far > 0.).then_some(far)
        }).collect()
    }
    fn holds(&self, p: V3) -> bool {
        // Three rays agree, or it is an edge that was hit.
        [v3(0.577, 0.61, 0.543), v3(-0.7, 0.32, 0.637), v3(0.13, -0.88, 0.457)].iter().all(|&d| self.hits(p, d).len() % 2 == 1)
    }
    /// Middle, direction out of the wall and area in cm² of every triangle that is not a sliver.
    fn faces(&self) -> Vec<(V3, V3, f32)> {
        self.f.iter().filter_map(|t| {
            let [a, b, c] = t.map(|i| self.v[i]);
            let n = (b - a).cross(c - a);
            (n.len() > 0.02).then(|| ((a + b + c) * (1. / 3.), n.unit(), n.len() / 200.))
        }).collect()
    }
    /// Distance to the surface, up to about 0.4 mm too large.
    fn near(&self, p: V3) -> f32 {
        self.f.iter().map(|t| {
            let [a, b, c] = t.map(|i| self.v[i]);
            // The closest point of the triangle: inside it, or on an edge.
            let n = (b - a).cross(c - a);
            let edge = |a: V3, b: V3| { let d = b - a; (a + d * ((p - a).dot(d) / d.dot(d).max(1e-9)).clamp(0., 1.) - p).len() };
            let within = [(a, b), (b, c), (c, a)].iter().all(|&(a, b)| (b - a).cross(p - a).dot(n) >= 0.);
            if within { (p - a).dot(n.unit()).abs() } else { edge(a, b).min(edge(b, c)).min(edge(c, a)) }
        }).fold(f32::MAX, f32::min)
    }
}
fn at(mut v: Vec<f32>, share: f32) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(((v.len().max(1) - 1) as f32 * share).round() as usize).copied().unwrap_or(f32::NAN)
}

pub fn run(scene: &Scene, script: &Script, r: &mut Report) {
    let step = script.step("blood-route").expect("the first step");
    let seconds = script.steps[step].seconds;
    const N: usize = 16;
    let moments: Vec<Vec<Affine>> = (0..N).map(|i| script.frame(scene, step, seconds * i as f32 / N as f32, None).joints).collect();
    let still = vec![Affine::ID; scene.joints.len()];

    // ---- muscle cannot be compressed
    for (key, name, low, high) in [("ventricles", "ventricles, opened", 0.95, 1.05), ("long-ventricles", "ventricles, long axis", 0.95, 1.05), ("left-atrium", "left atrium", 0.9, 1.1), ("right-atrium", "right atrium", 0.9, 1.1)] {
        let v: Vec<f32> = moments.par_iter().map(|p| body(scene, &whole(key), p).volume()).collect();
        r.within(&format!("{name}: least volume of the wall against the start of the beat"), v.iter().fold(f32::MAX, |a, b| a.min(b / v[0])), low, high);
        r.within(&format!("{name}: largest volume of the wall against the start of the beat"), v.iter().fold(0f32, |a, b| a.max(b / v[0])), low, high);
    }
    // ---- atria: thicker when they are small
    for (key, name) in [("left-atrium", "left atrium"), ("right-atrium", "right atrium")] {
        let thick = |poses: &[Affine]| {
            // Volume over area.
            body(scene, &whole(key), poses).volume() / body(scene, &whole(key)[2..], poses).faces().iter().map(|f| f.2).sum::<f32>()
        };
        // Full just before the inlet valves open, half way through the beat.
        r.within(&format!("{name}: wall when smallest against wall when largest"), thick(&moments[0]) / thick(&moments[N / 2]), 1.1, 2.5);
    }

    // ---- no wall passes through another, nor through itself
    for (key, other) in [("right-atrium", "left-atrium"), ("right-atrium", "ventricles"), ("left-atrium", "right-atrium"), ("right-atrium", "right-atrium"), ("left-atrium", "left-atrium"), ("right-atrium", "aorta"), ("left-atrium", "aorta")] {
        let (worst, when) = moments.iter().enumerate().step_by(2).map(|(i, p)| {
            let wall = body(scene, &whole(other), p);
            (body(scene, &whole(key)[2..], p).faces().into_par_iter().filter(|(c, n, _)| wall.holds(*c + *n * 0.2)).map(|f| f.2).sum::<f32>().abs()
                , i as f32 / N as f32)
        }).fold((0., 0.), |a: (f32, f32), b| if b.0 > a.0 { b } else { a });
        r.within(&format!("lining of the {key}: covered by the wall of the {other} (most at {when:.2} of the beat), cm²"), worst, 0., 1.);
    }

    // ---- blood stays inside its chamber
    let walls = ["ventricles", "left-atrium", "right-atrium"];
    for part in scene.parts.iter().filter(|p| p.key.starts_with("blood-")) {
        let (worst, when) = moments.iter().enumerate().step_by(2).map(|(i, p)| {
            let blood = body(scene, &[part.key.clone()], p);
            let solid = walls.map(|w| body(scene, &whole(w), p));
            let points: Vec<V3> = blood.v.iter().copied().step_by(blood.v.len() / 700 + 1).collect();
            let hit = points.par_iter().filter(|&&q| solid.iter().any(|w| w.holds(q))).count();
            (100. * hit as f32 / points.len() as f32, i as f32 / N as f32)
        }).fold((0., 0.), |a: (f32, f32), b| if b.0 > a.0 { b } else { a });
        r.within(&format!("{}: share of its surface inside a wall (most at {when:.2} of the beat), %", part.key), worst, 0., 4.);
    }

    // ---- nor does it reach through a closed valve
    // All valves are shut at the start of the beat, and those of the inlets until half way through.
    for (flaps, upper, lower, last) in [
        ("tricuspid-", "blood-right-atrium", "blood-right-ventricle", 7), ("mitral-", "blood-left-atrium", "blood-left-ventricle", 7),
        ("pulmonary-", "blood-right-ventricle", "blood-right-artery", 0), ("aortic-", "blood-left-ventricle", "blood-left-aorta", 0),
    ] {
        // The cords of an inlet valve do run through the blood of the ventricle.
        let own = if last > 0 { vec![upper] } else { vec![upper, lower] };
        let keys: Vec<String> = scene.parts.iter().map(|p| p.key.clone()).filter(|k| k.starts_with(flaps)).filter(|k| k != "pulmonary-artery").collect();
        let worst = moments[..=last].iter().step_by(2).map(|p| {
            let (flap, blood) = (body(scene, &keys, p), own.iter().map(|k| body(scene, &[k.to_string()], p)).collect::<Vec<_>>());
            let points: Vec<V3> = flap.v.iter().copied().step_by(flap.v.len() / 900 + 1).collect();
            100. * points.par_iter().filter(|&&q| blood.iter().any(|b| b.holds(q))).count() as f32 / points.len() as f32
        }).fold(0., f32::max);
        r.within(&format!("{flaps}*: share of the closed valve inside the blood, %"), worst, 0., 3.);
    }

    // ---- the floor of the right atrium bends, it does not break
    let cava = body(scene, &["inferior-vena-cava".into()], &still);
    let top = cava.v.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    let mouth = { let v: Vec<V3> = cava.v.iter().copied().filter(|p| p.y > top - 4.).collect(); v.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / v.len() as f32) };
    let keys = ["right-atrium", "right-atrium-cut", "right-atrium-inside", "inferior-vena-cava"].map(String::from);
    let rest = body(scene, &keys, &still);
    let steep = moments.iter().map(|p| {
        let now = body(scene, &keys, p);
        let v = rest.f.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).filter(|&(a, b)| (rest.v[a] - mouth).len() < 30. && (rest.v[a] - rest.v[b]).len() > 1.);
        at(v.map(|(a, b)| ((now.v[a] - rest.v[a]) - (now.v[b] - rest.v[b])).len() / (rest.v[a] - rest.v[b]).len()).collect(), 0.98)
    }).fold(0., f32::max);
    r.within("floor of the right atrium: difference in movement, mm per mm", steep, 0., 0.8);

    // ---- the septal leaflet and the atrium above it
    let flap = body(scene, &["tricuspid-septal".into()], &still);
    let wall = body(scene, &whole("right-atrium"), &still);
    let base: Vec<usize> = (0..flap.v.len()).into_par_iter().step_by(5).filter(|&i| wall.near(flap.v[i]) < 1.5).collect();
    let gaps: Vec<(f32, f32)> = moments.iter().step_by(2).map(|p| {
        let (flap, wall) = (body(scene, &["tricuspid-septal".into()], p), body(scene, &whole("right-atrium"), p));
        let v: Vec<f32> = base.par_iter().map(|&i| wall.near(flap.v[i])).collect();
        (at(v.clone(), 0.5), at(v, 0.95))
    }).collect();
    r.within(&format!("septal tricuspid leaflet: middle distance of {} points at its base from the atrium, mm", base.len()), gaps.iter().fold(0f32, |a, g| a.max(g.0)), 0., 2.);
    r.within("septal tricuspid leaflet: farthest 5 % from the atrium, mm", gaps.iter().fold(0f32, |a, g| a.max(g.1)), 0., 4.);
}
