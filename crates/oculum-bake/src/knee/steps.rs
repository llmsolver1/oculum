//! The sixteen steps of the operation: what is shown, how it moves, from where it is seen.
use super::parts::Knee;
use super::plan::{Frame, size::*};
use super::rig::{INCISION, incision_x, joint, joints};
use crate::solid::Plane;
use oculum_scene::format::Joint;
use oculum_scene::math::{Quat, Rigid, V3, v3};
use oculum_scene::script::{Camera, Cut, Ghost, Key, Label, Script, Step, Track};
use std::collections::BTreeMap;

const MUSCLES: [&str; 14] = [
    "vastus-*", "biceps-femoris", "semi*", "gracilis", "sartorius", "gastrocnemius-*", "popliteus", "soleus",
    "tibialis-anterior", "extensor-digitorum", "peroneus-longus", "iliotibial-tract", "biceps-tendon", "adductor-tendon",
];
const VESSELS: [&str; 7] = ["popliteal-artery", "popliteal-vein", "tibial-nerve", "peroneal-nerve", "small-saphenous-vein", "sural-nerve", "saphenous-vein"];

fn list(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
/// Movement keys of a step, by joint.
#[derive(Default)]
struct Moves(BTreeMap<&'static str, Vec<Key>>);

pub struct Author<'a> {
    k: &'a Knee,
    joints: Vec<Joint>,
}
impl<'a> Author<'a> {
    pub fn new(k: &'a Knee) -> Self {
        let mut joints = joints();
        // Bending joints turn about the condylar axis, so poses blend along the real path.
        for j in &mut joints {
            if matches!(j.key.as_str(), "tibia" | "patella" | "flap-medial" | "flap-lateral" | "sleeve-medial") {
                j.pivot = k.rig.axis[0];
            }
        }
        Author { k, joints }
    }
    pub fn joints(&self) -> Vec<Joint> {
        self.joints.clone()
    }
    fn key(&self, joint: &str, t: f32, r: Rigid) -> Key {
        let pivot = self.joints.iter().find(|j| j.key == joint).unwrap_or_else(|| panic!("joint {joint}")).pivot;
        let q = if r.q.w < 0. { Quat { v: -r.q.v, w: -r.q.w } } else { r.q };
        let half = q.w.clamp(-1., 1.).acos();
        let turn = (half > 1e-5).then(|| {
            let a = q.v.unit();
            [a.x, a.y, a.z, (2. * half).to_degrees()]
        });
        Key { t, turn, shift: r.p - pivot + r.q.rotate(pivot), linear: false }
    }
    fn at(&self, m: &mut Moves, joint: &'static str, t: f32, r: Rigid) {
        m.0.entry(joint).or_default().push(self.key(joint, t, r));
    }
    fn at_linear(&self, m: &mut Moves, joint: &'static str, t: f32, r: Rigid) {
        let k = Key { linear: true, ..self.key(joint, t, r) };
        m.0.entry(joint).or_default().push(k);
    }
    /// Everything that follows the bend of an opened knee.
    fn open_knee(&self, m: &mut Moves, t: f32, flex: f32, leg: Rigid, patella: Rigid, flap: f32, sleeve: f32, metal: bool) {
        let r = &self.k.rig;
        self.at_linear(m, "tibia", t, leg);
        self.at_linear(m, "patella", t, patella);
        self.at_linear(m, "flap-medial", t, r.flap(flex, true, flap, metal));
        self.at_linear(m, "flap-lateral", t, r.flap(flex, false, flap, metal));
        self.at_linear(m, "sleeve-medial", t, r.sleeve(flex, sleeve, metal));
    }
    fn tracks(m: Moves) -> Vec<Track> {
        m.0.into_iter().map(|(j, mut keys)| {
            keys.sort_by(|a, b| a.t.total_cmp(&b.t));
            Track { joint: j.into(), keys }
        }).collect()
    }
    fn label(key: &str, parts: &[&str]) -> Label {
        Label { key: key.into(), parts: list(parts) }
    }
    fn cam(eye: V3, target: V3, up: V3, fov: f32) -> Camera {
        Camera { eye, target, fov, up }
    }
    /// The surgeon's view of the bent knee: thigh above, leg hanging down, looking at the end of
    /// the femur. `side` moves towards the medial side, `high` towards the front of the thigh.
    fn surgeon(&self, side: f32, high: f32, distance: f32, at: V3) -> Camera {
        let f = self.k.plan.femur;
        let d = (f.y * -1. + f.x * side + f.z * high).unit();
        Self::cam(at + d * distance, at, f.z, 26.)
    }
    /// Blade strokes: a quick side-to-side shake on top of a slow path.
    fn saw(&self, m: &mut Moves, from: f32, to: f32, across: V3, path: impl Fn(f32) -> Rigid) {
        let n = ((to - from) * 14.) as usize;
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let mut r = path(u);
            let shake = if i == 0 || i == n { 0. } else if i % 2 == 0 { 1.3 } else { -1.3 };
            r.p = r.p + across * shake;
            self.at_linear(m, "saw", from + (to - from) * u, r);
        }
    }
    fn cut(parts: &[&str], p: Plane, toward: V3, progress: Vec<[f32; 2]>) -> Cut {
        Cut { parts: list(parts), normal: p.n, offset: p.d, toward, width: SAW, progress }
    }

    pub fn script(&self) -> Script {
        let (p, r) = (&self.k.plan, &self.k.rig);
        let (f, t) = (p.femur, p.tibia);
        let up = V3::Y;
        let shift = |v: V3| Rigid { p: v, ..Rigid::ID };
        let far = shift(v3(0., 0., 0.));
        let mut steps: Vec<Step> = vec![];
        let intact = ["femur", "tibia", "fibula", "patella", "cartilage-femur", "cartilage-tibia-*", "cartilage-patella"];
        let ligaments = ["acl", "pcl", "lcl", "mcl"];
        let with = |sets: &[&[&str]]| -> Vec<String> { sets.iter().flat_map(|s| list(s)).collect() };
        // Soft tissue around an open knee.
        let field = ["skin-*", "fat-medial", "fat-lateral", "capsule-*", "extensor", "extensor-cuff", "drape-*", "lcl", "mcl", "fibula"];
        const FLAP: f32 = 58.;
        const SLEEVE: f32 = 40.;
        const VARUS: f32 = 4.;
        let evert = 158.;

        // 1 ---- the worn knee
        {
            let mut m = Moves::default();
            for i in 0..=16 {
                let time = i as f32 * 0.5;
                let bend = 4. + 34. * (1. - (time / 8. * std::f32::consts::TAU).cos()) * 0.5;
                self.at_linear(&mut m, "tibia", time, r.leg_native(bend, VARUS));
                self.at_linear(&mut m, "patella", time, r.patella_tracking(bend, false));
                self.at_linear(&mut m, "flap-medial", time, r.front(bend, false));
            }
            steps.push(Step {
                key: "overview".into(),
                show: with(&[&intact, &ligaments, &["meniscus-*", "far-*"], &VESSELS]),
                ghost: vec![Ghost { parts: list(&["long-skin"]), opacity: 0.12 }, Ghost { parts: list(&["extensor", "extensor-cuff"]), opacity: 0.3 }],
                camera: Self::cam(v3(190., 10., 520.), v3(0., 0., 0.), up, 24.),
                seconds: 8.,
                still: 0.,
                motion: Self::tracks(m),
                labels: vec![
                    Self::label("meniscus", &["meniscus-*"]),
                    Self::label("cartilage", &["cartilage-*"]),
                    Self::label("ligament", &ligaments),
                    Self::label("nerve", &VESSELS),
                ],
                ..Default::default()
            });
        }
        // 2 ---- planning on the whole leg
        {
            let mut m = Moves::default();
            for (time, v) in [(0., VARUS), (1.4, VARUS), (3.2, 0.), (5.6, 0.), (7., VARUS)] {
                self.at(&mut m, "tibia", time, r.leg_native(0., v));
            }
            steps.push(Step {
                key: "planning".into(),
                show: list(&["femur", "tibia", "fibula", "far-*", "patella", "axis-*", "centres-*", "plane-*"]),
                ghost: vec![Ghost { parts: list(&["long-skin"]), opacity: 0.13 }],
                camera: Self::cam(v3(420., 60., 2050.), v3(-6., 4., -10.), up, 25.),
                seconds: 7.,
                still: 4.4,
                motion: Self::tracks(m),
                labels: vec![
                    Self::label("navigation-overlay", &["axis-*", "centres-*", "plane-*"]),
                    Self::label("cortical-bone", &["femur", "tibia", "fibula", "far-*"]),
                ],
                ..Default::default()
            });
        }
        // 3 ---- preparation
        {
            let mut m = Moves::default();
            self.at(&mut m, "tibia", 0., r.leg_native(2., VARUS));
            steps.push(Step {
                key: "prep".into(),
                show: list(&["long-skin", "tourniquet", "ink"]),
                camera: Self::cam(v3(420., 330., 900.), v3(4., 66., 0.), up, 27.),
                motion: Self::tracks(m),
                labels: vec![Self::label("tourniquet", &["tourniquet"]), Self::label("skin", &["long-skin", "ink"])],
                ..Default::default()
            });
        }
        // 4 ---- incision, arthrotomy and eversion of the patella
        let bent = 92.;
        {
            let mut m = Moves::default();
            let leg = r.leg_native(bent, VARUS);
            let n = 26;
            for i in 0..=n {
                // The knife follows the skin of the bent knee.
                let u = i as f32 / n as f32;
                let y = INCISION[1] + (INCISION[0] - INCISION[1]) * u;
                let (q, dir, out) = self.on_bent_skin(y, bent, leg);
                let along = Frame::new(q, (dir * -0.75 + out * 0.66).unit(), out);
                self.at_linear(&mut m, "tool", 0.6 + 3. * u, along.rigid());
            }
            let (q, _, out) = self.on_bent_skin(INCISION[1], bent, leg);
            self.at(&mut m, "tool", 0., Rigid { p: q + out * 60., ..Frame::new(q, (out * 0.9 + V3::Y * 0.4).unit(), out).rigid() });
            let (q, _, out) = self.on_bent_skin(INCISION[0], bent, leg);
            self.at(&mut m, "tool", 4.6, Rigid { p: q + out * 210. + V3::X * 120., ..Frame::new(q, out, V3::X).rigid() });
            for (time, flap, sleeve, turn) in [(0., 0., 0., 0.), (2.2, 0., 0., 0.), (3.7, 5., 0., 0.), (5.4, FLAP, 4., 0.), (6., FLAP, 14., 0.), (8.4, FLAP, SLEEVE, evert), (10., FLAP, SLEEVE, evert)] {
                let pat = if turn == 0. { r.patella_tracking(bent, false) } else { r.patella_everted(bent, turn) };
                self.at(&mut m, "tibia", time, leg);
                self.at(&mut m, "patella", time, pat);
                self.at(&mut m, "flap-medial", time, r.flap(bent, true, flap, false));
                self.at(&mut m, "flap-lateral", time, r.flap(bent, false, flap, false));
                self.at(&mut m, "sleeve-medial", time, r.sleeve(bent, sleeve, false));
            }
            self.retractors(&mut m, bent, 4.6, 5.6);
            steps.push(Step {
                key: "approach".into(),
                show: with(&[&intact, &field, &ligaments, &MUSCLES, &["meniscus-*", "fat-pad-*", "knife*", "retractor-medial", "retractor-lateral"]]),
                camera: self.surgeon(0.12, 0.8, 500., v3(0., 0., 14.)),
                seconds: 10.,
                once: true,
                still: 9.,
                motion: Self::tracks(m),
                labels: vec![
                    Self::label("skin", &["skin-*"]),
                    Self::label("tendon", &["extensor", "extensor-cuff"]),
                    Self::label("fat", &["fat-medial", "fat-lateral"]),
                    Self::label("instrument", &["retractor-*", "knife*"]),
                ],
                ..Default::default()
            });
        }
        // The exposed knee, held open.
        let hold = |m: &mut Moves, flex: f32, leg: Rigid| {
            for (j, q) in [
                ("tibia", leg),
                ("patella", r.patella_everted(flex, evert)),
                ("flap-medial", r.flap(flex, true, FLAP, false)),
                ("flap-lateral", r.flap(flex, false, FLAP, false)),
                ("sleeve-medial", r.sleeve(flex, SLEEVE, false)),
            ] {
                self.at(m, j, 0., q);
            }
            self.retractors(m, flex, 0., 0.);
        };
        // 5 ---- inspection
        {
            let mut m = Moves::default();
            for i in 0..=12 {
                let time = i as f32 * 0.5;
                let flex = 94. + 7. * (time / 6. * std::f32::consts::TAU).sin();
                self.open_knee(&mut m, time, flex, r.leg_native(flex, VARUS), r.patella_everted(flex, evert), FLAP, SLEEVE, false);
            }
            self.retractors(&mut m, 94., 0., 0.);
            steps.push(Step {
                key: "exposure".into(),
                show: with(&[&intact, &field, &MUSCLES, &["fat-pad-lateral", "retractor-medial", "retractor-lateral"]]),
                camera: self.surgeon(0.12, 0.45, 370., v3(0., -6., 2.)),
                seconds: 6.,
                motion: Self::tracks(m),
                labels: vec![Self::label("cartilage", &["cartilage-*"]), Self::label("cut-bone", &["femur", "tibia"]), Self::label("tendon", &["extensor", "extensor-cuff"])],
                ..Default::default()
            });
        }
        // 6 ---- registration: the pointer visits real landmarks
        {
            let mut m = Moves::default();
            let leg = r.leg_native(94., VARUS);
            hold(&mut m, 94., leg);
            let femur = &self.k.bones.femur;
            let lateral = p.epicondyles[1];
            let spots: Vec<(V3, V3)> = vec![
                (p.epicondyles[0], f.x * 0.9 - f.y * 0.4),
                (f.world(v3(23., -9.6, 4.)), -f.y + f.x * 0.25),
                (f.world(v3(0., -4., p.anterior - 8.)), -f.y * 0.7 + f.z * 0.6),
                (f.world(v3(-23., -9.6, 4.)), -f.y - f.x * 0.2),
                (lateral + f.x * 4. - f.y * 6., -f.y * 0.8 - f.x * 0.5 + f.z * 0.3),
            ];
            let n = spots.len();
            for (i, (at, dir)) in spots.iter().enumerate() {
                // Onto the bone surface.
                let q = femur.hit(*at + dir.unit() * 14., -*dir, 60.).unwrap_or_else(|| panic!("landmark {i} misses the femur"));
                let pose = Frame::new(q, *dir, f.z).rigid();
                let lift = Rigid { p: q + dir.unit() * 26., ..pose };
                let s = i as f32 * 2.2;
                self.at(&mut m, "tool", s, pose);
                self.at(&mut m, "tool", s + 1., pose);
                self.at(&mut m, "tool", s + 1.4, lift);
            }
            let first = m.0["tool"][0];
            m.0.get_mut("tool").unwrap().push(Key { t: n as f32 * 2.2 + 0.8, ..first });
            steps.push(Step {
                key: "registration".into(),
                show: with(&[&intact, &field, &MUSCLES, &["fat-pad-lateral", "retractor-*", "tracker-*", "probe*"]]),
                hide: list(&["retractor-posterior"]),
                camera: self.surgeon(0.35, 0.7, 600., v3(12., 10., 14.)),
                seconds: n as f32 * 2.2 + 0.8,
                still: 0.5,
                motion: Self::tracks(m),
                labels: vec![Self::label("tracker-array", &["tracker-*"]), Self::label("navigation-overlay", &["cartilage-femur"]), Self::label("instrument", &["probe*"])],
                ..Default::default()
            });
        }
        let femur_pieces = ["femur-*", "cartilage-distal-slab", "cartilage-anterior-piece", "cartilage-posterior-piece", "cartilage-chamfer-*"];
        // 7 ---- distal femoral cut
        {
            let mut m = Moves::default();
            let leg = r.leg_native(100., VARUS);
            hold(&mut m, 100., leg);
            let depth = p.anterior - p.posterior + 34.;
            self.at(&mut m, "saw", 0., shift(f.z * 70.));
            self.saw(&mut m, 1., 5., f.x, |u| shift(f.z * (6. - depth * u)));
            self.at(&mut m, "saw", 6.2, shift(f.z * 160. + f.x * 60.));
            let front = f.local(self.k.tools.pins[0].2).z + 24.;
            let start = f.o.dot(f.z) + front + 4.;
            for (time, d) in [(0., 0.), (6.2, 0.), (8., 1.), (9., 1.)] {
                self.at(&mut m, "distal-slab", time, Rigid::about(f.o, Quat::axis_deg(f.x, 34. * d), (f.x * 78. - f.y * 34. - f.z * 34.) * d));
            }
            steps.push(Step {
                key: "distal-femur".into(),
                show: with(&[&femur_pieces, &["tibia", "patella", "cartilage-tibia-*", "cartilage-patella"], &field, &MUSCLES, &["fat-pad-lateral", "retractor-medial", "retractor-lateral", "guide-distal", "pins-distal", "saw-distal*"]]),
                camera: self.surgeon(0.42, 0.62, 430., f.world(v3(6., 0., 14.))),
                seconds: 9.,
                once: true,
                still: 8.6,
                motion: Self::tracks(m),
                cuts: vec![Self::cut(&["femur-*", "cartilage-distal-slab", "cartilage-anterior-piece", "cartilage-posterior-piece", "cartilage-chamfer-*"], p.distal_femur, -f.z, vec![[1., -start - 6.], [5., -start - 6. + depth]])],
                labels: vec![Self::label("cutting-guide", &["guide-distal", "pins-distal"]), Self::label("saw-blade", &["saw-distal*"]), Self::label("cut-bone", &["femur-*"])],
                ..Default::default()
            });
        }
        // 8 ---- the other four cuts and the box
        {
            let mut m = Moves::default();
            let leg = r.leg_native(100., VARUS);
            hold(&mut m, 100., leg);
            // The blade is modelled in the posterior slot; each other cut is a rigid move of it.
            let base = Frame::new(f.world(v3(0., -14., p.posterior)), p.posterior_femur.n, f.y);
            let slot = |at: V3, n: V3, fwd: V3| Frame::new(at, n, fwd).rigid().then_inner(base.rigid().inverse());
            let r2 = std::f32::consts::FRAC_1_SQRT_2;
            let (za, zp) = (p.anterior, p.posterior);
            // All with the same side of the blade up, so the saw turns by 45° at most from the middle.
            let runs: [(V3, V3, V3, f32, Plane, [&str; 2]); 4] = [
                (v3(0., -14., za), -V3::Z, V3::Y, 62., p.anterior_femur, ["femur-anterior-piece", "cartilage-anterior-piece"]),
                (v3(0., -14., zp), -V3::Z, V3::Y, 42., p.posterior_femur, ["femur-posterior-piece", "cartilage-posterior-piece"]),
                (v3(0., -12., zp + 10.5 + 12.), v3(0., -r2, -r2), v3(0., r2, -r2), 42., p.posterior_chamfer, ["femur-chamfer-back", "cartilage-chamfer-back"]),
                (v3(0., -12., za - 9.5 - 12.), v3(0., r2, -r2), v3(0., r2, r2), 42., p.anterior_chamfer, ["femur-chamfer-front", "cartilage-chamfer-front"]),
            ];
            let mut cuts = vec![];
            for (i, (at, n, fwd, depth, plane, parts)) in runs.into_iter().enumerate() {
                let (at, n, fwd) = (f.world(at), f.dir(n), f.dir(fwd));
                let pose = |d: f32| { let mut q = slot(at, n, fwd); q.p = q.p + fwd * d; q };
                let s = 0.3 + i as f32 * 2.6 + if i == 3 { 0.5 } else { 0. };
                self.at(&mut m, "saw", s, pose(-32.));
                self.saw(&mut m, s + 0.4, s + 1.5, f.x, |u| pose(depth * u));
                self.at(&mut m, "saw", s + 1.85, pose(-32.));
                let from = at.dot(fwd);
                cuts.push(Self::cut(&parts, plane, fwd, vec![[s + 0.4, from], [s + 1.5, from + depth]]));
            }
            self.at(&mut m, "saw", 11.9, Rigid { p: f.y * -190. + f.x * 90., ..Rigid::ID });
            for (time, d) in [(0., 0.), (11., 0.), (12.2, 1.), (14.4, 1.)] {
                self.at(&mut m, "guide", time, shift((f.y * -120. + f.x * 150.) * d));
            }
            for (j, dir, turn) in [
                ("anterior-piece", f.z * 46. + f.x * 48. - f.y * 10., 30.),
                ("posterior-piece", f.z * -46. + f.x * 60. - f.y * 26., -24.),
                ("chamfer-front", f.z * 24. + f.x * 78. - f.y * 30., 40.),
                ("chamfer-back", f.z * -16. + f.x * 84. - f.y * 40., -36.),
                ("box-piece", f.y * -52. + f.x * 70., 20.),
            ] {
                for (time, d) in [(0., 0.), (11.8, 0.), (13.6, 1.), (14.4, 1.)] {
                    self.at(&mut m, j, time, Rigid::about(f.o, Quat::axis_deg(f.x, turn * d), dir * d));
                }
            }
            steps.push(Step {
                key: "femoral-prep".into(),
                show: with(&[&["femur-cut", "femur-box-piece", "femur-anterior-piece*", "femur-posterior-piece*", "femur-chamfer-*", "femur-box-piece*", "femur-cut-cut", "cartilage-anterior-piece", "cartilage-posterior-piece", "cartilage-chamfer-*"], &["tibia", "patella", "cartilage-tibia-*", "cartilage-patella"], &field, &MUSCLES, &["fat-pad-lateral", "retractor-medial", "retractor-lateral", "guide-four", "pins-four", "saw-four*"]]),
                camera: self.surgeon(0.42, 0.42, 430., f.world(v3(10., 0., 0.))),
                seconds: 14.4,
                once: true,
                still: 14.2,
                motion: Self::tracks(m),
                cuts,
                labels: vec![Self::label("cutting-guide", &["guide-four", "pins-four"]), Self::label("cut-bone", &["femur-cut-cut"]), Self::label("cortical-bone", &["femur-cut"])],
                ..Default::default()
            });
        }
        let femur_done = ["femur-cut", "femur-cut-cut"];
        // 9 ---- tibial cut, with the leg brought forward
        let forward = |flex: f32, by: f32| {
            let mut q = r.leg_native(flex, VARUS);
            q.p = q.p + f.y * -(by) - f.z * 3.;
            q
        };
        {
            let mut m = Moves::default();
            let leg = forward(104., 24.);
            hold(&mut m, 104., leg);
            self.at(&mut m, "guide", 0., leg);
            self.at(&mut m, "retractor-posterior", 0., leg.then_inner(Rigid { p: t.world(v3(0., 8., -34.)), ..Frame::new(V3::ZERO, t.y, -t.z).rigid() }));
            let depth = 66.;
            let run = |d: f32| leg.then_inner(shift(t.z * d));
            self.at(&mut m, "saw", 0., run(70.));
            self.saw(&mut m, 1., 4.6, leg.q.rotate(t.x), |u| run(10. - depth * u));
            self.at(&mut m, "saw", 5.8, run(170.));
            for (time, d) in [(0., 0.), (5.8, 0.), (7.6, 1.), (8.6, 1.)] {
                self.at(&mut m, "tibial-slab", time, Rigid::about(t.o, Quat::axis_deg(t.x, -22. * d), (t.y * 34. + t.z * 30. + t.x * 46.) * d));
            }
            let z0 = t.local(self.k.tools.pins.iter().find(|q| q.0 == "guide-tibia").unwrap().1).z - 19. - 6.;
            let start = t.o.dot(t.z) + z0;
            steps.push(Step {
                key: "tibial-cut".into(),
                show: with(&[&femur_done, &["tibia-cut*", "tibia-plug*", "tibia-slab*", "cartilage-tibia-*", "patella", "cartilage-patella"], &field, &MUSCLES, &["popliteal-artery", "popliteal-vein", "tibial-nerve", "fat-pad-lateral", "retractor-*", "guide-tibia", "pins-tibia", "saw-tibia*"]]),
                camera: self.surgeon(0.4, 0.3, 450., v3(4., -30., -14.)),
                seconds: 8.6,
                once: true,
                still: 8.2,
                motion: Self::tracks(m),
                cuts: vec![Self::cut(&["tibia-*", "cartilage-tibia-*"], p.tibial, -t.z, vec![[1., -start - 10.], [4.6, -start - 10. + depth]])],
                labels: vec![Self::label("cutting-guide", &["guide-tibia", "pins-tibia"]), Self::label("saw-blade", &["saw-tibia*"]), Self::label("artery", &["popliteal-artery", "popliteal-vein", "tibial-nerve"])],
                ..Default::default()
            });
        }
        let tibia_done = ["tibia-cut*", "tibia-plug*"];
        // 10 ---- gaps in extension: the tight medial side opens with the release
        {
            let mut m = Moves::default();
            let gap = self.k.implants.gap;
            let tilt = |v: f32| {
                let base = r.leg_spaced(0., gap);
                Rigid::about(f.world(v3(-24., -gap * 0.5, 0.)), Quat::axis_deg(f.z, v), V3::ZERO).then_inner(base)
            };
            for (time, v) in [(0., 3.2), (1.6, 3.2), (4.4, 0.), (7., 0.), (8., 3.2)] {
                let leg = tilt(v);
                self.at(&mut m, "tibia", time, leg);
                self.at(&mut m, "guide", time, leg);
                self.at(&mut m, "patella", time, r.patella_everted(8., 60.));
                self.at(&mut m, "flap-medial", time, r.flap(6., true, 46., false));
                self.at(&mut m, "flap-lateral", time, r.flap(6., false, 46., false));
                self.at(&mut m, "sleeve-medial", time, r.sleeve(6., 30., false));
                // The upper plate stays flat on the femur.
                self.at(&mut m, "tool", time, Frame { o: f.world(v3(0., -6.4, 3.)), ..f }.rigid().then_inner(t.rigid().inverse()));
            }
            steps.push(Step {
                key: "balance".into(),
                show: with(&[&femur_done, &tibia_done, &["patella", "cartilage-patella"], &field, &MUSCLES, &["tensioner-*"]]),
                camera: Self::cam(v3(80., -10., 360.), v3(0., -8., 6.), up, 26.),
                seconds: 8.,
                still: 5.5,
                motion: Self::tracks(m),
                labels: vec![Self::label("instrument", &["tensioner-*"]), Self::label("ligament", &["mcl"]), Self::label("cut-bone", &["femur-cut-cut", "tibia-cut-cut"])],
                ..Default::default()
            });
        }
        // 11 ---- patella
        {
            let mut m = Moves::default();
            let flex = 22.;
            let leg = r.leg_spaced(flex, self.k.implants.gap);
            let pat = r.patella_everted(flex, 172.);
            for (j, q) in [("tibia", leg), ("patella", pat), ("flap-medial", r.flap(flex, true, 50., false)), ("flap-lateral", r.flap(flex, false, FLAP, false)), ("sleeve-medial", r.sleeve(flex, SLEEVE, false))] {
                self.at(&mut m, j, 0., q);
            }
            let k = p.patella;
            let on = |v: V3| pat.then_inner(shift(k.dir(v)));
            for (time, d) in [(0., 0.), (5., 0.), (6., 1.), (10., 1.)] {
                self.at(&mut m, "guide", time, on(v3(0., -150., -30.) * d));
            }
            self.at(&mut m, "saw", 0., on(v3(60., 0., 0.)));
            self.saw(&mut m, 0.8, 3.6, pat.q.rotate(k.y), |u| on(v3(6. - 62. * u, 0., 0.)));
            self.at(&mut m, "saw", 4.8, on(v3(190., 0., 0.)));
            for (time, d) in [(0., 0.), (4.6, 0.), (5.8, 1.), (10., 1.)] {
                self.at(&mut m, "patella-slab", time, shift(k.dir(v3(70., -26., -34.)) * d));
            }
            for (time, d) in [(0., 1.), (6.4, 1.), (8.4, 0.), (10., 0.)] {
                self.at(&mut m, "button", time, shift(k.dir(v3(0., -30., -90.)) * d));
            }
            let start = -(k.world(v3((self.k.bones.patella.b.max.x - self.k.bones.patella.b.min.x) * 0.5 + 13., 0., 0.))).dot(k.x);
            let middle = pat.apply(k.o);
            let look = pat.q.rotate(-k.z);
            steps.push(Step {
                key: "patella".into(),
                show: with(&[&femur_done, &tibia_done, &["patella-cut*", "patella-slab*", "cartilage-patella", "guide-patella", "saw-patella*", "trial-button"], &field, &MUSCLES]),
                camera: Self::cam(middle + (look + V3::X * 0.35 - V3::Y * 0.12).unit() * 330., middle + V3::X * 10., up, 25.),
                seconds: 10.,
                once: true,
                still: 9.8,
                motion: Self::tracks(m),
                cuts: vec![Self::cut(&["patella-cut*", "patella-slab*", "cartilage-patella"], p.patellar, -k.x, vec![[0.8, start - 6.], [3.6, start + 56.]])],
                labels: vec![Self::label("cut-bone", &["patella-cut*"]), Self::label("patellar-button", &["trial-button"]), Self::label("tendon", &["extensor", "extensor-cuff"])],
                ..Default::default()
            });
        }
        // 12 and 14 ---- the reconstructed knee through its range
        let range = |top: f32, flap: f32, sleeve: f32| {
            let mut m = Moves::default();
            for i in 0..=20 {
                let time = i as f32 * 0.5;
                let flex = top * (1. - (time / 10. * std::f32::consts::TAU).cos()) * 0.5;
                self.open_knee(&mut m, time, flex, r.leg_implanted(flex), r.patella_tracking(flex, true), flap, sleeve, true);
            }
            Self::tracks(m)
        };
        steps.push(Step {
            key: "trial".into(),
            show: with(&[&femur_done, &["tibia-cut*", "patella-cut*", "trial-femoral", "trial-tray", "trial-insert", "trial-button", "lcl", "mcl", "fibula", "far-*"]]),
            // Skin and extensor mechanism are see-through, so that post and cam can be watched.
            ghost: vec![Ghost { parts: list(&["long-skin"]), opacity: 0.12 }, Ghost { parts: list(&["extensor", "extensor-cuff"]), opacity: 0.35 }],
            camera: Self::cam(v3(300., -10., 400.), v3(0., -8., 0.), up, 25.),
            seconds: 10.,
            still: 0.,
            motion: range(105., 0., 0.),
            labels: vec![Self::label("femoral-component", &["trial-femoral"]), Self::label("tibial-tray", &["trial-tray"]), Self::label("poly-insert", &["trial-insert"])],
            ..Default::default()
        });
        // 13 ---- cementing the final components
        {
            let mut m = Moves::default();
            let flex = 98.;
            let mut leg = r.leg_implanted(flex);
            leg.p = leg.p - f.y * 26.;
            let home = r.leg_implanted(flex);
            for (time, q) in [(0., leg), (6.4, leg), (8.2, home), (9.5, home)] {
                self.at(&mut m, "tibia", time, q);
            }
            for (j, q) in [("patella", r.patella_everted(flex, evert)), ("flap-medial", r.flap(flex, true, FLAP, false)), ("flap-lateral", r.flap(flex, false, FLAP, false)), ("sleeve-medial", r.sleeve(flex, SLEEVE, false))] {
                self.at(&mut m, j, 0., q);
            }
            self.retractors(&mut m, flex, 0., 0.);
            for (j, dir, a, b) in [("tibial-tray", t.y * 70. + t.z * 40., 0.4, 2.2), ("femoral-component", f.y * -78., 2.4, 4.4), ("insert", t.y * 34. + t.z * 74., 4.8, 6.2), ("button", p.patella.z * -46., 5.4, 6.8)] {
                for (time, d) in [(0., 1.), (a, 1.), (b, 0.), (9.5, 0.)] {
                    self.at(&mut m, j, time, shift(dir * d));
                }
            }
            for (time, d) in [(0., 190.), (3.6, 120.), (4.4, 0.), (4.7, 14.), (4.9, 0.), (5.2, 14.), (5.4, 0.), (6.4, 190.), (9.5, 190.)] {
                self.at(&mut m, "tool", time, shift(f.y * -(d + 9.)));
            }
            steps.push(Step {
                key: "final".into(),
                show: with(&[&femur_done, &["tibia-cut*", "patella-cut*", "implant-*", "cement-*", "impactor"], &field, &MUSCLES, &["retractor-medial", "retractor-lateral"]]),
                camera: self.surgeon(0.42, 0.4, 450., v3(4., -10., 0.)),
                seconds: 9.5,
                once: true,
                still: 9.4,
                motion: Self::tracks(m),
                labels: vec![Self::label("femoral-component", &["implant-femoral"]), Self::label("tibial-tray", &["implant-tray"]), Self::label("poly-insert", &["implant-insert"]), Self::label("cement", &["cement-*"])],
                ..Default::default()
            });
        }
        steps.push(Step {
            key: "check".into(),
            show: with(&[&femur_done, &["tibia-cut*", "patella-cut*", "implant-*", "cement-*", "lcl", "mcl", "extensor", "extensor-cuff", "fibula", "far-*", "axis-*"]]),
            ghost: vec![Ghost { parts: list(&["long-skin"]), opacity: 0.12 }],
            camera: Self::cam(v3(260., 0., 470.), v3(2., -6., 0.), up, 25.),
            seconds: 10.,
            still: 0.,
            motion: range(110., 0., 0.),
            labels: vec![Self::label("femoral-component", &["implant-*"]), Self::label("navigation-overlay", &["axis-*"]), Self::label("ligament", &["mcl", "lcl"])],
            ..Default::default()
        });
        // 15 ---- closure
        {
            let mut m = Moves::default();
            // Nearly straight, as the knee lay in the scanner, so the layers fit exactly.
            let flex = 6.;
            let (leg, pat) = (r.leg_implanted(flex), r.patella_tracking(flex, true));
            for (time, flap, sleeve) in [(0., 34., 14.), (1.8, 26., 0.), (4.2, 0., 0.), (7.5, 0., 0.)] {
                self.at(&mut m, "tibia", time, leg);
                self.at(&mut m, "patella", time, pat);
                self.at(&mut m, "flap-medial", time, r.flap(flex, true, flap, true));
                self.at(&mut m, "flap-lateral", time, r.flap(flex, false, flap, true));
                self.at(&mut m, "sleeve-medial", time, r.sleeve(flex, sleeve, true));
            }
            steps.push(Step {
                key: "closure".into(),
                show: with(&[&femur_done, &["tibia-cut*", "patella-cut*", "implant-*", "fat-pad-lateral", "wound-line"], &field, &MUSCLES]),
                camera: Self::cam(v3(70., -10., 470.), v3(-2., 14., 16.), up, 26.),
                seconds: 7.5,
                once: true,
                still: 7.4,
                motion: Self::tracks(m),
                labels: vec![Self::label("scar", &["wound-line"]), Self::label("skin", &["skin-*"]), Self::label("tendon", &["capsule-*", "extensor", "extensor-cuff"])],
                ..Default::default()
            });
        }
        // 16 ---- recovery
        {
            let mut m = Moves::default();
            for i in 0..=16 {
                let time = i as f32 * 0.5;
                let flex = 52. * (1. - (time / 8. * std::f32::consts::TAU).cos()) * 0.5;
                self.at_linear(&mut m, "tibia", time, r.leg_implanted(flex));
                self.at_linear(&mut m, "flap-medial", time, r.front(flex, true));
            }
            steps.push(Step {
                key: "recovery".into(),
                show: list(&["long-skin", "scar"]),
                camera: Self::cam(v3(380., 40., 1050.), v3(-2., -40., -20.), up, 27.),
                seconds: 8.,
                still: 0.,
                motion: Self::tracks(m),
                labels: vec![Self::label("scar", &["scar"]), Self::label("skin", &["long-skin"])],
                ..Default::default()
            });
        }
        let _ = far;
        Script { schema: 1, scene: "knee.osc".into(), steps }
    }

    /// Retractors sit in the opened wound and move with its edges.
    fn retractors(&self, m: &mut Moves, flex: f32, from: f32, to: f32) {
        let (p, r) = (&self.k.plan, &self.k.rig);
        let f = p.femur;
        for (j, s) in [("retractor-medial", 1.), ("retractor-lateral", -1.)] {
            let bend = r.front(flex, false);
            // Tip under the collateral ligament at the joint line, handle outwards.
            let place = Frame::new(f.world(v3(s * 43., 2., -2.)), f.y * 0.4 + f.z * 0.9, f.x * 0. - f.y);
            let pose = place.rigid();
            let _ = bend;
            let away = Rigid { p: pose.p + f.x * (s * 250.) - f.y * 60., ..pose };
            if to > from {
                self.at(m, j, from, away);
            }
            self.at(m, j, to, pose);
        }
    }
    /// A point of the incision on the bent knee: position, direction towards the foot, outward.
    fn on_bent_skin(&self, y: f32, flex: f32, leg: Rigid) -> (V3, V3, V3) {
        let (skin, r) = (&self.k.tissue.skin, &self.k.rig);
        let rest = |y: f32| {
            skin.hit(v3(incision_x(y), y, 74.), -V3::Z, 90.).expect("skin in front")
        };
        // Exactly where the closed skin is, because it uses the same joints and weights.
        let (tibia, front) = (joint("tibia"), r.front(flex, false));
        let bent = |q: V3| {
            let (joints, weights) = r.cover(q, true);
            joints.iter().zip(weights).fold(V3::ZERO, |s, (&j, w)| {
                s + (if j == tibia { leg.apply(q) } else if j == joint("flap-medial") { front.apply(q) } else { q }) * w
            })
        };
        let (a, b) = (bent(rest(y + 3.)), bent(rest(y - 3.)));
        let q = bent(rest(y));
        let dir = (b - a).unit();
        (q, dir, dir.cross(V3::X).unit())
    }
}
