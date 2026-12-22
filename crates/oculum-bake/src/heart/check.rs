//! Checks a cardiologist would make: the model must move as much blood as the calculated beat, its
//! valves must close and open, and nothing may tear.
use super::parts::Heart;
use super::rig::{FLAPS, Rig, carried};
use crate::emit::Tie;
use crate::knee::check::{Report, jumps};
use crate::solid::Solid;
use oculum_physiology::{CardiacCycle, Chamber, HeartSide, Phase, Valve};
use oculum_scene::format::Scene;
use oculum_scene::math::{Affine, V3};
use oculum_scene::script::Script;

/// Share of the opening of a valve that its leaflets leave free, seen along the stream.
fn free(rig: &Rig, scene: &Scene, poses: &[Affine], valve: Valve, ring: super::parts::Ring) -> f32 {
    const N: usize = 96;
    let base = poses[super::rig::joint(if matches!(valve, Valve::Mitral | Valve::Aortic) { "base-left" } else { "base-right" }) as usize];
    let (at, out) = (base.apply(ring.at), base.direction(ring.out).unit());
    let side = out.cross(V3::Z).unit();
    let up = out.cross(side);
    let mut covered = vec![false; N * N];
    let cell = |v: f32| (v / ring.r * 0.5 + 0.5) * N as f32;
    for (key, _) in FLAPS.iter().filter(|f| f.1 == valve) {
        let Some(part) = scene.part(key).map(|i| &scene.parts[i]) else { continue };
        let v: Vec<[f32; 2]> = (0..part.vertices).map(|i| {
            let x = scene.vertex(part, i);
            let q = carried(poses, (x.joints, x.weights), x.pos) - at;
            // Cords below the leaflets do not close a valve.
            if (x.pos - ring.at).dot(ring.out) > 14. { [f32::NAN; 2] } else { [cell(q.dot(side)), cell(q.dot(up))] }
        }).collect();
        for t in scene.indices[part.first_index as usize..(part.first_index + part.indices) as usize].chunks_exact(3) {
            let p = [v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]];
            if p.iter().any(|q| q[0].is_nan()) {
                continue;
            }
            let (lo, hi) = ([0, 1].map(|a| p.iter().map(|q| q[a]).fold(f32::MAX, f32::min)), [0, 1].map(|a| p.iter().map(|q| q[a]).fold(f32::MIN, f32::max)));
            for y in lo[1].max(0.) as usize..=(hi[1].max(0.) as usize).min(N - 1) {
                for x in lo[0].max(0.) as usize..=(hi[0].max(0.) as usize).min(N - 1) {
                    let q = [x as f32 + 0.5, y as f32 + 0.5];
                    let edge = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
                    let e = [edge(p[0], p[1]), edge(p[1], p[2]), edge(p[2], p[0])];
                    if e.iter().all(|&v| v >= -0.4) || e.iter().all(|&v| v <= 0.4) {
                        covered[y * N + x] = true;
                    }
                }
            }
        }
    }
    let _ = rig;
    let (mut open, mut all) = (0, 0);
    for y in 0..N {
        for x in 0..N {
            let (a, b) = ((x as f32 + 0.5) / N as f32 * 2. - 1., (y as f32 + 0.5) / N as f32 * 2. - 1.);
            // What lies in front of the cut has been taken away.
            let rest = ring.at + (side * a + up * b) * ring.r;
            if a.hypot(b) < 0.9 && rest.z < super::parts::window(rest) - 1. {
                all += 1;
                open += usize::from(!covered[y * N + x]);
            }
        }
    }
    open as f32 / all as f32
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
    let base = super::rig::joint("base-left") as usize;
    r.within("valve plane: descent, mm", (empty[base].apply(h.mitral.at) - full[base].apply(h.mitral.at)).len(), 9., 19.);

    // ---- valves
    let rings = [(Valve::Mitral, h.mitral), (Valve::Tricuspid, h.tricuspid), (Valve::Aortic, h.aortic), (Valve::Pulmonary, h.pulmonary)];
    let filling = pose(cycle.still(Phase::RapidFilling));
    let ejecting = pose(cycle.still(Phase::Ejection));
    for (valve, ring) in rings {
        let (open, shut) = if valve.is_inlet() { (&filling, &ejecting) } else { (&ejecting, &filling) };
        r.within(&format!("{valve:?} valve closed: share left free"), free(rig, scene, shut, valve, ring), 0., 0.15);
        r.within(&format!("{valve:?} valve open: share left free"), free(rig, scene, open, valve, ring), 0.45, 1.);
        r.within(&format!("{valve:?} ring: diameter, mm"), 2. * ring.r, 17., 42.);
    }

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
