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
    // Tendons and ligaments follow from the poses of the leg and the patella, see `Rig::follow`.
    ("quad", None),
    ("quad-twist", None),
    ("tendon-twist", None),
    ("mcl", None),
    ("lcl", None),
    ("punch", None),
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
    /// Axis of the cam bar in the femoral frame.
    cam: [f32; 2],
    /// How far the femur has rolled back, and what keeps the dishes in contact, every 5°.
    rolled: Vec<[f32; 2]>,
    /// Patellar tendon: where it holds on the tibia and on the lower pole. Quadriceps tendon: at the
    /// upper pole.
    pub tubercle: V3,
    pub pole: V3,
    upper: V3,
    /// Collateral ligaments, leg end first: medial, lateral.
    pub sides: [[V3; 2]; 2],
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
        let ends = |n: &str| { let s = &t.bands[n].s; [s[0].at, s[s.len() - 1].at] };
        // The tendon's course goes on over the front of the patella; its free part ends at the pole.
        let low = b.patella.b.min.y + 3.;
        let pole = t.bands["patellar-tendon"].s.iter().map(|s| s.at).min_by(|a, b| (a.y - low).abs().total_cmp(&(b.y - low).abs())).unwrap();
        let upper = t.bands["quadriceps-tendon"].s[0].at;
        let mut rig = Rig {
            cam: i.cam,
            rolled: vec![[0.; 2]; 25],
            tubercle: ends("patellar-tendon")[0],
            pole,
            upper,
            sides: [ends("mcl"), ends("lcl")],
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
        };
        rig.roll();
        rig
    }
    /// Finds how far the femur rolls back: not at all until the cam reaches the back of the post, then
    /// just as far as the cam needs. The condyles stay on their dishes all the way.
    fn roll(&mut self) {
        let t = self.plan[1];
        let dishes: Vec<V3> = self.insert_points.iter().copied().filter(|&q| t.local(q).x.abs() > 10.5).collect();
        let post: Vec<V3> = self.insert_points.iter().copied().filter(|&q| { let l = t.local(q); l.x.abs() < 9. && l.y > 12.5 }).collect();
        let mut least = 0f32;
        for i in 0..self.rolled.len() {
            let flex = i as f32 * 5.;
            let seated = |back: f32| -> (f32, f32) {
                let mut down = 0.;
                for _ in 0..12 {
                    let pose = self.implanted(flex, back, down);
                    let near = dishes.iter().map(|&q| self.femur_metal.at(pose.apply(q))).fold(f32::MAX, f32::min);
                    if (0.05 - near).abs() < 0.02 {
                        break;
                    }
                    down += (0.05 - near).clamp(-4., 4.);
                }
                let pose = self.implanted(flex, back, down);
                let f = self.plan[0];
                let cam = post.iter().map(|&q| { let l = f.local(pose.apply(q)); (l.y - self.cam[0]).hypot(l.z - self.cam[1]) - 4.5 }).fold(f32::MAX, f32::min);
                (down, cam)
            };
            let mut back = least;
            while back < 14. && seated(back).1 < 0.05 {
                back += 0.25;
            }
            least = back;
            self.rolled[i] = [back, seated(back).0];
        }
    }
    fn implanted(&self, flex: f32, back: f32, down: f32) -> Rigid {
        let pose = self.leg_spaced(flex, self.gap).then_inner(Rigid { p: self.plan[1].z * back, ..Rigid::ID });
        Rigid { p: pose.p - pose.q.rotate(self.plan[1].y) * down, ..pose }
    }
    /// Flexion at which the cam meets the post.
    pub fn cam_meets(&self) -> f32 {
        self.rolled.iter().position(|r| r[0] > 0.1).map_or(180., |i| i as f32 * 5.)
    }
    /// Joints that follow from the leg and the patella: tendons keep their length and turn over in two
    /// halves, collateral ligaments run straight between the places where they hold.
    pub fn follow(&self, leg: Rigid, patella: Rigid) -> [(&'static str, Rigid); 5] {
        let half = |a: Rigid, b: Rigid, at: V3| {
            let q = a.q.slerp(b.q, 0.5);
            Rigid { q, p: a.apply(at).lerp(b.apply(at), 0.5) - q.rotate(at) }
        };
        // Forwards it gives less: there it lies under the skin.
        let pull = patella.apply(self.upper) - self.upper;
        let front = self.plan[0].z;
        let quad = Rigid { p: pull - front * pull.dot(front).max(0.), ..Rigid::ID };
        let across = |[a, b]: [V3; 2]| {
            let (was, now) = (b - a, b - leg.apply(a));
            let axis = was.cross(now);
            let q = if axis.len() < 1e-4 { Quat::ID } else { Quat::axis_deg(axis.unit(), was.unit().dot(now.unit()).clamp(-1., 1.).acos().to_degrees()) };
            // In a bent knee it bows out around the rim of the plateau.
            let bend = 2. * leg.q.w.abs().min(1.).acos();
            let out = self.plan[0].x * if a.x > 0. || b.x > 0. { 1. } else { -1. };
            Rigid { q, p: (leg.apply(a) + b) * 0.5 - q.rotate((a + b) * 0.5) + out * (3.6 * smooth(bend / 1.7)) }
        };
        [("quad", quad), ("quad-twist", half(quad, patella, self.upper + V3::Y * 32.)), ("tendon-twist", half(leg, patella, self.tubercle.lerp(self.pole, 0.5))), ("mcl", across(self.sides[0])), ("lcl", across(self.sides[1]))]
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
    /// The replaced knee: the condyles roll on their dishes, and once the cam has met the back of the
    /// post, the femur rolls back.
    pub fn leg_implanted(&self, flex: f32) -> Rigid {
        let x = (flex / 5.).clamp(0., self.rolled.len() as f32 - 1.001);
        let (a, b, u) = (self.rolled[x as usize], self.rolled[x as usize + 1], x.fract());
        self.implanted(flex, a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u)
    }
    /// Distance of the metal to the two dishes of the insert (the greater one) and to its post.
    pub fn contact(&self, leg: &Rigid) -> (f32, f32) {
        let t = self.plan[1];
        let near = |which: &dyn Fn(V3) -> bool| self.insert_points.iter().filter(|&&q| which(t.local(q))).map(|&q| self.femur_metal.at(leg.apply(q))).fold(f32::MAX, f32::min);
        (near(&|q| q.x > 12.).max(near(&|q| q.x < -12.)), near(&|q| q.x.abs() < 9. && q.y > 12.5))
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
    /// Turned over beside the lateral condyle, joint surface facing the surgeon. Its tendon does not
    /// give, so it goes towards the tubercle of `leg` instead.
    pub fn patella_everted(&self, flex: f32, turn: f32, leg: &Rigid) -> Rigid {
        let n = self.patella_tracking(flex, false);
        let c = n.apply(self.patella_centre);
        let long = n.q.rotate(self.plan[2].y);
        let flip = Rigid::about(c, Quat::axis_deg(long, -turn), V3::ZERO);
        let (out, front) = (-self.axis[1], self.plan[0].z);
        // In a bent knee it lies beside the condyle; in a straight one, in front of it.
        let side = smooth((flex - 20.) / 45.);
        let mut r = flip.then_inner(n);
        let on = (turn / 60.).clamp(0., 1.);
        r.p = r.p + (out * (10. + 24. * side) + front * 2.) * on;
        let away = (out * (0.12 + side) + front * (1.2 - side)).unit();
        r = Rig::settle(r, &self.patella_points, &self.femur_native, away, 0.15 + 3.85 * on);
        let rest = (self.pole - self.tubercle).len();
        for _ in 0..12 {
            let (from, to) = (r.apply(self.pole), leg.apply(self.tubercle));
            let over = (from - to).len() - rest * 1.02;
            if over < 0.2 {
                break;
            }
            r.p = r.p + (to - from).unit() * over;
            // Only outwards: it must not sink into the condyle on its way.
            let near = self.patella_points.iter().map(|&q| self.femur_native.at(r.apply(q))).fold(f32::MAX, f32::min);
            r.p = r.p + away * (0.15 + 3.85 * on - near).max(0.);
        }
        r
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
    /// Tubercle, tendon, patella, quadriceps tendon and its muscle: each piece goes with its own joint
    /// and hands over to the next. The muscle takes up what the tendon does not give.
    pub fn extensor(&self, p: V3) -> Tie {
        const CHAIN: [(f32, f32, &str); 6] = [(-999., -50., "tibia"), (-28., -18., "tendon-twist"), (3., 44., "patella"), (70., 78., "quad-twist"), (112., 160., "quad"), (300., 999., "femur")];
        let i = CHAIN.iter().rposition(|c| p.y >= c.0).unwrap_or(0);
        let next = CHAIN.get(i + 1);
        let w = next.map_or(0., |n| smooth(((p.y - CHAIN[i].1) / (n.0 - CHAIN[i].1)).clamp(0., 1.)));
        ([joint(CHAIN[i].2), joint(next.map_or("femur", |n| n.2)), 0, 0], [1. - w, w, 0., 0.])
    }
    /// A collateral ligament, from the leg (`t` = 0) to the thigh: lies on the bones at both ends and
    /// runs straight between them.
    pub fn collateral(name: &str, t: f32, from: f32) -> Tie {
        let (a, b) = (1. - smooth((t - from) / 0.22), smooth((t - 0.86) / 0.12));
        ([joint("femur"), joint("tibia"), joint(name), 0], [b, a, 1. - a - b, 0.])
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
        // Its edge bends along the whole length of the opening; short ramps would stretch it at both ends.
        let along = smooth((p.y - ARTHROTOMY[0] + 4.) / 62.) * (1. - smooth((p.y - ARTHROTOMY[1] + 68.) / 74.));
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
