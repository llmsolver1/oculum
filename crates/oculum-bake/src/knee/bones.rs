//! The four bones: MRI surfaces at the joint, continued by the full-length atlas bones.
use super::atlas::{Atlas, FEMUR, FIBULA, PATELLA, TIBIA};
use crate::cache;
use crate::field::{Bounds, Field};
use crate::import::{self, Similar};
use crate::solid::Solid;
use crate::surface::Mesh;
use oculum_scene::math::{Quat, Rigid, V3, smooth, v3};

pub struct Bones {
    pub femur: Solid,
    pub tibia: Solid,
    pub fibula: Solid,
    pub patella: Solid,
    /// Body atlas to scene, for the thigh and for the leg.
    pub thigh: Similar,
    pub leg: Similar,
    /// Whole bones at lower resolution, for the alignment views.
    pub long: [Solid; 3],
}

/// The scan covers -59 to 59 mm. Blending starts where the outline is still certain.
const FADE_UP: [f32; 2] = [38., 55.];
const FADE_DOWN: [f32; 2] = [-38., -55.];
/// Height of the working region.
pub const TOP: f32 = 128.;
pub const BOTTOM: f32 = -128.;

/// Degrees by which the shafts of the body atlas are turned, seen from the front.
const THIGH_TURN: f32 = 4.3;
const LEG_TURN: f32 = 3.2;

fn fade(y: f32, [a, b]: [f32; 2]) -> f32 {
    smooth((y - a) / (b - a))
}
fn clip_y(b: Bounds) -> Bounds {
    b.clip(Bounds::new(v3(-1e3, BOTTOM, -1e3), v3(1e3, TOP, 1e3)))
}
/// Bounds of a body-atlas mesh in scene coordinates.
fn moved(m: &Mesh, s: Similar) -> Bounds {
    m.v.iter().map(|&p| s.apply(p)).fold(Bounds::new(v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9)), |b, p| b.union(Bounds::new(p, p)))
}

impl Bones {
    pub fn build(a: &Atlas, body: &str) -> Bones {
        let h = 0.6;
        let scan = |name: &str, l: &[i16]| cache::field(&format!("scan-{name}-1"), || a.tissue(l, h, 0.75));
        let (femur, tibia, fibula, patella) = (scan("femur", FEMUR), scan("tibia", TIBIA), scan("fibula", FIBULA), scan("patella", PATELLA));
        let load = |n: &str| import::obj(format!("{body}/right-leg/bone--{n}.r.obj"));
        let long: Vec<(Mesh, Field)> = ["femur", "tibia", "fibula"].iter().map(|n| {
            let m = load(n);
            let f = cache::field(&format!("body-{n}-2"), || import::field(&m, None, 1.).blur(1.3));
            (m, f)
        }).collect();
        // Surface points of the scan, away from its cut ends.
        let points = |f: &Field, lo: f32, hi: f32| -> Vec<V3> {
            let mut m = Mesh::extract_raw(f);
            m.v.retain(|p| p.y > lo && p.y < hi);
            m.v.into_iter().step_by(37).collect()
        };
        let start = |scan: &[V3], body: V3| Similar {
            r: Rigid { p: scan.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / scan.len() as f32) - body, ..Rigid::ID },
            scale: 1.,
        };
        let turns = [-24., -12., 0., 12., 24.];
        let pf = points(&femur, -40., 52.);
        let kept = |name: &str, find: &dyn Fn() -> (Similar, f32)| -> (Similar, f32) {
            let v = cache::numbers(name, || {
                let (s, e) = find();
                let (q, p): ([f32; 4], [f32; 3]) = (s.r.q.into(), s.r.p.into());
                [q[0], q[1], q[2], q[3], p[0], p[1], p[2], s.scale, e]
            });
            let r = Rigid { q: [v[0], v[1], v[2], v[3]].into(), p: v3(v[4], v[5], v[6]) };
            (Similar { r, scale: v[7] }, v[8])
        };
        let (thigh, e1) = kept("align-thigh-2", &|| import::align(&pf, &long[0].1, start(&pf, v3(-80., 455., -22.)), &turns));
        let mut pt = points(&tibia, -52., 0.);
        pt.extend(points(&fibula, -52., 0.));
        let shin = Field::from_fn(long[1].1.bounds().union(long[2].1.bounds()), 1.5, |p| long[1].1.at(p).min(long[2].1.at(p)));
        let (leg, e2) = kept("align-leg-2", &|| import::align(&pt, &shin, start(&pt, v3(-82., 402., -28.)), &turns));
        // Hip and ankle lie outside the scan, and the joint line of the body atlas is about 4° more
        // oblique than usual (its femur measures 83° on the outer side, most people 87°). Turning
        // both shafts by the same angle gives an average limb: 87° at the femur, 87° at the tibia.
        let turned = |s: Similar, y: f32, degrees: f32| {
            let c = v3(2., y, 0.);
            Similar { r: Rigid::about(c, Quat::axis_deg(V3::Z, -degrees), V3::ZERO).then_inner(s.r), ..s }
        };
        let (thigh, leg) = (turned(thigh, 46., THIGH_TURN), turned(leg, -46., LEG_TURN));
        println!("femur fit: median {e1:.2} mm, scale {:.3}; leg fit: median {e2:.2} mm, scale {:.3}", thigh.scale, leg.scale);
        // Mean radius and centre of a section.
        let section = |f: &dyn Fn(V3) -> f32, y: f32| -> (V3, f32) {
            let (mut c, mut n) = (V3::ZERO, 0f32);
            for i in -110..=110 {
                for k in -110..=110 {
                    let p = v3(i as f32 * 0.7, y, k as f32 * 0.7);
                    if f(p) < 0. {
                        c = c + p;
                        n += 1.;
                    }
                }
            }
            (c * (1. / n.max(1.)), (n * 0.49 / std::f32::consts::PI).sqrt())
        };
        let extend = |name: &str, scan: &Field, i: usize, s: Similar, up: bool| -> Solid {
            let seam = if up { 46. } else { -46. };
            let (c0, r0) = section(&|p| scan.at(p), seam);
            let (c1, r1) = section(&|p| long[i].1.at(s.undo(p)), seam);
            println!("{name}: section radius {r0:.1} mm in the scan, {r1:.1} in the body atlas, {:.1} mm apart", (c0 - c1).len());
            let fit = move |p: V3| {
                let away = smooth(((p.y - seam).abs() / 75.).min(1.)) * f32::from((p.y > seam) == up);
                let k = 1. + (r1 / r0 - 1.) * (1. - away);
                let shift = (c1 - c0) * (1. - away);
                v3(c0.x + (p.x - c0.x) * k + shift.x, p.y, c0.z + (p.z - c0.z) * k + shift.z)
            };
            let range = clip_y(Solid::from(scan.clone()).b.union(moved(&long[i].0, s))).grow(2.);
            let f = cache::field(&format!("bone-{name}-6"), || Field::from_fn(range, h, |p| {
                let w = fade(p.y, if up { FADE_UP } else { FADE_DOWN });
                let near = if w < 1. { scan.at(p) } else { 0. };
                let far = if w > 0. { long[i].1.at(s.undo(fit(p))) * s.scale } else { 0. };
                near * (1. - w) + far * w
            }).blur(0.4));
            Solid::from(f)
        };
        let whole = |i: usize, s: Similar| {
            let f = long[i].1.clone();
            Solid::new(moved(&long[i].0, s), move |p| f.at(s.undo(p)) * s.scale)
        };
        Bones {
            femur: extend("femur", &femur, 0, thigh, true),
            tibia: extend("tibia", &tibia, 1, leg, false),
            fibula: extend("fibula", &fibula, 2, leg, false),
            patella: patella.into(),
            thigh,
            leg,
            long: [whole(0, thigh), whole(1, leg), whole(2, leg)],
        }
    }
}
