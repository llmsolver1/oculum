//! Reads the heart of BodyParts3D into distance fields. Scene coordinates: millimetres from the
//! middle of the heart, X to the subject's left, Y up, Z to the front.
use crate::cache;
use crate::field::{Bounds, Field};
use crate::import;
use crate::surface::Mesh;
use oculum_scene::math::{V3, v3};
use std::fs;

/// Middle of the heart in the body atlas.
pub const CENTRE: V3 = v3(26., 1296., 26.);

/// The front of the heart is taken away, but some papillary muscles and their cords reach far
/// forward. They are pressed back to the cut, together, so that every cord keeps its hold.
fn tucked(name: &str, p: V3) -> V3 {
    let left = name.contains("mitral") || name.contains("papillary-muscle-of-left");
    if !left && !name.contains("tricuspid") && !name.contains("papillary-muscle-of-right") {
        return p;
    }
    let from = if left { -10. } else { 13. };
    let s = (p.z - from).max(0.);
    V3 { z: p.z.min(from) + 0.15 * s + 0.85 * 5. * (1. - (-s / 5.).exp()), ..p }
}

pub struct Source {
    dir: String,
    files: Vec<String>,
}
impl Source {
    pub fn new(body: &str) -> Source {
        let dir = format!("{body}/bodyparts3d");
        let mut files: Vec<String> = fs::read_dir(&dir).expect("body atlas").filter_map(|f| f.ok()?.file_name().into_string().ok()).collect();
        files.sort();
        Source { dir, files }
    }
    /// All meshes whose name starts with `heart--<name>--`, joined and moved to the scene.
    pub fn mesh(&self, name: &str) -> Mesh {
        let start = format!("heart--{name}--");
        let mut out = Mesh::default();
        for f in self.files.iter().filter(|f| f.starts_with(&start)) {
            let m = import::obj(format!("{}/{f}", self.dir));
            let first = out.v.len() as u32;
            out.v.extend(m.v.iter().map(|&p| tucked(name, p - CENTRE)));
            out.f.extend(m.f.iter().map(|t| t.map(|i| i + first)));
        }
        assert!(!out.f.is_empty(), "no mesh called {name}");
        out
    }
    /// Signed distance of a closed mesh, sampled every `h` mm and smoothed by `soft` mm.
    pub fn field(&self, name: &str, h: f32, soft: f32) -> Field {
        self.field_of(name, name, h, soft)
    }
    /// The same under another cache key.
    pub fn field_of(&self, key: &str, name: &str, h: f32, soft: f32) -> Field {
        cache::field(&format!("heart-{key}-2"), || {
            let m = self.mesh(name);
            let b = m.v.iter().fold(Bounds::new(m.v[0], m.v[0]), |b, &p| b.union(Bounds::new(p, p)));
            import::field(&m, Some(b.grow(6.)), h).blur(soft)
        })
    }
}
