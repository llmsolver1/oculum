//! Test shapes: meshes an implicit surface and bakes the values the renderer expects. Only for
//! judging materials; real scenes come from the baker.
use oculum_scene::{Joint, Material, Scene, V3, Vertex, math::v3};
use std::collections::HashMap;

pub type Field<'a> = dyn Fn(V3) -> f32 + Sync + 'a;

pub fn sphere(p: V3, c: V3, r: f32) -> f32 {
    (p - c).len() - r
}
pub fn capsule(p: V3, a: V3, b: V3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0., 1.);
    (pa - ba * h).len() - (ra + (rb - ra) * h)
}
pub fn block(p: V3, c: V3, half: V3, round: f32) -> f32 {
    let q = p - c;
    let d = v3(q.x.abs() - half.x + round, q.y.abs() - half.y + round, q.z.abs() - half.z + round);
    d.max(V3::ZERO).len() + d.x.max(d.y).max(d.z).min(0.) - round
}
pub fn ellipsoid(p: V3, c: V3, r: V3) -> f32 {
    let q = p - c;
    let a = v3(q.x / r.x, q.y / r.y, q.z / r.z).len();
    let b = v3(q.x / (r.x * r.x), q.y / (r.y * r.y), q.z / (r.z * r.z)).len();
    if b > 1e-9 { a * (a - 1.) / b } else { -r.x.min(r.y).min(r.z) }
}
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0., 1.);
    b + (a - b) * h - k * h * (1. - h)
}
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}
/// Cheap smooth noise in -1 to 1.
pub fn lumps(p: V3, size: f32) -> f32 {
    let q = p * (1. / size);
    ((q.x * 1.7 + (q.y * 1.3).sin() * 1.2).sin() + (q.y * 1.9 + (q.z * 1.1).sin() * 1.3).sin() + (q.z * 1.6 + (q.x * 1.4).sin()).sin()) / 3.
}

pub struct Build<'a> {
    pub field: &'a Field<'a>,
    pub min: V3,
    pub max: V3,
    pub cell: f32,
    /// Fibre direction at a point.
    pub tangent: &'a (dyn Fn(V3) -> V3 + Sync),
    pub wear: &'a (dyn Fn(V3, V3) -> f32 + Sync),
    /// Joint indices and weights at a point.
    pub skin: &'a (dyn Fn(V3) -> ([u8; 4], [f32; 4]) + Sync),
}
pub fn still(_: V3) -> ([u8; 4], [f32; 4]) {
    ([0; 4], [1., 0., 0., 0.])
}
pub fn no_wear(_: V3, _: V3) -> f32 {
    0.
}
fn slope(f: &Field, p: V3, e: f32) -> V3 {
    let d = |a: V3| f(p + a * e) - f(p - a * e);
    v3(d(V3::X), d(V3::Y), d(V3::Z)).unit()
}

/// Surface nets: one vertex per cell the surface passes through, moved onto the surface.
pub fn mesh(b: &Build) -> (Vec<Vertex>, Vec<u32>) {
    let n = {
        let s = (b.max - b.min) * (1. / b.cell);
        [s.x.ceil() as usize + 2, s.y.ceil() as usize + 2, s.z.ceil() as usize + 2]
    };
    let at = |x: usize, y: usize, z: usize| {
        b.min + v3(x as f32 - 0.5, y as f32 - 0.5, z as f32 - 0.5) * b.cell
    };
    let index = |x: usize, y: usize, z: usize| x + n[0] * (y + n[1] * z);
    let mut value = vec![0f32; n[0] * n[1] * n[2]];
    let layer = n[0] * n[1];
    std::thread::scope(|s| {
        let per = n[2].div_ceil(4);
        for (k, chunk) in value.chunks_mut(layer * per).enumerate() {
            s.spawn(move || {
                for (i, v) in chunk.iter_mut().enumerate() {
                    *v = (b.field)(at(i % n[0], i / n[0] % n[1], i / layer + k * per));
                }
            });
        }
    });
    let mut ids: HashMap<usize, u32> = HashMap::new();
    let mut points = vec![];
    for z in 0..n[2] - 1 {
        for y in 0..n[1] - 1 {
            for x in 0..n[0] - 1 {
                let corner = |i: usize| (x + (i & 1), y + (i >> 1 & 1), z + (i >> 2));
                let v: [f32; 8] = std::array::from_fn(|i| {
                    let (x, y, z) = corner(i);
                    value[index(x, y, z)]
                });
                if v.iter().all(|&v| v < 0.) || v.iter().all(|&v| v >= 0.) {
                    continue;
                }
                let (mut sum, mut count) = (V3::ZERO, 0.);
                for i in 0..8 {
                    for axis in [1, 2, 4] {
                        let j = i | axis;
                        if j != i && (v[i] < 0.) != (v[j] < 0.) {
                            let (a, c) = (corner(i), corner(j));
                            let t = v[i] / (v[i] - v[j]);
                            sum = sum + at(a.0, a.1, a.2).lerp(at(c.0, c.1, c.2), t);
                            count += 1.;
                        }
                    }
                }
                ids.insert(index(x, y, z), points.len() as u32);
                points.push(sum * (1. / count));
            }
        }
    }
    let mut triangles = vec![];
    for z in 1..n[2] - 1 {
        for y in 1..n[1] - 1 {
            for x in 1..n[0] - 1 {
                let a = value[index(x, y, z)] < 0.;
                for (axis, q) in [(0, (x + 1, y, z)), (1, (x, y + 1, z)), (2, (x, y, z + 1))] {
                    if a == (value[index(q.0, q.1, q.2)] < 0.) {
                        continue;
                    }
                    let cell = |u: usize, w: usize| {
                        let c = match axis {
                            0 => (x, y - u, z - w),
                            1 => (x - w, y, z - u),
                            _ => (x - u, y - w, z),
                        };
                        ids[&index(c.0, c.1, c.2)]
                    };
                    let quad = [cell(1, 1), cell(0, 1), cell(0, 0), cell(1, 0)];
                    let quad = if a { quad } else { [quad[3], quad[2], quad[1], quad[0]] };
                    triangles.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]]);
                }
            }
        }
    }
    let mut vertices = vec![Vertex::default(); points.len()];
    std::thread::scope(|s| {
        let per = points.len().div_ceil(4).max(1);
        for (out, from) in vertices.chunks_mut(per).zip(points.chunks(per)) {
            s.spawn(move || {
                for (v, &p) in out.iter_mut().zip(from) {
                    *v = bake(b, p);
                }
            });
        }
    });
    (vertices, triangles)
}
fn bake(b: &Build, p: V3) -> Vertex {
    let f = b.field;
    let mut p = p;
    for _ in 0..2 {
        let n = slope(f, p, b.cell * 0.2);
        p = p - n * f(p).clamp(-b.cell, b.cell);
    }
    let n = slope(f, p, b.cell * 0.6);
    // Ambient visibility: how much free space there is along the normal.
    let mut open = 1.;
    for (i, d) in [1., 2.5, 5., 10.].into_iter().enumerate() {
        open -= (d - f(p + n * d)).max(0.) / d * [0.30, 0.25, 0.2, 0.15][i];
    }
    let mut thick = 0.3;
    while thick < 20. && f(p - n * thick) < 0. {
        thick += 0.6;
    }
    let e = 2.;
    let around = [V3::X, V3::Y, V3::Z].iter().map(|&a| f(p + a * e) + f(p - a * e)).sum::<f32>() / (e * e) - 6. * f(p) / (e * e);
    let (joints, weights) = (b.skin)(p);
    Vertex {
        pos: p,
        normal: n,
        tangent: (b.tangent)(p).unit_or(V3::Y),
        joints,
        weights,
        open: open.clamp(0., 1.),
        thick: thick / 20.,
        curve: (0.5 + around * 1.5).clamp(0., 1.),
        wear: (b.wear)(p, n),
    }
}

/// Collects shapes into a scene.
pub struct Stage {
    pub scene: Scene,
}
impl Stage {
    pub fn new(key: &str) -> Stage {
        let mut scene = Scene::new(key);
        scene.joints.push(Joint { key: "root".into(), parent: None, pivot: V3::ZERO });
        Stage { scene }
    }
    pub fn material(&mut self, m: Material) -> u16 {
        if let Some(i) = self.scene.materials.iter().position(|o| *o == m) {
            return i as u16;
        }
        self.scene.materials.push(m);
        (self.scene.materials.len() - 1) as u16
    }
    pub fn preset(&mut self, key: &str) -> u16 {
        self.material(oculum_scene::presets::material(key).unwrap_or_else(|| panic!("no preset {key}")))
    }
    pub fn add(&mut self, key: &str, material: u16, build: &Build) {
        let (v, i) = mesh(build);
        self.scene.push(key, material, "modelled", &v, &i);
    }
}
