//! A fibre frame per muscle for the material: centre, main axis, and a convergence point for
//! fan-shaped muscles. Illustrative directions, not measured fascicles.
use crate::{blend::Result, geom::*, pack::Ready};
use std::path::Path;

/// Area-weighted centre and longest principal axis.
fn frame(r: &Ready) -> (V3, V3) {
    let (mut area, mut centre) = (0.0, [0.0; 3]);
    let parts: Vec<(V3, f64)> = r
        .mesh
        .tris
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| r.mesh.pos[v as usize]);
            (mean([a, b, c]), len(cross(sub(b, a), sub(c, a))))
        })
        .collect();
    for (p, w) in &parts {
        area += w;
        centre = mad(centre, *p, *w);
    }
    centre = mul(centre, 1.0 / f64::max(area, 1e-300));
    let mut m = [[0.0; 3]; 3];
    for (p, w) in &parts {
        let d = sub(*p, centre);
        for (row, x) in m.iter_mut().zip(d) {
            *row = mad(*row, d, x * w);
        }
    }
    // Power iteration. The start is off every axis of symmetry.
    let mut axis = unit([0.31, 0.83, 0.47]);
    for _ in 0..200 {
        let next = unit([dot(m[0], axis), dot(m[1], axis), dot(m[2], axis)]);
        if dot(next, next) < 0.5 {
            break;
        }
        axis = next;
    }
    (centre, axis)
}

/// Broad muscles converge on a narrow tendon: a point outside the surface and an axis.
fn fan(name: &str, side: f64) -> Option<(V3, V3)> {
    let has = |s: &str| name.contains(s);
    Some(if has("pectoralis major") {
        ([side * 0.204, 1.302, 0.028], [-side, 0.0, 0.0])
    } else if has("deltoid") {
        ([side * 0.22, 1.18, -0.03], [0.0, 1.0, 0.0])
    } else if has("temporalis muscle") {
        ([side * 0.056, 1.516, 0.026], [0.0, 1.0, 0.0])
    } else if has("gluteus medius") || has("gluteus minimus") {
        ([side * 0.137, 0.79, -0.026], [0.0, 1.0, 0.0])
    } else if has("latissimus") {
        ([side * 0.20, 1.315, -0.02], [-side * 0.55, -0.835, 0.0])
    } else {
        return None;
    })
}

/// `fibres.bin`: eight f32 per pick id, from 0 to the last detail part.
pub fn write(ready: &[Ready], base: usize, out: &Path) -> Result<()> {
    let mut data = vec![0f32; (base + ready.len() + 1) * 8];
    for (i, r) in ready.iter().enumerate().filter(|(_, r)| r.part.layer == 1) {
        let (mut centre, mut axis) = frame(r);
        let mut fans = 0.0;
        let side = if centre[0] < 0.0 { -1.0 } else { 1.0 };
        if let Some((c, a)) = fan(&r.part.name.to_lowercase(), side) {
            (centre, axis, fans) = (c, a, 1.0);
        }
        let size = sub(r.part.bounds[1], r.part.bounds[0]);
        let scale = (size[0].max(size[1]).max(size[2]) * 6.0).clamp(0.28, 1.0);
        let at = (base + i + 1) * 8;
        let row = [
            centre[0], centre[1], centre[2], fans, axis[0], axis[1], axis[2], scale,
        ];
        data[at..at + 8].copy_from_slice(&row.map(|x| x as f32));
    }
    let bytes: Vec<u8> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
    Ok(std::fs::write(out, bytes)?)
}
