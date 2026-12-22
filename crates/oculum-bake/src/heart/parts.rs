//! Every part of the opened heart.
use super::rig::Rig;
use super::source::Source;
use crate::cache;
use crate::emit::{Recipe, Tie};
use crate::field::{Bounds, Field, smax, smin};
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
    // The great vessels stay whole above their roots.
    z + 60. * smooth((p.y - 58.) / 10.)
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
        let outlet = |cusps: [&str; 3], vessel: &str, v: &Solid| -> Ring {
            let pts: Vec<V3> = cusps.iter().flat_map(|c| s.mesh(c).v).collect();
            let c = mean(&pts);
            let tube = s.mesh(vessel).v;
            let near: Vec<V3> = tube.iter().copied().filter(|p| (*p - c).len() < 26.).collect();
            let (m, axes) = crate::knee::band::principal(&near);
            let _ = m;
            // The vessel leads away from the chamber.
            let away = mean(&tube) - c;
            let n = axes.iter().map(|a| a.1).max_by(|a, b| a.dot(away).abs().total_cmp(&b.dot(away).abs())).unwrap();
            let out = if n.dot(away) > 0. { n } else { -n };
            let _ = v;
            let r = pts.iter().map(|&p| { let q = p - c; (q - out * q.dot(out)).len() }).fold(0., f32::max);
            Ring { at: c, out, r }
        };
        let aortic = outlet(["anterior-cusp-of-aortic-valve", "left-posterior-cusp-of-aortic-valve", "right-posterior-cusp-of-aortic-valve"], "ascending-aorta", &lv);
        let pulmonary = outlet(["left-anterior-cusp-of-pulmonary-valve", "right-anterior-cusp-of-pulmonary-valve", "posterior-cusp-of-pulmonary-valve"], "pulmonary-trunk", &rv);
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

    /// The stream of blood through each side: a body along the way it takes, thinner than the
    /// chambers so that walls and valves stay in view.
    fn blood(&self, rig: &Arc<Rig>) -> Vec<Recipe> {
        let middle = |s: &Solid| (s.b.min + s.b.max) * 0.5;
        let get = |n: &str| solid(self.source.field(n, 0.6, 0.7));
        let (ao, pt, svc, ivc) = (get("ascending-aorta"), get("pulmonary-trunk"), get("superior-vena-cava"), get("inferior-vena-cava"));
        // Middle of a tube at a height.
        let centre = |s: &Solid, y: f32| -> V3 {
            let (mut c, mut n) = (V3::ZERO, 0.);
            for i in 0..=(s.b.max.x - s.b.min.x) as usize {
                for k in 0..=(s.b.max.z - s.b.min.z) as usize {
                    let p = v3(s.b.min.x + i as f32, y, s.b.min.z + k as f32);
                    if s.at(p) < 0. {
                        c = c + p;
                        n += 1.;
                    }
                }
            }
            assert!(n > 0., "the tube has no section at {y}");
            c * (1. / n)
        };
        let (m, t, a, p) = (self.mitral, self.tricuspid, self.aortic, self.pulmonary);
        let (lv, rv) = (m.at.lerp(self.apex[0], 0.62), t.at.lerp(self.apex[1], 0.58));
        let (la, ra) = (middle(&self.la), middle(&self.ra));
        let svc_top = centre(&svc, svc.b.min.y + 24.);
        let ivc_low = centre(&ivc, -62.);
        // Key, side, material, way with radii.
        let ways: Vec<(&str, usize, &'static str, Vec<(V3, f32)>)> = vec![
            ("blood-right-in", 1, "blood-venous", vec![(svc_top, 7.), (centre(&svc, svc.b.min.y + 3.), 7.5), (ra, 12.), (t.at - t.out * 3., 10.), (t.at + t.out * 14., 8.5), (rv, 11.)]),
            ("blood-right-cava", 1, "blood-venous", vec![(ivc_low, 8.), (centre(&ivc, ivc.b.max.y - 3.), 8.5), (ra, 11.)]),
            ("blood-right-out", 1, "blood-venous", vec![(rv, 10.5), (p.at - p.out * 26., 9.), (p.at - p.out * 6., 9.), (p.at + p.out * 8., 10.), (centre(&pt, p.at.y + 20.), 10.), (centre(&pt, pt.b.max.y - 9.), 7.5)]),
            ("blood-left-in", 0, "blood-arterial", vec![(la + V3::X * 16., 7.), (la, 11.), (m.at - m.out * 3., 9.5), (m.at + m.out * 14., 8.), (lv, 11.)]),
            ("blood-left-out", 0, "blood-arterial", vec![(lv, 10.5), (a.at - a.out * 22., 8.5), (a.at - a.out * 5., 8.5), (a.at + a.out * 9., 9.5), (centre(&ao, a.at.y + 24.), 10.), (centre(&ao, ao.b.max.y - 4.), 10.)]),
        ];
        let rooms = [Solid::all([&self.la, &self.lv, &ao].map(Clone::clone)), Solid::all([&self.ra, &self.rv, &pt, &svc, &ivc].map(Clone::clone))];
        ways.into_iter().map(|(key, side, material, way)| {
            let way = Arc::new(smoothed(&way));
            let b = way.iter().fold(Bounds::new(way[0].0, way[0].0), |b, w| b.union(Bounds::new(w.0, w.0))).grow(15.);
            let (path, room) = (way.clone(), rooms[side].clone());
            // Away from the wall by 2 mm; inside a valve ring the necks narrow it further.
            let body = Solid::new(b, move |q| smax(along(&path, q).0, room.at(q) + 2., 2.5)).baked(0.7);
            let (path, r) = (way, rig.clone());
            Recipe::new(key, material, body, move |q| r.blood(side, q)).fine(0.8, 0.05).bends(4.).along(move |q| along(&path, q).1)
        }).collect()
    }

    pub fn recipes(&self, rig: &Arc<Rig>) -> Vec<Recipe> {
        let muscle_tie = || { let r = rig.clone(); move |p: V3| r.ventricle(p) };
        let vessel_tie = |v: Valve| { let r = rig.clone(); move |p: V3| r.vessel(v, p) };
        let get = |n: &str, h: f32, soft: f32| solid(self.source.field(n, h, soft));
        let opened = |s: Solid| { let f = s.clone(); Solid::new(s.b, move |p| f.at(p).max(p.z - window(p))) };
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
            let f = cache::field("heart-muscle-1", || Field::from_fn(b, 0.7, |p| {
                let (l, r) = (lv.at(p), rv.at(p));
                // The outflow tracts are smooth.
                let calm = |o: super::parts::Ring| smooth(((p - o.at).len() - 20.) / 16.);
                let fold = if l < r { -l - 3.4 * trabeculae(p, m, a[0], 9.) * calm(ao) } else { -r - 4. * trabeculae(p, t, a[1], 7.) * calm(pu) };
                let inside = l.min(r);
                // Folds only exist inside a chamber.
                let lined = if inside < 0.5 { smin(w.at(p), fold.max(inside - 0.5), 0.8) } else { w.at(p) };
                smin(lined, pap.at(p), 1.6)
            }).blur(0.45));
            solid(f)
        };
        let whole = muscle.clone();
        let (l, r) = (self.lv.clone(), self.rv.clone());
        // Papillary muscles are never cut: the cords that hold the leaflets end in them.
        let kept = { let (m, pap) = (opened(muscle), papillary); Solid::new(m.b, move |p| m.at(p).min(pap.at(p))) };
        out.push(Recipe::new("ventricles", "epicardium", kept, muscle_tie()).fine(0.8, 0.05).bends(5.).from(BP3D)
            .split("cut", "myocardium", move |p| whole.at(p) < -0.25 && (p.z - window(p)).abs() < 0.8)
            .split("inside", "endocardium", move |p| l.at(p).min(r.at(p)) < 1.4));

        // ---- atria
        for (side, key, name, cavity) in [(0, "left-atrium", "wall-of-left-atrium", &self.la), (1, "right-atrium", "wall-of-right-atrium", &self.ra)] {
            let r = rig.clone();
            let w = get(name, 0.6, 0.5);
            let (whole, c) = (w.clone(), cavity.clone());
            out.push(Recipe::new(key, "epicardium", opened(w), move |p| r.atrium(side, p)).fine(0.7, 0.05).bends(5.).from(BP3D)
                .split("cut", "myocardium", move |p| whole.at(p) < -0.22)
                .split("inside", "endocardium", move |p| c.at(p) < 1.3));
        }

        // ---- great vessels: the atlas gives solid tubes, so their walls are made here
        for (key, name, material, wall, valve) in [
            ("aorta", "ascending-aorta", "aorta-wall", 2.2, Valve::Aortic), ("aortic-arch", "arch-of-aorta", "aorta-wall", 2.2, Valve::Aortic),
            ("pulmonary-trunk", "pulmonary-trunk", "aorta-wall", 1.8, Valve::Pulmonary),
            
        ] {
            let tube = get(name, 0.6, 0.7);
            let t = tube.clone();
            // Open at both ends: the lumen of the tube goes on through its caps.
            let hollow = Solid::new(tube.b, move |q| smax(t.at(q), -(t.at(q) + wall), 0.3).max(-78. - q.y).max(q.y - 104.));
            out.push(Recipe::new(key, material, opened(hollow), vessel_tie(valve)).fine(0.7, 0.04).bends(5.).from(BP3D));
        }

        for (key, name) in [("superior-vena-cava", "superior-vena-cava"), ("inferior-vena-cava", "inferior-vena-cava")] {
            let tube = get(name, 0.6, 0.7);
            let hollow = Solid::new(tube.b, { let t = tube.clone(); move |q| smax(t.at(q), -(t.at(q) + 1.4), 0.3).max(-78. - q.y).max(q.y - 104.) });
            out.push(Recipe::new(key, "vein", opened(hollow), |_| ([0; 4], [1., 0., 0., 0.])).fine(0.7, 0.04).bends(5.).from(BP3D));
        }

        // ---- valves
        for (key, name) in LEAFLETS {
            // Some cords are thinner than a cell; 0.18 mm more keeps them whole.
            let f = solid(self.source.field_of(&format!("{name}-fine"), name, 0.24, 0.1));
            let (b, r) = (f.b.grow(0.3), rig.clone());
            out.push(Recipe::new(key, "valve-leaflet", Solid::new(b, move |p| f.at(p) - 0.18), move |p| r.flap(key, p)).fine(0.26, 0.03).bends(2.5).from(BP3D));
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
            let f = cache::field("heart-fat-2", || Field::from_fn(b, 0.8, |p| {
                let near = a.at(p).min(v.at(p) + 1.);
                let lump = 0.9 * ((p.x * 0.55).sin() * (p.y * 0.62 + 1.).sin() * (p.z * 0.58 + 2.).sin());
                // Fills the grooves around the vessels, never the chambers.
                let sheet = smax(w.at(p) - 2.6 - lump, near - 4.6 - lump, 2.);
                smax(sheet, 2.4 - rooms.at(p), 0.6)
            }).blur(0.6));
            solid(f)
        };
        let whole = fat.clone();
        out.push(Recipe::new("epicardial-fat", "epicardial-fat", opened(fat), muscle_tie()).fine(0.9, 0.07).bends(6.).from(BP3D).split("cut", "epicardial-fat", move |p| whole.at(p) < -0.3));
        out.push(Recipe::new("coronary-arteries", "artery", opened(arteries), muscle_tie()).fine(0.45, 0.04).bends(5.).from(BP3D));
        out.push(Recipe::new("coronary-veins", "vein", opened(veins), muscle_tie()).fine(0.5, 0.05).bends(5.).from(BP3D));
        out.extend(self.blood(rig));
        out
    }
}
