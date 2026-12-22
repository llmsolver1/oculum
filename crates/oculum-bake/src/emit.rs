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

/// Meshes a recipe and adds it to the scene. `material` finds a material's index.
pub fn emit(scene: &mut Scene, r: &Recipe, material: &dyn Fn(&str) -> u16) {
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
    let s = &r.solid;
    let vertices: Vec<Vertex> = points.par_iter().map(|&(p, n)| {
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
        let g = (r.tangent)(p);
        let (joints, weights) = (r.tie)(p);
        Vertex {
            pos: p,
            normal: n,
            tangent: (g - n * g.dot(n)).unit_or(side),
            joints,
            weights,
            open,
            thick: thick / 20.,
            curve: 0.5 + 0.5 * (bend * 1.6).clamp(-1., 1.),
            wear: (r.wear)(p).clamp(0., 1.),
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
        scene.push(key, material(mat), r.source, &v, &i);
    };
    let tris: Vec<[u32; 3]> = idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
    match &r.whole {
        None => add(&r.key, r.material, &tris, None),
        Some(w) => {
            let centre = |t: &[u32; 3]| t.iter().fold(V3::ZERO, |s, &k| s + points[k as usize].0) * (1. / 3.);
            let (cut, skin): (Vec<_>, Vec<_>) = tris.into_iter().partition(|t| w.at(centre(t)) < -0.22);
            add(&r.key, r.material, &skin, None);
            // The dense rim of a sawn surface.
            let rim = |p: V3| 1. - ((-w.at(p) - 0.9) / 1.1).clamp(0., 1.);
            add(&format!("{}-cut", r.key), "cancellous-bone", &cut, Some(&rim));
        }
    }
}
