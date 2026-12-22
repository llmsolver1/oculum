//! Checks a surgeon or anatomist would make. `oculum-bake check` fails if any of them does.
use super::parts::Knee;
use super::plan::size::*;
use crate::solid::Solid;
use oculum_scene::format::Scene;
use oculum_scene::math::{V3, v3};

pub struct Report {
    pub lines: Vec<String>,
    pub failed: usize,
}
impl Report {
    /// Records a value that must lie in `lo..=hi`.
    fn within(&mut self, what: &str, v: f32, lo: f32, hi: f32) {
        let ok = v >= lo && v <= hi;
        self.failed += usize::from(!ok);
        self.lines.push(format!("{} {what}: {v:.2} (allowed {lo} to {hi})", if ok { "ok  " } else { "FAIL" }));
    }
}

/// Smallest value of `other` over points of a surface.
fn nearest(points: &[V3], other: &Solid, place: impl Fn(V3) -> V3) -> f32 {
    points.iter().map(|&p| other.at(place(p))).fold(f32::MAX, f32::min)
}

pub fn run(k: &Knee, scene: &Scene) -> Report {
    let mut r = Report { lines: vec![], failed: 0 };
    let (p, im, rig, bones) = (&k.plan, &k.implants, &k.rig, &k.bones);

    // ---- anatomy
    let outside = ["implant", "trial", "cement", "guide", "pins", "saw", "knife", "retractor", "tensioner", "probe", "impactor", "tracker", "skin", "long", "tourniquet", "drape", "axis", "centres", "plane", "staples", "wound", "scar", "ink"];
    let skin = &k.tissue.skin;
    for part in scene.parts.iter().filter(|q| !outside.iter().any(|o| q.key.starts_with(o))) {
        let worst = (0..part.vertices).map(|i| scene.vertex(part, i).pos).filter(|v| v.y.abs() < 110.).map(|v| skin.at(v)).fold(f32::MIN, f32::max);
        if worst > -1.2 {
            r.within(&format!("{} lies under the skin", part.key), worst, -999., -1.2);
        }
    }
    r.within("tissues checked against the skin", scene.parts.len() as f32, 60., 400.);
    let note = |name: &str| p.notes.iter().find(|n| n.0 == name).unwrap_or_else(|| panic!("{name}")).1;
    // Published adult ranges.
    r.within("femoral head diameter, mm", note("femoral head diameter"), 40., 54.);
    r.within("patella thickness with cartilage, mm", note("patella thickness with cartilage"), 19., 28.);
    r.within("femur width at the distal cut, mm", note("femur width at the distal cut"), 60., 90.);
    r.within("medial posterior condyle radius, mm", note("medial posterior condyle radius"), 15., 25.);
    r.within("lateral posterior condyle radius, mm", note("lateral posterior condyle radius"), 15., 25.);
    for (key, lo, hi) in [("acl", 20., 40.), ("pcl", 24., 42.), ("lcl", 45., 75.), ("mcl", 75., 125.), ("patellar-tendon", 38., 62.)] {
        // Free length: the part between its bones.
        let s = &k.tissue.bands[key].s;
        let free: f32 = s.windows(2).filter(|w| {
            let m = (w[0].at + w[1].at) * 0.5;
            [&bones.femur, &bones.tibia, &bones.fibula, &bones.patella].iter().all(|b| b.at(m) > 0.) && (key != "patellar-tendon" || m.y < bones.patella.b.min.y + 4.)
        }).map(|w| (w[1].at - w[0].at).len()).sum();
        r.within(&format!("{key} free length, mm"), free, lo, hi);
    }
    for (key, low, high) in [("acl", &bones.tibia, &bones.femur), ("pcl", &bones.tibia, &bones.femur), ("mcl", &bones.tibia, &bones.femur), ("lcl", &bones.fibula, &bones.femur), ("patellar-tendon", &bones.tibia, &bones.patella)] {
        let s = &k.tissue.bands[key].s;
        r.within(&format!("{key} enters bone below"), low.at(s[0].at), -8., 0.3);
        r.within(&format!("{key} enters bone above"), high.at(s[s.len() - 1].at), -8., 0.3);
    }

    // ---- cuts
    r.within("distal cut below the joint surface, mm", DISTAL_CUT, 8., 12.);
    r.within("posterior bone removed medially, mm", note("posterior bone removed, medial"), 8., 13.);
    r.within("posterior bone removed laterally, mm", note("posterior bone removed, lateral"), 6., 11.);
    r.within("patellar bone left, mm", PATELLA_LEFT, 12., 16.);
    r.within("bone around the keel, mm", im.keel_cover, 2., 40.);

    // ---- guides: the blade runs freely through its slot, on the plane of the cut
    let s = &k.tools.solids;
    for (blade, guide, along, reach) in [("saw-distal-blade", "guide-distal", -p.femur.z, 60.), ("saw-four-blade", "guide-four", p.femur.y, 42.), ("saw-tibia-blade", "guide-tibia", -p.tibia.z, 56.)] {
        let pts = s[blade].dual(1.2).v;
        let g = &s[guide];
        let mut least = f32::MAX;
        for i in 0..=8 {
            let d = reach * i as f32 / 8.;
            least = least.min(nearest(&pts, g, |q| q + along * d));
        }
        r.within(&format!("{blade} clear of its guide, mm"), least, 0.01, 2.);
    }
    for (blade, plane) in [("saw-distal-blade", p.distal_femur), ("saw-four-blade", p.posterior_femur), ("saw-tibia-blade", p.tibial), ("saw-patella-blade", p.patellar)] {
        let off = s[blade].dual(1.2).v.iter().map(|&q| plane.at(q).abs()).fold(0., f32::max);
        r.within(&format!("{blade} on the cut plane, mm"), off, 0., SAW * 0.5 + 0.1);
    }
    for (name, from, to) in &k.tools.pins {
        let bone = if name.contains("tibia") { &bones.tibia } else { &bones.femur };
        let n = 200;
        let len = (*to - *from).len();
        let inside = (0..n).filter(|&i| bone.at(from.lerp(*to, i as f32 / n as f32)) < 0.).count() as f32 / n as f32 * len;
        r.within(&format!("pin of {name} in bone, mm"), inside, 14., 80.);
    }

    // ---- movement
    let insert = im.insert.dual(1.3).v;
    let carts: Vec<V3> = ["tibia-medial", "tibia-lateral"].iter().flat_map(|c| k.tissue.cartilage[c].solid.dual(1.6).v).collect();
    let femur = bones.femur.clone().or(k.tissue.cartilage["femur"].solid.clone());
    let button = im.button.dual(1.3).v;
    let back = k.tissue.cartilage["patella"].solid.dual(1.6).v;
    for flex in [0., 30., 60., 90., 110.] {
        let leg = rig.leg_implanted(flex);
        r.within(&format!("metal to polyethylene at {flex}°, mm"), nearest(&insert, &im.femoral, |q| leg.apply(q)), -0.35, 1.2);
        let leg = rig.leg_native(flex, 4.);
        r.within(&format!("cartilage contact at {flex}°, mm"), nearest(&carts, &femur, |q| leg.apply(q)), -0.6, 0.6);
        let pat = rig.patella_tracking(flex, false);
        r.within(&format!("patella on its groove at {flex}°, mm"), nearest(&back, &femur, |q| pat.apply(q)), -0.5, 1.);
        let pat = rig.patella_tracking(flex, true);
        r.within(&format!("button on the metal groove at {flex}°, mm"), nearest(&button, &im.femoral, |q| pat.apply(q)), -0.6, 4.);
    }
    // Neutral leg after the operation: hip, knee and ankle in line.
    let ankle = rig.leg_implanted(0.).apply(p.ankle);
    let (a, b) = (p.femur.local(p.hip), p.femur.local(ankle));
    // Seen from the front, positive when the ankle lies towards the midline (varus).
    let varus = (a.x.atan2(a.y) + b.x.atan2(-b.y)).to_degrees();
    r.within("hip-knee-ankle angle after the operation, degrees from straight", varus, -1.5, 1.5);
    // The cam works from behind the post.
    let (post, cam) = (p.tibia, p.femur);
    let bent = rig.leg_implanted(100.);
    let cam_at = bent.inverse().apply(cam.world(v3(0., im.cam[0], im.cam[1])));
    r.within("cam behind the post at 100°, mm in front of the tray centre", post.local(cam_at).z, -22., -9.);
    r
}
