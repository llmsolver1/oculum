//! Muscles over the whole limb: the scan at the knee, Z-Anatomy above and below it. Where the two
//! meet, the atlas muscle is brought to the thickness and place it has in the scan.
use super::bones::Bones;
use super::tissue::Tissue;
use crate::cache;
use crate::field::{Bounds, Field};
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

pub fn build(t: &Tissue, bones: &Bones, body: &str) -> Vec<Long> {
    let (thigh, leg) = (bones.thigh, bones.leg);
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
        Long { key, solid: Solid::new(b, move |p| f.at(p)), along: Arc::new(along), tendon: Arc::new(tendon) }
    }).collect()
}
