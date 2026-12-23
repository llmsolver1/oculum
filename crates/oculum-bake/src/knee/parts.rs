//! Every surface of the scene: what it is made of, how it moves and which way its fibres run.
use super::atlas::Atlas;
use super::band::{Band, Station};
use super::bones::Bones;
use super::implants::Implants;
use super::plan::Plan;
use super::rig::{ARTHROTOMY, INCISION, Rig, arthrotomy_x, incision_x, rigid};
use super::tissue::Tissue;
use super::tools::Tools;
use super::weights::{behind_joint, calf, lateral, pulled_along, tract};
use crate::cache;
use crate::emit::Recipe;
use crate::field::{Bounds, Field, smax, smin};
use crate::import::{self, Similar};
use crate::solid::{Plane, Solid};
use oculum_scene::math::{V3, smooth, v3};
use std::sync::Arc;

const SPL: &str = "SPL Knee Atlas";
const SPL_BODY: &str = "SPL Knee Atlas; Z-Anatomy";
const BODY: &str = "Z-Anatomy; BodyParts3D";

/// Bands that go on beyond the scan taper off into the muscle there.
fn taper(s: &Solid) -> Solid {
    let s = s.clone();
    Solid::new(s.b, move |q| s.at(q) + 3.4 * smooth((q.y - 84.) / 42.))
}

/// Outer surface of the deep layer above metal and insert, in mm.
const OVER_METAL: f32 = 3.8;
/// Longest edge on sawn bone, in mm. The dense rim is stored in the corners of the triangles; larger ones have all
/// corners on the rim and look solid from edge to edge.
const SAWN_EDGE: f32 = 2.6;

/// Stitches in the capsule, and as many in the skin.
pub const STITCHES: usize = 12;

pub struct Knee {
    pub bones: Bones,
    pub tissue: Tissue,
    pub plan: Plan,
    pub implants: Implants,
    pub tools: Tools,
    pub rig: Arc<Rig>,
}
impl Knee {
    pub fn build(scan: &str, body: &str) -> Knee {
        let a = Atlas::open(scan);
        let bones = Bones::build(&a, body);
        let tissue = Tissue::build(&a, &bones);
        let plan = Plan::new(&bones, &tissue, body);
        let implants = Implants::build(&plan, &bones.tibia);
        let tools = Tools::build(&plan, &bones);
        let rig = Arc::new(Rig::build(&bones, &tissue, &plan, &implants));
        Knee { bones, tissue, plan, implants, tools, rig }
    }

    /// Quadriceps tendon, the layer over the patella and the patellar tendon. Tapers off upwards
    /// into rectus femoris.
    pub fn extensor(&self) -> Solid {
        taper(&self.tissue.solids["extensor"])
    }
    /// A point of the opening at a height: of the joint capsule beside the patella, or of the skin.
    pub fn opening(&self, deep: bool, y: f32) -> V3 {
        let (x, surface) = if deep { (arthrotomy_x(y), &self.tissue.deep) } else { (incision_x(y), &self.tissue.skin) };
        let q = surface.hit(v3(x, y, 78.), -V3::Z, 95.).unwrap_or_else(|| panic!("nothing to open at {y}"));
        // The capsule lies just under the fascia that is found here.
        if deep { q - V3::Z * 0.6 } else { q }
    }
    /// Places of the stitches: point on the surface, direction across the wound, outwards.
    pub fn stitches(&self, deep: bool) -> Vec<[V3; 3]> {
        let (surface, range) = if deep { (self.tissue.deep.clone(), [ARTHROTOMY[0] + 16., ARTHROTOMY[1] - 18.]) } else { (self.tissue.skin.clone(), [INCISION[0] + 6., INCISION[1] - 6.]) };
        let line = |y: f32| if deep { arthrotomy_x(y) } else { incision_x(y) };
        (0..STITCHES).map(|i| {
            let y = range[0] + i as f32 * (range[1] - range[0]) / (STITCHES - 1) as f32;
            let at = self.opening(deep, y);
            let up = V3::Z.lerp(surface.grad(at, 1.5).unit_or(V3::Z), 0.6).unit();
            let course = v3(line(y + 2.) - line(y - 2.), 4., 0.).unit();
            [at, course.cross(up).unit(), up]
        }).collect()
    }
    /// The same outline, fine enough to cut: the scan at the knee, the rest of the leg beyond.
    pub fn whole_skin(&self, body: &str) -> Solid {
        let (near, far) = (self.tissue.skin.clone(), self.long_skin(body));
        let area = far.b;
        let f = cache::field("whole-skin-5", || Field::from_fn(area, 1.3, |p| {
            let w = smooth((p.y.abs() - 70.) / 30.);
            near.at(p) * (1. - w) + if w > 0. { far.at(p) * w } else { 0. }
        }).largest());
        // It gives way over the front of the implant, which stands a little further out than the bone did.
        let metal = self.outside_metal();
        Solid::new(area, move |p| {
            let d = f.at(p);
            if p.y.abs() > 60. || p.z < -5. { d } else { smin(d, metal.at(p) - 9.4 + 20. * (1. - smooth((p.z + 5.) / 14.)), 5.) }
        })
    }

    /// Distance to femoral component, tray and insert together, sampled for use by the layers above.
    fn outside_metal(&self) -> Solid {
        let i = &self.implants;
        let all = [i.femoral.clone(), i.tray.clone(), i.insert.clone()];
        let b = all[0].b.union(all[1].b).union(all[2].b).grow(14.);
        let f = Field::from_fn(b, 0.8, |q| all.iter().map(|s| s.at(q)).fold(f32::MAX, f32::min));
        Solid::new(b, move |q| f.at(q))
    }
    /// Middle of the keel in the frame of the tibia, at the height of the cut.
    pub fn keel(&self) -> V3 {
        let t = self.plan.tibia;
        let v: Vec<V3> = self.implants.keel_hole.dual(1.5).v.into_iter().map(|q| t.local(q)).collect();
        let low = v.iter().map(|q| q.y).fold(f32::MAX, f32::min);
        let tip: Vec<V3> = v.into_iter().filter(|q| q.y < low + 6.).collect();
        let c = tip.iter().fold(V3::ZERO, |s, &q| s + q) * (1. / tip.len() as f32);
        v3(c.x, 0., c.z)
    }
    /// Outline of the whole leg: the scan at the knee, the body atlas elsewhere.
    pub fn long_skin(&self, body: &str) -> Solid {
        let (up, down) = (self.bones.thigh, self.bones.leg);
        let near = self.tissue.skin.clone();
        let area = Bounds::new(v3(-150., -455., -140.), v3(135., 304., 175.));
        let f = cache::field("long-skin-12", || {
            let m = import::obj(format!("{body}/bodyparts3d/skin--skin--FJ2810.obj"));
            let region = Bounds::new(v3(-260., -5., -170.), v3(8., 850., 190.));
            // The atlas skin is a hollow shell.
            let far = import::filled(&m, Some(region), 2., v3(-255., 700., 180.));
            // Thickness and position of the atlas limb are matched where the two meet.
            let section = |f: &dyn Fn(V3) -> f32, y: f32| -> (V3, f32) {
                let (mut c, mut n) = (V3::ZERO, 0f32);
                for i in -100..=100 {
                    for k in -100..=100 {
                        let p = v3(i as f32 * 1.2, y, k as f32 * 1.2);
                        if f(p) < 0. {
                            c = c + p;
                            n += 1.;
                        }
                    }
                }
                (c * (1. / n.max(1.)), n.sqrt())
            };
            let meet = |s: Similar, y: f32| {
                let ((c0, r0), (c1, r1)) = (section(&|p| near.at(p), y), section(&|p| far.at(s.undo(p)), y));
                println!("  leg skin at {y}: atlas {:.2} times the scan, {:.1} mm beside it", r1 / r0, (c1 - c0).len());
                move |p: V3| {
                    let w = 1. - smooth(((p.y - y) * y.signum() / 190.).clamp(0., 1.));
                    let k = 1. + (r1 / r0 - 1.) * w;
                    let c = c0 + (c1 - c0) * w;
                    v3(c.x + (p.x - c0.x) * k, p.y, c.z + (p.z - c0.z) * k)
                }
            };
            let (above, below) = (meet(up, 92.), meet(down, -92.));
            Field::from_fn(area, 2., |p| {
                let a = far.at(up.undo(above(p))) * up.scale;
                let b = far.at(down.undo(below(p))) * down.scale;
                let u = smooth((p.y + 40.) / 80.);
                let body = b + (a - b) * u;
                let w = smooth((p.y.abs() - 74.) / 36.);
                if w < 1. { near.at(p) * (1. - w) + body * w } else { body }
            }).blur(1.5).largest().without_flaps(9.)
        });
        Solid::new(area, move |p| f.at(p))
    }

    pub fn recipes(&self, body: &str) -> Vec<Recipe> {
        let (b, t, p, im) = (&self.bones, &self.tissue, &self.plan, &self.implants);
        let mut out: Vec<Recipe> = vec![];
        let rig = &self.rig;
        let y_axis = |_: V3| V3::Y;

        // ---- femur, whole and in pieces
        let f = p.femur;
        out.push(Recipe::new("femur", "cortical-bone", b.femur.clone(), |_| rigid("femur")).from(SPL_BODY).worn({
            let c = t.cartilage["femur"].solid.clone();
            let cover = t.cartilage["femur"].cover.clone();
            move |q| smooth((cover.value(q) - 0.45) / 0.3) * smooth((c.at(q) + 0.05) / 0.6)
        }));
        // A cut reaches only as far up as the blade goes.
        let beyond = move |pl: Plane, top: f32| {
            Solid::new(Bounds::new(v3(-90., -70., -90.), v3(90., 70., 90.)), move |q| (-pl.at(q)).max(f.local(q).y - top))
        };
        let regions: [(&str, Solid); 5] = [
            ("distal-slab", beyond(p.distal_femur, 70.)),
            ("anterior-piece", beyond(p.anterior_femur, 45.)),
            ("posterior-piece", beyond(p.posterior_femur, 27.)),
            ("chamfer-front", beyond(p.anterior_chamfer, 70.)),
            ("chamfer-back", beyond(p.posterior_chamfer, 70.)),
        ];
        let mut rest = b.femur.clone();
        let after = b.femur.clone().minus(&regions[0].1);
        let mut cart = t.cartilage["femur"].solid.clone();
        for (name, region) in &regions {
            let key = format!("femur-{name}");
            let joint: &'static str = name;
            out.push(Recipe::new(&key, "cortical-bone", rest.clone().and(region), move |_| rigid(joint)).sawn(&b.femur).like(&b.femur).like(&after).fine(0.7, 0.04).from(SPL));
            out.push(Recipe::new(&format!("cartilage-{name}"), "cartilage", cart.clone().and(region).within(b.femur.b), move |_| rigid(joint)).like(&t.cartilage["femur"].solid).fine(0.6, 0.04).from(SPL).worn(self.fray(true)));
            rest = rest.minus(region);
            cart = cart.minus(region);
        }
        out.push(Recipe::new("femur-box-piece", "cortical-bone", rest.clone().and(&im.box_cut), |_| rigid("box-piece")).sawn(&b.femur).like(&b.femur).like(&after).fine(0.7, 0.04).from(SPL));
        let rest = rest.minus(&im.box_cut);
        // What the drill takes out for the pegs; shown as long as the holes are not made yet.
        out.push(Recipe::new("femur-plugs", "cortical-bone", rest.clone().and(&im.femur_holes), |_| rigid("femur")).sawn(&b.femur).like(&after).fine(0.6, 0.04).from(SPL));
        out.push(Recipe::new("femur-cut", "cortical-bone", rest.minus(&im.femur_holes), |_| rigid("femur")).sawn(&b.femur).like(&b.femur).like(&after).fine(0.7, 0.04).from(SPL_BODY));
        out.push(Recipe::new("cartilage-femur", "cartilage", t.cartilage["femur"].solid.clone(), |_| rigid("femur")).fine(0.6, 0.04).from(SPL).worn(self.fray(true)));

        // ---- tibia and fibula
        out.push(Recipe::new("tibia", "cortical-bone", b.tibia.clone(), |_| rigid("tibia")).from(SPL_BODY));
        out.push(Recipe::new("fibula", "cortical-bone", b.fibula.clone(), |_| rigid("tibia")).from(SPL_BODY));
        let slab = Solid::new(b.tibia.b, { let q = p.tibial; move |x| -q.at(x) });
        out.push(Recipe::new("tibia-slab", "cortical-bone", b.tibia.clone().and(&slab), |_| rigid("tibial-slab")).sawn(&b.tibia).like(&b.tibia).fine(0.7, 0.04).from(SPL));
        let low = b.tibia.clone().cut(p.tibial);
        out.push(Recipe::new("tibia-plug", "cortical-bone", low.clone().and(&im.keel_hole), |_| rigid("tibia")).sawn(&b.tibia).like(&low).fine(0.7, 0.04).from(SPL));
        out.push(Recipe::new("tibia-cut", "cortical-bone", low.clone().minus(&im.keel_hole), |_| rigid("tibia")).sawn(&b.tibia).like(&b.tibia).like(&low).fine(0.7, 0.04).from(SPL_BODY));
        for k in ["tibia-medial", "tibia-lateral"] {
            out.push(Recipe::new(&format!("cartilage-{k}"), "cartilage", t.cartilage[k].solid.clone(), |_| rigid("tibial-slab")).fine(0.6, 0.04).from(SPL).worn(self.fray(false)));
        }
        for (k, c) in [("meniscus-medial", v3(21., -18., -5.)), ("meniscus-lateral", v3(-23., -13., -14.))] {
            out.push(Recipe::new(k, "meniscus", t.solids[k].clone(), |_| rigid("tibia")).fine(0.55, 0.04).from(SPL)
                .along(move |q| v3(-(q.z - c.z), 0., q.x - c.x).unit()));
        }

        // ---- patella
        out.push(Recipe::new("patella", "cortical-bone", b.patella.clone(), |_| rigid("patella")).from(SPL).fine(0.7, 0.04));
        let behind = Solid::new(b.patella.b, { let q = p.patellar; move |x| -q.at(x) });
        // The rim of the cut is told by the depth in the bone, and that has to be a true distance.
        let deep = { let b = b.patella.clone(); Solid::from(crate::field::Field::from_fn(b.b.grow(3.), 0.7, |q| b.at(q)).redistance()) };
        out.push(Recipe::new("patella-slab", "cortical-bone", b.patella.clone().and(&behind), |_| rigid("patella-slab")).sawn(&deep).fine(0.55, 0.03).from(SPL));
        out.push(Recipe::new("patella-cut", "cortical-bone", b.patella.clone().cut(p.patellar).minus(&im.peg_holes), |_| rigid("patella")).sawn(&deep).fine(0.55, 0.03).from(SPL));
        out.push(Recipe::new("cartilage-patella", "cartilage", t.cartilage["patella"].solid.clone(), |_| rigid("patella-slab")).fine(0.6, 0.04).from(SPL));

        // ---- ligaments and tendons
        let banded = |key: &str, mat: &'static str, from: f32, to: f32| {
            let band = t.bands[key].clone();
            let (a, c) = (band.clone(), band.clone());
            Recipe::new(key, mat, Solid::new(band.bounds().grow(1.), move |q| band.at(q).0), move |q| Rig::ligament(a.at(q).1, from, to))
                .along(move |q| c.at(q).2).fine(0.5, 0.03).bends(4.).from(SPL)
        };
        out.push(banded("acl", "ligament", 0.12, 0.85));
        out.push(banded("pcl", "ligament", 0.12, 0.85));
        for (key, from) in [("lcl", 0.08), ("mcl", 0.3)] {
            let band = t.bands[key].clone();
            let (a, c) = (band.clone(), band.clone());
            out.push(Recipe::new(key, "ligament", Solid::new(band.bounds().grow(1.), move |q| band.at(q).0), move |q| Rig::collateral(key, a.at(q).1, from))
                .along(move |q| c.at(q).2).fine(0.5, 0.03).bends(4.).from(SPL));
        }
        // The extensor sheet, divided by the arthrotomy.
        let side = lateral(rig, &self.extensor());
        let split = |s: &Solid, medial: bool, gap: f32| {
            let s = s.clone();
            Solid::new(s.b, move |q| {
                let d = q.x - arthrotomy_x(q.y);
                // Above and below the cut the tissue stays whole.
                let inside = q.y > ARTHROTOMY[0] && q.y < ARTHROTOMY[1];
                let g = if inside { gap } else { 0. };
                smax(s.at(q), if medial { g - d } else { d + g }, 0.15)
            })
        };
        let ex = &self.extensor();
        let (qt, pt) = (t.bands["quadriceps-tendon"].clone(), t.bands["patellar-tendon"].clone());
        let grain = move |q: V3| if q.y > 30. { qt.at(q).2 } else { pt.at(q).2 };
        let r = rig.clone();
        out.push(Recipe::new("extensor", "tendon", split(ex, false, 0.05), move |q| r.extensor(q)).like(ex).fine(0.6, 0.04).bends(5.).along(grain.clone()).from(SPL));
        let r = rig.clone();
        out.push(Recipe::new("extensor-cuff", "tendon", split(ex, true, 0.05), move |q| r.capsule_medial(q)).like(ex).fine(0.6, 0.04).bends(5.).along(grain).from(SPL));
        {
            let band = t.bands["iliotibial-tract"].clone();
            let a = band.clone();
            out.push(Recipe::new("iliotibial-tract", "tendon", taper(&Solid::new(band.bounds().grow(1.), move |q| band.at(q).0)), tract(rig, ex))
                .along(move |q| a.at(q).2).fine(0.6, 0.04).bends(6.).from(SPL));
        }
        for (k, dir) in [("biceps-tendon", v3(-0.1, 1., 0.05)), ("adductor-tendon", v3(0., 1., 0.1))] {
            let r = rig.clone();
            out.push(Recipe::new(k, "tendon", t.solids[k].clone(), move |q| r.soft(q)).fine(0.6, 0.05).bends(6.).along(move |_| dir).from(SPL));
        }

        // ---- muscles, over the whole limb
        for m in super::limb::build(t, b, body) {
            let r = rig.clone();
            let key = m.key;
            let (along, white) = (m.along, m.tendon);
            let side = pulled_along(rig, ex);
            // Thin tendons need smaller cells than bellies.
            let (h, error) = if matches!(key, "sartorius" | "gracilis" | "semitendinosus" | "semimembranosus" | "vastus-lateralis") { (0.75, 0.07) } else { (1.1, 0.09) };
            out.push(Recipe::new(m.key, "muscle", m.solid, move |q| match key { "vastus-lateralis" => side(q), "popliteus" | "semimembranosus" | "gastrocnemius-medial" | "gastrocnemius-lateral" => calf(&r, q), "vastus-medialis" => r.vastus(q), "rectus-femoris" => r.extensor(q), _ => r.soft(q) })
                .fine(h, error).bends(8.).from("SPL Knee Atlas; Z-Anatomy").along(move |q| along(q)).worn(move |q| {
                    // The three tendons of the inner hamstring group are white from the joint line down to the shin.
                    let thin = if matches!(key, "sartorius" | "gracilis" | "semitendinosus") { 1. - smooth((q.y + 8.) / 42.) } else { 0. };
                    white(q).max(thin)
                }));
        }

        // ---- vessels and nerves
        for (k, m) in [("popliteal-artery", "artery"), ("popliteal-vein", "vein"), ("tibial-nerve", "nerve"), ("peroneal-nerve", "nerve"), ("small-saphenous-vein", "vein"), ("sural-nerve", "nerve")] {
            let band = t.bands[k].clone();
            let (a, r) = (band.clone(), rig.clone());
            let s = Solid::new(band.bounds().grow(1.), move |q| band.at(q).0);
            let deep = matches!(k, "popliteal-artery" | "popliteal-vein" | "tibial-nerve");
            out.push(Recipe::new(k, m, s, move |q| if deep { behind_joint(q) } else { r.soft(q) }).along(move |q| a.at(q).2).fine(0.55, 0.03).bends(5.).from(SPL));
        }
        let r = rig.clone();
        out.push(Recipe::new("saphenous-vein", "vein", t.solids["saphenous-vein"].clone(), move |q| r.soft(q)).fine(0.5, 0.04).bends(5.).from(SPL));

        // ---- fat pad, capsule, fat and skin, each divided where it is opened
        // The foot of the iliotibial tract lies in its surface.
        let pad = &{ let (s, b) = (t.solids["fat-pad"].clone(), t.bands["iliotibial-tract"].clone()); let tract = Solid::new(b.bounds().grow(4.), move |q| b.at(q).0).baked(0.6); Solid::new(s.b, move |q| smax(s.at(q), 0.3 - tract.at(q), 0.5)) };
        let r = rig.clone();
        out.push(Recipe::new("fat-pad-lateral", "fat", split(pad, false, 0.2), move |q| r.extensor(q)).fine(0.8, 0.06).bends(5.).from(SPL));
        let r = rig.clone();
        out.push(Recipe::new("fat-pad-medial", "fat", split(pad, true, 0.2), move |q| r.capsule_medial(q)).fine(0.8, 0.06).bends(5.).from(SPL));
        // The iliotibial tract is a part of this layer: the sheet ends at its borders.
        let tract = { let b = t.bands["iliotibial-tract"].clone(); Solid::new(b.bounds().grow(4.), move |q| b.at(q).0).baked(0.6) };
        // The layer under the fat. In front it also has to pass over the implant, with room for the
        // few mm by which the metal moves against it.
        let deep = {
            let (d, metal) = (t.deep.clone(), self.outside_metal());
            let raised = Solid::new(t.deep.b, move |q| {
                let base = d.at(q);
                if q.y.abs() > 60. || q.z < -44. { return base; }
                // It lets go of the metal towards the back.
                // On the outer side the skin is tighter.
                let room = OVER_METAL - 1.4 * smooth((-18. - q.x) / 12.) - 24. * (1. - smooth((q.z + 44.) / 10.));
                smin(base, metal.at(q) - room, 5.)
            });
            // Many layers build on this one, so it is sampled once.
            let b = raised.b;
            let f = Field::from_fn(Bounds::new(v3(b.min.x, -64., -47.), v3(b.max.x, 64., b.max.z)), 0.8, |q| raised.at(q));
            let d = t.deep.clone();
            Solid::new(b, move |q| if q.y.abs() > 62. || q.z < -45. { d.at(q) } else { f.at(q) })
        };
        let fascia = {
            let (d, e, i) = (deep.clone(), ex.clone(), tract.clone());
            Solid::new(t.deep.b, move |q| {
                let s = d.at(q);
                smax(smax(smax(s, -s - 1.5, 0.1), 1.2 - e.at(q), 0.5), 0.1 - i.at(q), 0.4)
            })
        };
        out.push(Recipe::new("posterior-capsule", "capsule", { let (c, d) = (t.capsule_back.clone(), t.deep.clone()); Solid::new(c.b, move |q| smax(c.at(q), d.at(q) + 1.6, 0.6)) }, behind_joint).fine(0.7, 0.06).bends(4.).from(SPL));
        out.push(Recipe::new("capsule-lateral", "capsule", split(&fascia, false, 0.05), { let r = rig.clone(); move |q| r.capsule_lateral(q) }).like(&fascia).fine(1.05, 0.16).bends(9.).from(SPL));
        let r = rig.clone();
        out.push(Recipe::new("capsule-medial", "capsule", split(&fascia, true, 0.05), move |q| r.capsule_medial(q)).like(&fascia).fine(1.05, 0.16).bends(9.).from(SPL));
        // The retinacula beside the patella: the part of that layer that stays in view when the rest has
        // been faded out. Their borders lie under the vasti, the collateral ligaments and at the shin.
        let band = {
            let (d, e, i) = (deep.clone(), ex.clone(), tract.clone());
            Solid::new(t.deep.b, move |q| {
                let s = d.at(q) + 0.5;
                // On the outer side it ends at the upper pole: higher up it would lie across the opened joint.
                let top = if q.x < arthrotomy_x(q.y) { q.y - 38. } else { q.y - 48. };
                let near = top.max(-46. - q.y).max(-6. - q.z);
                // It is grown onto the extensor and the iliotibial tract, without a gap.
                smax(smax(smax(smax(s, -s - 1.3, 0.1), -0.3 - e.at(q), 0.3), -0.2 - i.at(q), 0.3), near, 1.)
            })
        };
        for (k, medial) in [("retinaculum-medial", true), ("retinaculum-lateral", false)] {
            let r = rig.clone();
            let slant = if medial { v3(-0.75, 0.6, 0.2) } else { v3(0.75, 0.6, 0.2) };
            out.push(Recipe::new(k, "ligament", split(&band, medial, 0.05), { let side = side.clone(); move |q| if medial { r.capsule_medial(q) } else { side(q) } }).like(&band)
                .fine(0.7, 0.06).bends(5.).along(move |_| slant).from(SPL));
        }
        let part = |s: Solid, medial: bool| Solid::new(s.b, move |q| {
            let d = q.x - incision_x(q.y);
            // Outside the cut the halves overlap a little, so that no crack shows.
            let g = if q.y > INCISION[0] && q.y < INCISION[1] && q.z > 0. { 0.04 } else { -0.2 };
            smax(s.at(q), if medial { g - d } else { d + g }, if g > 0. { 0.3 } else { 0.02 })
        });
        const SKIN: f32 = 2.2;
        let whole = self.whole_skin(body);
        let fat = { let (b, s, d) = (t.skin.b, whole.clone(), deep.clone()); Solid::new(b, move |q| {
            let outer = s.at(q) + SKIN + 2.5 * smooth((q.y.abs() - 104.) / 20.);
            // At least 2.4 mm everywhere, also over the kneecap, or it would have holes.
            smax(outer, (0.15 - d.at(q)).min(-outer - 2.4), 0.2)
        }) };
        let hide = { let s = whole.clone(); Solid::new(s.b, move |q| { let d = s.at(q); smax(d, -d - SKIN, 0.1) }) };
        for (n, m, s, h) in [("fat", "fat", &fat, 1.), ("skin", "skin", &hide, 1.2)] {
            for (side, medial) in [("medial", true), ("lateral", false)] {
                let r = rig.clone();
                // Every depth goes with the skin above it. Otherwise the deep fat, which lies nearer to the
                // cut, would swing further than the skin and come out through it.
                let above = whole.clone();
                let foot = move |q: V3| q - above.grad(q, 1.).unit_or(V3::Z) * above.at(q);
                out.push(Recipe::new(&format!("{n}-{side}"), m, part(s.clone(), medial), move |q| r.cover(foot(q), medial)).like(s)
                    // Fat hides its own small bumps; skin does not.
                    .fine(h, if n == "fat" { 0.11 } else { 0.06 }).bends(7.).from(SPL));
            }
        }

        // ---- closure
        let on_skin = |y: f32, dx: f32, lift: f32| {
            let q = t.skin.hit(v3(incision_x(y) + dx, y, 74.), -V3::Z, 90.).expect("skin in front");
            q + V3::Z * lift
        };
        let line = |lift: f32, r: f32| Solid::wire((0..=36).map(|i| on_skin(INCISION[0] + (INCISION[1] - INCISION[0]) * i as f32 / 36., 0., lift)).collect(), r);
        let tie = |r: &Arc<Rig>| { let r = r.clone(); move |q: V3| r.cover(q, true) };
        out.push(Recipe::new("wound-line", "muscle", line(-0.35, 0.75), tie(rig)).fine(0.4, 0.03).bends(5.));
        let r2 = rig.clone();
        out.push(Recipe::new("scar", "scar", line(-0.75, 1.15), move |q| r2.cover(q, true)).fine(0.45, 0.03).bends(5.));
        let r2 = rig.clone();
        out.push(Recipe::new("ink", "ink", line(-0.3, 0.55), move |q| r2.cover(q, true)).fine(0.35, 0.03).bends(5.));
        // A single stitch across a line: two limbs that dive into the tissue, a knot beside it.
        let stitch = |at: V3, across: V3, up: V3, half: f32, r: f32| {
            let along = up.cross(across).unit();
            let loop_ = Solid::wire(vec![at - across * half - up * 2.2, at - across * half * 0.96 + up * 0.2, at + up * 0.55, at + across * half * 0.96 + up * 0.2, at + across * half - up * 2.2], r);
            let k = at + across * (half * 0.55) + up * 0.7;
            loop_.or(Solid::ball(k, r * 2.1)).or(Solid::wire(vec![k, k + across * 1.6 + along * 2.4 + up * 0.8], r * 0.8)).or(Solid::wire(vec![k, k + across * 2.4 - along * 1.6 + up * 0.7], r * 0.8))
        };
        for (i, ([at, across, up], [skin_at, skin_across, _])) in self.stitches(true).into_iter().zip(self.stitches(false)).enumerate() {
            let r = rig.clone();
            out.push(Recipe::new(&format!("deep-stitch-{i:02}"), "suture-pale", stitch(at, across, up, 4., 0.36), move |q| r.extensor(q)).fine(0.24, 0.02));
            let r = rig.clone();
            out.push(Recipe::new(&format!("stitch-{i:02}"), "suture", stitch(skin_at, skin_across, V3::Z, 4.6, 0.3), move |q| r.cover(q, true)).fine(0.22, 0.02));
        }

        // ---- implants
        let brushed = f.x;
        out.push(Recipe::new("implant-femoral", "cobalt-chrome", im.femoral.clone(), |_| rigid("femoral-component")).fine(0.42, 0.012).along(move |_| brushed));
        out.push(Recipe::new("implant-tray", "titanium", im.tray.clone(), |_| rigid("tibial-tray")).fine(0.4, 0.012).along(move |_| brushed));
        out.push(Recipe::new("implant-insert", "polyethylene", im.insert.clone(), |_| rigid("insert")).fine(0.45, 0.015));
        out.push(Recipe::new("implant-button", "polyethylene", im.button.clone(), |_| rigid("button")).fine(0.4, 0.012));
        // Trials fill the cement gap, so they sit on bone.
        out.push(Recipe::new("trial-femoral", "instrument-steel", im.femoral.clone().or(im.cement_femur.clone()), |_| rigid("femoral-component")).fine(0.45, 0.02).along(move |_| brushed));
        // The trial tray lies flat on the bone; the hole for the keel is punched after it has been tried.
        let (flat, tf) = (im.tray.clone().or(im.cement_tibia.clone()), p.tibia);
        let flat = Solid::new(flat.b, move |q| flat.at(q).max(-tf.local(q).y));
        out.push(Recipe::new("trial-tray", "instrument-steel", flat, |_| rigid("tibial-tray")).fine(0.45, 0.02).along(move |_| brushed));
        {
            // The punch has the shape of the hole it makes.
            let keel = im.keel_hole.clone();
            let at = self.keel();
            let hold = tf.place(Solid::rod(v3(at.x, 1., at.z), v3(at.x, 7., at.z), 17., 1.5).join(Solid::rod(v3(at.x, 5., at.z), v3(at.x, 104., at.z), 6.5, 1.5), 4.).or(Solid::rod(v3(at.x, 98., at.z), v3(at.x, 112., at.z), 14., 3.)));
            out.push(Recipe::new("keel-punch", "instrument-steel", Solid::new(keel.b, move |q| keel.at(q) + 0.15).or(hold), |_| rigid("punch")).fine(0.6, 0.03).along(move |_| brushed));
        }
        out.push(Recipe::new("trial-insert", "trial-plastic", im.insert.clone(), |_| rigid("insert")).fine(0.5, 0.02));
        out.push(Recipe::new("trial-button", "trial-plastic", im.button.clone().or(im.cement_patella.clone()), |_| rigid("button")).fine(0.45, 0.02));
        out.push(Recipe::new("cement-femur", "cement", im.cement_femur.clone(), |_| rigid("femur")).fine(0.45, 0.03));
        out.push(Recipe::new("cement-tibia", "cement", im.cement_tibia.clone(), |_| rigid("tibia")).fine(0.45, 0.03));
        out.push(Recipe::new("cement-patella", "cement", im.cement_patella.clone(), |_| rigid("patella")).fine(0.45, 0.03));

        // ---- instruments
        let s = &self.tools.solids;
        let steel: [(&'static str, &'static str, &'static str, V3); 23] = [
            ("guide-distal", "instrument-steel", "guide", f.x),
            ("pins-distal", "saw-blade", "guide", f.z),
            ("guide-four", "instrument-steel", "guide", f.x),
            ("pins-four", "saw-blade", "guide", f.y),
            ("guide-tibia", "instrument-steel", "guide", p.tibia.x),
            ("pins-tibia", "saw-blade", "guide", p.tibia.z),
            ("guide-patella", "instrument-steel", "guide", p.patella.y),
            ("bowl", "instrument-steel", "bowl", V3::X),
            ("mallet", "instrument-steel", "mallet", V3::X),
            ("mallet-grip", "instrument-black", "mallet", V3::X),
            ("needle-holder", "instrument-steel", "hand", V3::Y),
            ("needle", "instrument-steel", "hand", V3::Z),
            ("cement-gun-nozzle", "polyethylene", "hand", V3::Y),
            ("cement-gun", "instrument-black", "hand", V3::Y),
            ("knife", "instrument-steel", "tool", V3::Y),
            ("knife-blade", "saw-blade", "tool", V3::Y),
            ("retractor-medial", "instrument-steel", "retractor-medial", V3::X),
            ("retractor-lateral", "instrument-steel", "retractor-lateral", V3::X),
            ("retractor-posterior", "instrument-steel", "retractor-posterior", V3::Y),
            ("tensioner-lower", "instrument-steel", "guide", p.tibia.z),
            ("tensioner-upper", "instrument-steel", "tool", p.tibia.z),
            ("tensioner-grip", "instrument-black", "guide", p.tibia.z),
            ("probe", "instrument-steel", "tool", V3::Y),
        ];
        for (k, m, j, g) in steel {
            out.push(Recipe::new(k, m, s[k].clone(), move |_| rigid(j)).fine(match k { "knife-blade" | "needle" => 0.22, "needle-holder" => 0.36, _ => 0.5 }, 0.02).along(move |_| g));
        }
        for (k, dir) in [("distal", -f.z), ("four", f.y), ("tibia", -p.tibia.z), ("patella", -p.patella.x)] {
            let blade: String = format!("saw-{k}-blade");
            out.push(Recipe::new(&blade, "saw-blade", s[blade.as_str()].clone(), |_| rigid("saw")).fine(0.42, 0.02).along(move |_| dir));
            let hand: String = format!("saw-{k}");
            out.push(Recipe::new(&hand, "instrument-black", s[hand.as_str()].clone(), |_| rigid("saw")).fine(1.1, 0.05).along(move |_| dir));
        }
        out.push(Recipe::new("probe-balls", "tracker-ball", s["probe-balls"].clone(), |_| rigid("tool")).fine(0.7, 0.03));
        out.push(Recipe::new("impactor", "instrument-black", s["impactor"].clone(), |_| rigid("tool")).fine(0.9, 0.04));
        for (k, j) in [("tracker-femur", "femur"), ("tracker-tibia", "tracker-tibia")] {
            out.push(Recipe::new(k, "instrument-steel", s[k].clone(), move |_| rigid(j)).fine(0.5, 0.025));
            let balls = format!("{k}-balls");
            out.push(Recipe::new(&balls, "tracker-ball", s[balls.as_str()].clone(), move |_| rigid(j)).fine(0.7, 0.03));
        }

        // ---- the whole leg for planning, preparation and recovery
        // The rest of each long bone, from where the detailed end stops.
        for (k, i, j) in [("far-femur", 0, "femur"), ("far-tibia", 1, "tibia"), ("far-fibula", 2, "tibia")] {
            let whole = b.long[i].clone();
            let mut area = whole.b;
            if i == 0 { area.min.y = 125. } else { area.max.y = -125. }
            let part = Solid::new(area, move |q| whole.at(q).max(if i == 0 { 127.4 - q.y } else { q.y + 127.4 }));
            out.push(Recipe::new(k, "cortical-bone", part, move |_| rigid(j)).fine(1.6, 0.1).bends(8.).from("Z-Anatomy"));
        }
        let skin = self.long_skin(body);
        let r = rig.clone();
        out.push(Recipe::new("long-skin", "skin", skin.clone(), move |q| r.cover(q, true)).fine(2.4, 0.12).bends(12.).from(BODY));
        let cuff = {
            let s = skin.clone();
            Solid::new(Bounds::new(v3(-140., 205., -140.), v3(130., 290., 140.)), move |q| {
                let y = (q.y - 247.).abs() - 36.;
                let d = s.at(q);
                let bulge = 9. * (1. - (y + 36.).powi(2) / 1700.).max(0.).sqrt();
                smax(smax(d - 3. - bulge, -d + 0.2, 0.5), y, 3.)
            })
        };
        out.push(Recipe::new("tourniquet", "tourniquet", cuff, |_| rigid("femur")).fine(1.6, 0.08));

        // ---- guide lines
        let rod = |a: V3, c: V3, r: f32| Solid::rod(a, c, r, 0.2);
        out.push(Recipe::new("axis-femur", "overlay-blue", rod(p.knee, p.hip, 1.6), |_| rigid("femur")).fine(1., 0.05));
        out.push(Recipe::new("axis-tibia", "overlay-blue", rod(p.ankle, p.tibia.world(v3(0., 14., 0.)), 1.6), |_| rigid("tibia")).fine(1., 0.05));
        out.push(Recipe::new("centres-femur", "overlay-green", Solid::ball(p.hip, 6.).or(Solid::ball(p.knee, 5.)), |_| rigid("femur")).fine(1., 0.05));
        out.push(Recipe::new("centres-tibia", "overlay-green", Solid::ball(p.ankle, 6.), |_| rigid("tibia")).fine(1., 0.05));
        let frame_of = |fr: super::plan::Frame, w: f32, d: f32, z: f32| {
            // An open rectangle that marks a cut plane.
            Solid::new(Bounds::new(v3(-w - 1., -1., -d - 1.), v3(w + 1., 1., d + 1.)), move |q| {
                let r = (q.x.abs() - w).max(q.z.abs() - d).abs();
                r.hypot(q.y) - 0.7
            }).moved(v3(0., 0., z)).placed(fr.rigid())
        };
        out.push(Recipe::new("plane-femur", "overlay-amber", frame_of(p.femur, 46., 40., 0.), |_| rigid("femur")).fine(0.6, 0.04));
        out.push(Recipe::new("plane-tibia", "overlay-amber", frame_of(p.tibia, 46., 38., 0.), |_| rigid("tibia")).fine(0.6, 0.04));
        for r in &mut out {
            if r.whole.is_some() {
                r.longest = SAWN_EDGE;
            }
        }
        // Deep tissue stays under the skin.
        const UNDER: [&str; 9] = ["extensor", "extensor-cuff", "mcl", "lcl", "iliotibial-tract", "biceps-tendon", "adductor-tendon", "fat-pad-lateral", "fat-pad-medial"];
        for r in &mut out {
            if r.material == "muscle" && r.key != "wound-line" || matches!(r.material, "artery" | "vein" | "nerve") || UNDER.contains(&r.key.as_str()) || r.key.starts_with("capsule") || r.key.starts_with("retinaculum") {
                let (f, s) = (r.solid.f.clone(), whole.clone());
                // The tendon and its muscle glide under the skin and need a little more room.
                let room = if r.key.starts_with("extensor") || r.key == "rectus-femoris" || r.key == "iliotibial-tract" { 4.6 } else { 2.7 };
                r.solid = Solid::new(r.solid.b, move |q| smax(f(q), s.at(q) + room, 0.6));
            }
        }
        let _ = (y_axis, Station { at: V3::ZERO, side: V3::X, wide: 1., thin: 1. }, Band { s: vec![] });
        out
    }

    /// Fraying of worn medial cartilage, for the shader.
    fn fray(&self, femur: bool) -> impl Fn(V3) -> f32 + Sync + 'static + use<> {
        let (c, h) = if femur { (v3(24., -19., 3.), v3(12., 14., 17.)) } else { (v3(20., -20., -6.), v3(11., 12., 13.)) };
        let w = super::tissue::medial_wear(c, h * 1.35, 0.7);
        move |p| w(p)
    }
}
