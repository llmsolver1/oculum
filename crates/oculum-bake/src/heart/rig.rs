//! How the heart moves. Every number comes from `oculum-physiology`: chamber volumes set the
//! narrowing, the valve plane moves towards the apex, and the wall thickens because muscle
//! keeps its volume.
use super::parts::{Heart, Ring};
use crate::emit::Tie;
use crate::solid::Solid;
use oculum_physiology::{CardiacCycle, CardiacState, HeartSide, Valve};
use oculum_scene::format::Joint;
use oculum_scene::math::{Quat, V3, smooth, v3};
use oculum_scene::script::Key;

/// Leaflets and cusps: part, ring it belongs to.
pub const FLAPS: [(&str, Valve); 11] = [
    ("mitral-anterior", Valve::Mitral), ("mitral-posterior", Valve::Mitral),
    ("tricuspid-anterior", Valve::Tricuspid), ("tricuspid-posterior", Valve::Tricuspid), ("tricuspid-septal", Valve::Tricuspid),
    ("aortic-front", Valve::Aortic), ("aortic-left", Valve::Aortic), ("aortic-right", Valve::Aortic),
    ("pulmonary-left", Valve::Pulmonary), ("pulmonary-right", Valve::Pulmonary), ("pulmonary-back", Valve::Pulmonary),
];
const PLAIN: [&str; 14] = ["body", "base-left", "base-right", "lv-in-0", "lv-in-1", "lv-in-2", "lv-out-0", "lv-out-1", "lv-out-2", "rv-0", "rv-1", "rv-2", "left-atrium", "right-atrium"];
const NECKS: [(&str, Valve); 4] = [("neck-mitral", Valve::Mitral), ("neck-tricuspid", Valve::Tricuspid), ("neck-aortic", Valve::Aortic), ("neck-pulmonary", Valve::Pulmonary)];

pub fn joint(key: &str) -> u8 {
    let all = PLAIN.iter().copied().chain(FLAPS.iter().map(|f| f.0)).chain(NECKS.iter().map(|n| n.0));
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
    pub rv: Solid,
    outer: Solid,
    /// Ventricles: middle of the inlet, direction to the apex, length.
    axis: [(V3, V3, f32); 2],
    /// From the left ventricle to the middle of the right one, and where the septum ends.
    towards_right: V3,
    septum: f32,
    /// Atria: middle, direction from the valve to the roof, length.
    atria: [(V3, V3, f32); 2],
    rings: [Ring; 4],
    pub flaps: Vec<(&'static str, Valve, Flap)>,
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
            let hinge = if inlet { ring.at + side * ring.r } else { ring.at + side * ring.r + ring.out * low };
            (key, valve, Flap { ring, hinge, axis, side, closed: if inlet { 42. } else { 0. }, open: if inlet { -14. } else { 0. } })
        }).collect();
        let outer = Solid::all([&h.wall, &h.lv, &h.rv].map(Clone::clone));
        Rig {
            lv: h.lv.clone(), rv: h.rv.clone(), outer, axis, towards_right, septum: inner_radius + 10.5,
            atria: [atrium(&h.la, h.mitral), atrium(&h.ra, h.tricuspid)], rings, flaps, inner_radius,
        }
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
        for (key, valve) in NECKS {
            let r = ring_of(&self.rings, valve);
            let parent = joint(if matches!(valve, Valve::Mitral | Valve::Aortic) { "base-left" } else { "base-right" });
            out.push(Joint { key: key.into(), parent: Some(parent), pivot: r.at, axes: up(r.out) });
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
        let depth = l / (l + out + 1e-3);
        // The septum belongs to the left ventricle; only the free wall of the right one is its own.
        let right = smooth((l - 12.) / 9.);
        let mut w = vec![];
        for (i, s) in self.levels(0, p).into_iter().enumerate() {
            w.push((joint("lv-in-0") + i as u8, s * (1. - depth) * (1. - right)));
            w.push((joint("lv-out-0") + i as u8, s * depth * (1. - right)));
        }
        for (i, s) in self.levels(1, p).into_iter().enumerate() {
            w.push((joint("rv-0") + i as u8, s * right));
        }
        four(w)
    }
    /// Wall of an atrium: held at the roof by its veins, drawn down by the valve plane.
    pub fn atrium(&self, side: usize, p: V3) -> Tie {
        let (_, up, long) = self.atria[side];
        let u = ((p - self.rings[side].at).dot(up) / long).clamp(0., 1.);
        let (base, roof) = ((1. - u / 0.45).max(0.), ((u - 0.55) / 0.45).max(0.));
        four(vec![(joint(["base-left", "base-right"][side]), base), (joint("body"), roof), (joint(["left-atrium", "right-atrium"][side]), 1. - base - roof)])
    }
    /// A great vessel: its root moves with the valve plane, the rest stays.
    pub fn vessel(&self, valve: Valve, p: V3) -> Tie {
        let r = ring_of(&self.rings, valve);
        let w = 1. - smooth(((p - r.at).dot(r.out) - 4.) / 46.);
        let base = joint(if matches!(valve, Valve::Mitral | Valve::Aortic) { "base-left" } else { "base-right" });
        four(vec![(base, w), (joint("body"), 1. - w)])
    }
    /// A leaflet hangs from its ring; its cords end in the papillary muscles.
    pub fn flap(&self, key: &'static str, p: V3) -> Tie {
        let (_, valve, f) = self.flaps.iter().find(|x| x.0 == key).unwrap();
        let base = joint(if matches!(valve, Valve::Mitral | Valve::Aortic) { "base-left" } else { "base-right" });
        if !valve.is_inlet() {
            return four(vec![(joint(key), 1.)]);
        }
        let h = (p - f.ring.at).dot(f.ring.out);
        let (free, cord) = (smooth((h - 1.) / 5.), smooth((h - 17.) / 15.));
        let mut w = vec![(base, 1. - free), (joint(key), free * (1. - cord))];
        let (joints, shares) = self.ventricle(p);
        w.extend(joints.into_iter().zip(shares).map(|(j, s)| (j, s * free * cord)));
        four(w)
    }
    /// Blood moves with the chamber it is in, and is pinched off where a valve closes.
    pub fn blood(&self, side: usize, p: V3) -> Tie {
        let (inlet, outlet) = (self.rings[side], self.rings[side + 2]);
        let near = |r: Ring| { let q = p - r.at; 1. - smooth((q.dot(r.out).abs() - 3.) / 11.) };
        let (a, b) = (near(inlet), near(outlet) * (1. - near(inlet)));
        let below = smooth(((p - inlet.at).dot(inlet.out) + 2.) / 4.);
        let beyond = smooth(((p - outlet.at).dot(outlet.out) + 2.) / 4.);
        let mut w = vec![(joint(["neck-mitral", "neck-tricuspid"][side]), a), (joint(["neck-aortic", "neck-pulmonary"][side]), b)];
        let rest = 1. - a - b;
        let mut add = |t: Tie, k: f32| w.extend(t.0.into_iter().zip(t.1).map(|(j, s)| (j, s * k * rest)));
        add(self.atrium(side, p), 1. - below);
        add(self.vessel([Valve::Aortic, Valve::Pulmonary][side], p), below * beyond);
        add(self.ventricle(p), below * (1. - beyond));
        // The same joint can come from two lists.
        let mut sum: Vec<(u8, f32)> = vec![];
        for (j, s) in w {
            match sum.iter_mut().find(|x| x.0 == j) {
                Some(x) => x.1 += s,
                None => sum.push((j, s)),
            }
        }
        four(sum)
    }

    // ---- where each joint is at a moment of the beat

    pub fn keys(&self, s: &CardiacState, t: f32) -> Vec<(&'static str, Key)> {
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
                key(V3::ZERO, Some([f.axis.x, f.axis.y, f.axis.z, f.closed + (f.open - f.closed) * o]), None)
            } else {
                // An open cusp lies against the wall.
                key(V3::ZERO, None, Some([1., 1. + 0.12 * o, 1. - 0.72 * o]))
            }));
        }
        for (name, valve) in NECKS {
            let o = s.opening(valve) as f32;
            let wide = 0.06 + 0.94 * o;
            out.push((name, key(V3::ZERO, None, Some([wide, 1., wide]))));
        }
        out
    }
}

/// A point carried by the joints of a frame.
pub fn carried(joints: &[oculum_scene::math::Affine], (j, w): Tie, p: V3) -> V3 {
    (0..4).fold(v3(0., 0., 0.), |s, i| s + joints[j[i] as usize].apply(p) * w[i])
}
