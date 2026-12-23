//! Every part of the opened heart.
use super::rig::Rig;
use super::source::Source;
use crate::cache;
use crate::emit::Recipe;
use crate::field::{Bounds, Field, smax, smin};
use crate::import;
use crate::solid::Solid;
use oculum_physiology::Valve;
use oculum_scene::math::{V3, smooth, v3};
use std::sync::Arc;

const BP3D: &str = "BodyParts3D 4.0";

/// A valve ring: its middle, the way blood leaves through it, and its radius.
#[derive(Clone, Copy, Debug)]
pub struct Ring {
    pub at: V3,
    pub out: V3,
    pub r: f32,
}

pub struct Heart {
    pub wall: Solid,
    pub lv: Solid,
    pub rv: Solid,
    pub la: Solid,
    pub ra: Solid,
    pub mitral: Ring,
    pub tricuspid: Ring,
    pub aortic: Ring,
    pub pulmonary: Ring,
    /// Lowest points of the two chambers.
    pub apex: [V3; 2],
    pub source: Source,
}

/// Name of a leaflet or cusp in the atlas.
pub fn atlas_name(key: &str) -> &'static str {
    LEAFLETS.iter().find(|l| l.0 == key).unwrap_or_else(|| panic!("{key}")).1
}
const LEAFLETS: [(&str, &str); 11] = [
    ("mitral-anterior", "anterior-leaflet-of-mitral-valve"), ("mitral-posterior", "posterior-leaflet-of-mitral-valve"),
    ("tricuspid-anterior", "anterior-leaflet-of-tricuspid-valve"), ("tricuspid-posterior", "posterior-leaflet-of-tricuspid-valve"), ("tricuspid-septal", "septal-leaflet-of-tricuspid-valve"),
    ("aortic-front", "anterior-cusp-of-aortic-valve"), ("aortic-left", "left-posterior-cusp-of-aortic-valve"), ("aortic-right", "right-posterior-cusp-of-aortic-valve"),
    ("pulmonary-left", "left-anterior-cusp-of-pulmonary-valve"), ("pulmonary-right", "right-anterior-cusp-of-pulmonary-valve"), ("pulmonary-back", "posterior-cusp-of-pulmonary-valve"),
];

fn solid(f: Field) -> Solid {
    Solid::from(f)
}
fn mean(v: &[V3]) -> V3 {
    v.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / v.len().max(1) as f32)
}
/// How far the front of the heart is taken away: everything in front of this depth.
/// The right side is opened further forward than the left, so all four chambers can be seen.
pub fn window(p: V3) -> f32 {
    let left = smooth((p.x + 2.) / 24.);
    let z = 15. - 19. * left - 10. * smooth((p.y - 6.) / 14.) * smooth((p.x - 8.) / 14.);
    // The pulmonary valve lies furthest forward and is cut through its middle.
    let z = z + 11. * (-((p.x - 1.).powi(2) + (p.y - 47.).powi(2)) / 420.).exp();
    // The great vessels stay whole above their roots.
    z + 60. * smooth((p.y - 62.) / 10.)
}

/// A piece of the way blood takes, between a valve and the next place where blood gathers.
#[derive(Clone)]
pub struct Way {
    pub line: Arc<Vec<(V3, f32)>>,
    /// Point, direction and distance along the line of the three places that set the thickness.
    pub places: Vec<(V3, V3, f32)>,
}
impl Way {
    /// A smooth line through five points, divided at the third, where the valve or the apex is.
    fn halves(points: [(V3, f32); 5]) -> [Way; 2] {
        let line = smoothed(&points);
        [0, 24].map(|first| {
            let part = line[first..=first + 24].to_vec();
            let mut far = vec![0f32];
            for w in part.windows(2) {
                far.push(far[far.len() - 1] + (w[1].0 - w[0].0).len());
            }
            let places = [0, 12, 24].map(|i| {
                let k = first + i;
                let (a, b) = (line[k.saturating_sub(1)].0, line[(k + 1).min(line.len() - 1)].0);
                (line[k].0, (b - a).unit(), far[i])
            });
            Way { line: Arc::new(part), places: places.to_vec() }
        })
    }
    /// Distance to the full body around the line, and how far along the line a point lies.
    pub fn near(&self, p: V3) -> (f32, f32) {
        let (mut best, mut at, mut gone) = (f32::MAX, 0., 0.);
        for w in self.line.windows(2) {
            let ab = w[1].0 - w[0].0;
            let t = ((p - w[0].0).dot(ab) / ab.dot(ab).max(1e-6)).clamp(0., 1.);
            let d = (p - w[0].0 - ab * t).len() - (w[0].1 + (w[1].1 - w[0].1) * t);
            if d < best {
                (best, at) = (d, gone + ab.len() * t);
            }
            gone += ab.len();
        }
        (best, at)
    }
}

/// A solid tube along a way with radii.
fn tube(way: &[(V3, f32)]) -> Solid {
    let way = smoothed(way);
    let b = way.iter().fold(Bounds::new(way[0].0, way[0].0), |b, w| b.union(Bounds::new(w.0, w.0))).grow(12.);
    Solid::new(b, move |p| along(&way, p).0)
}

/// One pocket of a semilunar valve, closed. It hangs from a scalloped line on the vessel wall; its
/// free edge runs from one end to the middle of the vessel and on to the other end.
fn cusp(ring: Ring, side: V3) -> Solid {
    let (r, out) = (ring.r, ring.out);
    let across = out.cross(side).unit();
    let height = r * 1.05;
    let place = |radius: f32, turn: f32, h: f32| {
        let (s, c) = (turn * std::f32::consts::FRAC_PI_3).sin_cos();
        ring.at + side * (radius * c) + across * (radius * s) + out * h
    };
    const N: usize = 28;
    let mut m = crate::surface::Mesh::default();
    for i in 0..=N {
        let s = i as f32 / N as f32 * 2. - 1.;
        for j in 0..=N {
            let v = j as f32 / N as f32;
            let hang = place(r, s * 0.98, height * (s * s - 0.35));
            // The edge meets its neighbours along the line to the middle.
            let edge = place(r * s.abs().powf(0.8), if s < 0. { -0.98 } else { 0.98 }, height * (0.42 + 0.23 * s * s));
            let belly = out * (-0.34 * height * (v * std::f32::consts::PI).sin() * (1. - s * s)) + side * (0.16 * r * (v * std::f32::consts::PI).sin() * (1. - s * s));
            m.v.push(hang.lerp(edge, v) + belly);
        }
    }
    let at = |i: usize, j: usize| (i * (N + 1) + j) as u32;
    for i in 0..N {
        for j in 0..N {
            m.f.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            m.f.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    solid(import::sheet(&m, 0.2, 0.42))
}

/// A smooth curve through points with radii.
fn smoothed(way: &[(V3, f32)]) -> Vec<(V3, f32)> {
    let at = |i: isize| way[i.clamp(0, way.len() as isize - 1) as usize];
    let mut out = vec![];
    for i in 0..way.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..12 {
            let t = k as f32 / 12.;
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2. * b + (c - a) * t + (2. * a - 5. * b + 4. * c - d) * t * t + (3. * b - a - 3. * c + d) * t * t * t);
            out.push((v3(f(a.0.x, b.0.x, c.0.x, d.0.x), f(a.0.y, b.0.y, c.0.y, d.0.y), f(a.0.z, b.0.z, c.0.z, d.0.z)), f(a.1, b.1, c.1, d.1)));
        }
    }
    out.push(way[way.len() - 1]);
    out
}
/// Distance to the body around a way, and the direction of the way there.
fn along(way: &[(V3, f32)], p: V3) -> (f32, V3) {
    let mut best = (f32::MAX, V3::Y);
    for w in way.windows(2) {
        let ab = w[1].0 - w[0].0;
        let t = ((p - w[0].0).dot(ab) / ab.dot(ab).max(1e-6)).clamp(0., 1.);
        let d = (p - w[0].0 - ab * t).len() - (w[0].1 + (w[1].1 - w[0].1) * t);
        if d < best.0 {
            best = (d, ab.unit());
        }
    }
    best
}

/// How far a point lies in front of the long-axis cut: the plane through mitral valve, apex and
/// aortic valve, seen from the right.
pub fn before_long_axis(p: V3) -> f32 {
    (p - v3(-3., 3., -32.)).dot(LONG_AXIS)
}
/// Towards the viewer of the long-axis cut.
pub const LONG_AXIS: V3 = v3(-0.808, -0.513, 0.290);

/// Folds of muscle that line the ventricles: height 0 to 1 at a point.
fn trabeculae(p: V3, from: V3, to: V3, turns: f32) -> f32 {
    let axis = (to - from).unit();
    let long = (to - from).len();
    let u = (p - from).dot(axis);
    let side = axis.cross(V3::Z).unit();
    let up = axis.cross(side);
    let q = p - from - axis * u;
    let a = q.dot(up).atan2(q.dot(side));
    // Strands wind towards the apex and cross each other here and there.
    let strand = |k: f32, twist: f32, shift: f32| 1. - (k * a + twist * u + 0.7 * (0.16 * u + 2. * a + shift).sin()).sin().abs();
    let r = strand(turns, 0.045, 0.).powf(1.6).max(0.8 * strand(turns * 0.7, -0.075, 2.).powf(2.2));
    // Smooth near the valves, rough towards the apex.
    r * smooth((u / long - 0.22) / 0.3)
}

impl Heart {
    pub fn build(body: &str) -> Heart {
        let s = Source::new(body);
        let get = |n: &str, soft: f32| solid(s.field(n, 0.7, soft));
        let (lv, rv) = (get("cavity-of-left-ventricle", 0.8), get("cavity-of-right-ventricle", 0.8));
        let (la, ra) = (get("cavity-of-left-atrium", 0.9), get("cavity-of-right-atrium", 0.9));
        // Where an atrium and its ventricle touch.
        let ring = |a: &Solid, v: &Solid| -> Ring {
            let b = a.b.clip(v.b.grow(3.));
            let mut pts = vec![];
            let n = ((b.max - b.min) * 1.).max(v3(1., 1., 1.));
            for i in 0..=n.x as usize {
                for j in 0..=n.y as usize {
                    for k in 0..=n.z as usize {
                        let p = b.min + v3(i as f32, j as f32, k as f32);
                        if a.at(p).abs() + v.at(p).abs() < 3.2 {
                            pts.push(p);
                        }
                    }
                }
            }
            assert!(pts.len() > 60, "chambers do not touch");
            let (c, axes) = crate::knee::band::principal(&pts);
            let n = axes[2].1;
            let out = if v.at(c + n * 6.) < v.at(c - n * 6.) { n } else { -n };
            Ring { at: c, out, r: (2. * pts.iter().map(|&p| (p - c).len().powi(2)).sum::<f32>() / pts.len() as f32).sqrt() }
        };
        let (mitral, tricuspid) = (ring(&la, &lv), ring(&ra, &rv));
        // Where a vessel begins, the way it leads, and the radius of its lumen.
        let outlet = |cusps: [&str; 3], vessel: &str, wall: f32| -> Ring {
            let c = mean(&cusps.iter().flat_map(|c| s.mesh(c).v).collect::<Vec<_>>());
            let tube = solid(s.field(vessel, 0.7, 0.7));
            let mut out = (mean(&s.mesh(vessel).v) - c).unit();
            let mut ring = Ring { at: c, out, r: 0. };
            for _ in 0..6 {
                // Middle and area of the slice between two heights.
                let slice = |lo: f32, hi: f32| {
                    let (mut m, mut n) = (V3::ZERO, 0f32);
                    let side = out.cross(V3::Z).unit();
                    let up = out.cross(side);
                    for h in 0..5 {
                        for i in -26..=26 {
                            for j in -26..=26 {
                                let q = ring.at + out * (lo + (hi - lo) * h as f32 / 4.) + side * i as f32 + up * j as f32;
                                if tube.at(q) < 0. {
                                    m = m + q;
                                    n += 1.;
                                }
                            }
                        }
                    }
                    (m * (1. / n.max(1.)), (n / 5. / std::f32::consts::PI).sqrt())
                };
                let ((m0, r), (m1, _)) = (slice(5., 9.), slice(17., 21.));
                out = (m1 - m0).unit();
                ring = Ring { at: m0 - out * (m0 - c).dot(out), out, r: r - wall };
            }
            ring
        };
        let aortic = outlet(["anterior-cusp-of-aortic-valve", "left-posterior-cusp-of-aortic-valve", "right-posterior-cusp-of-aortic-valve"], "ascending-aorta", 2.2);
        let pulmonary = outlet(["left-anterior-cusp-of-pulmonary-valve", "right-anterior-cusp-of-pulmonary-valve", "posterior-cusp-of-pulmonary-valve"], "pulmonary-trunk", 1.8);
        let apex = [("cavity-of-left-ventricle", mitral.at), ("cavity-of-right-ventricle", tricuspid.at)].map(|(n, from)| {
            s.mesh(n).v.into_iter().max_by(|a, b| (*a - from).len().total_cmp(&(*b - from).len())).unwrap()
        });
        let wall = get("wall-of-ventricle", 0.6);
        for (n, r) in [("mitral", mitral), ("tricuspid", tricuspid), ("aortic", aortic), ("pulmonary", pulmonary)] {
            println!("{n}: middle {:.0} {:.0} {:.0}, out {:.2} {:.2} {:.2}, diameter {:.0} mm", r.at.x, r.at.y, r.at.z, r.out.x, r.out.y, r.out.z, 2. * r.r);
        }
        println!("volumes: LV {:.0} RV {:.0} LA {:.0} RA {:.0} ml", lv.volume(1.) / 1000., rv.volume(1.) / 1000., la.volume(1.) / 1000., ra.volume(1.) / 1000.);
        println!("length: LV {:.0} mm, RV {:.0} mm", (apex[0] - mitral.at).len(), (apex[1] - tricuspid.at).len());
        Heart { wall, lv, rv, la, ra, mitral, tricuspid, aortic, pulmonary, apex, source: s }
    }

    /// Wall of the left (0) or the right atrium. In the atlas the two overlap; each reaches to the middle
    /// between the cavities here.
    pub fn atrium_wall(&self, side: usize) -> Solid {
        let w = solid(self.source.field(["wall-of-left-atrium", "wall-of-right-atrium"][side], 0.6, 0.5));
        let (own, other) = if side == 0 { (self.la.clone(), self.ra.clone()) } else { (self.ra.clone(), self.la.clone()) };
        Solid::new(w.b, move |p| w.at(p).max((own.at(p) - other.at(p)) * 0.5 + 0.1))
    }
    /// Ascending aorta, arch with its three branches, and the descending aorta behind the heart.
    fn aorta(&self) -> Solid {
        let get = |n: &str| solid(self.source.field(n, 0.6, 0.7));
        let arch = get("arch-of-aorta");
        // Top of the arch at a depth.
        let top = |z: f32| -> V3 {
            let mut best = v3(0., f32::MIN, z);
            for i in 0..=(arch.b.max.x - arch.b.min.x) as usize {
                for j in 0..=(arch.b.max.y - arch.b.min.y) as usize {
                    let p = v3(arch.b.min.x + i as f32, arch.b.min.y + j as f32, z);
                    if arch.at(p) < -5. && p.y > best.y {
                        best = p;
                    }
                }
            }
            assert!(best.y > f32::MIN, "no arch at depth {z}");
            best
        };
        let (z0, z1) = (arch.b.max.z, arch.b.min.z);
        let depth = |u: f32| z0 + (z1 - z0) * u;
        let (a, b, c) = (top(depth(0.36)), top(depth(0.5)), top(depth(0.63)));
        let branch = |from: V3, dir: V3, r: f32| tube(&[(from, r), (from + dir * 16., r), (from + v3(dir.x * 1.5, dir.y, dir.z) * 34., r * 0.96), (from + v3(dir.x * 1.8, dir.y, dir.z) * 60., r * 0.94)]);
        let trunk = [get("ascending-aorta"), arch.clone(), get("descending-aorta")].into_iter().reduce(|a, b| a.join(b, 3.)).unwrap();
        [branch(a, v3(-0.42, 0.9, 0.12).unit(), 6.4), branch(b, v3(-0.05, 1., 0.05).unit(), 4.2), branch(c, v3(0.26, 0.95, -0.1).unit(), 5.)]
            .into_iter().fold(trunk, |t, b| t.join(b, 2.5)).baked(0.6)
    }
    /// Pulmonary trunk and its two arteries. The right one passes behind the ascending aorta.
    fn pulmonary_tree(&self) -> Solid {
        let trunk = solid(self.source.field("pulmonary-trunk", 0.6, 0.7));
        // The end of the trunk lies high and at the back.
        let end = {
            let v = self.source.mesh("pulmonary-trunk").v;
            let far = v.iter().map(|&p| p.y - p.z).fold(f32::MIN, f32::max);
            mean(&v.into_iter().filter(|p| p.y - p.z > far - 7.).collect::<Vec<_>>())
        };
        let from = end + v3(0., -5., 5.);
        let left = tube(&[(from, 9.), (end + v3(8., 2., -8.), 9.), (end + v3(24., -3., -22.), 8.), (end + v3(64., -12., -30.), 7.)]);
        let right = tube(&[(from, 9.), (end + v3(-8., -4., -9.), 9.), (end + v3(-30., -9., -15.), 8.5), (end + v3(-80., -14., -14.), 7.5)]);
        trunk.join(left, 3.).join(right, 3.).baked(0.6)
    }
    /// The ways blood takes: for the right and then the left side the way into the atrium, from the
    /// inlet valve to the apex, from there to the outlet valve, and the root of the vessel.
    pub fn ways(&self) -> Vec<Way> {
        let middle = |s: &Solid| (s.b.min + s.b.max) * 0.5;
        let get = |n: &str| solid(self.source.field(n, 0.6, 0.7));
        let (ao, pt, svc) = (get("ascending-aorta"), get("pulmonary-trunk"), get("superior-vena-cava"));
        // Middle of a tube at a height.
        let centre = |s: &Solid, y: f32| crate::knee::limb::section(&|p| s.at(p), s.b, y).unwrap_or_else(|| panic!("the tube has no section at {y}")).0;
        let (m, t, a, p) = (self.mitral, self.tricuspid, self.aortic, self.pulmonary);
        let deep = [m.at.lerp(self.apex[0], 0.66), t.at.lerp(self.apex[1], 0.62)];
        let (la, ra) = (middle(&self.la), middle(&self.ra));
        // An inlet: vein, atrium, valve, upper and lower ventricle. An outlet: lower ventricle, outflow
        // tract, valve, root and vessel. The thickness is that of the full chamber.
        let inlet = |vein: V3, atrium: V3, r: Ring, deep: V3, wide: f32| Way::halves([(vein, 8.), (atrium, wide), (r.at, r.r * 0.72), (r.at.lerp(deep, 0.52), 15.), (deep, 18.)]);
        // The outflow tract bends away from the line of its vessel: its middle is looked for in the cavity.
        let tract = |room: &Solid, r: Ring| -> (V3, f32) {
            let mut best = (V3::ZERO, f32::MAX);
            for i in 0..29i32.pow(3) {
                let q = v3((i % 29 - 14) as f32, (i / 29 % 29 - 14) as f32, (i / 841 - 14) as f32) * 1.5;
                if (15. ..20.).contains(&q.len()) && q.dot(r.out) < -7. {
                    let d = room.at(r.at + q);
                    if d < best.1 {
                        best = (r.at + q, d);
                    }
                }
            }
            (best.0, (-best.1).clamp(6., 12.))
        };
        let outlet = |room: &Solid, deep: V3, r: Ring, up: V3, top: V3| Way::halves([(deep, 18.), tract(room, r), (r.at, r.r * 0.84), (up, r.r * 0.94), (top, r.r * 0.94)]);
        let arch = centre(&ao, ao.b.max.y - 4.);
        [
            inlet(centre(&svc, svc.b.min.y + 26.), ra, t, deep[1], 20.),
            outlet(&self.rv, deep[1], p, centre(&pt, p.at.y + 17.), centre(&pt, pt.b.max.y - 8.)),
            inlet(la + v3(18., 4., -4.), la, m, deep[0], 18.),
            outlet(&self.lv, deep[0], a, centre(&ao, a.at.y + 20.), arch),
        ].into_iter().flatten().collect()
    }
    fn blood(&self, rig: &Arc<Rig>) -> Vec<Recipe> {
        let get = |n: &str| solid(self.source.field(n, 0.6, 0.7));
        // In the atlas a few millimetres separate the cavities at each valve.
        let door = |r: Ring| Solid::rod(r.at - r.out * 9., r.at + r.out * 9., r.r * 0.72 + 2., 1.);
        let rooms = [
            Solid::all([self.la.clone(), self.lv.clone(), get("ascending-aorta"), door(self.mitral), door(self.aortic)]),
            Solid::all([self.ra.clone(), self.rv.clone(), get("pulmonary-trunk"), get("superior-vena-cava"), get("inferior-vena-cava"), door(self.tricuspid), door(self.pulmonary)]),
        ];
        let mut out: Vec<Recipe> = vec![];
        for (n, material, keys, room, valves) in [
            (0, "blood-venous", ["blood-right-atrium", "blood-right-ventricle", "blood-right-artery"], &rooms[1], [self.tricuspid, self.pulmonary]),
            (4, "blood-arterial", ["blood-left-atrium", "blood-left-ventricle", "blood-left-aorta"], &rooms[0], [self.mitral, self.aortic]),
        ] {
            // Each piece ends at a valve. Open, neighbours reach 3 mm into each other and look like one;
            // closed, they draw apart and the leaflets lie between them.
            let end = |i: usize| -> Solid {
                let (ring, before) = [(valves[0], true), (valves[0], false), (valves[1], true), (valves[1], false)][i];
                let (line, sign) = (rig.ways[n + i].line.clone(), if before { 1. } else { -1. });
                let b = line.iter().fold(Bounds::new(line[0].0, line[0].0), |b, p| b.union(Bounds::new(p.0, p.0))).grow(21.);
                Solid::new(b, move |q| smax(along(&line, q).0, (q - ring.at).dot(ring.out) * sign - 3., 3.))
            };
            for (key, body, ways) in [(keys[0], end(0), vec![0]), (keys[1], end(1).join(end(2), 7.), vec![1, 2]), (keys[2], end(3), vec![3])] {
                let room = room.clone();
                // 2 mm away from the wall, with a lively surface.
                let body = Solid::new(body.b, move |q| {
                    let wave = 0.7 * ((q.x * 0.33).sin() * (q.y * 0.29 + 1.).sin() * (q.z * 0.37 + 2.).sin());
                    smax(body.at(q) + wave, room.at(q) + 2., 3.)
                }).whole(0.7);
                let lines: Vec<_> = ways.iter().map(|i| rig.ways[n + i].line.clone()).collect();
                let r = rig.clone();
                let ways: Vec<usize> = ways.into_iter().map(|i| n + i).collect();
                // Down one side of a ventricle, across, and up the other, without a jump.
                let middle = |l: &[(V3, f32)]| mean(&l.iter().map(|w| w.0).collect::<Vec<_>>());
                let across = middle(&lines[lines.len() - 1]) - middle(&lines[0]);
                let stream = move |q: V3| {
                    let near: Vec<(f32, V3)> = lines.iter().map(|l| along(l, q)).collect();
                    if near.len() == 1 {
                        return near[0].1;
                    }
                    let m = smooth((near[0].0 - near[1].0) / 24. + 0.5);
                    let axis = near[0].1;
                    let across = (across - axis * across.dot(axis)).unit_or(axis.cross(V3::Z).unit());
                    (near[0].1 * (1. - m) + near[1].1 * m + across * (4. * m * (1. - m))).unit_or(across)
                };
                out.push(Recipe::new(key, material, body, move |q| r.blood(&ways, q)).fine(0.8, 0.05).bends(3.5).along(stream));
            }
        }
        // The lower cava only leads into the atrium.
        let ivc = get("inferior-vena-cava");
        let c = |y: f32| crate::knee::limb::section(&|p| ivc.at(p), ivc.b, y).expect("a cava").0;
        let ra = (self.ra.b.min + self.ra.b.max) * 0.5;
        let line = Arc::new(smoothed(&[(c(-58.), 9.), (c(ivc.b.max.y - 3.), 9.), (ra, 14.)]));
        let b = line.iter().fold(Bounds::new(line[0].0, line[0].0), |b, p| b.union(Bounds::new(p.0, p.0))).grow(18.);
        let (l, room, r) = (line.clone(), rooms[1].clone(), rig.clone());
        out.push(Recipe::new("blood-right-cava", "blood-venous", Solid::new(b, move |q| smax(along(&l, q).0, room.at(q) + 2., 3.)).whole(0.7), move |q| r.atrium(q)).fine(0.8, 0.05).bends(4.).along(move |q| along(&line, q).1));
        out
    }

    pub fn recipes(&self, rig: &Arc<Rig>) -> Vec<Recipe> {
        let mut out = self.tissue(rig, false);
        out.extend(self.tissue(rig, true));
        out.extend(self.blood(rig));
        out.extend(super::lung::recipes(super::rig::joint_count()));
        out
    }
    /// Everything but the blood, opened from the front, or (`long`) cut along the long axis of the left
    /// heart. The parts of the second set are called `long-...`.
    fn tissue(&self, rig: &Arc<Rig>, long: bool) -> Vec<Recipe> {
        let before = move |p: V3| if long { before_long_axis(p) } else { p.z - window(p) };
        let name = |k: &str| if long { format!("long-{k}") } else { k.to_string() };
        let muscle_tie = || { let r = rig.clone(); move |p: V3| r.ventricle(p) };
        let get = |n: &str, h: f32, soft: f32| solid(self.source.field(n, h, soft));
        let opened = |s: Solid| { let f = s.clone(); Solid::new(s.b, move |p| f.at(p).max(before(p))) };
        let mut out: Vec<Recipe> = vec![];

        // ---- ventricles: wall, papillary muscles and folds as one piece of muscle
        let papillary = Solid::all([
            "lateral-papillary-muscle-of-left-ventricle", "region-of-papillary-muscle-of-left-ventricle",
            "anterior-papillary-muscle-of-right-ventricle", "posterior-papillary-muscle-of-right-ventricle", "septal-papillary-muscle-of-right-ventricle",
        ].map(|n| get(n, 0.7, 0.6)));
        let muscle = {
            let (w, lv, rv, pap) = (self.wall.clone(), self.lv.clone(), self.rv.clone(), papillary.clone());
            let (m, t, a) = (self.mitral.at, self.tricuspid.at, self.apex);
            let (ao, pu) = (self.aortic, self.pulmonary);
            let b = w.b;
            let root = get("ascending-aorta", 0.6, 0.7);
            let f = cache::field("heart-muscle-3", || Field::from_fn(b, 0.7, |p| {
                let (l, r) = (lv.at(p), rv.at(p));
                // The outflow tracts are smooth.
                let calm = |o: super::parts::Ring| smooth(((p - o.at).len() - 20.) / 16.);
                let fold = if l < r { -l - 3.4 * trabeculae(p, m, a[0], 9.) * calm(ao) } else { -r - 4. * trabeculae(p, t, a[1], 7.) * calm(pu) };
                let inside = l.min(r);
                // Folds only exist inside a chamber.
                let lined = if inside < 0.5 { smin(w.at(p), fold.max(inside - 0.5), 0.8) } else { w.at(p) };
                // The outflow tract of the right ventricle has a wall of its own in front of the aorta.
                let d = root.at(p);
                let front = (d - 1.8).max(-d - 0.6).max(r - 5.);
                smin(smin(lined, front, 0.8), pap.at(p), 1.6)
            }).blur(0.45));
            solid(f)
        };
        let whole = muscle.clone();
        let (l, r) = (self.lv.clone(), self.rv.clone());
        // Papillary muscles are never cut: the cords that hold the leaflets end in them.
        let kept = { let (m, pap) = (opened(muscle), papillary); Solid::new(m.b, move |p| m.at(p).min(pap.at(p).max(if long { before(p) } else { f32::MIN }))) };
        out.push(Recipe::new(&name("ventricles"), "epicardium", kept, muscle_tie()).fine(0.8, 0.05).bends(5.).from(BP3D)
            .split("cut", "myocardium", move |p| whole.at(p) < -0.25 && before(p).abs() < 0.8)
            .split("inside", "endocardium", move |p| l.at(p).min(r.at(p)) < 1.4));

        // ---- atria
        for (side, key, cavity) in [(0, "left-atrium", &self.la), (1, "right-atrium", &self.ra)] {
            if long && side == 1 {
                continue;
            }
            let r = rig.clone();
            let w = self.atrium_wall(side);
            let (whole, c) = (w.clone(), cavity.clone());
            out.push(Recipe::new(&name(key), "epicardium", opened(w), move |p| r.atrium(p)).fine(0.7, 0.05).bends(5.).from(BP3D)
                .split("cut", "myocardium", move |p| whole.at(p) < -0.22)
                .split("inside", "endocardium", move |p| c.at(p) < 1.3));
        }

        // ---- great vessels: the atlas gives solid tubes, so walls and first branches are made here
        for (key, material, wall, tree, valve) in [("aorta", "aorta-wall", 2., self.aorta(), Some(Valve::Aortic)), ("pulmonary-artery", "aorta-wall", 1.7, self.pulmonary_tree(), Some(Valve::Pulmonary)),
            ("superior-vena-cava", "great-vein", 1.4, get("superior-vena-cava", 0.6, 0.7), None), ("inferior-vena-cava", "great-vein", 1.4, get("inferior-vena-cava", 0.6, 0.7), None)] {
            if long && key != "aorta" {
                continue;
            }
            let t = tree.clone();
            // The planes cut through lumen and wall alike, so every end is open.
            let ends = move |q: V3| (-74. - q.y).max(q.y - 122.).max(q.x.abs() - 62.);
            // The root opens into its ventricle, a cava into the atrium.
            let door = match valve {
                Some(v) => { let o = if v == Valve::Aortic { self.aortic } else { self.pulmonary }; Solid::rod(o.at - o.out * 14., o.at + o.out * 9., o.r, 0.2) }
                None => { let y = if tree.b.max.y > 60. { tree.b.min.y + 2. } else { tree.b.max.y - 2. }; let c = (tree.b.min + tree.b.max) * 0.5; Solid::new(tree.b, move |q| (q.y - y).abs() - 3.).and(&Solid::rod(v3(c.x, -200., c.z), v3(c.x, 200., c.z), 40., 0.)).and(&{ let t = tree.clone(); Solid::new(tree.b, move |q| t.at(q) + wall) }) }
            };
            let hollow = Solid::new(tree.b, move |q| { let d = t.at(q); smax(d, -(d + wall), 0.3).max(ends(q)).max(-door.at(q)) });
            let r = rig.clone();
            out.push(Recipe::new(&name(key), material, opened(hollow), move |q| match valve { Some(v) => r.vessel(v, q), None if key == "inferior-vena-cava" => r.atrium(q), None => ([0; 4], [1., 0., 0., 0.]) }).fine(0.7, 0.04).bends(5.).from(BP3D));
        }

        // ---- valves
        for (key, _, f) in rig.flaps.iter().filter(|f| !f.1.is_inlet() && (!long || f.1 == Valve::Aortic)) {
            let (r, k) = (rig.clone(), *key);
            // Closed cusps bulge towards the viewer. Cut with the wall, they would seem to have a hole.
            let f = { let s = cusp(f.ring, f.side); Solid::new(s.b, move |p| s.at(p).max(before(p) - if long { 0. } else { 7. })) };
            // A cusp in front of the cut goes with the front wall.
            if f.dual(0.6).f.is_empty() {
                continue;
            }
            out.push(Recipe::new(&name(k), "valve-leaflet", f, move |p| r.flap(k, p)).fine(0.26, 0.02).bends(1.8));
        }
        for (key, atlas) in LEAFLETS.into_iter().take(if long { 2 } else { 5 }) {
            // The atlas draws the cords as thick as pencil leads; below the leaflet they are made thinner.
            let ring = if key.starts_with("mitral") { self.mitral } else { self.tricuspid };
            let f = solid(self.source.field_of(&format!("{atlas}-fine"), atlas, 0.24, 0.1));
            let (b, r) = (f.b.grow(0.3), rig.clone());
            out.push(Recipe::new(&name(key), "valve-leaflet", Solid::new(b, move |p| (f.at(p) - 0.12 + 0.36 * smooth(((p - ring.at).dot(ring.out) - 11.) / 9.)).max(if long { before(p) - 1.5 } else { f32::MIN })), move |p| r.flap(key, p)).fine(0.26, 0.03).bends(2.5).from(BP3D));
        }

        // ---- coronary vessels, cut where the wall is cut
        let arteries = Solid::all(["trunk-of-right-coronary-artery", "trunk-of-left-coronary-artery", "trunk-of-branch-of-coronary-artery", "circumflex-branch-of-left-coronary-artery",
            "diagonal-branch-of-anterior-descending-branch-of-left-coronary-artery", "marginal-branch-of-right-coronary-artery", "first-anterior-ventricular-branch-of-right-coronary-artery",
            "posterior-interventricular-branch-of-right-coronary-artery", "posterior-ventricular-branch-of-right-coronary-artery"].map(|n| get(n, 0.4, 0.25)));
        let veins = Solid::all(["anterior-interventricular-vein", "great-cardiac-vein", "coronary-sinus", "left-marginal-vein", "posterior-vein-of-left-ventricle"].map(|n| get(n, 0.4, 0.25)));
        let fat = {
            let (a, v, w) = (arteries.clone(), veins.clone(), self.wall.clone());
            let rooms = Solid::all([&self.la, &self.ra, &self.lv, &self.rv].map(Clone::clone));
            let b = self.wall.b.grow(5.);
            let f = cache::field("heart-fat-3", || Field::from_fn(b, 0.8, |p| {
                let near = a.at(p).min(v.at(p) + 1.);
                let lump = 0.9 * ((p.x * 0.55).sin() * (p.y * 0.62 + 1.).sin() * (p.z * 0.58 + 2.).sin());
                // Fills the grooves around the vessels, never the chambers.
                let sheet = smax(w.at(p) - 2.6 - lump, near - 4.6 - lump, 2.);
                smax(sheet, 2.4 - rooms.at(p), 0.6)
            }).blur(0.6));
            solid(f)
        };
        // Beside the muscle, not inside it: on the cut both would lie in one plane and tear each other up.
        let fat = { let w = self.wall.clone(); Solid::new(fat.b, move |p| smax(fat.at(p), -w.at(p) - 0.25, 0.1)) };
        let whole = fat.clone();
        let fat = Solid::new(fat.b, move |p| fat.at(p).max(before(p) + 0.08));
        out.push(Recipe::new(&name("epicardial-fat"), "epicardial-fat", fat, muscle_tie()).fine(0.9, 0.07).bends(6.).from(BP3D).split("cut", "epicardial-fat", move |p| whole.at(p) < -0.3));
        out.push(Recipe::new(&name("coronary-arteries"), "artery", opened(arteries), muscle_tie()).fine(0.45, 0.04).bends(5.).from(BP3D));
        out.push(Recipe::new(&name("coronary-veins"), "vein", { let v = opened(veins); Solid::new(v.b, move |p| v.at(p).max(before(p) + 0.12)) }, muscle_tie()).fine(0.5, 0.05).bends(5.).from(BP3D));
        out
    }
}
