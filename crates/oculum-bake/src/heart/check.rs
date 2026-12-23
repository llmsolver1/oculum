//! Checks a cardiologist would make: the model must move as much blood as the calculated beat, its
//! valves must close and open, and nothing may tear.
use super::parts::Heart;
use super::rig::{FLAPS, Look, Rig, base_of, carried};
use crate::emit::Tie;
use crate::knee::check::{Report, jumps};
use crate::solid::Solid;
use oculum_physiology::{CardiacCycle, Chamber, HeartSide, Phase, Valve};
use oculum_scene::format::Scene;
use oculum_scene::math::{Affine, V3};
use oculum_scene::script::Script;

/// Share of the opening of a valve that its leaflets leave free, seen along the stream, and share of
/// the leaflets that lies more than 2 mm above the ring.
fn free(scene: &Scene, poses: &[Affine], valve: Valve, ring: super::parts::Ring) -> (f32, f32) {
    let base = poses[super::rig::joint(base_of(valve)) as usize];
    let (at, out) = (base.apply(ring.at), base.direction(ring.out).unit());
    let mut tris: Vec<[V3; 3]> = vec![];
    for (key, _) in FLAPS.iter().filter(|f| f.1 == valve) {
        let Some(part) = scene.part(key).map(|i| &scene.parts[i]) else { continue };
        let v: Vec<(V3, bool)> = (0..part.vertices).map(|i| {
            let x = scene.vertex(part, i);
            // Cords below the leaflets do not close a valve.
            (carried(poses, (x.joints, x.weights), x.pos), (x.pos - ring.at).dot(ring.out) < 14.)
        }).collect();
        tris.extend(scene.indices[part.first_index as usize..(part.first_index + part.indices) as usize].chunks_exact(3)
            .map(|t| [v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]]).filter(|t| t.iter().all(|q| q.1)).map(|t| t.map(|q| q.0)));
    }
    let look = Look::new(tris.into_iter(), at, out, ring.r);
    let side = ring.out.cross(V3::Z).unit();
    let up = ring.out.cross(side);
    let (mut open, mut all) = (0, 0);
    for (y, row) in Look::ring().into_iter().enumerate() {
        for x in (0..Look::N).filter(|x| row >> x & 1 == 1) {
            let [a, b] = Look::place(x, y);
            // What lies in front of the cut has been taken away. Cusps bulge by some millimetres.
            let rest = ring.at + (side * a + up * b) * ring.r;
            if rest.z < super::parts::window(rest) - 5. {
                all += 1;
                open += usize::from(look.covered[y] >> x & 1 == 0);
            }
        }
    }
    (open as f32 / all as f32, look.high)
}

pub fn run(h: &Heart, rig: &Rig, scene: &Scene, script: &Script) -> Report {
    let mut r = Report { lines: vec![], failed: 0 };
    let cycle = CardiacCycle::RESTING;
    let joints = rig.joints();
    let pose = |t: f64| rig.poses(&joints, &rig.keys(&joints, &cycle, t, 0.));
    let t = cycle.timing();
    let (full, empty) = (pose(0.), pose(t.relaxation));

    // ---- blood moved
    let volume = |s: &Solid, tie: &dyn Fn(V3) -> Tie, poses: &[Affine]| {
        let mut m = s.dual(2.);
        for v in &mut m.v {
            *v = carried(poses, tie(*v), *v);
        }
        m.volume() / 1000.
    };
    for (name, s, side, chamber) in [("left", &h.lv, HeartSide::Left, Chamber::LeftVentricle), ("right", &h.rv, HeartSide::Right, Chamber::RightVentricle)] {
        let (a, b) = (volume(s, &|p| rig.ventricle(p), &full), volume(s, &|p| rig.ventricle(p), &empty));
        let want = cycle.at(t.relaxation).volume(chamber) / cycle.at(0.).volume(chamber);
        r.within(&format!("{name} ventricle: volume left after ejection, share"), b / a, want as f32 - 0.09, want as f32 + 0.09);
        r.within(&format!("{name} ventricle: largest volume, ml"), a, 85., 180.);
        let _ = side;
    }
    // ---- atria, and the heart as a whole: what the ventricles lose, the atria take in
    let largest = |chamber: Chamber| (0..60).map(|i| cycle.period_s() * f64::from(i) / 60.).max_by(|a, b| cycle.at(*a).volume(chamber).total_cmp(&cycle.at(*b).volume(chamber))).unwrap();
    for (name, s, chamber) in [("left", &h.la, Chamber::LeftAtrium), ("right", &h.ra, Chamber::RightAtrium)] {
        let at = largest(chamber);
        let grown = volume(s, &|p| rig.atrium(p), &pose(at)) / volume(s, &|p| rig.atrium(p), &full);
        let want = (cycle.at(at).volume(chamber) / cycle.at(0.).volume(chamber)) as f32;
        r.within(&format!("{name} atrium: largest against smallest volume"), grown, want * 0.88, want * 1.12);
    }
    let all = |poses: &[Affine]| volume(&h.lv, &|p| rig.ventricle(p), poses) + volume(&h.rv, &|p| rig.ventricle(p), poses) + volume(&h.la, &|p| rig.atrium(p), poses) + volume(&h.ra, &|p| rig.atrium(p), poses);
    // With the muscle as it is moved. In life about 8 %.
    let muscle = |poses: &[Affine]| volume(&h.wall, &|p| rig.ventricle(p), poses);
    r.within("ventricular muscle: volume at the end of ejection against the start", muscle(&empty) / muscle(&full), 0.97, 1.03);
    r.within("whole heart: smaller at the end of ejection, share", 1. - (all(&empty) + muscle(&empty)) / (all(&full) + muscle(&full)), 0.04, 0.12);

    // ---- wall
    let (c, axis, long) = rig.axis(0);
    let middle = c + axis * (long * 0.5);
    let thick = |poses: &[Affine]| {
        let mut sum = 0.;
        for i in 0..12 {
            let a = i as f32 / 12. * std::f32::consts::TAU;
            let side = axis.cross(V3::Z).unit();
            let d = side * a.cos() + axis.cross(side) * a.sin();
            // From the cavity outwards: where the lining and the outer surface are.
            let hit = |f: &dyn Fn(V3) -> f32| (0..160).map(|k| middle + d * (k as f32 * 0.4)).find(|&p| f(p) > 0.);
            if let (Some(inner), Some(outer)) = (hit(&|p| h.lv.at(p)), hit(&|p| h.lv.at(p).min(h.wall.at(p)))) {
                sum += (carried(poses, rig.ventricle(outer), outer) - carried(poses, rig.ventricle(inner), inner)).len();
            }
        }
        sum / 12.
    };
    r.within("left wall: thickness when full, mm", thick(&full), 6., 13.);
    r.within("left wall: thickening in systole, share", thick(&empty) / thick(&full), 1.2, 1.75);
    // The septum and the free wall of the right ventricle, looked for from its cavity.
    let (c1, a1, l1) = rig.axis(1);
    let mut walls = [(vec![], "septum", 1.15, 1.7), (vec![], "right free wall", 1.3, 2.1)];
    for level in [0.35, 0.5, 0.65] {
        let p = c1 + a1 * (l1 * level);
        let left = c + axis * (p - c).dot(axis);
        let across = { let d = p - left; (d - axis * d.dot(axis)).unit() };
        for tilt in [-24f32, -12., 0., 12., 24.] {
            let d = oculum_scene::math::Quat::axis_deg(axis, tilt).rotate(across);
            let line = |from: V3, f: &dyn Fn(V3) -> bool| (0..300).map(|k| from + d * (k as f32 * 0.3)).find(|&p| f(p));
            // From the left cavity: its lining, the right side of the septum, then the free wall.
            let Some(s0) = line(left, &|p| h.lv.at(p) > 0.) else { continue };
            let Some(s1) = line(s0, &|p| h.rv.at(p) < 0.) else { continue };
            let Some(w0) = line(s1 + d * 2., &|p| h.rv.at(p) > 0.) else { continue };
            let Some(w1) = line(w0 + d * 0.6, &|p| h.wall.at(p) > 0.) else { continue };
            for (n, (a, b)) in [(s0, s1), (w0, w1)].into_iter().enumerate() {
                let gap = |poses: &[Affine]| (carried(poses, rig.ventricle(b), b) - carried(poses, rig.ventricle(a), a)).len();
                if (1.5..18.).contains(&(b - a).len()) {
                    walls[n].0.push(gap(&empty) / gap(&full));
                }
            }
        }
    }
    for (v, name, low, high) in walls {
        r.within(&format!("{name}: thickening in systole, share, from {} places", v.len()), v.iter().sum::<f32>() / v.len().max(1) as f32, low, high);
    }
    let base = super::rig::joint("base-left") as usize;
    r.within("valve plane: descent, mm", (empty[base].apply(h.mitral.at) - full[base].apply(h.mitral.at)).len(), 9., 19.);

    // ---- valves
    let rings = [(Valve::Mitral, h.mitral), (Valve::Tricuspid, h.tricuspid), (Valve::Aortic, h.aortic), (Valve::Pulmonary, h.pulmonary)];
    let filling = pose(cycle.still(Phase::RapidFilling));
    let ejecting = pose(cycle.still(Phase::Ejection));
    for (valve, ring) in rings {
        let (open, shut) = if valve.is_inlet() { (&filling, &ejecting) } else { (&ejecting, &filling) };
        let (gap, high) = free(scene, shut, valve, ring);
        r.within(&format!("{valve:?} valve closed: share left free"), gap, 0., 0.07);
        if valve.is_inlet() {
            r.within(&format!("{valve:?} valve closed: share more than 2 mm inside the atrium"), high, 0., 0.12);
        }
        r.within(&format!("{valve:?} valve open: share left free"), free(scene, open, valve, ring).0, 0.45, 1.);
        r.within(&format!("{valve:?} ring: diameter, mm"), 2. * ring.r, 17., 42.);
    }

    // ---- blood never runs through a closed valve
    let ends = |poses: &[Affine], a: &str, b: &str, ring: super::parts::Ring, valve: Valve| {
        let base = poses[super::rig::joint(base_of(valve)) as usize];
        let (at, out) = (base.apply(ring.at), base.direction(ring.out).unit());
        let far = |key: &str, sign: f32| {
            let part = &scene.parts[scene.part(key).unwrap_or_else(|| panic!("{key}"))];
            (0..part.vertices).map(|i| scene.vertex(part, i)).filter(|x| { let q = x.pos - ring.at; let h = q.dot(ring.out); h.abs() < ring.r * 1.5 && (q - ring.out * h).len() < ring.r * 0.75 }).map(|x| (carried(poses, (x.joints, x.weights), x.pos) - at).dot(out) * sign).fold(f32::MIN, f32::max)
        };
        -(far(a, 1.) + far(b, -1.))
    };
    for (valve, ring, a, b) in [
        (Valve::Mitral, h.mitral, "blood-left-atrium", "blood-left-ventricle"), (Valve::Aortic, h.aortic, "blood-left-ventricle", "blood-left-aorta"),
        (Valve::Tricuspid, h.tricuspid, "blood-right-atrium", "blood-right-ventricle"), (Valve::Pulmonary, h.pulmonary, "blood-right-ventricle", "blood-right-artery"),
    ] {
        let shut = (0..60).map(|i| cycle.period_s() * f64::from(i) / 60.).filter(|&t| cycle.at(t).opening(valve) < 0.01);
        r.within(&format!("{valve:?} valve closed: smallest gap in the blood, mm"), shut.map(|t| ends(&pose(t), a, b, ring, valve)).fold(f32::MAX, f32::min), 6., 40.);
        r.within(&format!("{valve:?} valve open: overlap of the blood, mm"), -ends(if valve.is_inlet() { &filling } else { &ejecting }, a, b, ring, valve), 1., 12.);
    }
    for part in scene.parts.iter().filter(|p| p.key.starts_with("blood-")) {
        // Pieces that hang together, by joining the ends of every edge.
        let mut root: Vec<u32> = (0..part.vertices).collect();
        fn top(root: &mut [u32], mut i: u32) -> u32 {
            while root[i as usize] != i {
                root[i as usize] = root[root[i as usize] as usize];
                i = root[i as usize];
            }
            i
        }
        let mut places: std::collections::HashMap<[i32; 3], u32> = Default::default();
        for i in 0..part.vertices {
            let p = scene.vertex(part, i).pos;
            let first = *places.entry([p.x, p.y, p.z].map(|v| (v * 50.).round() as i32)).or_insert(i);
            let (a, b) = (top(&mut root, i), top(&mut root, first));
            root[a as usize] = b;
        }
        for t in scene.indices[part.first_index as usize..(part.first_index + part.indices) as usize].chunks_exact(3) {
            for k in 1..3 {
                let (a, b) = (top(&mut root, t[0]), top(&mut root, t[k]));
                root[a as usize] = b;
            }
        }
        let mut sizes: std::collections::HashMap<u32, u32> = Default::default();
        for i in 0..part.vertices {
            *sizes.entry(top(&mut root, i)).or_default() += 1;
        }
        // A small second surface is a bubble inside, which nobody sees.
        let pieces = sizes.values().filter(|&&n| n * 20 > part.vertices).count();
        r.within(&format!("{}: pieces", part.key), pieces as f32, 1., 1.);
    }
    let hinge = rig.flaps.iter().find(|f| f.0 == "tricuspid-septal").unwrap().2.hinge;
    let apart = |t: f64| { let p = pose(t); (carried(&p, rig.flap("tricuspid-septal", hinge), hinge) - carried(&p, rig.ventricle(hinge), hinge)).len() };
    r.within("septal tricuspid leaflet: farthest from the septum, mm", (0..30).map(|i| apart(cycle.period_s() * f64::from(i) / 30.)).fold(0., f32::max), 0., 2.);
    for (name, p) in [("apex", h.apex[0]), ("mitral ring", h.mitral.at), ("aortic ring", h.aortic.at)] {
        r.within(&format!("long-axis cut: distance from the {name}, mm"), super::parts::before_long_axis(p).abs(), 0., 4.);
    }
    r.within("twist undone when the mitral valve opens, share", 1. - cycle.at(t.filling).twist() as f32, 0.3, 0.45);

    super::walls::run(scene, script, &mut r);

    // ---- nothing tears or jumps
    let lung = ["cell-", "oxygen-", "dioxide-", "alveolar", "capillary"];
    for part in scene.parts.iter().filter(|p| !lung.iter().any(|l| p.key.starts_with(l))) {
        let tris = &scene.indices[part.first_index as usize..(part.first_index + part.indices) as usize];
        let (a, b): (Vec<V3>, Vec<V3>) = (0..part.vertices).map(|i| {
            let x = scene.vertex(part, i);
            (carried(&full, (x.joints, x.weights), x.pos), carried(&empty, (x.joints, x.weights), x.pos))
        }).unzip();
        let (mut worst, mut at) = (1f32, V3::ZERO);
        for t in tris.chunks_exact(3) {
            for k in 0..3 {
                let (i, j) = (t[k] as usize, t[(k + 1) % 3] as usize);
                let (l0, l1) = ((a[i] - a[j]).len(), (b[i] - b[j]).len());
                if l0 > 0.6 {
                    if l1 / l0 > worst {
                        (worst, at) = (l1 / l0, a[i]);
                    }
                }
            }
        }
        if !part.key.starts_with("blood") {
            r.within(&format!("{}: longest stretch of an edge, at {:.0} {:.0} {:.0}", part.key, at.x, at.y, at.z), worst, 0., if FLAPS.iter().any(|f| f.0 == part.key) { 6. } else { 4. });
        }
    }
    for (i, step) in script.steps.iter().enumerate().take(1) {
        let [(d, part, t), (seam, late, _)] = jumps(scene, script, i);
        r.within(&format!("{}: fastest part ({part} at {t:.2} s), mm per frame", step.key), d, 0., 5.);
        r.within(&format!("{}: jump where the beat repeats ({late}), mm", step.key), seam, 0., 4.);
    }
    r
}
