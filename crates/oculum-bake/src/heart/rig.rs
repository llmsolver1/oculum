//! How the heart moves. Every number comes from `oculum-physiology`: chamber volumes set the
//! narrowing, the valve plane moves towards the apex, and the wall thickens because muscle
//! keeps its volume.
use super::parts::{Heart, Ring, Way};
use crate::emit::Tie;
use crate::field::{Bounds, Field};
use crate::solid::Solid;
use crate::surface::Mesh;
use oculum_physiology::{CardiacCycle, CardiacState, Chamber, HeartSide, Valve};
use oculum_scene::format::Joint;
use oculum_scene::math::{Affine, Quat, Stretch, V3, smooth, v3};
use oculum_scene::script::Key;
use rayon::prelude::*;
use std::sync::Arc;

/// Leaflets and cusps: part, ring it belongs to.
pub const FLAPS: [(&str, Valve); 11] = [
    ("mitral-anterior", Valve::Mitral), ("mitral-posterior", Valve::Mitral),
    ("tricuspid-anterior", Valve::Tricuspid), ("tricuspid-posterior", Valve::Tricuspid), ("tricuspid-septal", Valve::Tricuspid),
    ("aortic-front", Valve::Aortic), ("aortic-left", Valve::Aortic), ("aortic-right", Valve::Aortic),
    ("pulmonary-left", Valve::Pulmonary), ("pulmonary-right", Valve::Pulmonary), ("pulmonary-back", Valve::Pulmonary),
];
const PLAIN: [&str; 16] = ["body", "base-left", "base-right", "lv-in-0", "lv-in-1", "lv-in-2", "lv-out-0", "lv-out-1", "lv-out-2", "rv-0", "rv-1", "rv-2", "la-in", "la-out", "ra-in", "ra-out"];
/// Places that set the thickness of the blood, first on the right, then on the left. `PLACES` says
/// where they lie. Blood on the two sides of a valve has a joint each, so that it can part.
const BLOOD: [&str; 18] = [
    "right-above-inlet", "right-below-inlet", "right-upper", "right-deep", "right-tract", "right-below-outlet", "right-above-outlet", "right-root", "right-vessel",
    "left-above-inlet", "left-below-inlet", "left-upper", "left-deep", "left-tract", "left-below-outlet", "left-above-outlet", "left-root", "left-vessel",
];
/// Way within a side (see `Heart::ways`) and place on it, for each of the nine.
const PLACES: [(usize, usize); 9] = [(0, 2), (1, 0), (1, 1), (1, 2), (2, 1), (2, 2), (3, 0), (3, 1), (3, 2)];
/// Moments of the beat for which the shape of the walls is worked out.
const MOMENTS: usize = 64;
/// Share of the calculated emptying that the left and the right atrium are given. Held by veins and
/// aorta, the walls of the atlas would fold if they went all the way.
const EMPTIES: [f32; 2] = [0.925, 0.89];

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
    /// Closed, a leaflet is this much flatter and longer than in the atlas.
    pub shut: [f32; 2],
}

#[derive(Clone)]
pub struct Rig {
    pub lv: Solid,
    rv: Solid,
    outer: Solid,
    /// Middle of the left cavity at its three levels.
    middles: [V3; 3],
    /// Through the beat: thickness of the left wall against that of the cycle, so that the muscle
    /// keeps its volume.
    swell: Vec<f32>,
    /// Share by which the outer surface of the right free wall stays behind its lining, so that it
    /// gets as thick as the cycle says.
    lag: f32,
    /// Through the beat: width of the lining and of the outer surface of the left and the right atrium.
    atria_width: Vec<[f32; 4]>,
    /// Cavities of the atria, and both with their walls.
    rooms: [Solid; 2],
    atria_outer: Solid,
    /// Middle of the wall between the atria, and from there to the right one.
    between: (V3, V3),
    /// The upper cava holds the right atrium in place; the lower one gives way.
    upper_cava: Solid,
    lower_cava: Solid,
    aorta: Solid,
    /// See `hold`.
    held: Arc<Shares>,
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

/// Joint that carries the ring of a valve.
pub fn base_of(v: Valve) -> &'static str {
    if matches!(v, Valve::Mitral | Valve::Aortic) { "base-left" } else { "base-right" }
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
        let rings = [h.mitral, h.tricuspid, h.aortic, h.pulmonary];
        let mut flaps: Vec<(&'static str, Valve, Flap)> = FLAPS.iter().map(|&(key, valve)| {
            let ring = ring_of(&rings, valve);
            let v = h.source.mesh(super::parts::atlas_name(key)).v;
            let height = |p: V3| (p - ring.at).dot(ring.out);
            let inlet = valve.is_inlet();
            let low = v.iter().map(|&p| height(p)).fold(f32::MAX, f32::min);
            let near: Vec<V3> = v.iter().copied().filter(|&p| !inlet || height(p) < low + 5.).collect();
            let c = near.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / near.len() as f32);
            let side = { let q = c - ring.at; (q - ring.out * q.dot(ring.out)).unit() };
            // About this axis the free edge moves towards the middle of the ring.
            let axis = ring.out.cross(-side).unit();
            let hinge = if inlet { ring.at + side * ring.r } else { ring.at + side * (ring.r - 0.6) };
            (key, valve, Flap { ring, hinge, axis, side, closed: if inlet { 42. } else { 0. }, open: match key { "tricuspid-septal" => -4., "mitral-posterior" => -10., _ if inlet => -24., _ => 0. }, shut: [1.; 2] })
        }).collect();
        // The three cusps of an outlet valve share its ring evenly. The atlas gives their order and
        // how they are turned.
        for valve in [Valve::Aortic, Valve::Pulmonary] {
            let ring = ring_of(&rings, valve);
            let x = ring.out.cross(V3::Z).unit();
            let y = ring.out.cross(x);
            let mut own: Vec<(usize, f32)> = flaps.iter().enumerate().filter(|(_, f)| f.1 == valve).map(|(i, f)| (i, f.2.side.dot(y).atan2(f.2.side.dot(x)))).collect();
            own.sort_by(|a, b| a.1.total_cmp(&b.1));
            let third = std::f32::consts::TAU / 3.;
            let (s, c) = own.iter().enumerate().fold((0., 0.), |(s, c), (k, (_, a))| { let d = a - k as f32 * third; (s + d.sin(), c + d.cos()) });
            let first = s.atan2(c);
            for (k, (i, was)) in own.into_iter().enumerate() {
                let a = first + k as f32 * third;
                let side = x * a.cos() + y * a.sin();
                println!("{}: {:.0}° in the atlas, {:.0}° here, towards {:.1} {:.1} {:.1}", flaps[i].0, was.to_degrees(), a.to_degrees(), side.x, side.y, side.z);
                let f = &mut flaps[i].2;
                (f.side, f.axis, f.hinge) = (side, ring.out.cross(-side).unit(), ring.at + side * (ring.r - 0.6));
            }
        }
        // Chambers and wall as one body. In the atlas they are separate, with hairline gaps between
        // them, which are closed here.
        // The right cavity counts as outside: the septum is a wall like any other.
        let all = Solid::all([&h.wall, &h.lv].map(Clone::clone));
        let outer: Solid = crate::cache::field("heart-outer-2", || {
            Field::from_fn(all.b.grow(8.), 1.2, |p| all.at(p)).map(|_, d| d - 2.).redistance().map(|_, d| d + 2.)
        }).into();
        let [upper_cava, lower_cava, aorta] = ["superior-vena-cava", "inferior-vena-cava", "ascending-aorta"].map(|n| Solid::from(h.source.field(n, 0.7, 0.7)));
        let atria_walls = [0, 1].map(|side| h.atrium_wall(side));
        let atria_outer = Solid::all([h.la.clone(), h.ra.clone(), atria_walls[0].clone(), atria_walls[1].clone()]);
        // Where both cavities are near.
        let between = {
            let b = h.la.b.grow(4.).clip(h.ra.b.grow(4.));
            let (mut sum, mut n) = (V3::ZERO, 0f32);
            let size = b.max - b.min;
            for i in 0..(size.x.max(0.) * size.y.max(0.) * size.z.max(0.) / 8.) as usize {
                let k = [size.x, size.y].map(|v| (v / 2.) as usize + 1);
                let p = b.min + v3((i % k[0]) as f32, (i / k[0] % k[1]) as f32, (i / k[0] / k[1]) as f32) * 2.;
                if h.la.at(p) < 4.5 && h.ra.at(p) < 4.5 {
                    sum = sum + p;
                    n += 1.;
                }
            }
            let up = (middle(&h.ra) - h.tricuspid.at).unit();
            let d = middle(&h.ra) - middle(&h.la);
            (sum * (1. / n.max(1.)), (d - up * d.dot(up)).unit())
        };
        println!("between the atria: {:?}", between);
        // Each level narrows towards the middle of the cavity there.
        let middles = [0.1, 0.5, 0.88].map(|at| {
            let (mut sum, mut n) = (V3::ZERO, 0f32);
            let (x, y) = { let x = a.cross(V3::Z).unit(); (x, a.cross(x)) };
            for i in -40..=40 {
                for j in -40..=40 {
                    let p = c + a * (l * at) + x * i as f32 + y * j as f32;
                    if h.lv.at(p) < 0. {
                        sum = sum + p;
                        n += 1.;
                    }
                }
            }
            sum * (1. / n.max(1.))
        });
        let mut rig = Rig {
            rv: h.rv.clone(), middles, atria_width: vec![[1.; 4]; MOMENTS], swell: vec![1.; MOMENTS], lag: 0.45,
            rooms: [h.la.clone(), h.ra.clone()], atria_outer, between, upper_cava, lower_cava, aorta, held: Arc::default(),
            ways: h.ways(),
            lv: h.lv.clone(), outer, axis, towards_right, septum: inner_radius + 10.5,
            atria: [atrium(&h.la, h.mitral), atrium(&h.ra, h.tricuspid)], rings, flaps, inner_radius,
        };
        rig.keep_muscle(h, cycle);
        rig.held = Arc::new(Shares::new(rig.atria_outer.b.union(rig.lower_cava.b).grow(8.), &|p| rig.hold(p)));
        rig.fill_atria(&atria_walls, cycle);
        rig.shut_inlets(h, cycle);
        rig
    }
    /// Points on the lining of the right free wall, each with one on its outer surface.
    pub fn right_wall(&self) -> Vec<(V3, V3)> {
        let (c, a, _) = self.axis[0];
        let (c1, a1, l1) = self.axis[1];
        let mut out = vec![];
        for level in [0.35, 0.5, 0.65] {
            let p = c1 + a1 * (l1 * level);
            let left = c + a * (p - c).dot(a);
            let across = { let d = p - left; (d - a * d.dot(a)).unit() };
            for tilt in [-24f32, -12., 0., 12., 24.] {
                let d = Quat::axis_deg(a, tilt).rotate(across);
                let line = |from: V3, f: &dyn Fn(V3) -> bool| (0..300).map(|k| from + d * (k as f32 * 0.3)).find(|&p| f(p));
                let Some(s) = line(left, &|p| self.rv.at(p) < 0.) else { continue };
                let Some(w0) = line(s + d * 2., &|p| self.rv.at(p) > 0.) else { continue };
                let Some(w1) = line(w0 + d * 0.6, &|p| self.outer.at(p) > 0.) else { continue };
                if (1.5..18.).contains(&(w1 - w0).len()) {
                    out.push((w0, w1));
                }
            }
        }
        out
    }
    /// Muscle cannot be compressed: finds how thick the walls have to get.
    fn keep_muscle(&mut self, h: &Heart, cycle: &CardiacCycle) {
        let joints = self.joints();
        let (rest, end) = (cycle.at(0.), cycle.at(cycle.timing().relaxation));
        let want = (end.wall(HeartSide::Right).wall_mm / rest.wall(HeartSide::Right).wall_mm) as f32;
        let wall = self.right_wall();
        let mesh = h.wall.dual(2.);
        for _ in 0..2 {
        let (full, empty) = (self.poses(&joints, &self.tissue(&rest, 0.)), self.poses(&joints, &self.tissue(&end, 0.)));
        // The mean over the places counts, not the sum: thin places thicken like thick ones.
        self.lag = between(0., 1., |lag| {
            self.lag = lag;
            let share = wall.iter().map(|&(a, b)| { let thick = |poses: &[Affine]| (carried(poses, self.ventricle(b), b) - carried(poses, self.ventricle(a), a)).len(); thick(&empty) / thick(&full) }).sum::<f32>();
            share < wall.len() as f32 * want
        });
        let ties: Vec<Tie> = mesh.v.iter().map(|&p| self.ventricle(p)).collect();
        let volume = |rig: &Rig, s: &CardiacState| moved(&mesh, &ties, &rig.poses(&joints, &rig.tissue(s, 0.))).volume();
        let whole = volume(self, &rest);
        for i in 0..MOMENTS {
            let s = cycle.at(cycle.period_s() * i as f64 / MOMENTS as f64);
            self.swell[i] = between(0.7, 1.8, |v| {
                self.swell[i] = v;
                volume(self, &s) < whole
            });
        }
        let most = self.swell.iter().fold(0f32, |a, &b| a.max(b));
        println!("muscle {:.0} ml; left wall up to {most:.2} of the cycle's thickness, right outer surface {:.2} behind", whole / 1000., self.lag);
        }
    }
    /// Works out how wide the lining and the outer surface of each atrium are at every moment, so that
    /// it holds as much blood as the cycle says and its wall keeps its volume. The atlas shows it full.
    fn fill_atria(&mut self, walls: &[Solid; 2], cycle: &CardiacCycle) {
        let joints = self.joints();
        let bodies = [(&self.rooms[0], 3.), (&walls[0], 1.5), (&self.rooms[1], 3.), (&walls[1], 1.5)].map(|(s, h)| {
            let m = s.dual(h);
            let ties: Vec<Tie> = m.v.iter().map(|&p| self.atrium(p)).collect();
            (m, ties)
        });
        let full = bodies.each_ref().map(|b| b.0.volume());
        self.atria_width = (0..MOMENTS).into_par_iter().map(|i| {
            let mut rig = self.clone();
            let s = cycle.at(cycle.period_s() * i as f64 / MOMENTS as f64);
            for _ in 0..2 {
                for (k, (mesh, ties)) in bodies.iter().enumerate() {
                    let chamber = [Chamber::LeftAtrium, Chamber::RightAtrium][k / 2];
                    let most = (0..MOMENTS).map(|i| cycle.at(cycle.period_s() * i as f64 / MOMENTS as f64).volume(chamber)).fold(0., f64::max);
                    let empty = 1. - (s.volume(chamber) / most) as f32;
                    // The parts of the wall that are held do not get thicker, so a little is missing.
                    let share = 1. - empty * if k % 2 == 1 { 0.07 } else { EMPTIES[k / 2] };
                    rig.atria_width[i][k] = between(0.2, 1.5, |v| {
                        rig.atria_width[i][k] = v;
                        moved(mesh, ties, &rig.poses(&joints, &rig.tissue(&s, 0.))).volume() < full[k] * share
                    });
                }
            }
            rig.atria_width[i]
        }).collect();
        for (k, name) in ["left atrium, lining", "left atrium, outside", "right atrium, lining", "right atrium, outside"].into_iter().enumerate() {
            let (a, b) = self.atria_width.iter().fold((f32::MAX, 0f32), |(a, b), w| (a.min(w[k]), b.max(w[k])));
            println!("{name}: width {a:.2} to {b:.2}");
        }
    }
    /// Finds how the leaflets of the inlet valves have to swing and flatten to close their ring
    /// without bulging into the atrium.
    fn shut_inlets(&mut self, h: &Heart, cycle: &CardiacCycle) {
        let joints = self.joints();
        let poses = self.poses(&joints, &self.tissue(&cycle.at(cycle.still(oculum_physiology::Phase::Ejection)), 0.));
        for valve in [Valve::Mitral, Valve::Tricuspid] {
            let ring = ring_of(&self.rings, valve);
            let base = poses[joint(base_of(valve)) as usize];
            let (at, out) = (base.apply(ring.at), base.direction(ring.out).unit());
            let own: Vec<usize> = (0..self.flaps.len()).filter(|&i| self.flaps[i].1 == valve).collect();
            // For each leaflet every shape it can take: what it covers, and how much of it lies too high.
            let choices: Vec<Vec<([f32; 3], Vec<u64>, f32)>> = own.iter().map(|&i| {
                let (key, _, f) = self.flaps[i];
                let mesh = h.source.mesh(super::parts::atlas_name(key));
                let ties: Vec<Tie> = mesh.v.iter().map(|&p| self.flap(key, p)).collect();
                let j = joint(key) as usize;
                let parent = poses[joints[j].parent.unwrap() as usize];
                let tris: Vec<[u32; 3]> = mesh.f.iter().copied().filter(|t| t.iter().all(|&k| (mesh.v[k as usize] - ring.at).dot(ring.out) < 14.)).collect();
                let mut all = vec![];
                for turn in 0..15 {
                    for flat in [0.3, 0.45, 0.6, 0.8, 1.] {
                        for long in [1., 1.15, 1.3, 1.45] {
                            let shape = [-10. + turn as f32 * 5., flat, long];
                            let mut now = poses.clone();
                            let own = Affine::about(f.hinge, Quat::axis_deg(f.axis, shape[0]), Stretch::along(joints[j].axes, v3(1., flat, long)), V3::ZERO);
                            now[j] = parent.then_inner(own);
                            let v: Vec<V3> = mesh.v.iter().zip(&ties).map(|(&p, t)| carried(&now, *t, p)).collect();
                            let look = Look::new(tris.iter().map(|t| t.map(|k| v[k as usize])), at, out, ring.r);
                            all.push((shape, look.covered, look.high));
                        }
                    }
                }
                all
            }).collect();
            let inside = Look::ring();
            let count = |m: &[u64]| m.iter().zip(&inside).map(|(a, b)| (a & b).count_ones()).sum::<u32>() as f32;
            let whole = count(&inside);
            let cost = |pick: &[usize]| {
                let mut union = vec![0u64; inside.len()];
                let (mut sum, mut worse) = (0., 0.);
                for (c, &k) in choices.iter().zip(pick) {
                    let (shape, mask, high) = &c[k];
                    union.iter_mut().zip(mask).for_each(|(u, m)| *u |= m);
                    sum += count(mask);
                    worse += 1.4 * high + 0.05 * (1. - shape[1]) + 0.2 * (shape[2] - 1.);
                }
                let free = 1. - count(&union) / whole;
                free + 5. * (free - 0.03).max(0.) + 0.3 * (sum - count(&union)) / whole + worse
            };
            let mut pick = vec![0; own.len()];
            let mut best = f32::MAX;
            // From several starts, one leaflet after the other.
            for start in (0..choices[0].len()).step_by(17) {
                let mut now = vec![start; own.len()];
                let mut value = cost(&now);
                loop {
                    let before = value;
                    for l in 0..own.len() {
                        for k in 0..choices[l].len() {
                            let old = std::mem::replace(&mut now[l], k);
                            let v = cost(&now);
                            if v < value - 1e-6 { value = v } else { now[l] = old }
                        }
                    }
                    if value > before - 1e-5 {
                        break;
                    }
                }
                if value < best {
                    (best, pick) = (value, now);
                }
            }
            for (l, &i) in own.iter().enumerate() {
                let (shape, _, high) = &choices[l][pick[l]];
                println!("{}: closed at {:.0}°, height x {:.2}, length x {:.2}, {:.0} % too high", self.flaps[i].0, shape[0], shape[1], shape[2], high * 100.);
                let f = &mut self.flaps[i].2;
                (f.closed, f.shut) = (shape[0], [shape[1], shape[2]]);
            }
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
                k if k.starts_with("lv-") => (self.middles[k[k.len() - 1..].parse::<usize>().unwrap()], up(self.axis[0].1)),
                k if k.starts_with("rv-") => {
                    // On the septum, so that the outer wall moves towards it.
                    let (c, a, _) = self.axis[0];
                    let p = level(1, &k[3..]);
                    let foot = c + a * (p - c).dot(a);
                    (foot + self.towards_right * self.septum, turned(self.axis[1].1, self.towards_right))
                }
                "la-in" | "la-out" => (self.left_pivot(), turned(self.atria[0].1, self.between.1)),
                // On the wall between the atria, so that the free wall moves towards it.
                "ra-in" | "ra-out" => (self.between.0, turned(self.atria[1].1, self.between.1)),
                _ => (V3::ZERO, Quat::ID),
            };
            out.push(Joint { key: key.into(), parent: None, pivot, axes });
        }
        for (key, valve, f) in &self.flaps {
            // The septal leaflet hangs from the septum, which belongs to the left ventricle.
            let parent = joint(if *key == "tricuspid-septal" { "lv-out-0" } else { base_of(*valve) });
            out.push(Joint { key: (*key).into(), parent: Some(parent), pivot: f.hinge, axes: turned(f.ring.out, f.side) });
        }
        for (i, key) in BLOOD.into_iter().enumerate() {
            let (way, place) = PLACES[i % 9];
            let (at, dir, _) = self.ways[i / 9 * 4 + way].places[place];
            // At a valve it narrows within the plane of the ring.
            let dir = self.gate(i).map_or(dir, |g| g.0.out);
            out.push(Joint { key: key.into(), parent: None, pivot: at, axes: up(dir) });
        }
        out
    }

    /// From the middle of the tricuspid ring to its septal leaflet.
    fn septal(&self) -> V3 {
        self.flaps.iter().find(|f| f.0 == "tricuspid-septal").map_or(V3::ZERO, |f| f.2.side)
    }
    /// The left atrium narrows towards a place between its middle and the wall it shares.
    fn left_pivot(&self) -> V3 {
        self.atria[0].0.lerp(self.between.0, 0.6)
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
        // The outer surface of the right free wall stays a little behind its lining.
        let r = self.rv.at(p).max(0.);
        // Not at the outflow tract, which goes with its vessel.
        let calm = smooth(((p - self.rings[3].at).len() - 18.) / 24.);
        // Nor where the free wall joins the septum: too many joints would share one place.
        let late = self.lag * r / (r + out).max(3.5) * right * calm * smooth((right - 0.62) / 0.38);
        let (mut with_base, mut still) = (0., 0.);
        for (i, s) in self.levels(1, p).into_iter().enumerate() {
            w.push((joint("rv-0") + i as u8, s * (right - late)));
            with_base += s * late * [1., 0.5, 0.][i];
            still += s * late * [0., 0.5, 1.][i];
        }
        w.push((joint("base-right"), with_base));
        w.push((joint("body"), still));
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
    /// Walls of both atria, and the lower cava. One rule for the whole space, so that the wall between
    /// the atria moves as one. It belongs to the left side, like the wall between the ventricles.
    pub fn atrium(&self, p: V3) -> Tie {
        let held = self.held.at(p);
        let wide = [held[joint("la-in") as usize], held[joint("ra-in") as usize]];
        let out = (-self.atria_outer.at(p)).max(0.);
        let mut w: Vec<(u8, f32)> = held.into_iter().enumerate().take(joint("la-in") as usize).map(|(j, s)| (j as u8, s)).collect();
        for side in 0..2 {
            let up = self.atria[side].1;
            let d = self.rooms[side].at(p).max(0.);
            // 0 at the lining, 1 at the outer surface.
            // Where the wall faces the pivot, in the auricles, both move alike: the lining would pass
            // through the outer surface.
            let pivot = if side == 0 { self.left_pivot() } else { self.between.0 };
            let away = { let q = p - pivot; (q - up * q.dot(up)).unit_or(V3::ZERO) };
            let depth = d / (d + out).max(0.8) * smooth(self.rooms[side].grad(p, 1.).unit_or(V3::ZERO).dot(away) / 0.6 - 0.4);
            w.push((joint(["la-in", "ra-in"][side]), wide[side] * (1. - depth)));
            w.push((joint(["la-out", "ra-out"][side]), wide[side] * depth));
        }
        four(w)
    }
    /// What holds the wall of the atria at a place: the share of each plain joint. That of an atrium as
    /// it narrows stands at its lining.
    fn hold(&self, p: V3) -> [f32; PLAIN.len()] {
        let near = self.rooms[0].at(p).min(self.lv.at(p) - 7.);
        let left = 1. - smooth((near - 3.) / 22.);
        // The aorta lies in the bay between the atria, and they against it. It moves less than the
        // tricuspid ring beside it, so its hold reaches far.
        let bay = 1. - gentle((self.aorta.at(p) - 1.) / 24.);
        // At its ring the wall sits on the muscle, like the leaflets.
        let ring = self.rings[1];
        let to_ring = { let q = p - ring.at; let h = q.dot(ring.out); ((q - ring.out * h).len() - ring.r).hypot(h) };
        let septal = smooth((p - ring.at).unit_or(V3::ZERO).dot(self.septal()) / 0.6);
        let seat = smooth((self.rooms[0].at(p) - self.rooms[1].at(p) + 1.) / 5.) * (1. - smooth((to_ring - 6.) / 13.)) * (1. - 0.4 * bay * septal);
        // The upper cava does not move. The lower one follows the valve plane half way and bends below.
        let fixed = 1. - gentle((self.upper_cava.at(p) - 1.) / 25.);
        // In front the wall leaves the tricuspid ring first and reaches the aorta higher up.
        let beside = bay * septal.max(smooth((to_ring - 2.) / 30.)) * (1. - seat) * (1. - fixed);
        let low = 1. - smooth((self.lower_cava.at(p) - 1.) / 34.);
        let top = self.lower_cava.b.max.y;
        let sink = 0.5 + 0.5 * smooth((top - p.y) / 42.);
        let (mut w, mut own) = (vec![], [0f32; 2]);
        for (side, share) in [(0, left), (1, 1. - left)] {
            let share = share * (1. - fixed) * (1. - seat) * (1. - beside);
            let (_, up, long) = self.atria[side];
            let u = ((p - self.rings[side].at).dot(up) / long).clamp(0., 1.);
            let (base, roof) = ((1. - u / 0.36f32).max(0.), if side == 0 { 0.4 * ((u - 0.6) / 0.4).max(0.) } else { 0. });
            let (base, roof) = (base + ((1. - sink) - base) * low, roof + (sink - roof) * low);
            own[side] = share * (1. - base - roof).max(0.);
            w.push((joint(["base-left", "base-right"][side]), share * base));
            w.push((joint("body"), share * roof));
        }
        w.push((joint("body"), fixed * (1. - seat)));
        if beside > 0. {
            let (joints, shares) = self.vessel(Valve::Aortic, p);
            w.extend(joints.into_iter().zip(shares).map(|(j, s)| (j, s * beside)));
        }
        if seat > 0. {
            let (joints, shares) = self.ventricle(p);
            w.extend(joints.into_iter().zip(shares).map(|(j, s)| (j, s * seat)));
        }
        w.extend([(joint("la-in"), own[0]), (joint("ra-in"), own[1])]);
        let mut all = [0.; PLAIN.len()];
        for (j, s) in w {
            all[j as usize] += s;
        }
        all
    }
    /// A great vessel: its root moves with the valve plane, the rest stays.
    pub fn vessel(&self, valve: Valve, p: V3) -> Tie {
        let r = ring_of(&self.rings, valve);
        let w = 1. - smooth(((p - r.at).len() - 16.) / 40.);
        four(vec![(joint(base_of(valve)), w), (joint("body"), 1. - w)])
    }
    /// A leaflet hangs from its ring; its cords end in the papillary muscles.
    pub fn flap(&self, key: &'static str, p: V3) -> Tie {
        let (_, valve, f) = self.flaps.iter().find(|x| x.0 == key).unwrap();
        let base = joint(base_of(*valve));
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
        let mut w = vec![(joint(key), free * (1. - cord))];
        // The septal leaflet goes with the septum, not with the ring.
        let (held, hung) = if key == "tricuspid-septal" { (0., 1. - free * (1. - cord)) } else { (1. - free, free * cord) };
        w.push((base, held));
        // Its base also hangs a little on the atrium above it.
        let above = if key == "tricuspid-septal" { 0.3 * (1. - cord) } else { 0. };
        for ((joints, shares), part) in [(self.ventricle(p), 1. - above), (self.atrium(p), above)] {
            for (j, s) in joints.into_iter().zip(shares) {
                match w.iter_mut().find(|x| x.0 == j) { Some(x) => x.1 += s * hung * part, None => w.push((j, s * hung * part)) }
            }
        }
        four(w)
    }
    /// Blood hangs on the two nearest places of its way. Where two ways meet, it goes with both.
    pub fn blood(&self, ways: &[usize], p: V3) -> Tie {
        let near: Vec<(f32, f32)> = ways.iter().map(|&w| self.ways[w].near(p)).collect();
        let other = if near.len() == 2 { smooth((near[0].0 - near[1].0) / 10. + 0.5) } else { 0. };
        let mut out = vec![];
        for (n, (&way, (_, at))) in ways.iter().zip(near).enumerate() {
            let places = &self.ways[way].places;
            let i = usize::from(at > places[1].2);
            let k = smooth(((at - places[i].2) / (places[i + 1].2 - places[i].2)).clamp(0., 1.));
            let share = if n == 0 { 1. - other } else { other };
            if way % 4 == 0 {
                // In an atrium it moves like the wall around it, so it never meets it. At the valve it
                // has an end of its own.
                let ring = self.rings[1 - way / 4];
                let (h, aside) = { let q = p - ring.at; let h = q.dot(ring.out); (h, (q - ring.out * h).len()) };
                // Only what stands before the opening, not what lies beside it.
                let end = smooth((h + 13.) / 12.) * (1. - smooth((aside - 0.8 * ring.r) / 9.));
                let (joints, shares) = self.atrium(p);
                out.extend(joints.into_iter().zip(shares).map(|(j, s)| (j, share * (1. - end) * s)));
                out.push((joint(BLOOD[way / 4 * 9]), share * end));
                continue;
            }
            let at = |place: usize| match (way % 4, place) { (2, 0) => joint(BLOOD[way / 4 * 9 + 3]), here => joint(BLOOD[way / 4 * 9 + PLACES.iter().position(|&x| x == here).unwrap()]) };
            out.extend([(at(i), share * (1. - k)), (at(i + 1), share * k)]);
        }
        four(out)
    }
    /// Valve at one of the places of the blood: its ring, which valve, how far the blood draws back
    /// from it when it is closed, and how wide its end stays.
    fn gate(&self, i: usize) -> Option<(Ring, Valve, f32, f32)> {
        let [inlet, outlet] = if i < 9 { [Valve::Tricuspid, Valve::Pulmonary] } else { [Valve::Mitral, Valve::Aortic] };
        // Leaflets reach about 1 cm into the ventricle, cusps as far into the vessel.
        let (valve, back, wide) = match i % 9 { 0 => (inlet, -8., if i == 0 { 0.55 } else { 0.75 }), 1 => (inlet, 17., 0.7), 5 => (outlet, -13., 0.8), 6 => (outlet, 9., 0.85), _ => return None };
        Some((ring_of(&self.rings, valve), valve, back, wide))
    }
    /// The tissue around one of the places of the blood.
    fn around(&self, i: usize, p: V3) -> Tie {
        let side = 1 - i / 9;
        match i % 9 {
            0 | 1 => ([joint(["base-left", "base-right"][side]), 0, 0, 0], [1., 0., 0., 0.]),
            2..=4 => self.ventricle(p),
            _ => self.vessel([Valve::Aortic, Valve::Pulmonary][side], p),
        }
    }
    /// Width of the blood at each place, 1 for a full chamber, and how far it has drawn back from a
    /// closed valve. In a chamber its cross-section follows the calculated volume, including the part
    /// that never leaves.
    fn thickness(&self, first: usize, cycle: &CardiacCycle, seconds: f64) -> [(f32, V3); 9] {
        let s = cycle.at(seconds);
        let ventricle = if first == 9 { Chamber::LeftVentricle } else { Chamber::RightVentricle };
        let share = |c: Chamber| {
            let most = (0..60).map(|i| cycle.at(cycle.period_s() * f64::from(i) / 60.).volume(c)).fold(0., f64::max);
            (s.volume(c) / most).sqrt() as f32
        };
        let full = share(ventricle);
        // The vessel swells with ejection and gives the blood on afterwards.
        let t = cycle.timing();
        let swollen = |late: f64| {
            let now = (seconds - late).rem_euclid(cycle.period_s());
            if now < t.ejection { ((now + cycle.period_s() - t.relaxation) / -0.28).exp() }
            else if now < t.relaxation { let u = (now - t.ejection) / (t.relaxation - t.ejection); (1. - (1. - u).powi(3)).max(((now + cycle.period_s() - t.relaxation) / -0.28).exp()) }
            else { ((now - t.relaxation) / -0.28).exp() }
        } as f32;
        std::array::from_fn(|i| if let Some((ring, valve, back, wide)) = self.gate(first + i) {
            let o = s.opening(valve) as f32;
            // It parts only when the leaflets are about to meet; half open, blood still passes.
            // Above an inlet it stays slim: the wall around it narrows, the ring does not.
            (if i == 0 { 0.82 } else { 1. } * (wide + (1. - wide) * o), ring.out * (back * (1. - smooth(o / 0.6))))
        } else {
            (match i { 2 | 3 => full, 4 => 0.88 * full, 7 => 0.88 + 0.12 * swollen(0.), _ => 0.88 + 0.12 * swollen(0.05) }, V3::ZERO)
        })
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
        for first in [0, 9] {
            for (k, (wide, back)) in self.thickness(first, cycle, seconds).into_iter().enumerate() {
                let (way, place) = PLACES[k];
                let p = self.ways[first / 9 * 4 + way].places[place].0;
                let shift = carried(&poses, self.around(first + k, p), p) - p + back;
                out.push((BLOOD[first + k], Key { t, shift, stretch: Some([wide, 1., wide]), linear: true, turn: None }));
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
        let c = s.twist() as f32;
        let mut out = vec![("base-left", key(a * dl, None, None)), ("base-right", key(b * dr, None, None))];
        // Wall thickness at rest gives the outer radius; both change with the beat.
        let thin = 10f32;
        let rest = self.inner_radius + thin;
        let (i, k) = { let x = s.beat as f32 * MOMENTS as f32; (x as usize, x.fract()) };
        let grown = left.wall_mm as f32 / 8. * thin * { let v = |i: usize| self.swell[i % MOMENTS]; v(i) + (v(i + 1) - v(i)) * k };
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
        let width = |n: usize| { let w = |i: usize| self.atria_width[i % MOMENTS][n]; w(i) + (w(i + 1) - w(i)) * k };
        // The right atrium goes along with the wall it shares.
        let (up, apart) = (self.atria[0].1, self.between.0 - self.left_pivot());
        let follow = (apart - up * apart.dot(up)) * (width(0) - 1.);
        for (n, (name, shift)) in [("la-in", a * (dl * 0.45)), ("la-out", a * (dl * 0.45)), ("ra-in", b * (dr * 0.45) + follow), ("ra-out", b * (dr * 0.45) + follow)].into_iter().enumerate() {
            let r = width(n);
            // Shorter as well, but less.
            let short = [0.75, 0.75, 0.7, 0.7][n];
            out.push((name, key(shift, None, Some([r, 1. - short * (1. - r), r]))));
        }
        for (name, valve, f) in &self.flaps {
            let o = s.opening(*valve) as f32;
            out.push((name, if valve.is_inlet() {
                // Opening, a leaflet folds back against the wall.
                key(V3::ZERO, Some([f.axis.x, f.axis.y, f.axis.z, f.closed + (f.open - f.closed) * o]), Some([1., f.shut[0] + (1. - f.shut[0]) * o, f.shut[1] + (0.4 - f.shut[1]) * o]))
            } else {
                // An open cusp lies against the wall.
                key(f.ring.out * (0.18 * f.ring.r * o), None, Some([1., 1. + 0.1 * o, 1. - 0.86 * o]))
            }));
        }
        out
    }
}

/// A valve seen along the stream.
pub struct Look {
    /// One bit for each of `N` x `N` cells over the ring.
    pub covered: Vec<u64>,
    /// Share of the surface that lies more than 2 mm above the ring, on the side the blood comes from.
    pub high: f32,
}
impl Look {
    pub const N: usize = 64;
    pub fn new(tris: impl Iterator<Item = [V3; 3]>, at: V3, out: V3, r: f32) -> Look {
        let side = out.cross(V3::Z).unit();
        let up = out.cross(side);
        let cell = |v: f32| (v / r * 0.5 + 0.5) * Self::N as f32;
        let mut covered = vec![0u64; Self::N];
        let (mut high, mut area) = (0., 0.);
        for t in tris {
            let size = (t[1] - t[0]).cross(t[2] - t[0]).len();
            area += size;
            if ((t[0] + t[1] + t[2]) * (1. / 3.) - at).dot(out) < -2. {
                high += size;
            }
            let p = t.map(|q| [cell((q - at).dot(side)), cell((q - at).dot(up))]);
            let (lo, hi) = ([0, 1].map(|a| p.iter().map(|q| q[a]).fold(f32::MAX, f32::min)), [0, 1].map(|a| p.iter().map(|q| q[a]).fold(f32::MIN, f32::max)));
            if hi[0] < 0. || hi[1] < 0. {
                continue;
            }
            for y in lo[1].max(0.) as usize..=(hi[1] as usize).min(Self::N - 1) {
                for x in lo[0].max(0.) as usize..=(hi[0] as usize).min(Self::N - 1) {
                    let q = [x as f32 + 0.5, y as f32 + 0.5];
                    let edge = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
                    let e = [edge(p[0], p[1]), edge(p[1], p[2]), edge(p[2], p[0])];
                    if e.iter().all(|&v| v >= -0.3) || e.iter().all(|&v| v <= 0.3) {
                        covered[y] |= 1 << x;
                    }
                }
            }
        }
        Look { covered, high: high / area.max(1e-6) }
    }
    /// Place of a cell, from -1 to 1 across the ring.
    pub fn place(x: usize, y: usize) -> [f32; 2] {
        [x, y].map(|v| (v as f32 + 0.5) / Self::N as f32 * 2. - 1.)
    }
    /// The cells well inside the ring.
    pub fn ring() -> Vec<u64> {
        (0..Self::N).map(|y| (0..Self::N).filter(|&x| { let [a, b] = Self::place(x, y); a.hypot(b) < 0.9 }).fold(0, |m, x| m | 1 << x)).collect()
    }
}

/// The place between `low` and `high` where `more` stops being true.
fn between(mut low: f32, mut high: f32, mut more: impl FnMut(f32) -> bool) -> f32 {
    for _ in 0..12 {
        let mid = 0.5 * (low + high);
        if more(mid) { low = mid } else { high = mid }
    }
    0.5 * (low + high)
}
/// A step from 0 to 1, less steep in its middle than `smooth`, so that less folds.
fn gentle(x: f32) -> f32 {
    0.6 * x.clamp(0., 1.) + 0.4 * smooth(x)
}
/// Shares of the plain joints on a grid. What holds a wall changes from place to place; the mean over
/// some millimetres has no steps, where the wall would fold.
#[derive(Default)]
struct Shares {
    min: V3,
    n: [usize; 3],
    v: Vec<[f32; PLAIN.len()]>,
}
impl Shares {
    const CELL: f32 = 3.;
    fn new(b: Bounds, f: &(dyn Fn(V3) -> [f32; PLAIN.len()] + Sync)) -> Shares {
        let size = b.max - b.min;
        let n = [size.x, size.y, size.z].map(|v| (v / Self::CELL).ceil() as usize + 2);
        let mut v: Vec<_> = (0..n[0] * n[1] * n[2]).into_par_iter().map(|i| f(b.min + v3((i % n[0]) as f32, (i / n[0] % n[1]) as f32, (i / n[0] / n[1]) as f32) * Self::CELL)).collect();
        for _ in 0..3 {
            for (axis, step) in [1, n[0], n[0] * n[1]].into_iter().enumerate() {
                v = (0..v.len()).into_par_iter().map(|i| {
                    let at = i / step % n[axis];
                    let (a, b) = (v[if at > 0 { i - step } else { i }], v[if at + 1 < n[axis] { i + step } else { i }]);
                    std::array::from_fn(|k| 0.25 * a[k] + 0.5 * v[i][k] + 0.25 * b[k])
                }).collect();
            }
        }
        Shares { min: b.min, n, v }
    }
    fn at(&self, p: V3) -> [f32; PLAIN.len()] {
        let q = (p - self.min) * (1. / Self::CELL);
        let place = |v: f32, n: usize| { let v = v.clamp(0., n as f32 - 1.001); (v as usize, v.fract()) };
        let ([x, y, z], [n0, n1, _]) = ([place(q.x, self.n[0]), place(q.y, self.n[1]), place(q.z, self.n[2])], self.n);
        let mut out = [0.; PLAIN.len()];
        for c in 0..8 {
            let pick = |a: (usize, f32), up: bool| if up { (a.0 + 1, a.1) } else { (a.0, 1. - a.1) };
            let (a, b, d) = (pick(x, c & 1 > 0), pick(y, c & 2 > 0), pick(z, c & 4 > 0));
            let from = &self.v[a.0 + n0 * (b.0 + n1 * d.0)];
            out.iter_mut().zip(from).for_each(|(o, f)| *o += f * a.1 * b.1 * d.1);
        }
        out
    }
}

/// A mesh in the pose of a moment.
pub fn moved(m: &Mesh, ties: &[Tie], poses: &[Affine]) -> Mesh {
    let mut m = m.clone();
    for (v, tie) in m.v.iter_mut().zip(ties) {
        *v = carried(poses, *tie, *v);
    }
    m
}

/// A point carried by the joints of a frame.
pub fn carried(joints: &[Affine], (j, w): Tie, p: V3) -> V3 {
    (0..4).fold(v3(0., 0., 0.), |s, i| s + joints[j[i] as usize].apply(p) * w[i])
}
