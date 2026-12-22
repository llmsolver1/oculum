//! How the heart moves. Every number comes from `oculum-physiology`: chamber volumes set the
//! narrowing, the valve plane moves towards the apex, and the wall thickens because muscle
//! keeps its volume.
use super::parts::{Heart, Ring, Way};
use crate::emit::Tie;
use crate::field::Field;
use crate::solid::Solid;
use oculum_physiology::{CardiacCycle, CardiacState, Chamber, HeartSide, Valve};
use oculum_scene::format::Joint;
use oculum_scene::math::{Affine, Quat, Stretch, V3, smooth, v3};
use oculum_scene::script::Key;

/// Leaflets and cusps: part, ring it belongs to.
pub const FLAPS: [(&str, Valve); 11] = [
    ("mitral-anterior", Valve::Mitral), ("mitral-posterior", Valve::Mitral),
    ("tricuspid-anterior", Valve::Tricuspid), ("tricuspid-posterior", Valve::Tricuspid), ("tricuspid-septal", Valve::Tricuspid),
    ("aortic-front", Valve::Aortic), ("aortic-left", Valve::Aortic), ("aortic-right", Valve::Aortic),
    ("pulmonary-left", Valve::Pulmonary), ("pulmonary-right", Valve::Pulmonary), ("pulmonary-back", Valve::Pulmonary),
];
const PLAIN: [&str; 14] = ["body", "base-left", "base-right", "lv-in-0", "lv-in-1", "lv-in-2", "lv-out-0", "lv-out-1", "lv-out-2", "rv-0", "rv-1", "rv-2", "left-atrium", "right-atrium"];
/// Five places along each way of the blood, in the order of `Heart::ways`.
const BLOOD: [&str; 20] = [
    "right-in-0", "right-in-1", "right-in-2", "right-in-3", "right-in-4", "right-out-0", "right-out-1", "right-out-2", "right-out-3", "right-out-4",
    "left-in-0", "left-in-1", "left-in-2", "left-in-3", "left-in-4", "left-out-0", "left-out-1", "left-out-2", "left-out-3", "left-out-4",
];

/// Joints of the heart; those of the lung follow.
pub fn joint_count() -> u8 {
    (PLAIN.len() + FLAPS.len() + BLOOD.len()) as u8
}
pub fn joint(key: &str) -> u8 {
    let all = PLAIN.iter().copied().chain(FLAPS.iter().map(|f| f.0)).chain(BLOOD);
    all.into_iter().position(|k| k == key).unwrap_or_else(|| panic!("joint {key}")) as u8
}

/// Keeps the four largest shares. The fifth is taken off first, so the result has no steps.
fn four(mut w: Vec<(u8, f32)>) -> Tie {
    w.sort_by(|a, b| b.1.total_cmp(&a.1));
    let floor = w.get(4).map_or(0., |x| x.1);
    w.resize(4, (0, 0.));
    let s: f32 = w.iter().map(|x| (x.1 - floor).max(0.)).sum::<f32>().max(1e-6);
    (std::array::from_fn(|i| w[i].0), std::array::from_fn(|i| (w[i].1 - floor).max(0.) / s))
}
fn turned(y: V3, z: V3) -> Quat {
    let y = y.unit();
    let x = y.cross(z).unit();
    Quat::from_columns([x, y, x.cross(y)])
}

/// A leaflet or cusp: hinge and the way it swings.
#[derive(Clone, Copy, Debug)]
pub struct Flap {
    pub ring: Ring,
    pub hinge: V3,
    /// Turning about this axis closes a leaflet.
    pub axis: V3,
    /// From the middle of the ring to the flap.
    pub side: V3,
    /// Degrees from the shape in the atlas to closed, and to fully open.
    pub closed: f32,
    pub open: f32,
}

pub struct Rig {
    pub lv: Solid,
    outer: Solid,
    /// Veins that hold the right atrium in place.
    veins: Solid,
    /// Ventricles: middle of the inlet, direction to the apex, length.
    axis: [(V3, V3, f32); 2],
    /// From the left ventricle to the middle of the right one, and where the septum ends.
    towards_right: V3,
    septum: f32,
    /// Atria: middle, direction from the valve to the roof, length.
    atria: [(V3, V3, f32); 2],
    rings: [Ring; 4],
    pub flaps: Vec<(&'static str, Valve, Flap)>,
    pub ways: Vec<Way>,
    inner_radius: f32,
}

fn ring_of(rings: &[Ring; 4], v: Valve) -> Ring {
    rings[match v { Valve::Mitral => 0, Valve::Tricuspid => 1, Valve::Aortic => 2, Valve::Pulmonary => 3 }]
}

impl Rig {
    pub fn build(h: &Heart, cycle: &CardiacCycle) -> Rig {
        let along = |r: Ring, apex: V3| (r.at, (apex - r.at).unit(), (apex - r.at).len());
        let axis = [along(h.mitral, h.apex[0]), along(h.tricuspid, h.apex[1])];
        let middle = |s: &Solid| (s.b.min + s.b.max) * 0.5;
        let atrium = |s: &Solid, r: Ring| {
            // The roof is the point of the chamber furthest from its valve.
            let c = middle(s);
            let up = (c - r.at).unit();
            let far = s.dual(3.).v.into_iter().map(|p| (p - r.at).dot(up)).fold(0., f32::max);
            (c, up, far)
        };
        let (c, a, l) = axis[0];
        let right = middle(&h.rv) - c;
        let towards_right = (right - a * right.dot(a)).unit();
        let inner_radius = (h.lv.volume(1.) / (2. / 3. * std::f32::consts::PI * l)).sqrt();
        let _ = cycle;
        let rings = [h.mitral, h.tricuspid, h.aortic, h.pulmonary];
        let flaps = FLAPS.iter().map(|&(key, valve)| {
            let ring = ring_of(&rings, valve);
            let v = h.source.mesh(super::parts::atlas_name(key)).v;
            let height = |p: V3| (p - ring.at).dot(ring.out);
            let inlet = valve.is_inlet();
            let low = v.iter().map(|&p| height(p)).fold(f32::MAX, f32::min);
            let near: Vec<V3> = v.iter().copied().filter(|&p| height(p) < low + 5.).collect();
            let c = near.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / near.len() as f32);
            let side = { let q = c - ring.at; (q - ring.out * q.dot(ring.out)).unit() };
            // About this axis the free edge moves towards the middle of the ring.
            let axis = ring.out.cross(-side).unit();
            let hinge = if inlet { ring.at + side * ring.r } else { ring.at + side * (ring.r - 0.6) };
            (key, valve, Flap { ring, hinge, axis, side, closed: if inlet { 42. } else { 0. }, open: match key { "tricuspid-septal" => -4., "mitral-posterior" => -10., _ if inlet => -24., _ => 0. } })
        }).collect();
        // Chambers and wall as one body. In the atlas they are separate, with hairline gaps between
        // them, which are closed here.
        let all = Solid::all([&h.wall, &h.lv, &h.rv].map(Clone::clone));
        let outer: Solid = crate::cache::field("heart-outer-1", || {
            Field::from_fn(all.b.grow(8.), 1.2, |p| all.at(p)).map(|_, d| d - 2.).redistance().map(|_, d| d + 2.)
        }).into();
        let veins = Solid::all(["superior-vena-cava", "inferior-vena-cava"].map(|n| Solid::from(h.source.field(n, 0.7, 0.7))));
        Rig {
            ways: h.ways(),
            veins,
            lv: h.lv.clone(), outer, axis, towards_right, septum: inner_radius + 10.5,
            atria: [atrium(&h.la, h.mitral), atrium(&h.ra, h.tricuspid)], rings, flaps, inner_radius,
        }
    }

    /// Middle of the inlet, direction to the apex and length of a ventricle.
    pub fn axis(&self, side: usize) -> (V3, V3, f32) {
        self.axis[side]
    }
    pub fn joints(&self) -> Vec<Joint> {
        let mut out: Vec<Joint> = vec![];
        let up = |a: V3| turned(a, if a.z.abs() < 0.9 { V3::Z } else { V3::X });
        for key in PLAIN {
            let level = |side: usize, k: &str| { let (c, a, l) = self.axis[side]; c + a * (l * 0.5 * k.parse::<f32>().unwrap()) };
            let (pivot, axes) = match key {
                k if k.starts_with("lv-") => (level(0, &k[k.len() - 1..]), up(self.axis[0].1)),
                k if k.starts_with("rv-") => {
                    // On the septum, so that the outer wall moves towards it.
                    let (c, a, _) = self.axis[0];
                    let p = level(1, &k[3..]);
                    let foot = c + a * (p - c).dot(a);
                    (foot + self.towards_right * self.septum, turned(self.axis[1].1, self.towards_right))
                }
                "left-atrium" => (self.atria[0].0, up(self.atria[0].1)),
                "right-atrium" => (self.atria[1].0, up(self.atria[1].1)),
                _ => (V3::ZERO, Quat::ID),
            };
            out.push(Joint { key: key.into(), parent: None, pivot, axes });
        }
        for (key, valve, f) in &self.flaps {
            let parent = joint(if matches!(valve, Valve::Mitral | Valve::Aortic) { "base-left" } else { "base-right" });
            out.push(Joint { key: (*key).into(), parent: Some(parent), pivot: f.hinge, axes: turned(f.ring.out, f.side) });
        }
        for (i, key) in BLOOD.into_iter().enumerate() {
            let (at, dir, _) = self.ways[i / 5].places[i % 5];
            out.push(Joint { key: key.into(), parent: None, pivot: at, axes: up(dir) });
        }
        out
    }

    // ---- which joints move a point

    /// Shares of the three levels of a ventricle.
    fn levels(&self, side: usize, p: V3) -> [f32; 3] {
        let (c, a, l) = self.axis[side];
        let u = ((p - c).dot(a) / l).clamp(0., 1.) * 2.;
        [(1. - u).max(0.), 1. - (u - 1.).abs(), (u - 1.).max(0.)]
    }
    /// Ventricular muscle and what is attached to it.
    pub fn ventricle(&self, p: V3) -> Tie {
        let (l, out) = (self.lv.at(p).max(0.), (-self.outer.at(p)).max(0.));
        // 0 at the lining, 1 at the outer surface.
        // Where there is no wall, at the valves, both are close: the lining counts.
        let depth = l / (l + out).max(6.);
        // The septum belongs to the left ventricle; only the free wall of the right one is its own.
        let (c, a, _) = self.axis[0];
        let q = p - c;
        let right = smooth((l - 11.) / 11.) * smooth(((q - a * q.dot(a)).dot(self.towards_right) - 4.) / 18.);
        let mut w = vec![];
        for (i, s) in self.levels(0, p).into_iter().enumerate() {
            w.push((joint("lv-in-0") + i as u8, s * (1. - depth) * (1. - right)));
            w.push((joint("lv-out-0") + i as u8, s * depth * (1. - right)));
        }
        for (i, s) in self.levels(1, p).into_iter().enumerate() {
            w.push((joint("rv-0") + i as u8, s * right));
        }
        // Muscle around the root of a great vessel moves with that vessel.
        let near = |r: Ring| 1. - smooth(((p - r.at).len() - 15.) / 13.);
        let (ao, pu) = (near(self.rings[2]), near(self.rings[3]));
        let (ao, pu) = (ao / (ao + pu).max(1.), pu / (ao + pu).max(1.));
        for x in &mut w {
            x.1 *= 1. - ao - pu;
        }
        w.push((joint("base-left"), ao));
        w.push((joint("base-right"), pu));
        four(w)
    }
    /// Wall of an atrium: held at the roof by its veins, drawn down by the valve plane.
    pub fn atrium(&self, side: usize, p: V3) -> Tie {
        let (_, up, long) = self.atria[side];
        let u = ((p - self.rings[side].at).dot(up) / long).clamp(0., 1.);
        // The mouths of the veins do not move.
        let held = if side == 1 { 1. - smooth((self.veins.at(p) - 1.) / 17.) } else { 0. };
        let (base, roof) = ((1. - u / 0.45).max(0.) * (1. - held), ((u - 0.55) / 0.45).max(0.) * (1. - held) + held);
        four(vec![(joint(["base-left", "base-right"][side]), base), (joint("body"), roof), (joint(["left-atrium", "right-atrium"][side]), 1. - base - roof)])
    }
    /// A great vessel: its root moves with the valve plane, the rest stays.
    pub fn vessel(&self, valve: Valve, p: V3) -> Tie {
        let r = ring_of(&self.rings, valve);
        let w = 1. - smooth(((p - r.at).len() - 16.) / 40.);
        let base = joint(if matches!(valve, Valve::Mitral | Valve::Aortic) { "base-left" } else { "base-right" });
        four(vec![(base, w), (joint("body"), 1. - w)])
    }
    /// A leaflet hangs from its ring; its cords end in the papillary muscles.
    pub fn flap(&self, key: &'static str, p: V3) -> Tie {
        let (_, valve, f) = self.flaps.iter().find(|x| x.0 == key).unwrap();
        let base = joint(if matches!(valve, Valve::Mitral | Valve::Aortic) { "base-left" } else { "base-right" });
        if !valve.is_inlet() {
            // Held at the wall, free towards the middle of the vessel.
            let q = p - f.ring.at;
            let inward = 1. - (q - f.ring.out * q.dot(f.ring.out)).len() / f.ring.r;
            let free = smooth((inward - 0.02) / 0.2);
            return four(vec![(base, 1. - free), (joint(key), free)]);
        }
        let h = (p - f.ring.at).dot(f.ring.out);
        // The base of a leaflet lies at the ring; what reaches inwards from there swings as well.
        let q = p - f.ring.at;
        let inward = 1. - (q - f.ring.out * h).len() / f.ring.r;
        let (free, cord) = (smooth((h - 1.) / 5.).max(smooth((inward - 0.04) / 0.16)), smooth((h - 17.) / 15.));
        let mut w = vec![(base, 1. - free), (joint(key), free * (1. - cord))];
        let (joints, shares) = self.ventricle(p);
        w.extend(joints.into_iter().zip(shares).map(|(j, s)| (j, s * free * cord)));
        four(w)
    }
    /// Blood hangs on the two nearest places of its way.
    pub fn blood(&self, way: usize, p: V3) -> Tie {
        let w = &self.ways[way];
        let at = w.reach(p);
        let i = w.places.iter().rposition(|x| x.2 <= at).unwrap_or(0).min(w.places.len() - 2);
        let k = smooth(((at - w.places[i].2) / (w.places[i + 1].2 - w.places[i].2)).clamp(0., 1.));
        let j = joint(BLOOD[way * 5]) + i as u8;
        four(vec![(j, 1. - k), (j + 1, k)])
    }
    /// The tissue around a place of a way.
    fn around(&self, way: &Way, place: usize) -> Tie {
        let p = way.places[place].0;
        match (way.outlet, place) {
            (false, 0 | 1) => self.atrium(way.side, p),
            (false, 2) => ([joint(["base-left", "base-right"][way.side]), 0, 0, 0], [1., 0., 0., 0.]),
            (true, 2..) => self.vessel([Valve::Aortic, Valve::Pulmonary][way.side], p),
            _ => self.ventricle(p),
        }
    }
    /// Thickness of the blood at each place, 1 for a full chamber. What is drawn follows the volume
    /// that moves with a beat; the rest that always stays is a thin remainder.
    fn thickness(&self, way: &Way, cycle: &CardiacCycle, seconds: f64) -> [f32; 5] {
        let s = cycle.at(seconds);
        let side = [HeartSide::Left, HeartSide::Right][way.side];
        let (ventricle, atrium) = if way.side == 0 { (Chamber::LeftVentricle, Chamber::LeftAtrium) } else { (Chamber::RightVentricle, Chamber::RightAtrium) };
        let (inlet, outlet) = if way.side == 0 { (Valve::Mitral, Valve::Aortic) } else { (Valve::Tricuspid, Valve::Pulmonary) };
        let moments = |c: Chamber| (0..60).map(move |i| cycle.at(cycle.period_s() * i as f64 / 60.).volume(c));
        let (least, most) = moments(ventricle).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let fill = (((s.volume(ventricle) - least) / (most - least)) as f32).clamp(0., 1.);
        let room = moments(atrium).fold(0., f64::max);
        let full = |x: f32, rest: f32| rest + (1. - rest) * x.clamp(0., 1.).sqrt();
        let lower = full((fill - 0.12) / 0.88, 0.1);
        if !way.outlet {
            let mean = s.stroke_ml() / cycle.period_s();
            return [
                (0.8 + 0.1 * (s.venous_return(side) / mean) as f32).min(1.),
                (s.volume(atrium) / room).sqrt() as f32,
                0.05 + 0.95 * s.opening(inlet) as f32,
                full(fill * 1.6, 0.1),
                lower,
            ];
        }
        // Blood in the vessel swells with ejection and runs off afterwards.
        let t = cycle.timing();
        let swollen = |late: f64| {
            let now = (seconds - late).rem_euclid(cycle.period_s());
            if now < t.ejection { ((now + cycle.period_s() - t.relaxation) / -0.28).exp() }
            else if now < t.relaxation { let u = (now - t.ejection) / (t.relaxation - t.ejection); (1. - (1. - u).powi(3)).max(((now + cycle.period_s() - t.relaxation) / -0.28).exp()) }
            else { ((now - t.relaxation) / -0.28).exp() }
        } as f32;
        [lower, full(fill * 1.25, 0.1), 0.05 + 0.95 * s.opening(outlet) as f32, 0.42 + 0.58 * swollen(0.), 0.5 + 0.5 * swollen(0.05)]
    }

    // ---- where each joint is at a moment of the beat

    /// Where the joints are for a set of keys.
    pub fn poses(&self, joints: &[Joint], keys: &[(&'static str, Key)]) -> Vec<Affine> {
        let mut out: Vec<Affine> = vec![];
        for j in joints {
            let k = keys.iter().find(|k| k.0 == j.key).map(|k| k.1);
            let own = k.map_or(Affine::ID, |k| {
                let q = k.turn.map_or(Quat::ID, |[x, y, z, d]| Quat::axis_deg(v3(x, y, z), d));
                Affine::about(j.pivot, q, Stretch::along(j.axes, V3::from(k.stretch.unwrap_or([1.; 3]))), k.shift)
            });
            out.push(j.parent.map_or(own, |p| out[p as usize].then_inner(own)));
        }
        out
    }
    /// All keys of a moment. Blood goes where the tissue around it goes.
    pub fn keys(&self, joints: &[Joint], cycle: &CardiacCycle, seconds: f64, t: f32) -> Vec<(&'static str, Key)> {
        let mut out = self.tissue(&cycle.at(seconds), t);
        let poses = self.poses(joints, &out);
        for (i, way) in self.ways.iter().enumerate() {
            let thick = self.thickness(way, cycle, seconds);
            for (k, wide) in thick.into_iter().enumerate() {
                let p = way.places[k].0;
                let shift = carried(&poses, self.around(way, k), p) - p;
                out.push((BLOOD[i * 5 + k], Key { t, shift, stretch: Some([wide, 1., wide]), linear: true, turn: None }));
            }
        }
        out
    }
    fn tissue(&self, s: &CardiacState, t: f32) -> Vec<(&'static str, Key)> {
        let key = |shift: V3, turn: Option<[f32; 4]>, stretch: Option<[f32; 3]>| Key { t, turn, shift, stretch, linear: true };
        let (left, right) = (s.wall(HeartSide::Left), s.wall(HeartSide::Right));
        let (_, a, _) = self.axis[0];
        let (_, b, _) = self.axis[1];
        // This heart is a little shorter than the one the cycle was measured on.
        let descent = |side: usize, long: f64| self.axis[side].2 * (1. - long as f32);
        let (dl, dr) = (descent(0, left.ventricle.long), descent(1, right.ventricle.long));
        let c = s.contraction() as f32;
        let mut out = vec![("base-left", key(a * dl, None, None)), ("base-right", key(b * dr, None, None))];
        // Wall thickness at rest gives the outer radius; both change with the beat.
        let thin = 10f32;
        let rest = self.inner_radius + thin;
        let grown = left.wall_mm as f32 / 8. * thin;
        for level in 0..3 {
            let fixed = level as f32 * 0.5;
            // The ring of the valve narrows little, the middle most.
            let share = [0.35, 1.12, 1.][level];
            let inner = 1. - (1. - left.ventricle.radial as f32) * share;
            let outer = 1. - (1. - (self.inner_radius * left.ventricle.radial as f32 + grown) / rest) * share;
            // Seen from the apex, the tip turns against the clock and the base with it.
            let twist = [-3.5, 2.5, 9.][level] * c;
            let turn = Some([a.x, a.y, a.z, twist]);
            let shift = a * (dl * (1. - fixed));
            out.push((["lv-in-0", "lv-in-1", "lv-in-2"][level], key(shift, turn, Some([inner, 1., inner]))));
            out.push((["lv-out-0", "lv-out-1", "lv-out-2"][level], key(shift, turn, Some([outer, 1., outer]))));
            // The right free wall comes towards the septum like a bellows.
            let v = right.ventricle;
            let across = 1. - (1. - (v.radial * v.radial) as f32 / 0.95) * [0.45, 1.15, 0.8][level];
            let follow = self.towards_right * (rest * (outer - 1.));
            out.push((["rv-0", "rv-1", "rv-2"][level], key(b * (dr * (1. - fixed)) + follow, None, Some([0.95 + 0.05 * v.radial as f32, 1., across]))));
        }
        for (name, w, d, axis) in [("left-atrium", left, dl, a), ("right-atrium", right, dr, b)] {
            let r = w.atrium.radial as f32;
            out.push((name, key(axis * (d * 0.45), None, Some([r, 1., r]))));
        }
        for (name, valve, f) in &self.flaps {
            let o = s.opening(*valve) as f32;
            out.push((name, if valve.is_inlet() {
                // Opening, a leaflet folds back against the wall.
                key(V3::ZERO, Some([f.axis.x, f.axis.y, f.axis.z, f.closed + (f.open - f.closed) * o]), Some([1., 1., 1. - 0.6 * o]))
            } else {
                // An open cusp lies against the wall.
                key(f.ring.out * (0.18 * f.ring.r * o), None, Some([1., 1. + 0.1 * o, 1. - 0.86 * o]))
            }));
        }
        out
    }
}

/// A point carried by the joints of a frame.
pub fn carried(joints: &[Affine], (j, w): Tie, p: V3) -> V3 {
    (0..4).fold(v3(0., 0., 0.), |s, i| s + joints[j[i] as usize].apply(p) * w[i])
}
