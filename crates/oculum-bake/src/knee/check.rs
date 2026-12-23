//! Checks a surgeon or anatomist would make. `oculum-bake check` fails if any of them does.
use super::parts::Knee;
use super::plan::size::*;
use crate::solid::Solid;
use oculum_scene::format::{Scene, Vertex};
use oculum_scene::math::{V3, v3};
use oculum_scene::script::Script;
use std::collections::HashMap;

pub struct Report {
    pub lines: Vec<String>,
    pub failed: usize,
}
impl Report {
    /// Records a value that must lie in `lo..=hi`.
    pub fn within(&mut self, what: &str, v: f32, lo: f32, hi: f32) {
        let ok = v >= lo && v <= hi;
        self.failed += usize::from(!ok);
        self.lines.push(format!("{} {what}: {v:.2} (allowed {lo} to {hi})", if ok { "ok  " } else { "FAIL" }));
    }
}

/// Smallest value of `other` over points of a surface.
fn nearest(points: &[V3], other: &Solid, place: impl Fn(V3) -> V3) -> f32 {
    points.iter().map(|&p| other.at(place(p))).fold(f32::MAX, f32::min)
}

/// Greatest height in mm by which each hidden part stands out of the closed skin at one moment.
fn shows_through(k: &Knee, scene: &Scene, script: &Script, step: &str, t: f32) -> Vec<(String, f32, V3)> {
    let index = script.steps.iter().position(|s| s.key == step).unwrap();
    let frame = script.frame(scene, index, t, None);
    // Only what the camera can see: at the back of a bent knee the skin folds onto itself.
    let view = script.steps[index].camera_at(t);
    let view = (view.eye - view.target).unit();
    let place = |v: &Vertex, dir: bool| -> V3 {
        (0..4).fold(V3::ZERO, |s, i| {
            let j = &frame.joints[v.joints[i] as usize];
            s + (if dir { j.q.rotate(v.normal) } else { j.apply(v.pos) }) * v.weights[i]
        })
    };
    let cell = |p: V3| [p.x, p.y, p.z].map(|v| (v / 6.).floor() as i32);
    let mut grid: HashMap<[i32; 3], Vec<(V3, V3)>> = HashMap::new();
    let mut hidden = vec![];
    for (i, part) in scene.parts.iter().enumerate().filter(|(i, _)| frame.opacity[*i] > 0.) {
        let outer = part.key.starts_with("skin-");
        if ["wound", "stitch"].iter().any(|n| part.key.starts_with(n)) {
            continue;
        }
        let v: Vec<Vertex> = (0..part.vertices).map(|n| scene.vertex(&scene.parts[i], n)).filter(|v| v.pos.y.abs() < 92.).collect();
        if outer {
            // Only the outside of the skin, not the edges of the incision.
            for v in v.iter().filter(|v| k.tissue.skin.at(v.pos) > -0.5 && k.tissue.skin.grad(v.pos, 1.).unit().dot(v.normal) > 0.8) {
                let p = place(v, false);
                if place(v, true).unit().dot(view) < 0.2 {
                    continue;
                }
                grid.entry(cell(p)).or_default().push((p, place(v, true).unit()));
            }
        } else {
            hidden.push((part.key.clone(), v.iter().map(|v| place(v, false)).collect::<Vec<_>>()));
        }
    }
    hidden.into_iter().filter_map(|(key, points)| {
        let worst = points.into_iter().filter_map(|p| {
            let c = cell(p);
            let around = (-2..=2).flat_map(|x| (-2..=2).flat_map(move |y| (-2..=2).map(move |z| [c[0] + x, c[1] + y, c[2] + z])));
            let (at, n) = around.filter_map(|c| grid.get(&c)).flatten().min_by(|a, b| (a.0 - p).len().total_cmp(&(b.0 - p).len()))?;
            Some(((p - *at).dot(*n), p))
        }).fold((f32::MIN, V3::ZERO), |a, b| if b.0 > a.0 { b } else { a });
        (worst.0 > f32::MIN).then_some((key, worst.0, worst.1))
    }).collect()
}

/// The largest movement of any visible point between two frames at 60 Hz, and between the end and
/// the start of a step that repeats. Returns mm, the part and the time.
pub fn jumps(scene: &Scene, script: &Script, index: usize) -> [(f32, String, f32); 2] {
    let step = &script.steps[index];
    let picks: Vec<Vec<Vertex>> = scene.parts.iter().map(|p| {
        let n = p.vertices.min(60);
        (0..n).map(|i| scene.vertex(p, (u64::from(i) * u64::from(p.vertices) / u64::from(n)) as u32)).collect()
    }).collect();
    let at = |t: f32| -> Vec<Option<Vec<V3>>> {
        let f = script.frame(scene, index, t, None);
        picks.iter().enumerate().map(|(i, v)| {
            (f.opacity[i] > 0.).then(|| v.iter().map(|v| (0..4).fold(V3::ZERO, |s, j| s + f.joints[v.joints[j] as usize].apply(v.pos) * v.weights[j])).collect())
        }).collect()
    };
    let apart = |a: &[Option<Vec<V3>>], b: &[Option<Vec<V3>>]| -> (f32, usize) {
        a.iter().zip(b).enumerate().filter_map(|(i, (a, b))| {
            let (a, b) = (a.as_ref()?, b.as_ref()?);
            Some((a.iter().zip(b).map(|(p, q)| (*p - *q).len()).fold(0., f32::max), i))
        }).fold((0., 0), |m, v| if v.0 > m.0 { v } else { m })
    };
    let named = |(d, i): (f32, usize), t: f32| (d, scene.parts[i].key.clone(), t);
    let frames = (step.seconds * 60.) as usize;
    let first = at(0.);
    let (mut last, mut worst) = (first.clone(), named((0., 0), 0.));
    for i in 1..frames {
        let t = i as f32 / 60.;
        let now = at(t);
        let d = apart(&last, &now);
        if d.0 > worst.0 {
            worst = named(d, t);
        }
        last = now;
    }
    // One more frame closes the loop.
    let seam = if step.once || frames == 0 { named((0., 0), 0.) } else { named(apart(&last, &first), step.seconds) };
    [worst, seam]
}

pub fn run(k: &Knee, scene: &Scene, script: &Script, skin: &Solid) -> Report {
    let mut r = Report { lines: vec![], failed: 0 };
    let (p, im, rig, bones) = (&k.plan, &k.implants, &k.rig, &k.bones);

    // ---- anatomy
    let outside = ["implant", "trial", "cement", "guide", "pins", "saw", "knife", "retractor", "tensioner", "probe", "impactor", "tracker", "skin", "long", "tourniquet", "bowl", "mallet", "needle", "stitch", "deep-stitch", "axis", "centres", "plane", "wound", "scar", "ink"];
    for part in scene.parts.iter().filter(|q| !outside.iter().any(|o| q.key.starts_with(o)) && !q.key.starts_with("far")) {
        let worst = (0..part.vertices).map(|i| scene.vertex(part, i).pos).filter(|v| v.y.abs() < 110.).map(|v| skin.at(v)).fold(f32::MIN, f32::max);
        if worst > -1.2 {
            r.within(&format!("{} lies under the skin", part.key), worst, -999., -1.2);
        }
    }
    for (step, t) in [("closure", 16.6), ("approach", 0.), ("approach", 3.)] {
        for (key, worst, at) in shows_through(k, scene, script, step, t) {
            // The knife stands on the skin; seen from a metre away, half a millimetre does not show.
            // Fat has the weights of the skin above it and cannot leave it.
            let limit = if step == "closure" { -0.3 } else { 0.3 };
            if worst > limit && !["knife", "retractor", "fat-m", "fat-l"].iter().any(|n| key.starts_with(n)) {
                r.within(&format!("{step} at {t} s: {key} hidden by the closed skin at {:.0} {:.0} {:.0}", at.x, at.y, at.z), worst, -99., limit);
            }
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
    r.within("distal bone removed laterally, mm", note("distal bone removed, lateral"), 5., 11.);
    r.within("distal bone removed medially, mm", note("distal bone removed, medial"), 8., 12.);
    r.within("tibia removed medially, mm", TIBIAL_CUT - note("lateral minus medial plateau height"), 0., 6.);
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
    for (i, step) in script.steps.iter().enumerate() {
        let [(d, part, t), (seam, late, _)] = jumps(scene, script, i);
        r.within(&format!("{}: fastest part ({part} at {t:.2} s), mm per frame", step.key), d, 0., 9.);
        r.within(&format!("{}: jump where the movement repeats ({late}), mm", step.key), seam, 0., 9.);
    }
    // ---- tools against what must not be touched
    let blades = [("distal-femur", "saw-distal-blade"), ("femoral-prep", "saw-four-blade"), ("tibial-cut", "saw-tibia-blade")];
    let vessels = ["popliteal-artery", "popliteal-vein", "tibial-nerve"];
    for (step, blade) in blades {
        let index = script.steps.iter().position(|s| s.key == step).unwrap();
        let points = s[blade].dual(1.5).v;
        let (mut vessel, mut bone) = ((f32::MAX, 0.), (f32::MAX, 0.));
        for n in 0..(script.steps[index].seconds * 8.) as usize {
            let t = n as f32 / 8.;
            let frame = script.frame(scene, index, t, None);
            let at = |j: &str| frame.joints[super::rig::joint(j) as usize];
            let (saw, leg) = (at("saw"), at("tibia"));
            let moved: Vec<V3> = points.iter().map(|&p| saw.apply(p)).collect();
            for key in vessels {
                let part = &scene.parts[scene.part(key).expect("a vessel")];
                for i in (0..part.vertices).step_by(3) {
                    let v = scene.vertex(part, i);
                    let q = (0..4).fold(V3::ZERO, |s, i| s + frame.joints[v.joints[i] as usize].apply(v.pos) * v.weights[i]);
                    // Only where the blade can be.
                    if (q - moved[0]).len() > 170. {
                        continue;
                    }
                    let d = moved.iter().map(|m| (*m - q).len()).fold(f32::MAX, f32::min);
                    if d < vessel.0 {
                        vessel = (d, t);
                    }
                }
            }
            if step != "tibial-cut" {
                let d = moved.iter().map(|&m| bones.tibia.at(leg.undo(m))).fold(f32::MAX, f32::min);
                if d < bone.0 {
                    bone = (d, t);
                }
            }
        }
        r.within(&format!("{step}: blade to the nearest vessel or nerve at {:.1} s, mm", vessel.1), vessel.0, 3., 999.);
        if step != "tibial-cut" {
            r.within(&format!("{step}: blade to the uncut tibia at {:.1} s, mm", bone.1), bone.0, 0.5, 999.);
        }
    }
    let after = script.steps.iter().position(|s| s.key == "tibial-cut").unwrap();
    for (index, step) in script.steps.iter().enumerate() {
        for name in ["retractor-medial", "retractor-lateral", "retractor-posterior"] {
            let i = scene.part(name).expect("a retractor");
            let mut worst = [(f32::MAX, 0f32); 3];
            for n in 0..=(step.seconds * 2.) as usize {
                let t = n as f32 / 2.;
                let frame = script.frame(scene, index, t, None);
                if frame.opacity[i] <= 0. {
                    continue;
                }
                let at = |j: &str| frame.joints[super::rig::joint(j) as usize];
                let own = at(name);
                for v in s[name].dual(2.).v {
                    let q = own.apply(v);
                    for (k, d) in [bones.femur.at(at("femur").undo(q)), bones.tibia.at(at("tibia").undo(q)), bones.patella.at(at("patella").undo(q))].into_iter().enumerate() {
                        // The notch is empty once the box is cut, and the cut ends are gone.
                        let cut = k == 0 && index >= after && im.box_cut.at(at("femur").undo(q)) < 1. || k == 0 && { let l = at("femur").undo(q); [p.distal_femur, p.posterior_femur, p.posterior_chamfer].iter().any(|c| c.at(l) > 0.) && index >= after };
                        if !cut && d < worst[k].0 {
                            worst[k] = (d, t);
                        }
                    }
                }
            }
            for (k, bone) in ["femur", "tibia", "patella"].iter().enumerate() {
                if worst[k].0 < 0. {
                    r.within(&format!("{}: {name} inside the {bone} at {:.1} s, mm", step.key, worst[k].1), worst[k].0, -0.9, 0.);
                }
            }
        }
        // The patellar tendon does not give.
        let mut most = (0f32, 0f32);
        for n in 0..=(step.seconds * 5.) as usize {
            let frame = script.frame(scene, index, n as f32 / 5., None);
            let at = |j: &str| frame.joints[super::rig::joint(j) as usize];
            let long = (at("patella").apply(rig.pole) - at("tibia").apply(rig.tubercle)).len() / (rig.pole - rig.tubercle).len();
            if long > most.0 {
                most = (long, n as f32 / 5.);
            }
        }
        if script.frame(scene, index, step.still, None).opacity[scene.part("extensor").expect("a tendon")] > 0. {
            r.within(&format!("{}: patellar tendon against its rest length at {:.1} s", step.key, most.1), most.0, 0.8, 1.06);
        }
    }
    for flex in [0., 30., 60., 90., 110.] {
        let (dish, post) = rig.contact(&rig.leg_implanted(flex));
        r.within(&format!("condyles on their dishes at {flex}°, mm"), dish, -0.15, 0.4);
        r.within(&format!("post free of the metal at {flex}°, mm"), post, -0.35, 9.);
    }
    r.within("flexion at which the cam reaches the post, degrees", rig.cam_meets(), 50., 95.);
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
    // The repaired capsule covers the implant.
    let band = scene.parts.iter().find(|q| q.key == "retinaculum-medial").expect("a retinaculum");
    let over = (0..band.vertices).map(|i| scene.vertex(band, i).pos).map(|v| im.femoral.at(v)).fold(f32::MAX, f32::min);
    r.within("inner retinaculum above the metal, mm", over, 0.3, 30.);
    // Neutral leg after the operation: hip, knee and ankle in line.
    let ankle = rig.leg_implanted(0.).apply(p.ankle);
    let (a, b) = (p.femur.local(p.hip), p.femur.local(ankle));
    // Seen from the front, positive when the ankle lies towards the midline (varus).
    let varus = (a.x.atan2(a.y) + b.x.atan2(-b.y)).to_degrees();
    r.lines.push(format!("     hip {:.1} mm and ankle {:.1} mm towards the midline from the centre of the metal; joint centre {:.1}; ankle {:.1} from the centre of the tray", a.x, b.x, p.femur.local(p.knee).x, p.tibia.local(p.ankle).x));
    r.within("hip-knee-ankle angle after the operation, degrees from straight", varus, -1.5, 1.5);
    // The operation puts the leg back about where it was.
    for flex in [6., 90.] {
        let (a, b) = (rig.leg_native(flex, 0.), rig.leg_implanted(flex));
        let d = p.femur.local(b.apply(p.tibia.o)) - p.femur.local(a.apply(p.tibia.o));
        // At 90° the leg points backwards: along the leg is then -Z of the thigh, forwards is -Y.
        let (long, ahead) = if flex > 45. { (d.z, -d.y) } else { (d.y, d.z) };
        r.within(&format!("leg made longer at {flex}°, mm"), -long, -2., 5.);
        r.within(&format!("shin moved forwards at {flex}°, mm"), ahead, -6., 6.);
        r.within(&format!("shin moved to the midline at {flex}°, mm"), d.x, -5., 5.);
        let turn = b.then_inner(a.inverse()).q;
        r.within(&format!("shin turned by the operation at {flex}°, degrees"), 2. * turn.w.abs().min(1.).acos().to_degrees(), 0., 8.);
    }
    r.within("tray front to the inner third of the tubercle, degrees", note("tray turned from the inner third of the tubercle, degrees"), -10., 10.);
    super::check_anatomy::run(&mut r, bones, p.tibia.o.y, scene, script);
    // The cam works from behind the post.
    let (post, cam) = (p.tibia, p.femur);
    let bent = rig.leg_implanted(100.);
    let cam_at = bent.inverse().apply(cam.world(v3(0., im.cam[0], im.cam[1])));
    r.within("cam behind the post at 100°, mm in front of the tray centre", post.local(cam_at).z, -22., -9.);
    r
}
