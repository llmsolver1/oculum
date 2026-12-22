//! How the knee moves: joints, their poses, and the weights that tie tissue to them.
use super::bones::Bones;
use super::implants::Implants;
use super::plan::{Plan, size::*};
use super::tissue::Tissue;
use crate::cache;
use crate::field::{Bounds, Field};
use crate::solid::Solid;
use oculum_scene::format::Joint;
use oculum_scene::math::{Quat, Rigid, V3, smooth, v3};

/// Order matters: a parent comes before its children.
pub const JOINTS: &[(&str, Option<&str>)] = &[
    ("femur", None),
    ("tibia", None),
    ("patella", None),
    ("flap-medial", None),
    ("flap-lateral", None),
    ("sleeve-medial", None),
    ("distal-slab", Some("femur")),
    ("anterior-piece", Some("femur")),
    ("posterior-piece", Some("femur")),
    ("chamfer-front", Some("femur")),
    ("chamfer-back", Some("femur")),
    ("box-piece", Some("femur")),
    ("tibial-slab", Some("tibia")),
    ("patella-slab", Some("patella")),
    ("femoral-component", Some("femur")),
    ("tibial-tray", Some("tibia")),
    ("insert", Some("tibia")),
    ("button", Some("patella")),
    ("guide", None),
    ("saw", None),
    ("tool", None),
    ("retractor-medial", None),
    ("retractor-lateral", None),
    ("retractor-posterior", None),
    ("tracker-tibia", Some("tibia")),
    ("bowl", None),
    ("mallet", None),
    ("hand", None),
];
pub fn joint(name: &str) -> u8 {
    JOINTS.iter().position(|j| j.0 == name).unwrap_or_else(|| panic!("joint {name}")) as u8
}
pub fn joints() -> Vec<Joint> {
    JOINTS.iter().map(|(k, p)| Joint { key: (*k).into(), parent: p.map(joint), pivot: V3::ZERO, ..Default::default() }).collect()
}

/// Joints and weights of one vertex.
pub type Tie = ([u8; 4], [f32; 4]);
pub fn rigid(name: &str) -> Tie {
    ([joint(name), 0, 0, 0], [1., 0., 0., 0.])
}

/// The skin incision: height range, and its X at a height.
pub const INCISION: [f32; 2] = [-52., 88.];
pub fn incision_x(y: f32) -> f32 {
    -7. - 3. * smooth((y - 40.) / 50.) - 2. * smooth((-10. - y) / 40.)
}
/// Medial parapatellar arthrotomy: through the inner third of the quadriceps tendon, around the
/// patella leaving a cuff, then along the inner edge of the patellar tendon.
pub fn arthrotomy_x(y: f32) -> f32 {
    const P: [[f32; 2]; 11] = [[-50., -8.], [-30., -6.], [-10., -4.], [0., 1.], [8., 8.], [17., 13.], [26., 14.], [36., 11.], [45., 3.], [58., -4.], [100., -7.]];
    let i = P.iter().position(|p| p[0] > y).unwrap_or(P.len()).clamp(1, P.len() - 1);
    let (a, b) = (P[i - 1], P[i]);
    a[1] + (b[1] - a[1]) * smooth(((y - a[0]) / (b[0] - a[0])).clamp(0., 1.))
}
pub const ARTHROTOMY: [f32; 2] = [-46., 88.];

pub struct Rig {
    /// Share of the leg in the movement of soft tissue.
    leg: Field,
    /// Middle of the flexion axis and its direction towards medial.
    pub axis: [V3; 2],
    align: Rigid,
    lateral_contact: V3,
    femur_native: Solid,
    femur_metal: Solid,
    tibia_points: Vec<V3>,
    patella_points: Vec<V3>,
    insert_points: Vec<V3>,
    button_points: Vec<V3>,
    patella_centre: V3,
    gap: f32,
    contact_z: [f32; 2],
    plan: [super::plan::Frame; 3],
    /// Centre of the posterior curve of the component, in the femoral frame.
    metal_centre: V3,
}

impl Rig {
    pub fn build(b: &Bones, t: &Tissue, p: &Plan, i: &Implants) -> Rig {
        let (f, ti, fi) = (b.femur.clone(), b.tibia.clone(), b.fibula.clone());
        let leg = cache::field("leg-share-4", || {
            let area = Bounds::new(v3(-78., -128., -76.), v3(82., 128., 76.));
            Field::from_fn(area, 2.5, |p| {
                let df = f.at(p).max(0.6).powi(2);
                let dt = ti.at(p).min(fi.at(p)).max(0.6).powi(2);
                let w = df / (df + dt);
                // Far from the joint only one bone counts.
                let w = w * (1. - smooth((p.y - 14.) / 26.));
                w.max(smooth((-26. - p.y) / 22.))
            }).blur(5.)
        });
        let native = Solid::all([b.femur.clone(), t.cartilage["femur"].solid.clone()]).within(Bounds::new(v3(-60., -40., -60.), v3(60., 60., 60.))).baked(0.9);
        let tibia_points = ["tibia-medial", "tibia-lateral"].iter().flat_map(|k| t.cartilage[k].solid.dual(1.6).v)
            .chain(b.tibia.clone().within(Bounds::new(v3(-60., -34., -60.), v3(60., 0., 60.))).dual(2.2).v).collect();
        let patella_points: Vec<V3> = t.cartilage["patella"].solid.dual(1.6).v.into_iter().chain(b.patella.dual(2.2).v).collect();
        let patella_centre = patella_points.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / patella_points.len() as f32);
        let mid = (p.flexion[0] + p.flexion[1]) * 0.5;
        let along = (p.flexion[0] - p.flexion[1]).unit();
        // Brings the scanned leg (slightly bent) in line with the thigh.
        let turn = p.tibia.y.cross(p.femur.y);
        let align = Rigid::about(mid, Quat::axis_deg(turn, turn.len().clamp(-1., 1.).asin().to_degrees()), V3::ZERO);
        Rig {
            leg,
            axis: [mid, along],
            align,
            lateral_contact: p.femur.world(v3(-23., -9., 0.)),
            femur_native: native,
            femur_metal: i.femoral.clone(),
            tibia_points,
            patella_points,
            insert_points: i.insert.dual(1.3).v,
            button_points: i.button.dual(1.4).v,
            patella_centre,
            gap: i.gap,
            contact_z: i.contact_z,
            plan: [p.femur, p.tibia, p.patella],
            metal_centre: v3(0., ROUND - FEMORAL_METAL - CEMENT, p.posterior - FEMORAL_METAL - CEMENT + ROUND),
        }
    }
    /// Moves `pose` along `away` until the closest of `points` is `clearance` from `other`.
    fn settle(pose: Rigid, points: &[V3], other: &Solid, away: V3, clearance: f32) -> Rigid {
        let mut r = pose;
        for _ in 0..14 {
            let near = points.iter().map(|&p| other.at(r.apply(p))).fold(f32::MAX, f32::min);
            let step = clearance - near;
            if step.abs() < 0.03 {
                break;
            }
            r.p = r.p + away * step.clamp(-6., 6.);
        }
        r
    }
    fn bend(&self, degrees: f32) -> Rigid {
        Rigid::about(self.axis[0], Quat::axis_deg(self.axis[1], degrees), V3::ZERO)
    }
    /// The unoperated leg: `flex` and `varus` in degrees, cartilage in contact.
    pub fn leg_native(&self, flex: f32, varus: f32) -> Rigid {
        let v = Rigid::about(self.lateral_contact, Quat::axis_deg(self.plan[0].z, varus), V3::ZERO);
        let pose = self.bend(flex).then_inner(v).then_inner(self.align);
        let down = -pose.q.rotate(self.plan[1].y);
        Rig::settle(pose, &self.tibia_points, &self.femur_native, down, 0.1)
    }
    /// The leg with cut bones held `gap` apart and parallel, as with a spacer or the implant.
    pub fn leg_spaced(&self, flex: f32, gap: f32) -> Rigid {
        let (f, t) = (self.plan[0], self.plan[1]);
        // In flexion the dish lies under the centre of the posterior curve.
        let u = smooth(flex / 70.);
        let z = (self.contact_z[0] + (self.metal_centre.z - self.contact_z[0]) * u) - self.contact_z[1];
        let seat = Rigid { p: f.world(v3(0., -gap, z)), ..f.rigid() }.then_inner(t.rigid().inverse());
        Rigid::about(f.world(self.metal_centre), Quat::axis_deg(f.x, flex), V3::ZERO).then_inner(seat)
    }
    /// The replaced knee. From about 55° the cam meets the back of the post and the femur rolls
    /// back on the tibia.
    pub fn leg_implanted(&self, flex: f32) -> Rigid {
        let back = 5.6 * smooth((flex - 45.) / 45.);
        let pose = self.leg_spaced(flex, self.gap).then_inner(Rigid { p: self.plan[1].z * back, ..Rigid::ID });
        let down = -pose.q.rotate(self.plan[1].y);
        Rig::settle(pose, &self.insert_points, &self.femur_metal, down, 0.05)
    }
    /// The patella in its groove. `resurfaced` uses the metal femur.
    pub fn patella_tracking(&self, flex: f32, resurfaced: bool) -> Rigid {
        if flex < 1. && !resurfaced {
            return Rigid::ID;
        }
        let pose = self.bend(flex * 0.74);
        let c = pose.apply(self.patella_centre);
        let (m, a) = (self.axis[0], self.axis[1]);
        let from = c - m;
        let away = (from - a * from.dot(a)).unit();
        let (points, other) = if resurfaced { (&self.button_points, &self.femur_metal) } else { (&self.patella_points, &self.femur_native) };
        Rig::settle(pose, points, other, away, 0.15)
    }
    /// Turned over beside the lateral condyle, joint surface facing the surgeon.
    pub fn patella_everted(&self, flex: f32, turn: f32) -> Rigid {
        let n = self.patella_tracking(flex, false);
        let c = n.apply(self.patella_centre);
        let long = n.q.rotate(self.plan[2].y);
        let flip = Rigid::about(c, Quat::axis_deg(long, -turn), V3::ZERO);
        let (out, front) = (-self.axis[1], self.plan[0].z);
        // In a bent knee it lies beside the condyle; in a straight one, in front of it.
        let side = smooth((flex - 20.) / 45.);
        let mut r = flip.then_inner(n);
        r.p = r.p + out * (10. + 24. * side) + front * 2.;
        Rig::settle(r, &self.patella_points, &self.femur_native, (out * (0.12 + side) + front * (1.2 - side)).unit(), 4.)
    }
    /// Follows the front of the bent knee: half way between thigh and leg, and gliding with the
    /// patella where it lies under the skin.
    pub fn front(&self, flex: f32, metal: bool) -> Rigid {
        let (a, b) = (self.bend(flex * 0.5), self.patella_tracking(flex, metal));
        let k = 1. - 0.2 * smooth((flex - 30.) / 40.);
        let q = a.q.slerp(b.q, k);
        let c = self.patella_centre;
        Rigid { q, p: a.apply(c).lerp(b.apply(c), k) - q.rotate(c) }
    }
    /// A wound edge swung open by `open` degrees around its outer hinge.
    pub fn flap(&self, flex: f32, medial: bool, open: f32, metal: bool) -> Rigid {
        let s = if medial { 1. } else { -1. };
        let hinge = v3(-8. + s * 47., 14., if medial { 30. } else { 26. });
        // The outer edge folds right over, to make room for the everted patella.
        let (open, k) = (open * if medial { 1. } else { 1.55 }, open / 60.);
        let swing = Rigid::about(hinge, Quat::axis_deg(V3::Y, s * open), v3(s * (if medial { 13. } else { 24. }) * k, 0., -(if medial { 7. } else { 15. }) * k));
        self.front(flex, metal).then_inner(swing)
    }
    pub fn sleeve(&self, flex: f32, open: f32, metal: bool) -> Rigid {
        let k = open / 40.;
        let swing = Rigid::about(v3(46., 14., 10.), Quat::axis_deg(V3::Y, open), v3(7. * k, 0., -13. * k));
        self.front(flex, metal).then_inner(swing)
    }

    // ---- weights
    pub fn leg_share(&self, p: V3) -> f32 {
        self.leg.value(p).clamp(0., 1.)
    }
    /// Deep tissue that only bends with the knee.
    pub fn soft(&self, p: V3) -> Tie {
        let w = self.leg_share(p);
        ([joint("femur"), joint("tibia"), 0, 0], [1. - w, w, 0., 0.])
    }
    /// Skin and fat: bend with the knee and open at the incision.
    pub fn cover(&self, p: V3, medial: bool) -> Tie {
        let w = self.leg_share(p);
        let d = p.x - incision_x(p.y);
        let along = smooth((p.y - INCISION[0] + 6.) / 34.) * (1. - smooth((p.y - INCISION[1] + 34.) / 38.));
        let front = smooth((p.z + 6.) / 26.);
        let l = along * front * (1. - smooth((d.abs() - 12.) / 42.));
        let flap = joint(if medial { "flap-medial" } else { "flap-lateral" });
        ([joint("femur"), joint("tibia"), flap, 0], [(1. - w) * (1. - l), w * (1. - l), l, 0.])
    }
    /// How firmly the extensor mechanism ties a point to the patella.
    fn patella_share(p: V3) -> f32 {
        if p.y > 42. {
            1. - smooth((p.y - 42.) / 54.)
        } else if p.y < 6. {
            1. - ((6. - p.y) / 50.).clamp(0., 1.)
        } else {
            1.
        }
    }
    pub fn extensor(&self, p: V3) -> Tie {
        let k = Rig::patella_share(p);
        let w = self.leg_share(p).max(smooth((4. - p.y) / 20.));
        ([joint("femur"), joint("tibia"), joint("patella"), 0], [(1. - w) * (1. - k), w * (1. - k), k, 0.])
    }
    /// Capsule and retinaculum outside the arthrotomy: go with the patella near it.
    pub fn capsule_lateral(&self, p: V3) -> Tie {
        let w = self.leg_share(p);
        let d = (arthrotomy_x(p.y) - 24. - p.x).max(0.);
        let k = Rig::patella_share(p) * (1. - smooth(d / 30.)) * smooth((p.z + 2.) / 20.);
        ([joint("femur"), joint("tibia"), joint("patella"), 0], [(1. - w) * (1. - k), w * (1. - k), k, 0.])
    }
    /// The medial sleeve: capsule, retinaculum and the edge of vastus medialis.
    pub fn capsule_medial(&self, p: V3) -> Tie {
        let w = self.leg_share(p);
        let d = (p.x - arthrotomy_x(p.y)).max(0.);
        let along = smooth((p.y - ARTHROTOMY[0] + 4.) / 30.) * (1. - smooth((p.y - ARTHROTOMY[1] + 34.) / 38.));
        let l = along * (1. - smooth((d - 3.) / 38.)) * smooth((p.z + 4.) / 22.);
        ([joint("femur"), joint("tibia"), joint("sleeve-medial"), 0], [(1. - w) * (1. - l), w * (1. - l), l, 0.])
    }
    /// Vastus medialis gives way under the skin, about half as far as its edge.
    pub fn vastus(&self, p: V3) -> Tie {
        let (j, w) = self.capsule_medial(p);
        let l = w[2] * 0.5;
        let k = (1. - l) / (1. - w[2]).max(1e-3);
        if w[2] > 0.98 {
            let s = self.leg_share(p);
            return (j, [(1. - s) * (1. - l), s * (1. - l), l, 0.]);
        }
        (j, [w[0] * k, w[1] * k, l, 0.])
    }
    /// A ligament from the leg (`t` = 0) to the thigh (`t` = 1).
    pub fn ligament(t: f32, from: f32, to: f32) -> Tie {
        let w = 1. - smooth((t - from) / (to - from));
        ([joint("femur"), joint("tibia"), 0, 0], [1. - w, w, 0., 0.])
    }
}
