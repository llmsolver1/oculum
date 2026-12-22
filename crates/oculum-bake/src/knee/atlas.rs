//! Tissues of the SPL Knee Atlas (Richolt, Jakab, Kikinis; Brigham and Women's Hospital) as
//! smooth fields. The scan is a left knee; it is mirrored here to a right knee.
use crate::field::{Bounds, Field, Stack};
use crate::nrrd::{self, Volume};
use oculum_scene::math::{V3, v3};
use std::fs;

pub const FEMUR: &[i16] = &[95];
pub const TIBIA: &[i16] = &[96];
pub const FIBULA: &[i16] = &[97];
pub const PATELLA: &[i16] = &[98];

pub struct Atlas {
    pub labels: Volume,
    pub mri: Volume,
}
/// Scene (X left, Y up, Z front, right knee) to the scan's own axes (left, posterior, superior
/// of a left knee). Only X changes sign for the mirror; the scan's posterior is minus Z.
pub fn to_scan(p: V3) -> [f32; 3] {
    [-p.x, -p.z, p.y]
}
impl Atlas {
    pub fn open(dir: &str) -> Atlas {
        let read = |n: &str| nrrd::read(&fs::read(format!("{dir}/{n}")).unwrap_or_else(|e| panic!("{dir}/{n}: {e}"))).unwrap();
        Atlas { labels: read("seg.nrrd"), mri: read("I.nrrd") }
    }
    pub fn stack(&self, labels: &[i16]) -> Stack {
        let v = &self.labels;
        let [w, h, n] = v.size;
        let (mut lo, mut hi) = ([usize::MAX; 3], [0; 3]);
        for (i, l) in v.data.iter().enumerate() {
            if labels.contains(l) {
                for (a, c) in [i % w, i / w % h, i / (w * h)].into_iter().enumerate() {
                    lo[a] = lo[a].min(c);
                    hi[a] = hi[a].max(c);
                }
            }
        }
        // In-plane margin, so distances outside stay right for a few mm.
        for a in 0..2 {
            lo[a] = lo[a].saturating_sub(24);
            hi[a] = (hi[a] + 24).min(v.size[a] - 1);
        }
        let (lo2, hi2) = (lo[2].saturating_sub(2), (hi[2] + 2).min(n - 1));
        let size = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi2 - lo2 + 1];
        let step = [v.step[0][0], v.step[1][1], v.step[2][2]];
        let low = [lo[0], lo[1], lo2];
        let origin = std::array::from_fn(|a| v.origin[a] + low[a] as f32 * step[a]);
        Stack::new(size, step, origin, |i, j, k| labels.contains(&v.data[lo[0] + i + w * (lo[1] + j + h * (lo2 + k))]))
    }
    /// Voxel centres of a tissue, for fitting.
    pub fn points(&self, labels: &[i16]) -> Vec<V3> {
        let v = &self.labels;
        let [w, h, _] = v.size;
        v.data.iter().enumerate().filter(|(_, l)| labels.contains(l)).map(|(i, _)| {
            let c = [i % w, i / w % h, i / (w * h)];
            let q: [f32; 3] = std::array::from_fn(|a| v.origin[a] + c[a] as f32 * v.step[a][a]);
            v3(-q[0], q[2], -q[1])
        }).collect()
    }
    /// Scene bounds of a set of labels.
    pub fn bounds(&self, labels: &[i16]) -> Bounds {
        let v = &self.labels;
        let [w, h, _] = v.size;
        let mut b = Bounds::new(v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9));
        for (i, l) in v.data.iter().enumerate() {
            if labels.contains(l) {
                let c = [i % w, i / w % h, i / (w * h)];
                let q: [f32; 3] = std::array::from_fn(|a| v.origin[a] + c[a] as f32 * v.step[a][a]);
                let p = v3(-q[0], q[2], -q[1]);
                b = b.union(Bounds::new(p, p));
            }
        }
        b
    }
    /// A tissue as a smooth field with spacing `h`; `soften` is the smoothing in mm.
    pub fn tissue(&self, labels: &[i16], h: f32, soften: f32) -> Field {
        let s = self.stack(labels);
        Field::from_fn(self.bounds(labels).grow(4.), h, |p| s.at(to_scan(p))).blur(soften)
    }
    pub fn mri_at(&self, p: V3) -> f32 {
        let v = &self.mri;
        let q = to_scan(p);
        let g: [f32; 3] = std::array::from_fn(|a| ((q[a] - v.origin[a]) / v.step[a][a]).clamp(0., v.size[a] as f32 - 1.001));
        let i = g.map(|x| x as usize);
        let f: [f32; 3] = std::array::from_fn(|a| g[a] - i[a] as f32);
        let mut sum = 0.;
        for c in 0..8 {
            let o = [c & 1, c >> 1 & 1, c >> 2];
            let w: f32 = (0..3).map(|a| if o[a] == 1 { f[a] } else { 1. - f[a] }).product();
            sum += w * f32::from(v.data[i[0] + o[0] + v.size[0] * (i[1] + o[1] + v.size[1] * (i[2] + o[2]))]);
        }
        sum
    }
}
