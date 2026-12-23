//! Muscles over the whole limb: the scan at the knee, Z-Anatomy above and below it. Where the two
//! meet, the atlas muscle is brought to the thickness and place it has in the scan.
use super::bones::Bones;
use super::band::{Band, Station};
use super::tissue::{Tissue, clear_of};
use crate::cache;
use crate::field::{Bounds, Field, smax, smin};
use crate::import::{self, Similar};
use crate::solid::Solid;
use oculum_scene::math::{V3, smooth, v3};
use std::sync::Arc;

/// Height range that is built. The skin of the atlas leg ends there too.
pub const HIGH: f32 = 392.;
pub const LOW: f32 = -380.;

pub struct Long {
    pub key: &'static str,
    pub solid: Solid,
    /// Direction of the fibres.
    pub along: Arc<dyn Fn(V3) -> V3 + Send + Sync>,
    /// 1 on tendon, 0 on red muscle.
    pub tendon: Arc<dyn Fn(V3) -> f32 + Send + Sync>,
}

/// Middle and mean radius of a section at height `y`, or `None` where there is none.
pub fn section(f: &dyn Fn(V3) -> f32, b: Bounds, y: f32) -> Option<(V3, f32)> {
    let step = 1.2;
    let (mut c, mut n) = (V3::ZERO, 0f32);
    for i in 0..=((b.max.x - b.min.x) / step) as usize {
        for k in 0..=((b.max.z - b.min.z) / step) as usize {
            let p = v3(b.min.x + i as f32 * step, y, b.min.z + k as f32 * step);
            if f(p) < 0. {
                c = c + p;
                n += 1.;
            }
        }
    }
    (n > 8.).then(|| (c * (1. / n), (n * step * step / std::f32::consts::PI).sqrt()))
}

/// Moves points of the scene so that `far` meets `near` at height `y`, and lets go over `reach` mm.
pub fn meeting(near: Option<(V3, f32)>, far: Option<(V3, f32)>, y: f32, reach: f32, limits: [f32; 2]) -> impl Fn(V3) -> V3 + Clone + Send + Sync {
    let fit = near.zip(far);
    move |p| {
        let Some(((c0, r0), (c1, r1))) = fit else { return p };
        let w = 1. - smooth(((p.y - y) * y.signum() / reach).clamp(0., 1.));
        let k = 1. + ((r1 / r0).clamp(limits[0], limits[1]) - 1.) * w;
        let c = c0 + (c1 - c0) * w;
        v3(c.x + (p.x - c0.x) * k, p.y, c.z + (p.z - c0.z) * k)
    }
}

/// Key, label in the scan, files of the atlas, lean of the fibres against the muscle's own
/// course (at the knee, away from it), and the height the atlas part starts from if it has no
/// counterpart in the scan.
type Entry = (&'static str, Option<&'static str>, &'static [&'static str], [V3; 2], f32);
const NONE: V3 = V3::ZERO;
const LIST: [Entry; 20] = [
    ("vastus-medialis", Some("vastus-medialis"), &["vastus-medialis-muscle"], [v3(0.95, -0.1, -0.2), v3(0.4, 0., -0.1)], 0.),
    ("vastus-lateralis", Some("vastus-lateralis"), &["vastus-lateralis-muscle"], [v3(-0.5, 0., -0.1), v3(-0.3, 0., -0.1)], 0.),
    ("rectus-femoris", None, &["rectus-femoris-muscle"], [NONE, NONE], 46.),
    ("vastus-intermedius", None, &["vastus-intermedius-muscle"], [NONE, NONE], 66.),
    ("biceps-femoris", Some("biceps-femoris"), &["long-head-of-biceps-femoris", "short-head-of-biceps-femoris"], [NONE, NONE], 0.),
    ("semimembranosus", Some("semimembranosus"), &["semimembranosus-muscle"], [v3(-0.12, 0., 0.), v3(-0.2, 0., 0.)], 0.),
    ("semitendinosus", Some("semitendinosus"), &["semitendinosus-muscle"], [NONE, NONE], 0.),
    ("gracilis", Some("gracilis"), &["gracilis-muscle"], [NONE, NONE], 0.),
    ("sartorius", Some("sartorius"), &["sartorius-muscle"], [NONE, NONE], 0.),
    ("adductor-magnus", None, &["adductor-magnus"], [NONE, v3(0.5, 0., 0.)], 60.),
    ("gastrocnemius-medial", Some("gastrocnemius-medial"), &["medial-head-of-gastrocnemius"], [v3(0.1, 0., 0.), v3(0.12, 0., 0.)], 0.),
    ("gastrocnemius-lateral", Some("gastrocnemius-lateral"), &["lateral-head-of-gastrocnemius"], [v3(-0.1, 0., 0.), v3(-0.12, 0., 0.)], 0.),
    ("popliteus", Some("popliteus"), &["popliteus-muscle"], [v3(-0.9, -0.2, -0.2), v3(-0.9, -0.2, -0.2)], 0.),
    ("soleus", Some("soleus"), &["soleus-muscle"], [NONE, NONE], 0.),
    ("tibialis-anterior", Some("tibialis-anterior"), &["tibialis-anterior-muscle"], [v3(-0.1, 0., 0.), v3(-0.1, 0., 0.)], 0.),
    ("extensor-digitorum", Some("extensor-digitorum"), &["extensor-digitorum-longus"], [NONE, NONE], 0.),
    ("peroneus-longus", Some("peroneus-longus"), &["fibularis-longus-muscle"], [NONE, NONE], 0.),
    ("extensor-hallucis", None, &["extensor-hallucis-longus"], [NONE, NONE], -100.),
    ("flexor-digitorum", None, &["flexor-digitorum-longus"], [NONE, NONE], -100.),
    ("calcaneal-tendon", None, &["calcaneal-tendon"], [NONE, NONE], -100.),
];

/// Half width and half thickness of a tendon at one point of its course.
type Mark = (V3, f32, f32);
/// A tendon through a few marks. It is drawn over what lies under it, `clear` mm away from it; both
/// ends stay where they are.
fn tendon(marks: &[Mark], under: &[&Solid]) -> Band {
    let mut s = vec![];
    for w in marks.windows(2) {
        let n = ((w[1].0 - w[0].0).len() / 2.).ceil().max(1.) as usize;
        for i in 0..n {
            let k = i as f32 / n as f32;
            s.push(Station { at: w[0].0.lerp(w[1].0, k), side: V3::X, wide: w[0].1 + (w[1].1 - w[0].1) * k, thin: w[0].2 + (w[1].2 - w[0].2) * k });
        }
    }
    let end = marks[marks.len() - 1];
    s.push(Station { at: end.0, side: V3::X, wide: end.1, thin: end.2 });
    let last = s.len() - 1;
    let mut b = Band { s };
    for _ in 0..50 {
        for i in 1..last {
            let e = b.s[i];
            // Close to an end the tendon may sink into its bone.
            let near_end = (last - i).min(i) as f32 * 2.;
            let clear = (e.thin + 0.4).min(near_end * 0.5 - 1.);
            b.s[i].at = under.iter().fold(e.at, |p, u| clear_of(p, u, clear));
        }
        b = b.smoothed(1);
    }
    for i in 0..=last {
        let along = b.s[(i + 1).min(last)].at - b.s[i.saturating_sub(1)].at;
        let p = b.s[i].at;
        let bed = under.iter().min_by(|a, c| a.at(p).total_cmp(&c.at(p))).unwrap();
        b.s[i].side = along.cross(bed.grad(p, 1.)).unit_or(V3::X);
    }
    b.smoothed(2)
}
/// Point on a bone seen from outside at height `y`, `angle` degrees from medial (0) to the front (90).
fn on_bone(bone: &Solid, y: f32, angle: f32) -> V3 {
    let c = section(&|p| bone.at(p), bone.b, y).expect("bone at this height").0;
    let d = v3(angle.to_radians().cos(), 0., angle.to_radians().sin());
    bone.hit(c + d * 70., -d, 90.).expect("bone in this direction") - d * 1.6
}
/// Tendons that lead a muscle to its bone. The labels of the scan stop where a tendon becomes thinner than
/// a slice, so these are laid by anatomy: from the end of the labelled muscle to its footprint.
fn tendons(key: &str, near: &Solid, t: &Tissue, bones: &Bones) -> Vec<Band> {
    // Middle of the labelled part at a height, or at the nearest height above it that has one.
    let mid = |y: f32| -> V3 {
        for k in 0..30 {
            let y = y + k as f32 * 0.7;
            let (mut c, mut n) = (V3::ZERO, 0f32);
            for i in 0..=((near.b.max.x - near.b.min.x) / 0.5) as usize {
                for j in 0..=((near.b.max.z - near.b.min.z) / 0.5) as usize {
                    let p = v3(near.b.min.x + i as f32 * 0.5, y, near.b.min.z + j as f32 * 0.5);
                    if near.at(p) < 0. {
                        (c, n) = (c + p, n + 1.);
                    }
                }
            }
            if n > 4. {
                return c * (1. / n);
            }
        }
        panic!("{key} has no section near {y}")
    };
    let (fem, tib) = (&bones.femur, &bones.tibia);
    let mcl = { let b = t.bands["mcl"].clone(); Solid::new(b.bounds().grow(4.), move |p| b.at(p).0) };
    match key {
        // Goose foot: three tendons side by side on the inner front of the shin, 4 to 5 cm below the
        // joint, over the collateral ligament. Sartorius is a broad sheet and lies furthest forward and up.
        "sartorius" => vec![tendon(&[(mid(4.), 5., 2.2), (mid(-12.), 5., 1.6), (v3(35., -34., -7.), 5., 1.2), (v3(17., -50., 3.), 5.5, 1.1), (on_bone(tib, -58., 58.), 6.5, 0.7)], &[fem, tib, &mcl])],
        "gracilis" => vec![tendon(&[(mid(4.), 1.8, 1.8), (mid(-11.), 1.8, 1.7), (v3(33., -34., -14.), 1.9, 1.5), (v3(15., -56., -1.), 2.6, 1.2), (on_bone(tib, -65., 48.), 4., 0.7)], &[fem, tib, &mcl])],
        "semitendinosus" => vec![tendon(&[(mid(-34.), 2.1, 2.1), (mid(-46.), 2.1, 1.9), (v3(15., -62., -6.), 2.6, 1.4), (on_bone(tib, -72., 40.), 4.2, 0.7)], &[tib, &mcl])],
        // The main slip, to the back of the inner condyle just under the joint.
        "semimembranosus" => vec![tendon(&[(mid(8.), 5., 4.), (mid(-7.), 4.6, 3.4), (v3(27., -20., -34.), 4.4, 2.8), (on_bone(tib, -30., -38.), 5., 2.2)], &[fem, tib])],
        // A sheet to the outer edge of the quadriceps tendon down to the upper outer corner of the patella.
        "vastus-lateralis" => {
            let e = &t.solids["extensor"];
            let edge = |y: f32| {
                let from = v3(-66., y, 26.);
                e.hit(from, V3::X, 60.).unwrap_or(v3(-29., y, 30.)) + V3::X * 3.2
            };
            let run = |top: f32, y: f32, wide: f32| tendon(&[(mid(top) + v3(-2., 0., 5.), wide, 1.6), (v3(-37., (top + y) * 0.5, 14.), wide, 1.3), (edge(y), wide * 0.9, 1.1)], &[fem]);
            vec![run(112., 92., 9.), run(96., 74., 9.), run(80., 59., 8.), run(70., 51., 5.)]
        }
        // Both heads start on the femur above their condyle.
        "gastrocnemius-medial" => vec![tendon(&[(mid(2.), 6., 3.), (mid(13.), 5.5, 2.4), (fem.hit(v3(13., 24., -70.), V3::Z, 80.).expect("femur") + V3::Z, 5., 1.6)], &[fem])],
        "gastrocnemius-lateral" => vec![tendon(&[(mid(2.), 5.5, 3.), (mid(13.), 5., 2.4), (fem.hit(v3(-22., 25., -70.), V3::Z, 80.).expect("femur") + V3::Z, 4.6, 1.6)], &[fem])],
        _ => vec![],
    }
}

pub fn build(t: &Tissue, bones: &Bones, body: &str) -> Vec<Long> {
    let (thigh, leg) = (bones.thigh, bones.leg);
    // Everything the muscles leave room for: vessels and nerves, and the capsule behind the joint.
    let sheath: Vec<Band> = ["popliteal-artery", "popliteal-vein", "tibial-nerve", "peroneal-nerve"].iter().map(|k| t.bands[k].clone()).collect();
    let area = sheath.iter().skip(1).fold(sheath[0].bounds(), |b, s| b.union(s.bounds())).union(t.capsule_back.b).grow(6.);
    let room = Arc::new(cache::field("limb-room-7", || Field::from_fn(area, 0.8, |p| {
        // The cords are round and their stations lie 1.5 mm apart, so balls are close enough.
        let balls = sheath.iter().flat_map(|b| &b.s).filter(|s| (s.at.y - p.y).abs() < 9.);
        let cords = balls.map(|s| (p - s.at).len() - s.wide).fold(8., f32::min);
        // The bent knee folds muscle against the capsule, so there is some room between them.
        cords.min(t.capsule_back.at(p) - 2.2)
    })));
    LIST.iter().map(|&(key, label, files, lean, from)| {
        let near = label.map(|l| t.solids[l].clone());
        let mesh = files.iter().map(|f| import::obj(format!("{body}/right-leg/muscle--{f}.r.obj"))).reduce(|mut a, b| {
            let first = a.v.len() as u32;
            a.v.extend(b.v);
            a.f.extend(b.f.iter().map(|t| t.map(|i| i + first)));
            a
        }).unwrap();
        let atlas = Arc::new(cache::field(&format!("limb-{key}-atlas-1"), || import::field(&mesh, None, 1.1).blur(0.9)));
        let white = files.iter().filter_map(|f| import::obj_material(format!("{body}/right-leg/muscle--{f}.r.obj"), "tendon")).reduce(|mut a, b| {
            let first = a.v.len() as u32;
            a.v.extend(b.v);
            a.f.extend(b.f.iter().map(|t| t.map(|i| i + first)));
            a
        });
        let white = white.map(|m| Arc::new(cache::field(&format!("limb-{key}-white-1"), || import::near(&m, 1.5))));
        // Extent in the scene, by both alignments.
        let mut b: Option<Bounds> = None;
        for &p in &mesh.v {
            for (s, up) in [(thigh, true), (leg, false)] {
                let q = s.apply(p);
                if (q.y > -5.) == up || q.y.abs() < 5. {
                    let one = Bounds::new(q, q);
                    b = Some(b.map_or(one, |b| b.union(one)));
                }
            }
        }
        let mut b = b.expect("an atlas muscle").grow(8.);
        if let Some(n) = &near {
            b = b.union(n.b);
        }
        b = b.clip(Bounds::new(v3(-140., LOW, -135.), v3(130., HIGH, 130.)));
        let at = |s: Similar| { let a = atlas.clone(); move |p: V3| a.at(s.undo(p)) * s.scale };
        let (up, down) = (at(thigh), at(leg));
        const SEAM: f32 = 60.;
        let near_at = |y: f32| near.as_ref().and_then(|n| section(&|p| n.at(p), b, y));
        let above = meeting(near_at(SEAM), section(&up, b, SEAM), SEAM, 130., [0.6, 1.7]);
        let below = meeting(near_at(-SEAM), section(&down, b, -SEAM), -SEAM, 130., [0.6, 1.7]);
        let n = near.clone();
        let field = cache::field(&format!("limb-{key}-2"), || Field::from_fn(b, 1., |p| {
            let far = if p.y > 0. { up(above(p)) } else { down(below(p)) };
            match &n {
                Some(n) => {
                    let w = smooth((p.y.abs() - 52.) / 46.);
                    let d = if w < 1. { n.at(p) } else { 0. };
                    d * (1. - w) + if w > 0. { far * w } else { 0. }
                }
                // Tapers off where it dives below what the scan shows.
                None => far + 5. * (1. - smooth((p.y * from.signum() - from.abs()) / 34.)),
            }
        }).blur(0.5).largest());
        // Course of the muscle: middles of its sections.
        let f = Arc::new(field);
        let g = f.clone();
        let mut middle: Vec<V3> = (0..=((b.max.y - b.min.y) / 10.) as usize).filter_map(|i| section(&|p| g.at(p), b, b.min.y + i as f32 * 10.)).map(|s| s.0).collect();
        for _ in 0..6 {
            let old = middle.clone();
            for i in 1..old.len().saturating_sub(1) {
                middle[i] = old[i - 1] * 0.25 + old[i] * 0.5 + old[i + 1] * 0.25;
            }
        }
        assert!(middle.len() > 3, "{key} is too short");
        let along = move |p: V3| {
            let i = middle.iter().position(|m| m.y > p.y).unwrap_or(middle.len()).clamp(1, middle.len() - 1);
            let (a, z) = (middle[i.saturating_sub(2)], middle[(i + 1).min(middle.len() - 1)]);
            ((z - a).unit() + lean[0].lerp(lean[1], smooth((p.y.abs() - 20.) / 90.))).unit()
        };
        let tendon = move |p: V3| white.as_ref().map_or(0., |w| {
            let q = if p.y > 0. { thigh.undo(above(p)) } else { leg.undo(below(p)) };
            1. - smooth((w.at(q) - 0.8) / 2.6)
        });
        let muscle = Solid::new(b, move |p| f.at(p));
        let behind = matches!(key, "popliteus" | "soleus" | "semimembranosus" | "semitendinosus" | "biceps-femoris" | "adductor-magnus" | "vastus-lateralis") || key.starts_with("gastrocnemius");
        let bare = muscle.clone();
        let muscle = if !behind { muscle } else {
            let room = room.clone();
            Solid::new(muscle.b, move |p| {
                let d = bare.at(p);
                if d > 6. { d } else { smax(d, 0.5 - room.at(p), 0.8) }
            })
        };
        let cords = Arc::new(near.as_ref().map_or(vec![], |n| tendons(key, n, t, bones)));
        if cords.is_empty() {
            return Long { key, solid: muscle, along: Arc::new(along), tendon: Arc::new(tendon) };
        }
        let b = cords.iter().fold(muscle.b, |b, c| b.union(c.bounds().grow(2.)));
        let nearest = { let c = cords.clone(); move |p: V3| c.iter().map(|c| c.at(p)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap() };
        // The distance alone is needed very often, so it is sampled once.
        let narrow = cords.iter().skip(1).fold(cords[0].bounds(), |b, c| b.union(c.bounds())).grow(5.);
        let cord = Solid::new(narrow, move |p| cords.iter().map(|c| c.at(p).0).fold(f32::MAX, f32::min)).baked(0.55);
        let (n1, n2, n3) = (cord.clone(), nearest, cord);
        let m1 = muscle.clone();
        Long {
            key,
            solid: Solid::new(b, move |p| smin(muscle.at(p), n1.at(p), 2.5)),
            along: Arc::new(move |p| { let c = n2(p); let w = 1. - smooth((c.0 + 0.5) / 3.); let u = c.2 * along(p).dot(c.2).signum(); along(p).lerp(u, w).unit_or(V3::Y) }),
            // White where the tendon is the surface, fading into the red over a few mm.
            tendon: Arc::new(move |p| tendon(p).max((1. - smooth((n3.at(p) - 0.2) / 1.2)) * smooth((m1.at(p) + 1.8) / 2.6))),
        }
    }).collect()
}
