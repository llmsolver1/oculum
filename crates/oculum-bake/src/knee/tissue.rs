//! Soft tissue around the joint, in its measured place.
use super::atlas::{Atlas, to_scan};
use super::band::{Band, Station};
use super::bones::{BOTTOM, Bones, TOP};
use crate::cache;
use crate::field::{Bounds, Field, smax, smin};
use crate::solid::Solid;
use oculum_scene::math::{V3, smooth, v3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Continues the scan's last sections along the limb, so skin, fat and muscle keep their order.
#[derive(Clone, Copy)]
pub struct Limb {
    /// Centre, slope of the centre line, and (radius growth per mm, 0, 0) at each end.
    up: [V3; 3],
    down: [V3; 3],
}
const EDGE: f32 = 54.;
impl Limb {
    /// Scan point to sample for `p`, and how much larger the section is there.
    pub fn map(&self, p: V3) -> (V3, f32) {
        // Beyond the scan the measured growth changes smoothly into the usual taper.
        let ([c, slope, grow], y, later) = if p.y > EDGE {
            (self.up, EDGE, 0.0016)
        } else if p.y < -EDGE {
            (self.down, -EDGE, 0.0006)
        } else {
            return (p, 1.);
        };
        let run = (p.y - y).abs();
        let settle = 22. * (1. - (-run / 22.).exp());
        let g = 1. + later * run + (grow.x - later) * settle;
        let centre = c + slope * settle;
        (v3(c.x + (p.x - centre.x) / g, y, c.z + (p.z - centre.z) / g), g)
    }
}
fn v3box(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32) -> Bounds {
    Bounds::new(v3(a, b, c), v3(d, e, f))
}
fn region() -> Bounds {
    Bounds::new(v3(-74., BOTTOM, -72.), v3(78., TOP, 72.))
}

pub struct Cartilage {
    pub solid: Solid,
    /// Smoothed cover: 1 well inside the cartilage, 0 on bare bone.
    pub cover: Field,
}

pub struct Tissue {
    pub skin: Solid,
    /// Everything under the subcutaneous fat.
    pub deep: Solid,
    /// The back of the joint capsule: from above the condyles, over the notch, to the tibia.
    pub capsule_back: Solid,
    pub cartilage: HashMap<&'static str, Cartilage>,
    pub solids: HashMap<&'static str, Solid>,
    pub bands: HashMap<&'static str, Band>,
}

/// Carries a point that is less than `clear` mm outside `solid` out to that distance.
pub fn clear_of(p: V3, solid: &Solid, clear: f32) -> V3 {
    let d = solid.at(p);
    if d < clear { p + solid.grad(p, 0.6).unit_or(V3::Z) * (clear - d).min(1.5) } else { p }
}

/// Popliteal artery, vein and tibial nerve as one bundle. The labels of the scan run into each other
/// below the joint line. Here each keeps its own round section; they lie one behind the other (artery next to
/// the bone, then the vein, then the nerve) and all of them behind the femur, the capsule, popliteus and the tibia.
fn bundle(bands: &mut HashMap<&'static str, Band>, front: &[(Solid, f32)]) {
    const KEYS: [&str; 3] = ["popliteal-artery", "popliteal-vein", "tibial-nerve"];
    const RADIUS: [f32; 3] = [3., 3.4, 2.3];
    const GAP: f32 = 1.4;
    let step = 1.5;
    let n = ((TOP - BOTTOM + 7.) / step) as usize;
    let level = |i: usize| BOTTOM - 3.5 + i as f32 * step;
    let on = |b: &Band, y: f32| b.s.iter().min_by(|a, c| (a.at.y - y).abs().total_cmp(&(c.at.y - y).abs())).unwrap().at;
    let mut way: Vec<[V3; 3]> = (0..=n).map(|i| KEYS.map(|k| V3 { y: level(i), ..on(&bands[k], level(i)) })).collect();
    // Where the labels are one lump, the vein starts behind the artery.
    for w in &mut way {
        let apart = RADIUS[0] + RADIUS[1] + GAP;
        let d = V3 { y: 0., ..w[1] - w[0] };
        if w[0].y < 8. || d.len() < apart || d.z > -0.5 * apart {
            w[1] = w[0] + v3(-0.35, 0., -0.94) * apart;
        }
    }
    let start = way.clone();
    for round in 0..500 {
        for (w, m) in way.iter_mut().zip(&start) {
            for k in 0..3 {
                if round < 440 {
                    w[k] = w[k] + (m[k] - w[k]) * 0.02;
                }
            }
            for (a, b) in [(0, 1), (1, 2), (0, 2)] {
                let apart = RADIUS[a] + RADIUS[b] + GAP;
                let d = V3 { y: 0., ..w[b] - w[a] };
                // The one further back also has to stay further back.
                let short = apart - d.len();
                if short > 0. {
                    let u = (d.unit_or(-V3::Z) - V3::Z * 0.6).unit();
                    (w[a], w[b]) = (w[a] - u * (short * 0.3), w[b] + u * (short * 0.7));
                }
                let level = w[a].z - w[b].z - 0.45 * apart;
                if level < 0. {
                    w[b].z += level * 0.5;
                }
            }
            for k in 0..3 {
                for (s, clear) in front {
                    // Always backwards: whatever is in the way lies in front.
                    let short = RADIUS[k] + clear - s.at(w[k]);
                    if short > 0. {
                        let out = V3 { y: 0., ..s.grad(w[k], 0.8) }.unit_or(-V3::Z);
                        w[k] = w[k] + (out - V3::Z * 0.9).unit() * short.min(1.2);
                    }
                }
            }
        }
        // Smooth along the course, except in the last rounds, which settle the distances.
        if round < 440 {
            let old = way.clone();
            for i in 1..n {
                for k in 0..3 {
                    way[i][k] = old[i - 1][k] * 0.25 + old[i][k] * 0.5 + old[i + 1][k] * 0.25;
                }
            }
        }
    }
    for (k, key) in KEYS.into_iter().enumerate() {
        let s = way.iter().map(|w| Station { at: w[k], side: V3::X, wide: RADIUS[k], thin: RADIUS[k] }).collect();
        bands.insert(key, Band { s }.smoothed(2));
    }
}

/// Nearest-point lookup.
struct Near<'a> {
    cell: f32,
    map: HashMap<[i32; 3], Vec<u32>>,
    pts: &'a [V3],
}
impl<'a> Near<'a> {
    fn new(pts: &'a [V3], cell: f32) -> Self {
        let mut map: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, p) in pts.iter().enumerate() {
            map.entry(p.arr().map(|v| (v / cell).floor() as i32)).or_default().push(i as u32);
        }
        Near { cell, map, pts }
    }
    fn find(&self, p: V3) -> Option<u32> {
        let c = p.arr().map(|v| (v / self.cell).floor() as i32);
        let mut best = (f32::MAX, None);
        for d in 0..27 {
            let k = [c[0] + d % 3 - 1, c[1] + d / 3 % 3 - 1, c[2] + d / 9 - 1];
            for &i in self.map.get(&k).into_iter().flatten() {
                let q = (self.pts[i as usize] - p).len();
                if q < best.0 {
                    best = (q, Some(i));
                }
            }
        }
        best.1
    }
}

/// Rebuilds a cartilage as a layer on its bone. The labels give the thickness at each point of
/// the bone; gaps and ragged edges in the labels are closed and the rim tapers to nothing.
fn cartilage(a: &Atlas, name: &str, bone: &Solid, labels: &[i16], wear: impl Fn(V3) -> f32 + Sync) -> Cartilage {
    let h = 0.7;
    let area = a.bounds(labels).grow(9.);
    let make = || {
        let m = bone.clone().within(area).dual(0.9);
        let normals: Vec<V3> = m.v.par_iter().map(|&p| bone.grad(p, 0.6).unit()).collect();
        let s = a.stack(labels);
        let raw: Vec<f32> = m.v.par_iter().zip(&normals).map(|(&p, &n)| {
            let mut out = 0f32;
            let mut first = f32::MAX;
            for i in -12..70 {
                let t = i as f32 * 0.1;
                if s.at(to_scan(p + n * t)) < 0. {
                    first = first.min(t);
                    // Stop at a second layer (the opposite cartilage).
                    if t - out > 1.4 && out > 0. {
                        break;
                    }
                    out = t;
                }
            }
            if first < 2.2 { out.max(0.) } else { 0. }
        }).collect();
        let mut ring = vec![vec![]; m.v.len()];
        for f in &m.f {
            for i in 0..3 {
                ring[f[i] as usize].push(f[(i + 1) % 3]);
            }
        }
        let spread = |v: &[f32], pick: fn(f32, f32) -> f32| -> Vec<f32> {
            (0..v.len()).into_par_iter().map(|i| ring[i].iter().fold(v[i], |b, &j| pick(b, v[j as usize]))).collect()
        };
        let soft = |v: &[f32]| -> Vec<f32> {
            (0..v.len()).into_par_iter().map(|i| {
                if ring[i].is_empty() { return v[i]; }
                let mean = ring[i].iter().map(|&j| v[j as usize]).sum::<f32>() / ring[i].len() as f32;
                0.4 * v[i] + 0.6 * mean
            }).collect()
        };
        // Close holes up to about 14 mm across, drop specks, smooth the outline.
        let mut mask: Vec<f32> = raw.iter().map(|&t| f32::from(t > 0.45)).collect();
        for _ in 0..8 { mask = spread(&mask, f32::max); }
        for _ in 0..11 { mask = spread(&mask, f32::min); }
        for _ in 0..3 { mask = spread(&mask, f32::max); }
        for _ in 0..34 { mask = soft(&mask); }
        // Thickness from the measured points only, spread over the gaps.
        let mut num: Vec<f32> = raw.iter().map(|&t| if t > 0.45 { t.min(6.) } else { 0. }).collect();
        let mut den: Vec<f32> = raw.iter().map(|&t| f32::from(t > 0.45)).collect();
        for _ in 0..22 {
            num = soft(&num);
            den = soft(&den);
        }
        let near = Near::new(&m.v, 4.);
        let value = |i: usize| {
            let rim = smooth((mask[i] - 0.35) / 0.4);
            let t = num[i] / den[i].max(0.02);
            t.clamp(1.1, 5.5) * rim - 1.2 * (1. - rim) * (1. - rim)
        };
        let thick = Field::from_fn(area, h, |p| if bone.at(p).abs() > 7. { -1.2 } else { near.find(p).map_or(-1.2, |i| value(i as usize)) }).blur(0.9);
        let cover = Field::from_fn(area, h, |p| if bone.at(p).abs() > 7. { 0. } else { near.find(p).map_or(0., |i| mask[i as usize]) }).blur(0.7);
        (thick, cover)
    };
    let both = std::cell::OnceCell::new();
    let thick = cache::field(&format!("cart-{name}-t3"), || both.get_or_init(make).0.clone());
    let cover = cache::field(&format!("cart-{name}-c3"), || both.get_or_init(make).1.clone());
    let worn = Field { d: vec![0.; thick.d.len()], ..thick.clone() }.map(|p, _| wear(p));
    let b = bone.clone();
    let solid = Solid::new(area, move |p| {
        let d = b.at(p);
        let w = worn.at(p);
        let t = thick.at(p) * (1. - w) - 1.2 * w * w;
        smax(d - t, -0.2 - d, 0.05)
    });
    let whole = Field::from_fn(solid.b.grow(1.5), 0.45, |p| solid.at(p)).largest();
    Cartilage { solid: Solid::new(solid.b, move |p| whole.at(p)), cover }
}

/// Medial wear, as in primary osteoarthritis with varus: 1 is bare bone.
pub fn medial_wear(centre: V3, half: V3, edge: f32) -> impl Fn(V3) -> f32 + Send + Sync + Clone {
    move |p: V3| {
        let d = p - centre;
        let r = v3(d.x / half.x, d.y / half.y, d.z / half.z).len();
        // An uneven border, as cartilage frays rather than ends in a circle.
        let a = d.z.atan2(d.x);
        let r = r * (1. + 0.07 * (3. * a + 0.7).sin() + 0.05 * (7. * a).sin() + 0.03 * (13. * a + 2.).sin());
        smooth((1. - r) / edge + 0.5)
    }
}

impl Tissue {
    pub fn build(a: &Atlas, bones: &Bones) -> Tissue {
        // ---- skin outline from the image itself
        let scan_skin = cache::field("scan-skin-1", || {
            let b = Bounds::new(v3(-72., -57., -69.), v3(72., 57., 69.));
            let f = Field::from_fn(b, 1., |p| a.mri_at(p)).blur(0.9);
            // Flood the air from the corners of every slice; what remains is the limb.
            let mut air = vec![false; f.d.len()];
            let mut stack: Vec<usize> = vec![];
            for j in 0..f.n[1] {
                for (i, k) in [(0, 0), (f.n[0] - 1, 0), (0, f.n[2] - 1), (f.n[0] - 1, f.n[2] - 1)] {
                    stack.push(f.idx(i, j, k));
                }
            }
            while let Some(at) = stack.pop() {
                if air[at] || f.d[at] > 235. {
                    continue;
                }
                air[at] = true;
                let c = [at % f.n[0], at / f.n[0] % f.n[1], at / (f.n[0] * f.n[1])];
                for (x, s) in [1, f.n[0], f.n[0] * f.n[1]].into_iter().enumerate() {
                    if c[x] > 0 { stack.push(at - s); }
                    if c[x] + 1 < f.n[x] { stack.push(at + s); }
                }
            }
            let d = air.iter().map(|&o| if o { 0.5 } else { -0.5 }).collect();
            Field { d, ..f }.blur(1.2).redistance().blur(1.6)
        });
        // Limb axis from the outline.
        let centre = |y: f32| -> V3 {
            let (mut s, mut n) = (V3::ZERO, 0.);
            for i in -70..=70 {
                for k in -68..=68 {
                    let p = v3(i as f32, y, k as f32);
                    if scan_skin.at(p) < 0. {
                        s = s + p;
                        n += 1.;
                    }
                }
            }
            s * (1. / f32::max(n, 1.))
        };
        let size = |y: f32| -> f32 {
            let mut n = 0.;
            for i in -70..=70 {
                for k in -68..=68 {
                    n += f32::from(scan_skin.at(v3(i as f32, y, k as f32)) < 0.);
                }
            }
            n.sqrt()
        };
        let end = |y: f32, back: f32| {
            let c = centre(y);
            let slope = (c - centre(back)) * (1. / (y - back).abs());
            [c, v3(slope.x, 0., slope.z), v3((size(y) / size(back) - 1.) / (y - back).abs(), 0., 0.)]
        };
        let limb = Limb { up: end(EDGE, 40.), down: end(-EDGE, -40.) };
        let on_limb = |f: Field| {
            let f = Arc::new(f);
            move |p: V3| {
                let (q, g) = limb.map(p);
                f.at(q) * g
            }
        };
        let skin = {
            let s = on_limb(scan_skin);
            let f = cache::field("skin-5", || Field::from_fn(region(), 1., &s).blur(1.).largest());
            // Skin rides over the bony ridges with at least 3 mm of cover.
            let ridge = Solid::all([bones.tibia.clone(), bones.fibula.clone(), bones.femur.clone(), bones.patella.clone()]);
            // Outside its box a solid only knows the way to the box, so measure again.
            let ridge = Field::from_fn(region(), 1., |p| ridge.at(p)).redistance();
            let f = cache::field("skin-over-bone-4", || Field::from_fn(region(), 1., |p| smin(f.at(p), ridge.at(p) - 3.4, 9.)).blur(0.8));
            Solid::new(region(), move |p| f.at(p))
        };

        // ---- muscles and other labelled tissue, continued along the limb
        let mut solids: HashMap<&'static str, Solid> = HashMap::new();
        let labelled: [(&'static str, &[i16], f32); 20] = [
            ("fat-pad", &[9], 1.),
            ("vastus-lateralis", &[12], 1.2),
            ("vastus-medialis", &[13], 1.2),
            ("biceps-femoris", &[15], 1.1),
            ("semimembranosus", &[16], 1.2),
            ("semitendinosus", &[17, 47], 0.8),
            ("gracilis", &[18, 48], 0.8),
            ("sartorius", &[19], 1.1),
            ("gastrocnemius-medial", &[20], 1.2),
            ("gastrocnemius-lateral", &[21], 1.2),
            ("popliteus", &[22, 44], 1.),
            ("soleus", &[23, 46], 1.2),
            ("tibialis-anterior", &[24], 1.2),
            ("extensor-digitorum", &[25], 1.1),
            ("peroneus-longus", &[26], 1.1),
            ("biceps-tendon", &[42], 0.9),
            ("adductor-tendon", &[41], 0.9),
            ("meniscus-lateral", &[81], 0.6),
            ("meniscus-medial", &[82], 0.6),
            ("saphenous-vein", &[77], 0.7),
        ];
        for (name, labels, soften) in labelled {
            let b = a.bounds(labels).grow(3.);
            let (up, down) = (b.max.y > 57., b.min.y < -57.);
            let b = Bounds::new(
                v3(b.min.x - 9., if down { BOTTOM } else { b.min.y }, b.min.z - 9.),
                v3(b.max.x + 9., if up { TOP } else { b.max.y }, b.max.z + 9.),
            ).clip(region());
            let f = cache::field(&format!("soft-{name}-4"), || {
                let scan = a.tissue(labels, 0.5, soften);
                let s = on_limb(scan);
                Field::from_fn(b, 0.6, &s).largest()
            });
            solids.insert(name, f.into());
        }

        // The label of the adductor tendon ends 34 mm below its muscle.
        {
            let (low, vm, fem) = (solids["adductor-tendon"].clone(), solids["vastus-medialis"].clone(), bones.femur.clone());
            let mut way: Vec<V3> = (0..=24).map(|i| v3(33., 32., -1.5).lerp(v3(30.5, 92., 8.), i as f32 / 24.)).collect();
            for _ in 0..60 {
                for p in &mut way[2..19] {
                    *p = clear_of(clear_of(*p, &fem, 3.), &vm, 1.8);
                }
                let old = way.clone();
                for i in 1..old.len() - 1 {
                    way[i] = old[i - 1] * 0.25 + old[i] * 0.5 + old[i + 1] * 0.25;
                }
            }
            solids.insert("adductor-tendon", low.join(Solid::wire(way, 2.1), 2.));
        }

        // ---- cords and bands
        let mut bands: HashMap<&'static str, Band> = HashMap::new();
        let fit = |l: &[i16], axis: Option<V3>, s: f32| Band::fit(&a.points(l), axis, s);
        // Ligaments spread slightly where they enter bone.
        let feet = |b: Band, by: f32| b.shape(move |t, s| {
            let e = (1. - (t.min(1. - t) / 0.18).min(1.)).powi(2);
            Station { wide: s.wide * (1. + by * e), thin: s.thin * (1. + 0.35 * by * e), ..s }
        });
        let root = |b: Band, low: &Solid, high: &Solid| -> Band {
            let ends = [low.clone(), high.clone()];
            b.shape(move |t, s| {
                let (bone, e) = if t < 0.5 { (&ends[0], t) } else { (&ends[1], 1. - t) };
                let w = (1. - e / 0.2).max(0.).powi(2);
                let depth = -1.6 - bone.at(s.at);
                Station { at: s.at + bone.grad(s.at, 0.8).unit() * (depth.clamp(-9., 9.) * w), ..s }
            })
        };
        let (fem, tib, fib) = (&bones.femur, &bones.tibia, &bones.fibula);
        bands.insert("acl", feet(root(fit(&[31], None, 4.), tib, fem), 0.35));
        bands.insert("pcl", feet(root(fit(&[32], None, 4.).no_longer(39.), tib, fem), 0.3));
        bands.insert("lcl", feet(root(fit(&[33], None, 5.), fib, fem).shape(|_, s| Station { wide: s.wide.clamp(2.2, 3.), thin: s.thin.clamp(1.6, 2.2), ..s }), 0.4));
        // The superficial MCL inserts about 60 mm below the joint line, beyond the label.
        let mcl = fit(&[34], None, 6.).shape(|_, s| Station { wide: s.wide.clamp(5., 7.5), thin: 1.3, ..s });
        let tibia = bones.tibia.clone();
        let mut low = mcl.s[0];
        let mut more = vec![];
        let down = (mcl.s[0].at - mcl.s[4.min(mcl.s.len() - 1)].at).unit();
        while low.at.y > -74. {
            let mut p = low.at + v3(down.x * 0.3, -1., down.z.max(0.12)) * 1.5;
            for _ in 0..4 {
                p = p - tibia.grad(p, 0.5) * (tibia.at(p) - 1.6);
            }
            let n = tibia.grad(p, 1.).unit();
            low = Station { at: p, side: n.cross(V3::Y).unit(), wide: 6.2, thin: 1.2 };
            more.push(low);
        }
        more.reverse();
        more.extend(mcl.s);
        bands.insert("mcl", feet(root(Band { s: more }.smoothed(6), tib, fem), 0.25));
        bands.insert("patellar-tendon", feet(root(fit(&[35], None, 5.), tib, &bones.patella).shape(|_, s| Station { wide: s.wide.clamp(12., 15.), thin: s.thin.clamp(2.3, 3.), ..s }), 0.12));
        // Not labelled in the atlas; placed from the MRI (axial slices at 48 and 57 mm).
        let q = |x: f32, y: f32, z: f32, w: f32, t: f32| Station { at: v3(x, y, z), side: v3(1., 0., 0.28).unit(), wide: w, thin: t };
        let mut quad = vec![q(-11.5, 38., 40.5, 17., 3.2), q(-9.5, 46., 38.5, 15.5, 4.2), q(-12.5, 57., 33.2, 14., 3.8)];
        for i in 1..=12 {
            let y = 57. + i as f32 * 6.;
    // Above the end of the arthrotomy it narrows to a point between the muscle bellies.
            let narrow = smooth((y - 68.) / 46.);
            quad.push(q(-13. - i as f32 * 0.5 + 3. * narrow, y, 33.4 + i as f32 * (0.25 + 0.5 * narrow), (14. + i as f32 * 0.35) * (1. - 0.86 * narrow), 3.8 - 1.6 * narrow));
        }
        let mut fine = vec![];
        for w in quad.windows(2) {
            for i in 0..5 {
                let t = i as f32 / 5.;
                fine.push(Station { at: w[0].at.lerp(w[1].at, t), side: w[0].side, wide: w[0].wide + (w[1].wide - w[0].wide) * t, thin: w[0].thin + (w[1].thin - w[0].thin) * t });
            }
        }
        bands.insert("quadriceps-tendon", Band { s: fine }.smoothed(8));
        // Gerdy's tubercle: the front outer corner of the tibial plateau.
        let mut gerdy = v3(-33., -31., 12.);
        for _ in 0..5 {
            gerdy = gerdy - tib.grad(gerdy, 0.6) * tib.at(gerdy);
        }
        let itb = fit(&[43], Some(V3::Y), 5.).shape(|_, s| Station { wide: s.wide.clamp(11., 15.), thin: 1.1, ..s });
        let bottom = itb.s[0];
        // Everything it runs over. It is a thickening of the fascia, so it lies on top of the fat pad,
        // the muscle and the capsule, not between them.
        let floor = {
            let parts: Vec<Solid> = ["fat-pad", "vastus-lateralis", "meniscus-lateral"].iter().map(|k| solids[k].clone()).chain([fem.clone()]).collect();
            let b = Bounds::new(v3(-66., -40., -34.), v3(-10., TOP, 48.));
            let f = cache::field("itb-floor-1", || Field::from_fn(b, 0.8, |p| parts.iter().map(|s| s.at(p)).fold(12., f32::min)).redistance().map(|_, d| d - 5.).redistance().map(|_, d| d + 5.).blur(1.5));
            Solid::new(b, move |p| f.at(p))
        };
        let n = 30;
        let mut course = vec![];
        for i in 0..n {
            let t = i as f32 / n as f32;
            let mut p = gerdy.lerp(bottom.at, t);
            // Slides over the lateral condyle without touching it.
            let d = fem.at(p).min(tib.at(p) + 40. * t);
            if d < 3.5 {
                p = p + fem.grad(p, 0.8).unit() * (3.5 - d);
            }
            course.push(Station { at: p, side: v3(0.25, 0., 1.).unit().lerp(bottom.side * bottom.side.z.signum(), t).unit(), wide: 7. + (bottom.wide - 7.) * t, thin: 1.1 });
        }
        course.extend(itb.s.iter().map(|s| Station { side: s.side * s.side.z.signum(), ..*s }));
        let mut course = Band { s: course }.smoothed(8);
        for _ in 0..40 {
            let last = course.s.len() - 1;
            for (i, s) in course.s.iter_mut().enumerate() {
                // The foot stays on its tubercle; the rest comes to lie on the floor, neither in it nor off it.
                let free = smooth((i as f32 / last as f32 - 0.04) / 0.10);
                let d = (1.9 - floor.at(s.at)).clamp(-1., 1.5) * free;
                let out = V3 { y: 0., ..floor.grad(s.at, 1.) }.unit_or(-V3::X);
                s.at = s.at + out * d;
                let side = V3::Y.cross(out);
                s.side = s.side.lerp(side * side.z.signum(), 0.5 * free).unit();
            }
            course = course.smoothed(2);
        }
        let itb = root(course, tib, &Solid::ball(v3(0., 900., 0.), 1.));
        let top = itb.s[itb.s.len() - 1].at;
        bands.insert("iliotibial-tract", itb.extend(true, v3(top.x + limb.up[1].x * 22., TOP + 3., top.z)));
        let round = |b: Band, lo: f32, hi: f32| b.shape(move |_, s| { let r = (s.wide * s.thin).sqrt().clamp(lo, hi); Station { wide: r, thin: r, ..s } });
        let run_on = |b: Band| {
            // Through-going vessels and nerves continue along the limb.
            let (top, bottom) = (b.s[b.s.len() - 1].at, b.s[0].at);
            let mut b = b;
            if top.y > 55. {
                b = b.extend(true, v3(top.x + limb.up[1].x * 22., TOP + 4., top.z + limb.up[1].z * 22.));
            }
            if bottom.y < -55. {
                b = b.extend(false, v3(bottom.x + limb.down[1].x * 22., BOTTOM - 4., bottom.z + limb.down[1].z * 22.));
            }
            b
        };
        for (name, l, lo, hi) in [
            ("popliteal-artery", 71, 3., 3.6),
            ("popliteal-vein", 72, 3.6, 4.6),
            ("tibial-nerve", 62, 2.2, 3.),
            ("peroneal-nerve", 61, 1.7, 2.4),
            ("small-saphenous-vein", 78, 1.2, 1.7),
            ("sural-nerve", 64, 0.9, 1.2),
        ] {
            bands.insert(name, run_on(round(fit(&[l], Some(V3::Y), 4.), lo, hi)));
        }

        // ---- the capsule behind the joint: a sheet drawn over the condyles and across the notch
        let capsule_back = {
            let mut parts = vec![fem.clone(), tib.clone(), solids["meniscus-lateral"].clone(), solids["meniscus-medial"].clone()];
            parts.extend(["acl", "pcl"].map(|k| { let b = bands[k].clone(); Solid::new(b.bounds().grow(3.), move |p| b.at(p).0) }));
            let b = Bounds::new(v3(-56., -52., -62.), v3(56., 44., 16.));
            let f = cache::field("capsule-back-1", || {
                let all = Field::from_fn(b, 0.9, |p| parts.iter().map(|s| s.at(p)).fold(16., f32::min)).redistance();
                all.map(|_, d| d - 14.).redistance().map(|_, d| d + 14.).blur(1.6)
            });
            let bone = fem.clone();
            Solid::new(v3box(-54., -37., -60., 54., 31., -1.), move |p| {
                // Drawn across the notch below, grown onto the femur just above the condyles.
                let w = smooth((p.y - 6.) / 12.);
                let d = f.at(p) * (1. - w) + bone.at(p) * w - 1.5;
                let top = p.y - 21.;
                let low = -33.5 - p.y;
                smax(smax(d, -d - 1.5, 0.1), top.max(low).max(p.z + 10. - 0.1 * p.x.abs()), 0.8)
            })
        };
        {
            // Muscle and tendon that the vessels pass behind, and the least distance to each.
            // Below the plateau popliteus and fat hold them further off the shin bone.
            // A scanned bone knows distances only up to about 4 mm; here they have to be right further out.
            let far = |s: &Solid, sink: f32| {
                let f = Field::from_fn(Bounds::new(v3(-60., BOTTOM - 6., -72.), v3(40., TOP + 6., 12.)), 1.2, |p| s.at(p)).redistance();
                Solid::new(f.bounds(), move |p| f.at(p) - sink * smooth((-26. - p.y) / 10.))
            };
            let front = [(far(fem, 0.), 4.), (far(tib, 3.), 3.), (far(fib, 0.), 1.6), (far(&solids["popliteus"], 0.), 0.5), (capsule_back.clone(), 0.5)];
            bundle(&mut bands, &front);
        }

        // The quadriceps tendon, the thin layer over the patella and the patellar tendon are one
        // continuous sheet.
        let (qt, pt, pat) = (bands["quadriceps-tendon"].clone(), bands["patellar-tendon"].clone(), bones.patella.clone());
        let range = qt.bounds().union(pt.bounds()).grow(3.).clip(region());
        let sheet = cache::field("extensor-8", || Field::from_fn(range, 0.6, |p| {
            let n = pat.grad(p, 1.).unit();
            let d = pat.at(p);
            // Front face of the patella only, thinning towards its edges.
            let cover = (d - 0.6).abs() - 1.1 + 3.5 * (1. - smooth((n.z - 0.15) / 0.45));
            smin(smin(qt.at(p).0, pt.at(p).0, 6.), cover, 5.)
        }).blur(0.5));
        solids.insert("extensor", sheet.into());

        // ---- cartilage
        let mut cart = HashMap::new();
        let femur_wear = medial_wear(v3(24., -19., 3.), v3(12., 14., 17.), 0.5);
        let tibia_wear = medial_wear(v3(20., -20., -6.), v3(11., 12., 13.), 0.5);
        cart.insert("femur", cartilage(a, "femur", &bones.femur, &[83], femur_wear));
        cart.insert("tibia-medial", cartilage(a, "tibia-medial", &bones.tibia, &[85], tibia_wear));
        cart.insert("tibia-lateral", cartilage(a, "tibia-lateral", &bones.tibia, &[84], |_| 0.));
        cart.insert("patella", cartilage(a, "patella", &bones.patella, &[86], |_| 0.));

        // ---- the deep envelope: fascia, retinacula and capsule wrap everything below the fat
        let deep = {
            let parts: Vec<Solid> = solids.iter().filter(|(k, _)| !matches!(**k, "saphenous-vein")).map(|(_, s)| s.clone())
                .chain([bones.femur.clone(), bones.tibia.clone(), bones.fibula.clone(), bones.patella.clone()])
                .chain(["iliotibial-tract", "mcl", "lcl"].iter().map(|k| {
                    let b = bands[k].clone();
                    Solid::new(b.bounds().grow(3.), move |p| b.at(p).0)
                })).collect();
            let s = skin.clone();
            let f = cache::field("deep-11", || {
                let all = Field::from_fn(region(), 1., |p| {
                    parts.iter().filter(|s| {
                        let b = s.b.grow(14.);
                        p.x > b.min.x && p.y > b.min.y && p.z > b.min.z && p.x < b.max.x && p.y < b.max.y && p.z < b.max.z
                    }).map(|s| s.at(p)).fold(14., f32::min)
                }).redistance();
                // Closing by 13 mm bridges the grooves between tendons and muscle, like fascia.
                all.map(|_, d| d - 13.).redistance().map(|_, d| d + 13.8).blur(2.6)
            });
            Solid::new(region(), move |p| smax(f.at(p), s.at(p) + 3.4, 1.))
        };
        Tissue { skin, deep, capsule_back, cartilage: cart, solids, bands }
    }
}
