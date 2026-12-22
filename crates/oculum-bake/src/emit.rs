//! Turns solids into scene parts: meshing, crease normals and baked surface data.
use crate::solid::Solid;
use crate::surface::Mesh;
use oculum_scene::format::{Scene, Vertex};
use oculum_scene::math::V3;
use rayon::prelude::*;
use std::collections::HashMap;

pub type Tie = ([u8; 4], [f32; 4]);

pub struct Recipe {
    pub key: String,
    pub material: &'static str,
    pub solid: Solid,
    /// Cell size, simplification error and longest edge in mm.
    pub h: f32,
    pub error: f32,
    pub longest: f32,
    pub tie: Box<dyn Fn(V3) -> Tie + Sync>,
    pub tangent: Box<dyn Fn(V3) -> V3 + Sync>,
    pub wear: Box<dyn Fn(V3) -> f32 + Sync>,
    /// The uncut bone. Faces inside it are saw cuts and become `<key>-cut` in cancellous bone.
    pub whole: Option<Solid>,
    /// The undivided solid. Where the surface is still its surface, it is shaded like it, so that
    /// two halves that touch show no seam.
    pub like: Vec<Solid>,
    /// Faces that become a part of their own: ending of its key, material, and which points.
    pub split: Vec<(&'static str, &'static str, Box<dyn Fn(V3) -> bool + Sync>)>,
    pub source: &'static str,
}
impl Recipe {
    pub fn new(key: &str, material: &'static str, solid: Solid, tie: impl Fn(V3) -> Tie + Sync + 'static) -> Recipe {
        Recipe {
            key: key.into(),
            material,
            solid,
            h: 0.8,
            error: 0.05,
            longest: f32::MAX,
            tie: Box::new(tie),
            tangent: Box::new(|_| V3::Y),
            wear: Box::new(|_| 0.),
            whole: None,
            like: vec![],
            split: vec![],
            source: "modelled",
        }
    }
    pub fn fine(mut self, h: f32, error: f32) -> Recipe {
        (self.h, self.error) = (h, error);
        self
    }
    pub fn bends(mut self, longest: f32) -> Recipe {
        self.longest = longest;
        self
    }
    pub fn along(mut self, f: impl Fn(V3) -> V3 + Sync + 'static) -> Recipe {
        self.tangent = Box::new(f);
        self
    }
    pub fn worn(mut self, f: impl Fn(V3) -> f32 + Sync + 'static) -> Recipe {
        self.wear = Box::new(f);
        self
    }
    pub fn sawn(mut self, whole: &Solid) -> Recipe {
        self.whole = Some(whole.clone());
        self
    }
    pub fn like(mut self, whole: &Solid) -> Recipe {
        self.like.push(whole.clone());
        self
    }
    pub fn split(mut self, name: &'static str, material: &'static str, which: impl Fn(V3) -> bool + Sync + 'static) -> Recipe {
        self.split.push((name, material, Box::new(which)));
        self
    }
    pub fn from(mut self, source: &'static str) -> Recipe {
        self.source = source;
        self
    }
}

/// Splits vertices where the surface has a crease, and gives each corner the true normal of the
/// face it belongs to.
fn corners(m: &Mesh, s: &Solid, e: f32) -> (Vec<(V3, V3)>, Vec<u32>) {
    let normals: Vec<[V3; 3]> = m.f.par_iter().map(|f| {
        let p = f.map(|i| m.v[i as usize]);
        let c = (p[0] + p[1] + p[2]) * (1. / 3.);
        let face = (p[1] - p[0]).cross(p[2] - p[0]).unit();
        p.map(|q| {
            // A little inside the triangle, so a sharp edge does not mix two faces.
            let n = s.grad(q.lerp(c, 0.12), e).unit_or(face);
            if n.dot(face) > 0.3 { n } else { face }
        })
    }).collect();
    let mut out: Vec<(V3, V3)> = vec![];
    let mut groups: Vec<Vec<u32>> = vec![vec![]; m.v.len()];
    let mut idx = Vec::with_capacity(m.f.len() * 3);
    let mut count: Vec<f32> = vec![];
    for (f, n) in m.f.iter().zip(&normals) {
        for (&i, &n) in f.iter().zip(n) {
            let g = &mut groups[i as usize];
            let found = g.iter().copied().find(|&k| (out[k as usize].1 * (1. / count[k as usize])).unit().dot(n) > 0.85);
            let k = found.unwrap_or_else(|| {
                out.push((m.v[i as usize], V3::ZERO));
                count.push(0.);
                g.push(out.len() as u32 - 1);
                out.len() as u32 - 1
            });
            out[k as usize].1 = out[k as usize].1 + n;
            count[k as usize] += 1.;
            idx.push(k);
        }
    }
    for v in &mut out {
        v.1 = v.1.unit();
    }
    (out, idx)
}

/// The parts of a vertex that do not depend on how it moves.
#[derive(Clone, Copy)]
struct Baked {
    p: V3,
    n: V3,
    open: f32,
    thick: f32,
    curve: f32,
}
/// Identifies a shape by its settings and by its value at many points.
fn fingerprint(r: &Recipe) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let s = &r.solid;
    for v in [r.h, r.error, r.longest, s.b.min.x, s.b.min.y, s.b.min.z, s.b.max.x, s.b.max.y, s.b.max.z] {
        v.to_bits().hash(&mut h);
    }
    let size = s.b.max - s.b.min;
    let values: Vec<u32> = (0..6000u32).into_par_iter().map(|i| {
        let f = |k: f32| (0.5 + i as f32 * k).fract();
        let q = s.b.min + V3 { x: size.x * f(0.819_172_5), y: size.y * f(0.671_043_6), z: size.z * f(0.549_700_5) };
        (s.at(q) * 512.).round().to_bits()
    }).collect();
    values.hash(&mut h);
    if !r.like.is_empty() {
        r.like.len().hash(&mut h);
    }
    h.finish()
}
fn bake(r: &Recipe) -> (Vec<Baked>, Vec<u32>) {
    let path = crate::cache::dir().join(format!("mesh-{}-{:016x}.bin", r.key, fingerprint(r)));
    if let Ok(b) = std::fs::read(&path) {
        let w: Vec<u32> = b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let n = w[0] as usize;
        let f = |i: usize| f32::from_bits(w[i]);
        let v = (0..n).map(|i| {
            let o = 1 + i * 9;
            Baked { p: V3 { x: f(o), y: f(o + 1), z: f(o + 2) }, n: V3 { x: f(o + 3), y: f(o + 4), z: f(o + 5) }, open: f(o + 6), thick: f(o + 7), curve: f(o + 8) }
        }).collect();
        return (v, w[1 + n * 9..].to_vec());
    }
    let made = surface(r);
    let mut w = vec![made.0.len() as u32];
    for v in &made.0 {
        w.extend([v.p.x, v.p.y, v.p.z, v.n.x, v.n.y, v.n.z, v.open, v.thick, v.curve].map(f32::to_bits));
    }
    w.extend(&made.1);
    std::fs::write(path, w.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>()).expect("write cache");
    made
}

fn surface(r: &Recipe) -> (Vec<Baked>, Vec<u32>) {
    let size = r.solid.b.max - r.solid.b.min;
    assert!(size.x > 0. && size.y > 0. && size.z > 0. && size.len() < 2000., "{}: bounds {:?}", r.key, r.solid.b);
    let mut m = r.solid.dual(r.h);
    m.simplify(r.error, r.longest, |_| 1.);
    assert!(!m.f.is_empty(), "{} is empty", r.key);
    let open = m.open_edges();
    if open > 0 {
        println!("  warning: {} has {open} open edges", r.key);
    }
    let (points, idx) = corners(&m, &r.solid, r.h * 0.3);
    let baked = points.par_iter().map(|&(p, n)| {
        let same = r.like.iter().filter(|w| w.at(p).abs() < 0.35).map(|w| (w, w.grad(p, r.h * 0.3).unit_or(n))).find(|(_, g)| g.dot(n) > 0.4);
        let (s, n) = same.unwrap_or((&r.solid, n));
        // Directions over the hemisphere for ambient visibility within 9 mm.
        let side = n.cross(if n.y.abs() < 0.9 { V3::Y } else { V3::X }).unit();
        let up = n.cross(side);
        let mut dark = 0.;
        for k in 0..12 {
            let a = k as f32 * 2.399963;
            let z = 1. - (k as f32 + 0.5) / 12. * 0.9;
            let q = (1. - z * z).sqrt();
            let d = side * (q * a.cos()) + up * (q * a.sin()) + n * z;
            let mut worst = 0f32;
            for t in [0.8, 1.8, 3.6, 6.5] {
                worst = worst.max(1. - (s.at(p + d * t) / (t * z.max(0.25))).clamp(0., 1.));
            }
            dark += worst * z;
        }
        let open = 1. - (dark / 6.6).clamp(0., 1.);
        let mut thick = 20f32;
        for t in [0.5f32, 1., 1.8, 3., 4.5, 6.5, 9., 12., 16.] {
            if s.at(p - n * t) > 0. {
                thick = t;
                break;
            }
        }
        let e = 1.2;
        let around: f32 = [V3::X, V3::Y, V3::Z].iter().map(|&a| s.at(p + a * e) + s.at(p - a * e)).sum();
        let bend = (around - 6. * s.at(p)) / (e * e);
        Baked { p, n, open, thick: thick / 20., curve: 0.5 + 0.5 * (bend * 1.6).clamp(-1., 1.) }
    }).collect();
    (baked, idx)
}

/// Meshes a recipe and adds it to the scene. `material` finds a material's index.
pub fn emit(scene: &mut Scene, r: &Recipe, material: &dyn Fn(&str) -> u16) {
    let (baked, idx) = bake(r);
    let vertices: Vec<Vertex> = baked.par_iter().map(|b| {
        let g = (r.tangent)(b.p);
        let side = b.n.cross(if b.n.y.abs() < 0.9 { V3::Y } else { V3::X }).unit();
        let (joints, weights) = (r.tie)(b.p);
        Vertex {
            pos: b.p,
            normal: b.n,
            tangent: (g - b.n * g.dot(b.n)).unit_or(side),
            joints,
            weights,
            open: b.open,
            thick: b.thick,
            curve: b.curve,
            wear: (r.wear)(b.p).clamp(0., 1.),
        }
    }).collect();
    let mut add = |key: &str, mat: &str, tris: &[[u32; 3]], wear: Option<&(dyn Fn(V3) -> f32 + Sync)>| {
        if tris.is_empty() {
            return;
        }
        let mut map = HashMap::new();
        let mut v = vec![];
        let i: Vec<u32> = tris.iter().flatten().map(|&k| *map.entry(k).or_insert_with(|| {
            let mut x = vertices[k as usize];
            if let Some(w) = wear {
                x.wear = w(x.pos).clamp(0., 1.);
            }
            v.push(x);
            v.len() as u32 - 1
        })).collect();
        if key.ends_with("-cut") {
            // A sawn face is flat up to its rim: its light comes from its own triangles only.
            let mut n = vec![V3::ZERO; v.len()];
            for t in i.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|k| v[k as usize].pos);
                for &k in t {
                    n[k as usize] = n[k as usize] + (b - a).cross(c - a);
                }
            }
            for (v, n) in v.iter_mut().zip(n) {
                v.normal = n.unit_or(v.normal);
            }
        }
        scene.push(key, material(mat), r.source, &v, &i);
    };
    let mut tris: Vec<[u32; 3]> = idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
    let centre = |t: &[u32; 3]| t.iter().fold(V3::ZERO, |s, &k| s + baked[k as usize].p) * (1. / 3.);
    for (name, mat, which) in &r.split {
        let (own, rest): (Vec<_>, Vec<_>) = tris.into_iter().partition(|t| which(centre(t)));
        add(&format!("{}-{name}", r.key), mat, &own, None);
        tris = rest;
    }
    match &r.whole {
        None => add(&r.key, r.material, &tris, None),
        Some(w) => {
            let (cut, skin): (Vec<_>, Vec<_>) = tris.into_iter().partition(|t| w.at(centre(t)) < -0.22);
            add(&r.key, r.material, &skin, None);
            // The dense rim of a sawn surface.
            let rim = |p: V3| 1. - ((-w.at(p) - 0.9) / 1.1).clamp(0., 1.);
            add(&format!("{}-cut", r.key), "cancellous-bone", &cut, Some(&rim));
        }
    }
}
