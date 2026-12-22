//! A small orthographic renderer for looking at results. Not used by the app.
use crate::{blend::Result, geom::*};
use std::path::Path;

pub struct Solid {
    pub pos: Vec<V3>,
    pub normal: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    pub colour: [f64; 3],
}

pub struct Camera {
    pub centre: V3,
    /// Half the picture height in metres.
    pub half: f64,
    /// Radians. Yaw 0 looks at the front.
    pub yaw: f64,
    pub pitch: f64,
    pub size: [usize; 2],
}

const SAMPLES: usize = 2;

pub fn draw(solids: &[Solid], cam: &Camera) -> Vec<u8> {
    let [w, h] = cam.size.map(|s| s * SAMPLES);
    let (sy, cy) = cam.yaw.sin_cos();
    let (sp, cp) = cam.pitch.sin_cos();
    let right = [cy, 0.0, -sy];
    let back = [sy * cp, sp, cy * cp];
    let up = cross(back, right);
    let scale = h as f64 / 2.0 / cam.half;
    let light = unit(add(add(mul(right, -0.45), mul(up, 0.6)), mul(back, 0.75)));
    let mut depth = vec![f64::NEG_INFINITY; w * h];
    let mut colour = vec![[0.965, 0.96, 0.95]; w * h];
    for s in solids {
        let p: Vec<V3> = s
            .pos
            .iter()
            .map(|p| {
                let q = sub(*p, cam.centre);
                [
                    dot(q, right) * scale + w as f64 / 2.0,
                    h as f64 / 2.0 - dot(q, up) * scale,
                    dot(q, back),
                ]
            })
            .collect();
        for t in &s.tris {
            let [a, b, c] = t.map(|i| p[i as usize]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area.abs() < 1e-12 {
                continue;
            }
            let lo = |k: usize| a[k].min(b[k]).min(c[k]).floor().max(0.0) as usize;
            let hi = |k: usize, n: usize| {
                (a[k].max(b[k]).max(c[k]).ceil().max(0.0) as usize).min(n.saturating_sub(1))
            };
            for y in lo(1)..=hi(1, h) {
                for x in lo(0)..=hi(0, w) {
                    let q = [x as f64 + 0.5, y as f64 + 0.5];
                    let e = |u: V3, v: V3| {
                        ((v[0] - u[0]) * (q[1] - u[1]) - (v[1] - u[1]) * (q[0] - u[0])) / area
                    };
                    let (wa, wb, wc) = (e(b, c), e(c, a), e(a, b));
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let z = wa * a[2] + wb * b[2] + wc * c[2];
                    if z <= depth[y * w + x] {
                        continue;
                    }
                    depth[y * w + x] = z;
                    let n = |i: usize| s.normal[t[i] as usize];
                    let n = unit(add(add(mul(n(0), wa), mul(n(1), wb)), mul(n(2), wc)));
                    // Back faces show up in red, so inverted parts are easy to spot.
                    let front = area < 0.0;
                    let n = if front { n } else { mul(n, -1.0) };
                    let diffuse = dot(n, light).max(0.0);
                    let rim = dot(n, back).max(0.0);
                    let shine = dot(n, unit(add(light, back))).max(0.0).powi(40);
                    let base = if front { s.colour } else { [0.85, 0.1, 0.1] };
                    let k = 0.16 + 0.2 * rim + 0.72 * diffuse;
                    colour[y * w + x] = base.map(|c| (c * k + 0.12 * shine).min(1.0));
                }
            }
        }
    }
    // Darken creases from the depth buffer, enough to read the shapes.
    let radius = (h / 160).max(2) as isize;
    let shaded: Vec<V3> = (0..w * h)
        .map(|i| {
            if depth[i] == f64::NEG_INFINITY {
                return colour[i];
            }
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let mut dark = 0.0;
            for k in 0..12 {
                let a = k as f64 / 12.0 * std::f64::consts::TAU;
                let r = radius as f64 * (0.35 + 0.65 * (k % 3) as f64 / 2.0);
                let (u, v) = (x + (a.cos() * r) as isize, y + (a.sin() * r) as isize);
                if u >= 0 && v >= 0 && (u as usize) < w && (v as usize) < h {
                    let d = (depth[v as usize * w + u as usize] - depth[i]) * scale;
                    dark += (d / radius as f64).clamp(0.0, 1.0) * f64::from(d < 60.0 * r);
                }
            }
            mul(colour[i], 1.0 - 0.55 * dark / 12.0)
        })
        .collect();
    let mut out = Vec::with_capacity(cam.size[0] * cam.size[1] * 3);
    for y in 0..cam.size[1] {
        for x in 0..cam.size[0] {
            let s = mean(
                (0..SAMPLES * SAMPLES)
                    .map(|k| shaded[(y * SAMPLES + k / SAMPLES) * w + x * SAMPLES + k % SAMPLES]),
            );
            out.extend(s.map(|c| (c.clamp(0.0, 1.0).powf(1.0 / 1.6) * 255.0).round() as u8));
        }
    }
    out
}

pub fn png(path: &Path, size: [usize; 2], rgb: &[u8]) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut e = png::Encoder::new(file, size[0] as u32, size[1] as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()?.write_image_data(rgb)?;
    Ok(())
}
