//! A plain software view of surfaces, for judging shape while baking. The final look comes from
//! the real renderer (`oculum-preview`).
use crate::image::Rgb;
use crate::surface::Mesh;
use oculum_scene::math::V3;
use rayon::prelude::*;

pub struct Item<'a> {
    pub mesh: &'a Mesh,
    pub normals: Vec<V3>,
    pub colour: [f32; 3],
}
impl<'a> Item<'a> {
    pub fn new(mesh: &'a Mesh, colour: [f32; 3]) -> Self {
        Item { mesh, normals: mesh.normals(), colour }
    }
}

/// Orthographic picture of `items` from direction `from`, `mm` high, centred on `at`.
pub fn picture(items: &[Item], from: V3, up: V3, at: V3, mm: f32, w: usize, h: usize) -> Rgb {
    let back = from.unit();
    let right = up.cross(back).unit();
    let up = back.cross(right);
    let ss = 2;
    let (sw, sh) = (w * ss, h * ss);
    let scale = sh as f32 / mm;
    let layers: Vec<(Vec<f32>, Vec<[f32; 3]>)> = items.par_iter().map(|it| {
        let mut z = vec![f32::MIN; sw * sh];
        let mut c = vec![[0f32; 3]; sw * sh];
        let p: Vec<[f32; 3]> = it.mesh.v.iter().map(|&v| {
            let d = v - at;
            [d.dot(right) * scale + sw as f32 * 0.5, sh as f32 * 0.5 - d.dot(up) * scale, d.dot(back)]
        }).collect();
        for f in &it.mesh.f {
            let [a, b, q] = f.map(|i| p[i as usize]);
            let area = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
            if area >= 0. {
                continue;
            }
            let lo = |i: usize| a[i].min(b[i]).min(q[i]).floor().max(0.) as usize;
            let hi = |i: usize, m: usize| (a[i].max(b[i]).max(q[i]).ceil().max(0.) as usize).min(m);
            for y in lo(1)..hi(1, sh) {
                for x in lo(0)..hi(0, sw) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let e = |s: [f32; 3], t: [f32; 3]| (t[0] - s[0]) * (py - s[1]) - (t[1] - s[1]) * (px - s[0]);
                    let (u, v, r) = (e(b, q) / area, e(q, a) / area, e(a, b) / area);
                    if u < 0. || v < 0. || r < 0. {
                        continue;
                    }
                    let depth = a[2] * u + b[2] * v + q[2] * r;
                    let i = y * sw + x;
                    if depth > z[i] {
                        z[i] = depth;
                        let n = (it.normals[f[0] as usize] * u + it.normals[f[1] as usize] * v + it.normals[f[2] as usize] * r).unit();
                        let key = (right * -0.45 + up * 0.6 + back * 0.66).unit();
                        let half = (key + back).unit();
                        let l = 0.18 + 0.72 * n.dot(key).max(0.) + 0.14 * (0.5 + 0.5 * n.dot(right));
                        let s = 0.22 * n.dot(half).max(0.).powi(40);
                        c[i] = it.colour.map(|v| v * l + s);
                    }
                }
            }
        }
        (z, c)
    }).collect();
    let mut img = Rgb::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0f32; 3];
            for s in 0..ss * ss {
                let i = (y * ss + s / ss) * sw + x * ss + s % ss;
                let best = layers.iter().max_by(|a, b| a.0[i].total_cmp(&b.0[i]));
                let c = best.filter(|l| l.0[i] > f32::MIN).map_or([0.02, 0.022, 0.03], |l| l.1[i]);
                for k in 0..3 {
                    sum[k] += c[k] / (ss * ss) as f32;
                }
            }
            img.set(x, y, sum.map(|v| (v.clamp(0., 1.).powf(1. / 2.2) * 255.) as u8));
        }
    }
    img
}
/// Places pictures of equal size in rows.
pub fn sheet(pics: &[Rgb], columns: usize) -> Rgb {
    let (w, h) = (pics[0].w, pics[0].h);
    let mut out = Rgb::new(w * columns, h * pics.len().div_ceil(columns));
    for (i, p) in pics.iter().enumerate() {
        for y in 0..h {
            let to = ((i / columns * h + y) * out.w + i % columns * w) * 3;
            out.data[to..to + w * 3].copy_from_slice(&p.data[y * w * 3..][..w * 3]);
        }
    }
    out
}
