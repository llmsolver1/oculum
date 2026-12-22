//! Lighting data for the heart: occlusion, epicardial fat and contact, one record per vertex.
//! These are estimates for shading, not measurements.
use crate::{bvh::Bvh, geom::*, pack::Ready};
use rayon::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Wall,
    Inner,
    Coronary,
    /// Runs inside the septum, so it carries no fat.
    Buried,
    Great,
}

/// The parts drawn in the heart view.
fn group(id: &str) -> Option<Group> {
    Some(match id {
        "ZA-5-5" | "ZA-5-8" | "ZA-5-11" | "ZA-5-14" => Group::Wall,
        "ZA-3-352" => Group::Buried,
        "ZA-3-211" | "ZA-3-344" | "ZA-3-345" | "ZA-3-29" | "ZA-3-75" | "ZA-4-34" | "ZA-4-64"
        | "ZA-4-138" | "ZA-4-87" | "ZA-4-88" => Group::Coronary,
        "ZA-3-52" | "ZA-3-335" | "ZA-4-220" | "ZA-3-59" | "ZA-4-115" | "ZA-4-120" | "ZA-4-175"
        | "ZA-4-181" | "ZA-3-40" | "ZA-4-113" | "ZA-4-172" => Group::Great,
        _ if id.starts_with("ZA-5-") => Group::Inner,
        _ => return None,
    })
}

pub fn drawn(id: &str) -> bool {
    group(id).is_some()
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cosine-weighted directions around +Z (Fibonacci spiral).
pub fn hemisphere(n: usize) -> Vec<V3> {
    let turn = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    (0..n)
        .map(|i| {
            let u = (i as f64 + 0.5) / n as f64;
            let (r, a) = (u.sqrt(), i as f64 * turn);
            [r * a.cos(), r * a.sin(), (1.0 - u).sqrt()]
        })
        .collect()
}

pub fn around(n: V3, d: V3) -> V3 {
    let s = if n[2] >= 0.0 { 1.0 } else { -1.0 };
    let a = -1.0 / (s + n[2]);
    let b = n[0] * n[1] * a;
    let x = [1.0 + s * n[0] * n[0] * a, s * b, -s * n[0]];
    let y = [b, s + n[1] * n[1] * a, -n[1]];
    add(add(mul(x, d[0]), mul(y, d[1])), mul(n, d[2]))
}

fn tree(parts: &[&Ready]) -> Bvh {
    let (mut pos, mut tris) = (vec![], vec![]);
    for r in parts {
        let base = pos.len() as u32;
        pos.extend(&r.mesh.pos);
        tris.extend(r.mesh.tris.iter().map(|t| t.map(|v| v + base)));
    }
    Bvh::new(&pos, &tris)
}

/// Mean over a vertex and its neighbours. Copies at a crease share their value.
fn smooth(r: &Ready, value: &[f64]) -> Vec<f64> {
    let mut at: HashMap<[u64; 3], usize> = HashMap::new();
    let same: Vec<usize> = r
        .mesh
        .pos
        .iter()
        .enumerate()
        .map(|(i, p)| *at.entry(p.map(f64::to_bits)).or_insert(i))
        .collect();
    let mut sum = vec![(0.0, 0.0); value.len()];
    for t in &r.mesh.tris {
        for k in 0..3 {
            let (a, b) = (same[t[k] as usize], same[t[(k + 1) % 3] as usize]);
            sum[a].0 += value[b];
            sum[a].1 += 1.0;
            sum[b].0 += value[a];
            sum[b].1 += 1.0;
        }
    }
    same.iter()
        .map(|&i| 0.5 * value[i] + 0.5 * sum[i].0 / f64::max(sum[i].1, 1.0))
        .collect()
}

/// How much a hit at this distance darkens: fully up to 1.5 mm, a quarter at 15 mm, nothing
/// from 30 mm.
fn weight(t: f64) -> f64 {
    let mm = t * 1000.0;
    if mm < 15.0 {
        1.0 - 0.75 * smoothstep(1.5, 15.0, mm)
    } else {
        0.25 * (1.0 - smoothstep(15.0, 30.0, mm))
    }
}

/// Records `[light, fat, contact, 0]` for each vertex of a drawn part, by part id.
pub fn bake(ready: &[Ready]) -> HashMap<String, Vec<[u8; 4]>> {
    let of = |want: &[Group]| -> Vec<&Ready> {
        ready
            .iter()
            .filter(|r| group(&r.part.id).is_some_and(|g| want.contains(&g)))
            .collect()
    };
    let all = [
        Group::Wall,
        Group::Inner,
        Group::Coronary,
        Group::Buried,
        Group::Great,
    ];
    let scene = tree(&of(&all));
    let walls = tree(&of(&[Group::Wall]));
    let vessels = tree(&of(&[Group::Coronary]));
    let rays = hemisphere(96);
    of(&all)
        .par_iter()
        .map(|r| {
            let g = group(&r.part.id).unwrap();
            let point = |i: usize| (r.mesh.pos[i], unit(r.mesh.normal[i]));
            let count = r.mesh.pos.len();
            let mut light: Vec<f64> = (0..count)
                .map(|i| {
                    let (p, n) = point(i);
                    let from = mad(p, n, 0.000_25);
                    let dark: f64 = rays
                        .iter()
                        .filter_map(|d| scene.ray(from, around(n, *d), 0.03))
                        .map(weight)
                        .sum();
                    1.0 - dark / rays.len() as f64
                })
                .collect();
            for _ in 0..2 {
                light = smooth(r, &light);
            }
            // Epicardium: at least a quarter of the light leaves without meeting another wall.
            let outer: Vec<bool> = if g == Group::Wall {
                let open: Vec<f64> = (0..count)
                    .map(|i| {
                        let (p, n) = point(i);
                        let from = mad(p, n, 0.0008);
                        let free = rays
                            .iter()
                            .step_by(2)
                            .filter(|d| walls.ray(from, around(n, **d), 1.0).is_none())
                            .count();
                        free as f64 / 48.0
                    })
                    .collect();
                smooth(r, &open).iter().map(|s| *s >= 0.25).collect()
            } else {
                vec![]
            };
            let data = (0..count)
                .map(|i| {
                    let (p, n) = point(i);
                    let (mut fat, mut contact) = (0.0, 0.0);
                    match g {
                        Group::Wall if outer[i] => {
                            if let Some(h) = vessels.closest(p, 0.006) {
                                fat = 1.0 - smoothstep(0.0, 0.006, h.distance);
                                contact = 1.0 - smoothstep(0.0, 0.0015, h.distance);
                            }
                        }
                        Group::Coronary | Group::Buried | Group::Great => {
                            if let Some(h) = walls.closest(p, 0.0015) {
                                // Only the side facing the wall, so the crest stays bright.
                                let to = unit(sub(h.point, p));
                                let side = if h.distance < 0.000_25 {
                                    1.0
                                } else {
                                    smoothstep(-0.2, 0.3, dot(to, n))
                                };
                                contact = side * (1.0 - smoothstep(0.0, 0.0015, h.distance));
                            }
                        }
                        _ => {}
                    }
                    let q = |x: f64| (x * 255.0).round() as u8;
                    [q(light[i].clamp(0.52, 1.0)), q(fat), q(contact), 0]
                })
                .collect();
            (r.part.id.clone(), data)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_follow_the_normal_and_the_cosine() {
        let d = hemisphere(400);
        let mean_z: f64 = d.iter().map(|d| d[2]).sum::<f64>() / 400.0;
        assert!((mean_z - 2.0 / 3.0).abs() < 0.01);
        for n in [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], unit([1.0, -2.0, 0.5])] {
            let m = d.iter().fold([0.0; 3], |s, d| add(s, around(n, *d)));
            assert!(dot(unit(m), n) > 0.999);
        }
        assert!(weight(0.001) == 1.0 && weight(0.03) == 0.0);
        assert!((weight(0.015) - 0.25).abs() < 1e-9);
    }
}
