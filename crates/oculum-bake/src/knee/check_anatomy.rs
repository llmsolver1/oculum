//! Checks an anatomist would make on the finished scene: order of the vessels, muscles that reach their
//! bones, layers that lie over each other and stay together when the knee is opened.
//! Everything is measured on the triangles of the scene, moved the way the renderer moves them.
use super::bones::Bones;
use super::check::Report;
use crate::solid::Solid;
use oculum_scene::format::Scene;
use oculum_scene::math::{Affine, V3, smooth, v3};
use oculum_scene::script::Script;
use rayon::prelude::*;
use std::collections::HashMap;

/// Blends joints like `pose_of` in the renderer: dual quaternions, which keep the volume at a bend.
fn moved(p: V3, joints: [u8; 4], w: [f32; 4], pose: &[Affine]) -> V3 {
    let lead = pose[joints[(0..4).max_by(|&a, &b| w[a].total_cmp(&w[b])).unwrap()] as usize];
    let (mut rv, mut rw, mut dv, mut dw) = (V3::ZERO, 0f32, V3::ZERO, 0f32);
    for k in (0..4).filter(|&k| w[k] > 0.) {
        let a = pose[joints[k] as usize];
        let (q, t) = (a.q, a.p);
        let s = if q.v.dot(lead.q.v) + q.w * lead.q.w < 0. { -w[k] } else { w[k] };
        (rv, rw) = (rv + q.v * s, rw + q.w * s);
        (dv, dw) = (dv + (t * q.w + t.cross(q.v)) * (0.5 * s), dw - 0.5 * t.dot(q.v) * s);
    }
    let n = 1. / (rv.dot(rv) + rw * rw).sqrt();
    let (rv, rw, dv, dw) = (rv * n, rw * n, dv * n, dw * n);
    p + rv.cross(rv.cross(p) + p * rw) * 2. + (dv * rw - rv * dw + rv.cross(dv)) * 2.
}
fn nearest_on(p: V3, [a, b, c]: [V3; 3]) -> V3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. { return a; }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 { return b; }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. { return a + ab * (d1 / (d1 - d3)); }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 { return c; }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. { return a + ac * (d2 / (d2 - d6)); }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. { return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6))); }
    let k = 1. / (va + vb + vc);
    a + ab * (vb * k) + ac * (vc * k)
}

/// A part of the scene at one moment. The two surfaces of a sawn piece count as one body.
struct Shape {
    rest: Vec<V3>,
    v: Vec<V3>,
    f: Vec<[u32; 3]>,
    cells: HashMap<[i32; 3], Vec<u32>>,
    columns: HashMap<[i32; 2], Vec<u32>>,
}
const CELL: f32 = 5.;
fn cell(x: f32) -> i32 {
    (x / CELL).floor() as i32
}
impl Shape {
    fn new(scene: &Scene, key: &str, pose: &[Affine]) -> Option<Shape> {
        let mut s = Shape { rest: vec![], v: vec![], f: vec![], cells: HashMap::new(), columns: HashMap::new() };
        for name in [key.to_string(), format!("{key}-cut")] {
            let whole = matches!(key, "femur" | "tibia" | "patella");
            let Some(part) = scene.part(&name).filter(|_| name == key || !whole).map(|i| &scene.parts[i]) else { continue };
            let base = s.v.len() as u32;
            for i in 0..part.vertices {
                let v = scene.vertex(part, i);
                s.rest.push(v.pos);
                s.v.push(moved(v.pos, v.joints, v.weights, pose));
            }
            s.f.extend(scene.indices[part.first_index as usize..][..part.indices as usize].chunks_exact(3).map(|t| [t[0] + base, t[1] + base, t[2] + base]));
        }
        for (i, t) in s.f.iter().enumerate() {
            let p = t.map(|k| s.v[k as usize]);
            let (a, b) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
            for y in cell(a.y)..=cell(b.y) {
                for z in cell(a.z)..=cell(b.z) {
                    s.columns.entry([y, z]).or_default().push(i as u32);
                    for x in cell(a.x)..=cell(b.x) {
                        s.cells.entry([x, y, z]).or_default().push(i as u32);
                    }
                }
            }
        }
        (!s.f.is_empty()).then_some(s)
    }
    fn corners(&self, i: u32) -> [V3; 3] {
        self.f[i as usize].map(|k| self.v[k as usize])
    }
    fn inside(&self, p: V3) -> bool {
        // Three rays, so that one that slips through a seam does not decide.
        [(0., 0.), (0.13, 0.07), (-0.09, 0.12)].iter().filter(|(dy, dz)| {
            let (y, z) = (f64::from(p.y + dy) + 1.4e-4, f64::from(p.z + dz) + 2.1e-4);
            let turns: i32 = self.columns.get(&[cell(y as f32), cell(z as f32)]).into_iter().flatten().map(|&i| {
                let [a, b, c] = self.corners(i);
                let e = |a: V3, b: V3| f64::from(b.y - a.y) * (z - f64::from(a.z)) - f64::from(b.z - a.z) * (y - f64::from(a.y));
                let (u, v, w) = (e(b, c), e(c, a), e(a, b));
                let hit = (u > 0. && v > 0. && w > 0.) || (u < 0. && v < 0. && w < 0.);
                let x = (u * f64::from(a.x) + v * f64::from(b.x) + w * f64::from(c.x)) / (u + v + w);
                if hit && x > f64::from(p.x) { if u > 0. { 1 } else { -1 } } else { 0 }
            }).sum();
            turns != 0
        }).count() >= 2
    }
    /// Distance to the surface, negative inside; at most `reach`.
    fn at(&self, p: V3, reach: f32) -> f32 {
        let c = [cell(p.x), cell(p.y), cell(p.z)];
        let mut best = reach;
        for r in 0..=(reach / CELL).ceil() as i32 {
            if best < (r - 1) as f32 * CELL { break; }
            for x in -r..=r {
                for y in -r..=r {
                    for z in -r..=r {
                        if x.abs().max(y.abs()).max(z.abs()) != r { continue; }
                        for &i in self.cells.get(&[c[0] + x, c[1] + y, c[2] + z]).into_iter().flatten() {
                            best = best.min((nearest_on(p, self.corners(i)) - p).len());
                        }
                    }
                }
            }
        }
        if self.inside(p) { -best } else { best }
    }
    /// First point where a ray meets the surface, as a distance.
    fn met(&self, from: V3, dir: V3) -> f32 {
        self.f.iter().filter_map(|t| {
            let [a, b, c] = t.map(|k| self.v[k as usize]);
            let (e1, e2) = (b - a, c - a);
            let h = dir.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-9 { return None; }
            let s = from - a;
            let u = s.dot(h) / det;
            let q = s.cross(e1);
            let (v, d) = (dir.dot(q) / det, e2.dot(q) / det);
            (u >= 0. && v >= 0. && u + v <= 1. && d > 0.).then_some(d)
        }).fold(f32::MAX, f32::min)
    }
    /// Middle and radius of a cord at rest height `y`. The radius is taken from side to side: a slanting cord has a longer section from front to back.
    fn section(&self, y: f32) -> Option<(V3, f32)> {
        let cut: Vec<V3> = self.f.iter().flat_map(|t| {
            let p = t.map(|k| self.v[k as usize]);
            (0..3).filter_map(move |i| {
                let (a, b) = (p[i], p[(i + 1) % 3]);
                ((a.y - y) * (b.y - y) < 0.).then(|| a.lerp(b, (y - a.y) / (b.y - a.y)))
            })
        }).collect();
        let (lo, hi) = cut.iter().fold((v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9)), |(a, b), &p| (a.min(p), b.max(p)));
        (cut.len() > 5).then(|| ((lo + hi) * 0.5, (hi.x - lo.x) * 0.5))
    }
    fn deepest_in(&self, other: &Shape) -> f32 {
        -self.v.par_iter().map(|&p| if other.inside(p) { other.at(p, 20.) } else { 0. }).reduce(|| 0., f32::min)
    }
    fn closest_to(&self, other: &Shape, which: impl Fn(V3) -> bool + Sync) -> f32 {
        self.v.par_iter().zip(&self.rest).filter(|(_, r)| which(**r)).map(|(&p, _)| other.at(p, 12.)).reduce(|| 12., f32::min).max(0.)
    }
}

/// Adds the checks to `r`. A part that is missing counts as a failure.
pub fn run(r: &mut Report, bones: &Bones, tibial_cut: f32, scene: &Scene, script: &Script) {
    let still = vec![Affine::default(); scene.joints.len()];
    let pose = |step: &str, t: f32| script.step(step).map_or(still.clone(), |i| script.frame(scene, i, t, None).joints);
    let rest = |key: &str| Shape::new(scene, key, &still);

    // ---- vessels and nerve behind the knee
    if let (Some(a), Some(v), Some(n), Some(muscle), Some(femur), Some(tibia), Some(fibula)) = (rest("popliteal-artery"), rest("popliteal-vein"), rest("tibial-nerve"), rest("popliteus"), rest("femur"), rest("tibia"), rest("fibula")) {
        let (mut wall, mut order, mut bone) = ([99f32; 2], [99f32; 2], 99f32);
        for i in 0..=48 {
            let y = 115. - 5. * i as f32;
            let (Some(a), Some(v), Some(n)) = (a.section(y), v.section(y), n.section(y)) else { continue };
            for (k, (p, q)) in [(a, v), (v, n)].into_iter().enumerate() {
                wall[k] = wall[k].min(V3 { y: 0., ..p.0 - q.0 }.len() - p.1 - q.1);
                order[k] = order[k].min(p.0.z - q.0.z);
            }
            // Measured on the triangles: a scanned bone field stops at about 4 mm.
            let all = [&femur, &tibia, &fibula].iter().map(|s| s.at(a.0, 40.)).fold(40., f32::min);
            bone = bone.min(all - a.1);
        }
        r.within("popliteal artery and vein, least room between their walls, mm", wall[0], 0.2, 12.);
        r.within("popliteal vein and tibial nerve, least room between their walls, mm", wall[1], 0.2, 20.);
        r.within("vein behind the artery everywhere, mm", order[0], 1.5, 12.);
        r.within("nerve behind the vein everywhere, mm", order[1], 1.5, 20.);
        r.within("artery clear of the bones, mm", bone, 1., 12.);
        let behind = a.section(25.).map_or(-1., |s| femur.at(s.0, 40.) - s.1);
        r.within("artery behind the femur above the condyles, mm", behind, 2., 14.);
        r.within("artery inside popliteus, mm", a.deepest_in(&muscle), 0., 0.4);
        // Published: 3.3 mm (2.6-4.1) at 1 cm and 7.8 mm (5.1-10.5) at 2 cm below the joint, straight knee.
        let joint = tibial_cut + 7.;
        for (below, lo, hi) in [(10., 2., 7.), (20., 5., 13.)] {
            let d = a.section(joint - below).map_or(-1., |s| tibia.at(s.0, 40.) - s.1);
            r.within(&format!("artery behind the shin bone {below} mm below the joint, mm"), d, lo, hi);
        }
    }

    // ---- both ends of the muscles around the joint
    type Where = fn(V3) -> bool;
    let ends: [(&str, &str, Where, &str); 12] = [
        ("sartorius", "tibia", |p| p.y < -50., "pes anserinus"),
        ("gracilis", "tibia", |p| p.y < -55., "pes anserinus"),
        ("semitendinosus", "tibia", |p| p.y < -60., "pes anserinus"),
        ("semimembranosus", "tibia", |p| p.y < -22. && p.z < -15., "back of the inner condyle"),
        ("vastus-lateralis", "extensor", |p| p.y > 55., "quadriceps tendon"),
        ("vastus-lateralis", "extensor", |p| p.y < 52., "upper outer corner of the patella"),
        ("vastus-medialis", "extensor-cuff", |_| true, "quadriceps tendon"),
        ("adductor-magnus", "adductor-tendon", |_| true, "its tendon"),
        ("adductor-tendon", "femur", |p| p.y < 25., "adductor tubercle"),
        ("gastrocnemius-medial", "femur", |p| p.y > 10., "above the inner condyle"),
        ("gastrocnemius-lateral", "femur", |p| p.y > 10., "above the outer condyle"),
        ("biceps-tendon", "fibula", |p| p.y < -20., "head of the fibula"),
    ];
    for (key, target, which, name) in ends {
        let gap = rest(key).zip(rest(target)).map_or(99., |(a, b)| a.closest_to(&b, which));
        r.within(&format!("{key} reaches {name}, gap in mm"), gap, 0., 1.);
    }

    // ---- layers
    if let (Some(tract), Some(pad)) = (rest("iliotibial-tract"), rest("fat-pad-lateral")) {
        r.within("iliotibial tract inside the fat pad, mm", tract.deepest_in(&pad), 0., 0.5);
    }
    let last = pose("final", 12.);
    if let (Some(tract), Some(metal)) = (Shape::new(scene, "iliotibial-tract", &last), Shape::new(scene, "implant-femoral", &last)) {
        r.within("iliotibial tract across the opened joint: depth in the metal, mm", tract.deepest_in(&metal), 0., 0.5);
    }
    if let Some(step) = script.step("exposure") {
        // Straight through the notch, as the surgeon looks in.
        let frame = script.frame(scene, step, 0., None);
        let load = |keys: &[&str]| -> Vec<Shape> { keys.iter().filter_map(|k| Shape::new(scene, k, &frame.joints)).collect() };
        let red = load(&["gastrocnemius-medial", "gastrocnemius-lateral", "popliteus", "semimembranosus", "soleus", "biceps-femoris"]);
        let front = load(&["femur", "cartilage-femur", "tibia", "cartilage-tibia-medial", "cartilage-tibia-lateral", "posterior-capsule"]);
        let eye = frame.camera.eye;
        let seen: usize = (0..13 * 9).into_par_iter().filter(|i| {
            let to = v3(2. + (i % 13) as f32 - 6., -14. + (i / 13) as f32 * 2.2, -6.);
            let dir = (to - eye).unit();
            let first = |s: &[Shape]| s.iter().map(|s| s.met(eye, dir)).fold(f32::MAX, f32::min);
            first(&red) < first(&front)
        }).count();
        r.within("muscle seen through the notch, of 117 lines of sight", seen as f32, 0., 1.);
        // The outer retinaculum stays on the everted patella.
        let (flap, plate) = (Shape::new(scene, "retinaculum-lateral", &frame.joints), Shape::new(scene, "extensor", &frame.joints));
        if let (Some(flap), Some(plate), Some(at_rest)) = (flap, plate, rest("extensor")) {
            let (mut worst, mut open) = (0f32, 0f32);
            for y in (8..36).step_by(3) {
                let here = |p: V3| (p.y - y as f32).abs() < 2.2;
                let (mut near, mut held) = (99f32, 99f32);
                for (p, q) in flap.rest.iter().zip(&flap.v).filter(|(p, _)| here(**p)) {
                    near = near.min(at_rest.at(*p, 12.));
                    held = held.min(plate.at(*q, 12.));
                }
                (worst, open) = (worst.max(near), open.max(held));
            }
            r.within("outer retinaculum grown onto the patella, widest gap in mm", worst, -9., 0.4);
            r.within("the same with the patella turned over, mm", open, -9., 0.6);
        }
    }
    let shut = pose("closure", 6.);
    if let Some(metal) = Shape::new(scene, "implant-femoral", &shut) {
        for key in ["retinaculum-medial", "capsule-medial"] {
            let through = Shape::new(scene, key, &shut).map_or(99., |s| s.deepest_in(&metal));
            r.within(&format!("metal coming through {key} in the closed knee, mm"), through, 0., 0.3);
        }
    }

    // ---- prepared bone
    for (bone, metal, name) in [("femur-cut", "implant-femoral", "pegs in undrilled bone"), ("tibia-cut", "implant-tray", "keel in unprepared bone")] {
        let placed = pose("check", 0.);
        if let (Some(b), Some(m)) = (Shape::new(scene, bone, &placed), Shape::new(scene, metal, &placed)) {
            r.within(&format!("{name}, mm"), m.deepest_in(&b), 0., 0.4);
        }
    }
    let sawn: [(&str, &Solid); 5] = [("femur-cut-cut", &bones.femur), ("femur-distal-slab-cut", &bones.femur), ("tibia-cut-cut", &bones.tibia), ("tibia-slab-cut", &bones.tibia), ("patella-cut-cut", &bones.patella)];
    for (key, whole) in sawn {
        let Some(part) = scene.part(key).map(|i| &scene.parts[i]) else { continue };
        let (mut inner, mut solid) = (0f32, 0f32);
        for t in scene.indices[part.first_index as usize..][..part.indices as usize].chunks_exact(3) {
            let v = [t[0], t[1], t[2]].map(|i| scene.vertex(part, i));
            let area = (v[1].pos - v[0].pos).cross(v[2].pos - v[0].pos).len() * 0.5;
            // Small samples of each triangle, because the renderer interpolates between corners.
            for a in 0..6 {
                for b in 0..6 - a {
                    let (a, b) = ((a as f32 + 0.33) / 6., (b as f32 + 0.33) / 6.);
                    let c = 1. - a - b;
                    let p = v[0].pos * a + v[1].pos * b + v[2].pos * c;
                    if whole.at(p) < -3.2 {
                        inner += area;
                        // From this value on the shader closes the pores.
                        solid += area * smooth((v[0].wear * a + v[1].wear * b + v[2].wear * c - 0.3) / 0.25);
                    }
                }
            }
        }
        r.within(&format!("{key}: spongy bone that looks solid, %"), 100. * solid / inner.max(1e-3), 0., 4.);
    }

    // ---- skin
    // Needs a joint that lets the skin of thigh and shin glide towards the knee (see the notes in docs).
    if scene.joint("front-slide").is_some() && let Some(line) = Shape::new(scene, "ink", &pose("approach", 0.)) {
        let length = |v: &[V3]| {
            let mid: Vec<V3> = (0..41).filter_map(|i| {
                let y = -52. + 3.5 * i as f32;
                let g: Vec<V3> = line.rest.iter().zip(v).filter(|(p, _)| (p.y - y).abs() < 1.6).map(|(_, q)| *q).collect();
                (!g.is_empty()).then(|| g.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / g.len() as f32))
            }).collect();
            mid.windows(2).map(|w| (w[1] - w[0]).len()).sum::<f32>()
        };
        r.within("skin line on the bent knee, % longer", 100. * (length(&line.v) / length(&line.rest) - 1.), 0., 42.);
    }
}
