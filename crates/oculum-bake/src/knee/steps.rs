//! The sixteen steps of the operation: what is shown, how it moves, from where it is seen.
use super::parts::Knee;
use super::plan::{Frame, size::*};
use super::parts::STITCHES;
use super::rig::{ARTHROTOMY, INCISION, Tie, incision_x, joint, joints};
use crate::solid::{Plane, Solid};
use oculum_scene::format::Joint;
use oculum_scene::math::{Quat, Rigid, V3, v3};
use oculum_scene::spray::{Spray, SprayKind};
use oculum_scene::script::{Camera, Cut, Fade, Ghost, Key, Label, Script, Shot, Step, Track};
use std::collections::BTreeMap;

const MUSCLES: [&str; 21] = [
    "vastus-*", "rectus-femoris", "biceps-femoris", "semi*", "gracilis", "sartorius", "adductor-magnus", "gastrocnemius-*", "popliteus", "soleus",
    "tibialis-anterior", "extensor-digitorum", "extensor-hallucis", "flexor-digitorum", "peroneus-longus", "calcaneal-tendon",
    "iliotibial-tract", "biceps-tendon", "adductor-tendon", "far-tibia", "far-fibula",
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
        Key { t, turn, shift: r.p - pivot + r.q.rotate(pivot), ..Default::default() }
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
    fn shot(t: f32, c: Camera) -> Shot {
        Shot { t, eye: c.eye, target: c.target, fov: c.fov, up: c.up }
    }
    fn fade(parts: &[&str], keys: &[[f32; 2]]) -> Fade {
        Fade { parts: list(parts), keys: keys.to_vec() }
    }
    /// A place for the bowl in a view, `left` and `down` of its middle, opening upwards on screen.
    fn bowl(cam: &Camera, left: f32, down: f32) -> Frame {
        let toward = (cam.eye - cam.target).unit();
        let up = (cam.up - toward * cam.up.dot(toward)).unit();
        let right = up.cross(toward);
        Frame::new(cam.target - right * left - up * down, (up * 0.78 + toward * 0.62).unit(), toward)
    }
    /// Something enters from `outside` between the first two times and leaves between the others.
    fn visit(&self, m: &mut Moves, joint: &'static str, home: Rigid, outside: V3, [a, b, c, d]: [f32; 4]) {
        let away = Rigid { p: home.p + outside, ..home };
        for (time, pose) in [(0., away), (a, away), (b, home), (c, home), (d, away)] {
            self.at(m, joint, time, pose);
        }
    }
    /// A piece of bone is lifted off, laid into the bowl with its face `flat` upwards, and leaves
    /// with the bowl. `parent` is the pose of the bone it came from.
    #[allow(clippy::too_many_arguments)]
    fn into_bowl(&self, m: &mut Moves, joint: &'static str, parent: Rigid, centre: V3, lift: V3, flat: V3, bowl: &Frame, place: V3, [a, b]: [f32; 2], [c, d]: [f32; 2], outside: V3) {
        let (n, to, place) = (parent.q.rotate(flat).unit(), bowl.y, bowl.world(place));
        let axis = n.cross(to);
        let q = Quat::axis_deg(if axis.len() > 1e-3 { axis.unit() } else { V3::X }, n.dot(to).clamp(-1., 1.).acos().to_degrees());
        let from = parent.apply(centre);
        let world = |q: Quat, by: V3| parent.inverse().then_inner(Rigid::about(from, q, by)).then_inner(parent);
        let rest = world(q, place - from);
        for (time, pose) in [(0., Rigid::ID), (a, Rigid::ID), (a + (b - a) * 0.36, world(Quat::ID.slerp(q, 0.15), lift)), (b, rest), (c, rest), (d, world(q, place - from + outside))] {
            self.at(m, joint, time, pose);
        }
    }
    /// Where a point of tissue lies when its joints have moved.
    fn carry(q: V3, (joints, weights): Tie, poses: &[(&str, Rigid)]) -> V3 {
        joints.iter().zip(weights).fold(V3::ZERO, |s, (&j, w)| {
            s + poses.iter().find(|p| joint(p.0) == j).map_or(q, |p| p.1.apply(q)) * w
        })
    }
    /// The needle holder sets one stitch after another.
    fn sew(&self, m: &mut Moves, points: &[[V3; 3]], shanks: V3, from: f32, each: f32) {
        for (i, [at, _, up]) in points.iter().enumerate() {
            let t = from + i as f32 * each;
            let pose = |turn: f32, lift: f32| {
                let base = Frame::new(*at + *up * lift, shanks, V3::X).rigid();
                Rigid::about(*at, Quat::axis_deg(shanks.cross(V3::X).unit(), turn), V3::ZERO).then_inner(base)
            };
            self.at(m, "hand", t, pose(-5., 6.));
            self.at(m, "hand", t + each * 0.42, pose(1., 1.));
            self.at(m, "hand", t + each * 0.72, pose(5., 4.));
        }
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
    /// Bone dust from the mouth of a saw cut: where a blade going `toward` through `middle` meets the bone.
    fn dust(joint: &str, bone: &Solid, plane: Plane, middle: V3, toward: V3, fly: V3, [from, to]: [f32; 2]) -> Spray {
        let on = middle - plane.n * plane.at(middle);
        let at = bone.hit(on - toward * 90., toward, 180.).unwrap_or(on);
        Spray { joint: joint.into(), at: at - toward * 1.5, dir: fly.unit(), kind: SprayKind::BoneDust, from, to, rate: 95. }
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
        // What covers the leg, and what stays when it has been faded out.
        let cover = ["skin-*", "fat-medial", "fat-lateral", "capsule-*"];
        let field = ["extensor", "extensor-cuff", "retinaculum-medial", "lcl", "mcl", "fibula"];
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
                camera: Self::cam(v3(170., 10., 460.), v3(0., 0., 0.), up, 24.),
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
                camera: Self::cam(v3(390., 270., 830.), v3(2., 44., 0.), up, 27.),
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
            self.at(&mut m, "tool", 5., Rigid { p: q + out * 60. + V3::X * 300., ..Frame::new(q, out, V3::X).rigid() });
            // The skin has faded out; the knife returns and opens the joint beside the patella.
            let poses = [("tibia", leg), ("patella", r.patella_tracking(bent, false))];
            let on = |y: f32| {
                let q = self.k.opening(true, y);
                Self::carry(q, r.extensor(q), &poses)
            };
            let line: Vec<V3> = (0..=n).map(|i| on(ARTHROTOMY[1] - 8. + (ARTHROTOMY[0] - ARTHROTOMY[1] + 12.) * i as f32 / n as f32)).collect();
            for i in 0..=n {
                // The hand turns slowly: the course over 5 cm, not the last millimetres.
                let dir = (line[(i + 6).min(n)] - line[i.saturating_sub(6)]).unit();
                let out = dir.cross(V3::X).unit();
                let pose = Frame::new(line[i], (dir * -0.75 + out * 0.66).unit(), out).rigid();
                let time = 8.2 + 2. * i as f32 / n as f32;
                if i == 0 {
                    self.at(&mut m, "tool", 7.2, Rigid { p: line[0] + out * 60. + V3::X * 300., ..pose });
                }
                self.at_linear(&mut m, "tool", time, pose);
                if i == n {
                    self.at(&mut m, "tool", 11.4, Rigid { p: line[n] + out * 60. + V3::X * 300., ..pose });
                }
            }
            for (time, flap, sleeve, turn) in [(0., 0., 0., 0.), (2.2, 0., 0., 0.), (3.7, 5., 0., 0.), (5.4, FLAP, 0., 0.), (9., FLAP, 0., 0.), (10.4, FLAP, 6., 0.), (12.8, FLAP, SLEEVE, evert), (14., FLAP, SLEEVE, evert)] {
                let pat = if turn == 0. { r.patella_tracking(bent, false) } else { r.patella_everted(bent, turn) };
                self.at(&mut m, "tibia", time, leg);
                self.at(&mut m, "patella", time, pat);
                self.at(&mut m, "flap-medial", time, r.flap(bent, true, flap, false));
                self.at(&mut m, "flap-lateral", time, r.flap(bent, false, flap, false));
                self.at(&mut m, "sleeve-medial", time, r.sleeve(bent, sleeve, false));
            }
            self.retractors(&mut m, bent, 4., 5.2);
            steps.push(Step {
                key: "approach".into(),
                show: with(&[&intact, &field, &cover, &ligaments, &MUSCLES, &["meniscus-*", "fat-pad-*", "retinaculum-lateral", "knife*", "retractor-medial", "retractor-lateral"]]),
                camera: self.surgeon(0.16, 0.9, 760., v3(0., 0., 10.)),
                seconds: 14.,
                once: true,
                still: 5.4,
                motion: Self::tracks(m),
                // From the whole leg to the joint.
                shots: vec![
                    Self::shot(0., self.surgeon(0.1, 0.95, 840., v3(0., -8., 0.))),
                    Self::shot(3.8, self.surgeon(0.16, 0.9, 700., v3(0., 0., 8.))),
                    Self::shot(8., self.surgeon(0.22, 0.88, 640., v3(2., 4., 6.))),
                    Self::shot(14., self.surgeon(0.24, 0.85, 520., v3(2., -4., 0.))),
                ],
                fades: vec![
                    Self::fade(&["skin-*"], &[[0., 1.], [5.8, 1.], [7.4, 0.]]),
                    Self::fade(&["fat-medial", "fat-lateral"], &[[0., 1.], [6.1, 1.], [7.7, 0.]]),
                    Self::fade(&["capsule-*"], &[[0., 1.], [6.4, 1.], [8., 0.]]),
                    // Seen once the skin is open.
                    Self::fade(&["retinaculum-medial"], &[[0., 0.], [5.2, 0.], [6., 1.]]),
                    Self::fade(&["retinaculum-lateral"], &[[0., 0.], [5.2, 0.], [6., 1.], [9.6, 1.], [10.8, 0.]]),
                    Self::fade(&["fat-pad-*", "acl", "pcl", "meniscus-*"], &[[0., 1.], [12., 1.], [13.6, 0.]]),
                ],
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
                show: with(&[&intact, &field, &MUSCLES, &["retractor-medial", "retractor-lateral"]]),
                camera: self.surgeon(0.24, 0.85, 520., v3(2., -4., 0.)),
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
                show: with(&[&intact, &field, &MUSCLES, &["retractor-*", "tracker-*", "probe*"]]),
                hide: list(&["retractor-posterior"]),
                camera: self.surgeon(0.35, 0.9, 700., v3(10., 8., 8.)),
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
            let camera = self.surgeon(0.3, 0.8, 600., f.world(v3(-2., 0., 6.)));
            let bowl = Self::bowl(&camera, 108., 66.);
            let outside = (bowl.o - camera.target) * 1.6;
            self.visit(&mut m, "bowl", bowl.rigid(), outside, [4.6, 6., 8.8, 10.2]);
            self.into_bowl(&mut m, "distal-slab", Rigid::ID, f.world(v3(0., -5., 0.)), f.y * -46., f.y, &bowl, v3(0., -22., 0.), [6.2, 8.2], [8.8, 10.2], outside);
            self.at(&mut m, "saw", 0., shift(f.z * 70.));
            self.saw(&mut m, 1., 5., f.x, |u| shift(f.z * (6. - depth * u)));
            self.at(&mut m, "saw", 6.2, shift(f.z * 160. + f.x * 60.));
            let front = f.local(self.k.tools.pins[0].2).z + 24.;
            let start = f.o.dot(f.z) + front + 4.;
            steps.push(Step {
                key: "distal-femur".into(),
                show: with(&[&femur_pieces, &["tibia", "patella", "cartilage-tibia-*", "cartilage-patella"], &field, &MUSCLES, &["retractor-medial", "retractor-lateral", "guide-distal", "pins-distal", "saw-distal*", "bowl"]]),
                camera,
                seconds: 10.4,
                once: true,
                still: 4.4,
                motion: Self::tracks(m),
                sprays: vec![Self::dust("femur", &self.k.bones.femur, p.distal_femur, f.o, -f.z, f.z - f.y * 0.7, [1.3, 5.])],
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
            let (mut cuts, mut sprays) = (vec![], vec![]);
            for (i, (at, n, fwd, depth, plane, parts)) in runs.into_iter().enumerate() {
                let (at, n, fwd) = (f.world(at), f.dir(n), f.dir(fwd));
                let pose = |d: f32| { let mut q = slot(at, n, fwd); q.p = q.p + fwd * d; q };
                let s = 0.3 + i as f32 * 2.6 + [0., 0., 0.5, 1.6][i];
                self.at(&mut m, "saw", s, pose(-32.));
                self.saw(&mut m, s + 0.4, s + 1.5, f.x, |u| pose(depth * u));
                self.at(&mut m, "saw", s + 1.85, pose(-32.));
                let from = at.dot(fwd);
                cuts.push(Self::cut(&parts, plane, fwd, vec![[s + 0.4, from], [s + 1.5, from + depth]]));
                sprays.push(Self::dust("femur", &self.k.bones.femur, plane, at, fwd, f.z * if i == 1 { -0.5 } else { 0.9 } - fwd * 0.6, [s + 0.6, s + 1.5]));
            }
            self.at(&mut m, "saw", 13., Rigid { p: f.y * -190. + f.x * 90., ..Rigid::ID });
            for (time, d) in [(0., 0.), (12.1, 0.), (13.3, 1.), (18.5, 1.)] {
                self.at(&mut m, "guide", time, shift((f.y * -120. + f.x * 150.) * d));
            }
            let camera = self.surgeon(0.3, 0.7, 560., f.world(v3(0., 0., 0.)));
            let bowl = Self::bowl(&camera, 104., 62.);
            let outside = (bowl.o - camera.target) * 1.6;
            self.visit(&mut m, "bowl", bowl.rigid(), outside, [12.3, 13.5, 16.7, 18.1]);
            let mid = (za + zp) * 0.5;
            for (i, (j, at, lift, spot)) in [
                ("anterior-piece", v3(0., 14., za + 3.), f.z * 26. - f.y * 34., v3(-16., -20., 14.)),
                ("chamfer-front", v3(0., 3., za - 3.), f.z * 18. - f.y * 40., v3(18., -22., 10.)),
                ("chamfer-back", v3(0., 3., zp + 3.), f.y * -44., v3(-14., -14., -14.)),
                ("posterior-piece", v3(0., 10., zp - 4.), f.y * -48. - f.z * 8., v3(16., -13., -14.)),
                ("box-piece", v3(0., 7., mid), f.y * -46., v3(0., -8., 2.)),
            ].into_iter().enumerate() {
                let t = 13.2 + i as f32 * 0.42;
                self.into_bowl(&mut m, j, Rigid::ID, f.world(at), lift, f.y, &bowl, spot, [t, t + 1.5], [16.7, 18.1], outside);
            }
            steps.push(Step {
                key: "femoral-prep".into(),
                show: with(&[&["femur-cut", "femur-box-piece", "femur-anterior-piece*", "femur-posterior-piece*", "femur-chamfer-*", "femur-box-piece*", "femur-cut-cut", "cartilage-anterior-piece", "cartilage-posterior-piece", "cartilage-chamfer-*"], &["tibia", "patella", "cartilage-tibia-*", "cartilage-patella"], &field, &MUSCLES, &["retractor-medial", "retractor-lateral", "guide-four", "pins-four", "saw-four*", "bowl"]]),
                camera,
                seconds: 18.5,
                once: true,
                still: 16.5,
                motion: Self::tracks(m),
                cuts,
                sprays,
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
            let camera = self.surgeon(0.3, 0.95, 580., v3(0., -18., -10.));
            let bowl = Self::bowl(&camera, 106., 64.);
            let outside = (bowl.o - camera.target) * 1.6;
            self.visit(&mut m, "bowl", bowl.rigid(), outside, [4.4, 5.8, 8.6, 10.]);
            self.into_bowl(&mut m, "tibial-slab", leg, t.world(v3(0., 5., 0.)), leg.q.rotate(t.y) * 40., t.y, &bowl, v3(0., -20., 0.), [5.9, 8.], [8.6, 10.], outside);
            let z0 = t.local(self.k.tools.pins.iter().find(|q| q.0 == "guide-tibia").unwrap().1).z - 19. - 6.;
            let start = t.o.dot(t.z) + z0;
            steps.push(Step {
                key: "tibial-cut".into(),
                show: with(&[&femur_done, &["tibia-cut*", "tibia-plug*", "tibia-slab*", "cartilage-tibia-*", "patella", "cartilage-patella"], &field, &MUSCLES, &["popliteal-artery", "popliteal-vein", "tibial-nerve", "retractor-*", "guide-tibia", "pins-tibia", "saw-tibia*", "bowl"]]),
                camera,
                seconds: 10.4,
                once: true,
                still: 4.,
                motion: Self::tracks(m),
                sprays: vec![Self::dust("tibia", &self.k.bones.tibia, p.tibial, t.o, -t.z, t.z + t.y * 0.5, [1.5, 4.6])],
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
            for (time, v) in [(0., 3.2), (0.7, 3.2), (2.7, 0.), (3.7, 0.), (5., 3.2)] {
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
                seconds: 5.,
                still: 3.2,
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
            for (time, d) in [(0., 0.), (6.4, 0.), (7.4, 1.), (10.6, 1.)] {
                self.at(&mut m, "guide", time, on(v3(0., -190., -30.) * d));
            }
            self.at(&mut m, "saw", 0., on(v3(60., 0., 0.)));
            self.saw(&mut m, 0.8, 3.6, pat.q.rotate(k.y), |u| on(v3(6. - 62. * u, 0., 0.)));
            self.at(&mut m, "saw", 4.8, on(v3(190., 0., 0.)));
            for (time, v) in [(0., v3(0., -260., -90.)), (7.2, v3(0., -260., -90.)), (8.8, v3(0., 0., -48.)), (9.8, V3::ZERO), (10.6, V3::ZERO)] {
                self.at(&mut m, "button", time, shift(k.dir(v)));
            }
            let start = -(k.world(v3((self.k.bones.patella.b.max.x - self.k.bones.patella.b.min.x) * 0.5 + 13., 0., 0.))).dot(k.x);
            let middle = pat.apply(k.o);
            let look = pat.q.rotate(-k.z);
            let camera = Self::cam(middle + (look + V3::X * 0.35 - V3::Y * 0.12).unit() * 440., middle + V3::X * 16., up, 25.);
            let bowl = Self::bowl(&camera, 92., 56.);
            let outside = (bowl.o - camera.target) * 1.7;
            self.visit(&mut m, "bowl", bowl.rigid(), outside, [3.8, 5., 7., 8.2]);
            self.into_bowl(&mut m, "patella-slab", pat, k.world(v3(0., 0., -4.)), look * 30., -k.z, &bowl, v3(0., -24., 0.), [4.8, 6.4], [7., 8.2], outside);
            steps.push(Step {
                key: "patella".into(),
                show: with(&[&femur_done, &tibia_done, &["patella-cut*", "patella-slab*", "cartilage-patella", "guide-patella", "saw-patella*", "trial-button", "bowl"], &field, &MUSCLES]),
                camera,
                seconds: 10.6,
                once: true,
                still: 10.4,
                motion: Self::tracks(m),
                sprays: vec![Self::dust("patella", &self.k.bones.patella, p.patellar, k.o, -k.x, k.x - k.z * 0.6, [1., 3.6])],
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
            for (time, q) in [(0., leg), (13., leg), (14.6, home), (15.4, home)] {
                self.at(&mut m, "tibia", time, q);
            }
            for (j, q) in [("patella", r.patella_everted(flex, evert)), ("flap-medial", r.flap(flex, true, FLAP, false)), ("flap-lateral", r.flap(flex, false, FLAP, false)), ("sleeve-medial", r.sleeve(flex, SLEEVE, false))] {
                self.at(&mut m, j, 0., q);
            }
            self.retractors(&mut m, flex, 0., 0.);
            let camera = self.surgeon(0.3, 0.85, 600., v3(0., -10., 0.));
            let toward = (camera.eye - camera.target).unit();
            // The gun runs over a cut surface and leaves a layer behind.
            let mut spread = |from: f32, to: f32, spots: &[V3]| {
                let gun = |at: V3| Frame::new(at + toward * 3., (toward * 0.7 - V3::X * 0.55 + f.z * 0.25).unit(), f.z).rigid();
                let out = toward * 130. - V3::X * 190.;
                self.at(&mut m, "hand", from - 0.8, Rigid { p: gun(spots[0]).p + out, ..gun(spots[0]) });
                for (i, q) in spots.iter().enumerate() {
                    self.at(&mut m, "hand", from + (to - from) * i as f32 / (spots.len() - 1) as f32, gun(*q));
                }
                let last = gun(spots[spots.len() - 1]);
                self.at(&mut m, "hand", to + 1., Rigid { p: last.p + out, ..last });
            };
            spread(0.8, 2.4, &[v3(-26., 1., 8.), v3(-20., 1., -8.), v3(0., 1., 6.), v3(20., 1., -8.), v3(26., 1., 8.)].map(|q| leg.apply(t.world(q))));
            let mid = (p.anterior + p.posterior) * 0.5;
            spread(4.6, 6.2, &[v3(-24., -1., mid + 12.), v3(-24., -1., mid - 12.), v3(-14., -1., mid + 14.), v3(22., -1., mid + 12.), v3(24., -1., mid - 12.)].map(|q| f.world(q)));
            // Each part waits outside the picture until its turn.
            for (j, dir, a, b) in [("tibial-tray", t.y * 56. + t.z * 20., 2.6, 4.2), ("insert", t.y * 34. + t.z * 74., 10.8, 12.4), ("button", p.patella.z * -46., 12., 13.4)] {
                let outside = dir + t.y * 120. + t.x * 230.;
                for (time, v) in [(0., outside), (a, outside), (a + (b - a) * 0.6, dir), (b, V3::ZERO)] {
                    self.at(&mut m, j, time, shift(v));
                }
            }
            // Three blows seat the femoral component: 4.5 mm of gap close in three steps.
            let blows = [8.6, 9.3, 10.];
            let open = |d: f32| shift(f.y * -d);
            for (time, d) in [(0., 260.), (6.2, 260.), (7.2, 40.), (7.8, 4.5)] {
                self.at(&mut m, "femoral-component", time, shift(f.y * -d + f.x * if d > 100. { 120. } else { 0. }));
            }
            for (time, d) in [(0., 330.), (6.8, 330.), (8., 13.5)] {
                self.at(&mut m, "tool", time, shift(f.y * -d + f.x * if d > 100. { 160. } else { 0. }));
            }
            let strike = |gap: f32, back: f32| Rigid { p: self.k.tools.strike - f.y * (9. + gap + back), ..Frame::new(V3::ZERO, -f.y, (V3::X * -0.9 + f.z * -0.4).cross(-f.y)).rigid() };
            self.at(&mut m, "mallet", 0., Rigid { p: strike(4.5, 60.).p - f.x * 300., ..strike(4.5, 60.) });
            self.at(&mut m, "mallet", 7.4, Rigid { p: strike(4.5, 60.).p - f.x * 300., ..strike(4.5, 60.) });
            for (i, hit) in blows.into_iter().enumerate() {
                let gap = 4.5 - 1.5 * i as f32;
                self.at(&mut m, "mallet", hit - 0.24, strike(gap, 52.));
                self.at_linear(&mut m, "mallet", hit, strike(gap, 0.));
                self.at(&mut m, "mallet", hit + 0.06, strike(gap - 1.5, 0.));
                for (j, extra) in [("femoral-component", 0.), ("tool", 9.)] {
                    self.at_linear(&mut m, j, hit, open(gap + extra));
                    self.at(&mut m, j, hit + 0.06, open(gap - 1.5 + extra));
                }
            }
            self.at(&mut m, "mallet", 11., Rigid { p: strike(0., 60.).p - f.x * 320., ..strike(0., 60.) });
            self.at(&mut m, "tool", 10.3, open(9.));
            self.at(&mut m, "tool", 11.4, shift(f.y * -300. + f.x * 160.));
            steps.push(Step {
                key: "final".into(),
                show: with(&[&femur_done, &["tibia-cut*", "patella-cut*", "implant-*", "cement-tibia", "cement-femur", "cement-patella", "cement-gun*", "impactor", "mallet*"], &field, &MUSCLES, &["retractor-medial", "retractor-lateral"]]),
                camera,
                seconds: 15.4,
                once: true,
                still: 12.7,
                motion: Self::tracks(m),
                fades: vec![Self::fade(&["cement-tibia"], &[[0.8, 0.], [2.4, 1.]]), Self::fade(&["cement-femur"], &[[4.6, 0.], [6.2, 1.]]), Self::fade(&["cement-patella"], &[[11., 0.], [12., 1.]])],
                labels: vec![Self::label("femoral-component", &["implant-femoral"]), Self::label("tibial-tray", &["implant-tray"]), Self::label("poly-insert", &["implant-insert"]), Self::label("cement", &["cement-tibia", "cement-femur", "cement-patella"])],
                ..Default::default()
            });
        }
        steps.push(Step {
            key: "check".into(),
            show: with(&[&femur_done, &["tibia-cut*", "patella-cut*", "implant-*", "cement-tibia", "cement-femur", "cement-patella", "lcl", "mcl", "extensor", "extensor-cuff", "fibula", "far-*", "axis-*"]]),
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
            for (time, flap, sleeve) in [(0., 40., 16.), (1.8, 40., 0.), (8.6, 40., 0.), (10.2, 0., 0.), (17., 0., 0.)] {
                self.at(&mut m, "tibia", time, leg);
                self.at(&mut m, "patella", time, pat);
                self.at(&mut m, "flap-medial", time, r.flap(flex, true, flap, true));
                self.at(&mut m, "flap-lateral", time, r.flap(flex, false, flap, true));
                self.at(&mut m, "sleeve-medial", time, r.sleeve(flex, sleeve, true));
            }
            let camera = Self::cam(v3(90., -20., 480.), v3(-2., 14., 16.), up, 26.);
            // First the capsule, then, with the skin back in the picture, the skin.
            let poses = [("tibia", leg), ("patella", pat), ("flap-medial", r.front(flex, true))];
            let moved = |deep: bool| -> Vec<[V3; 3]> {
                self.k.stitches(deep).into_iter().rev().map(|[at, across, up]| [Self::carry(at, if deep { r.extensor(at) } else { r.cover(at, true) }, &poses), across, up]).collect()
            };
            let shanks = v3(0.62, -0.34, 0.7).unit();
            let (each, deep, skin) = (0.4, 2., 10.6);
            let aside = |m: &mut Moves, time: f32| self.at(m, "hand", time, Rigid { p: v3(215., 10., 40.), ..Frame::new(V3::ZERO, shanks, V3::X).rigid() });
            aside(&mut m, 0.);
            aside(&mut m, 0.4);
            self.sew(&mut m, &moved(true), shanks, deep, each);
            aside(&mut m, deep + each * STITCHES as f32 + 1.2);
            aside(&mut m, skin - 1.3);
            self.sew(&mut m, &moved(false), shanks, skin, each);
            aside(&mut m, skin + each * STITCHES as f32 + 1.3);
            let mut fades = vec![
                Self::fade(&["capsule-*"], &[[0., 0.], [6.6, 0.], [8., 1.]]),
                Self::fade(&["fat-medial", "fat-lateral"], &[[0., 0.], [6.9, 0.], [8.3, 1.]]),
                Self::fade(&["skin-*"], &[[0., 0.], [7.2, 0.], [8.6, 1.]]),
                Self::fade(&["wound-line"], &[[0., 0.], [10., 0.], [10.4, 1.]]),
            ];
            // Stitches are numbered from below, and sewn from above.
            for i in 0..STITCHES {
                let n = STITCHES - 1 - i;
                for (name, from) in [(format!("deep-stitch-{n:02}"), deep), (format!("stitch-{n:02}"), skin)] {
                    let time = from + each * (i as f32 + 0.45);
                    fades.push(Self::fade(&[&name], &[[time, 0.], [time + 0.14, 1.]]));
                }
            }
            // Closer for the stitches, back for the whole leg at the end.
            let shots = vec![
                Self::shot(0., camera),
                Self::shot(3., Self::cam(v3(80., -20., 390.), v3(0., 16., 16.), up, 26.)),
                Self::shot(6.8, Self::cam(v3(80., -20., 400.), v3(0., 14., 16.), up, 26.)),
                Self::shot(9.6, camera),
                Self::shot(15., Self::cam(v3(90., -20., 500.), v3(-2., 12., 14.), up, 26.)),
                Self::shot(17., Self::cam(v3(150., -30., 820.), v3(-4., 0., 0.), up, 26.)),
            ];
            steps.push(Step {
                shots,
                key: "closure".into(),
                show: with(&[&femur_done, &["tibia-cut*", "patella-cut*", "implant-*", "wound-line", "stitch-*", "deep-stitch-*", "needle*", "retinaculum-lateral"], &field, &cover, &MUSCLES]),
                camera,
                seconds: 17.,
                once: true,
                still: 8.9,
                motion: Self::tracks(m),
                fades,
                labels: vec![Self::label("scar", &["wound-line", "stitch-*", "deep-stitch-*"]), Self::label("skin", &["skin-*"]), Self::label("tendon", &["capsule-*", "extensor", "extensor-cuff"])],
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
            let place = Frame::new(f.world(v3(s * if s > 0. { 35. } else { 39. }, 4., 4.)), f.y * 0.4 + f.z * 0.9, -f.y);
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
