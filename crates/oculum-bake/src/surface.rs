//! Triangle surfaces: extraction from fields, clean-up, simplification and checks.
use crate::field::Field;
use oculum_scene::math::{V3, v3};
use rayon::prelude::*;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

#[derive(Clone, Default)]
pub struct Mesh {
    pub v: Vec<V3>,
    pub f: Vec<[u32; 3]>,
}

impl Mesh {
    pub fn face_normal(&self, f: [u32; 3]) -> V3 {
        let [a, b, c] = f.map(|i| self.v[i as usize]);
        (b - a).cross(c - a)
    }
    /// Signed volume; positive when triangles face outward.
    pub fn volume(&self) -> f32 {
        self.f.iter().map(|f| {
            let [a, b, c] = f.map(|i| self.v[i as usize]);
            f64::from(a.dot(b.cross(c))) / 6.
        }).sum::<f64>() as f32
    }
    /// Edges not shared by exactly two triangles in opposite directions.
    pub fn open_edges(&self) -> usize {
        let mut e: HashMap<(u32, u32), i32> = HashMap::with_capacity(self.f.len() * 2);
        for f in &self.f {
            for i in 0..3 {
                let (a, b) = (f[i], f[(i + 1) % 3]);
                *e.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
        }
        e.values().filter(|&&n| n != 0).count()
    }
    /// Area-weighted vertex normals.
    pub fn normals(&self) -> Vec<V3> {
        let mut n = vec![V3::ZERO; self.v.len()];
        for &f in &self.f {
            let fnv = self.face_normal(f);
            for i in f {
                n[i as usize] = n[i as usize] + fnv;
            }
        }
        n.into_iter().map(V3::unit).collect()
    }
    fn compact(&mut self) {
        let mut map = vec![u32::MAX; self.v.len()];
        let mut v = vec![];
        for i in self.f.iter_mut().flatten() {
            let slot = &mut map[*i as usize];
            if *slot == u32::MAX {
                *slot = v.len() as u32;
                v.push(self.v[*i as usize]);
            }
            *i = *slot;
        }
        self.v = v;
    }

    /// Extracts the zero surface, then pulls every vertex onto `exact`. For smooth shapes.
    pub fn extract(field: &Field, exact: impl Fn(V3) -> f32 + Sync) -> Mesh {
        let mut m = Mesh::extract_raw(field);
        m.relax(&exact, field.h, 3);
        m
    }
    /// Surface nets: one vertex per crossed grid cell.
    pub fn extract_raw(field: &Field) -> Mesh {
        let [nx, ny, nz] = field.n;
        let mut cell = vec![u32::MAX; field.d.len()];
        let mut v = vec![];
        for k in 0..nz - 1 {
            for j in 0..ny - 1 {
                for i in 0..nx - 1 {
                    let c: [f32; 8] = std::array::from_fn(|q| field.d[field.idx(i + (q & 1), j + (q >> 1 & 1), k + (q >> 2))]);
                    let inside = c.iter().filter(|&&d| d < 0.).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    let (mut sum, mut n) = (V3::ZERO, 0.);
                    for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
                        if (c[a] < 0.) != (c[b] < 0.) {
                            let t = c[a] / (c[a] - c[b]);
                            let corner = |q: usize| v3((q & 1) as f32, (q >> 1 & 1) as f32, (q >> 2) as f32);
                            sum = sum + corner(a).lerp(corner(b), t);
                            n += 1.;
                        }
                    }
                    cell[field.idx(i, j, k)] = v.len() as u32;
                    v.push(field.origin + (v3(i as f32, j as f32, k as f32) + sum * (1. / n)) * field.h);
                }
            }
        }
        let mut f = vec![];
        for k in 0..nz - 1 {
            for j in 0..ny - 1 {
                for i in 0..nx - 1 {
                    let at = field.idx(i, j, k);
                    let a = field.d[at] < 0.;
                    let mut quad = |other: usize, cells: [usize; 4], ok: bool| {
                        if ok && (field.d[other] < 0.) != a {
                            let q = cells.map(|c| cell[c]);
                            let q = if a { q } else { [q[3], q[2], q[1], q[0]] };
                            // Split along the shorter diagonal.
                            let d = |x: u32, y: u32| (v[x as usize] - v[y as usize]).len();
                            if d(q[0], q[2]) <= d(q[1], q[3]) {
                                f.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
                            } else {
                                f.extend([[q[1], q[2], q[3]], [q[1], q[3], q[0]]]);
                            }
                        }
                    };
                    let id = |x: usize, y: usize, z: usize| field.idx(x, y, z);
                    if j > 0 && k > 0 {
                        quad(id(i + 1, j, k), [id(i, j - 1, k - 1), id(i, j, k - 1), at, id(i, j - 1, k)], true);
                    }
                    if i > 0 && k > 0 {
                        quad(id(i, j + 1, k), [id(i - 1, j, k - 1), id(i - 1, j, k), at, id(i, j, k - 1)], true);
                    }
                    if i > 0 && j > 0 {
                        quad(id(i, j, k + 1), [id(i - 1, j - 1, k), id(i, j - 1, k), at, id(i - 1, j, k)], true);
                    }
                }
            }
        }
        Mesh { v, f }
    }
    /// Evens out triangles by tangential smoothing, keeping every vertex on `exact`.
    pub fn relax(&mut self, exact: &(impl Fn(V3) -> f32 + Sync), h: f32, rounds: usize) {
        let e = h * 0.4;
        let grad = |p: V3| {
            v3(
                exact(p + V3::X * e) - exact(p - V3::X * e),
                exact(p + V3::Y * e) - exact(p - V3::Y * e),
                exact(p + V3::Z * e) - exact(p - V3::Z * e),
            ) * (0.5 / e)
        };
        let project = |mut p: V3| {
            for _ in 0..3 {
                let g = grad(p);
                let l = g.dot(g);
                if l < 1e-4 {
                    break;
                }
                let step = exact(p) / l;
                let s = g * step.clamp(-h, h);
                p = p - s;
            }
            p
        };
        let mut around = vec![vec![]; self.v.len()];
        for f in &self.f {
            for i in 0..3 {
                around[f[i] as usize].push(f[(i + 1) % 3]);
            }
        }
        for round in 0..=rounds {
            let old = &self.v;
            self.v = old.par_iter().enumerate().map(|(i, &p)| {
                if round == 0 || around[i].is_empty() {
                    return project(p);
                }
                let mean = around[i].iter().fold(V3::ZERO, |s, &q| s + old[q as usize]) * (1. / around[i].len() as f32);
                project(p.lerp(mean, 0.5))
            }).collect();
        }
    }

    /// Collapses edges while the surface stays within `error` mm (quadric error). Closed meshes
    /// stay closed. `keep` returns a multiplier for the error at a point: below 1 keeps detail.
    /// No edge grows beyond `longest` mm, so tissue that bends keeps enough vertices.
    pub fn simplify(&mut self, error: f32, longest: f32, keep: impl Fn(V3) -> f32) {
        #[derive(Clone, Copy, Default)]
        struct Q([f64; 10]);
        impl Q {
            fn plane(n: V3, d: f64, w: f64) -> Q {
                let (a, b, c) = (f64::from(n.x), f64::from(n.y), f64::from(n.z));
                Q([a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d].map(|v| v * w))
            }
            fn add(&mut self, o: &Q) {
                for (a, b) in self.0.iter_mut().zip(o.0) {
                    *a += b;
                }
            }
            fn eval(&self, p: V3) -> f64 {
                let (x, y, z) = (f64::from(p.x), f64::from(p.y), f64::from(p.z));
                let q = &self.0;
                q[0] * x * x + 2. * q[1] * x * y + 2. * q[2] * x * z + 2. * q[3] * x + q[4] * y * y + 2. * q[5] * y * z + 2. * q[6] * y + q[7] * z * z + 2. * q[8] * z + q[9]
            }
            fn best(&self) -> Option<V3> {
                let q = &self.0;
                let m = [[q[0], q[1], q[2]], [q[1], q[4], q[5]], [q[2], q[5], q[7]]];
                let r = [-q[3], -q[6], -q[8]];
                let det3 = |m: [[f64; 3]; 3]| {
                    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
                };
                let d = det3(m);
                let trace = q[0] + q[4] + q[7];
                if d.abs() < 1e-4 * trace.powi(3) {
                    return None;
                }
                let col = |c: usize| {
                    let mut m = m;
                    for i in 0..3 {
                        m[i][c] = r[i];
                    }
                    (det3(m) / d) as f32
                };
                Some(v3(col(0), col(1), col(2)))
            }
        }
        struct Edge {
            cost: f64,
            a: u32,
            b: u32,
            stamp: u32,
            p: V3,
        }
        impl PartialEq for Edge {
            fn eq(&self, o: &Self) -> bool {
                self.cost == o.cost
            }
        }
        impl Eq for Edge {}
        impl PartialOrd for Edge {
            fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for Edge {
            fn cmp(&self, o: &Self) -> Ordering {
                o.cost.total_cmp(&self.cost)
            }
        }
        let n = self.v.len();
        let mut q = vec![Q::default(); n];
        let mut area = vec![0f64; n];
        let mut faces = vec![vec![]; n];
        for (i, &f) in self.f.iter().enumerate() {
            let fnv = self.face_normal(f);
            let l = fnv.len();
            for a in f {
                faces[a as usize].push(i as u32);
            }
            if l < 1e-12 {
                continue;
            }
            let u = fnv * (1. / l);
            let d = -f64::from(u.dot(self.v[f[0] as usize]));
            for a in f {
                q[a as usize].add(&Q::plane(u, d, f64::from(l)));
                area[a as usize] += f64::from(l);
            }
        }
        let mut stamp = vec![0u32; n];
        let mut alive = vec![true; self.f.len()];
        let limit = f64::from(error * error);
        let make = |a: u32, b: u32, v: &[V3], q: &[Q], area: &[f64], stamp: &[u32]| -> Edge {
            let mut s = q[a as usize];
            s.add(&q[b as usize]);
            let (pa, pb) = (v[a as usize], v[b as usize]);
            let mid = pa.lerp(pb, 0.5);
            let len = (pa - pb).len();
            let mut options = vec![mid, pa, pb];
            if let Some(p) = s.best().filter(|p| (*p - mid).len() < len * 1.5) {
                options.push(p);
            }
            let w = (area[a as usize] + area[b as usize]).max(1e-12);
            let (p, cost) = options.into_iter().map(|p| (p, s.eval(p).max(0.) / w)).min_by(|x, y| x.1.total_cmp(&y.1)).unwrap();
            // A tiny length term keeps triangles even on flat areas.
            Edge { cost: cost + limit * 1e-4 * f64::from(len * len), a, b, stamp: stamp[a as usize].wrapping_add(stamp[b as usize]), p }
        };
        let mut heap = BinaryHeap::new();
        for f in &self.f {
            for i in 0..3 {
                let (a, b) = (f[i], f[(i + 1) % 3]);
                if a < b {
                    heap.push(make(a, b, &self.v, &q, &area, &stamp));
                }
            }
        }
        while let Some(e) = heap.pop() {
            let (a, b) = (e.a as usize, e.b as usize);
            if faces[a].is_empty() || faces[b].is_empty() || e.stamp != stamp[a].wrapping_add(stamp[b]) {
                continue;
            }
            let k = f64::from(keep(e.p));
            if e.cost > limit * k * k {
                continue;
            }
            // The two ends may share only the two vertices across the edge.
            let ring = |v: usize, faces: &[Vec<u32>], f: &[[u32; 3]]| -> Vec<u32> {
                let mut r: Vec<u32> = faces[v].iter().flat_map(|&i| f[i as usize]).filter(|&x| x as usize != v).collect();
                r.sort_unstable();
                r.dedup();
                r
            };
            let (ra, rb) = (ring(a, &faces, &self.f), ring(b, &faces, &self.f));
            if ra.iter().filter(|x| rb.binary_search(x).is_ok()).count() != 2 || ra.len() + rb.len() - 4 < 3 {
                continue;
            }
            // Refuse flips and slivers.
            let bad = ra.iter().chain(&rb).any(|&r| r as usize != a && r as usize != b && (self.v[r as usize] - e.p).len() > longest) || [a, b].into_iter().any(|v| {
                faces[v].iter().any(|&i| {
                    let f = self.f[i as usize];
                    if f.contains(&(a as u32)) && f.contains(&(b as u32)) {
                        return false;
                    }
                    let old = self.face_normal(f);
                    let g = f.map(|x| if x as usize == v { e.p } else { self.v[x as usize] });
                    let new = (g[1] - g[0]).cross(g[2] - g[0]);
                    let longest = (g[1] - g[0]).len().max((g[2] - g[1]).len()).max((g[0] - g[2]).len());
                    new.dot(old) < 0.35 * new.len() * old.len() || new.len() < 0.03 * longest * longest
                })
            });
            if bad {
                continue;
            }
            self.v[a] = e.p;
            let qb = q[b];
            q[a].add(&qb);
            area[a] += area[b];
            let moved = std::mem::take(&mut faces[b]);
            for i in moved {
                let f = &mut self.f[i as usize];
                if f.contains(&(a as u32)) {
                    alive[i as usize] = false;
                    let gone = *f;
                    for x in gone {
                        faces[x as usize].retain(|&y| y != i);
                    }
                } else {
                    for x in f.iter_mut() {
                        if *x as usize == b {
                            *x = a as u32;
                        }
                    }
                    faces[a].push(i);
                }
            }
            stamp[a] += 1;
            stamp[b] += 1;
            for r in ring(a, &faces, &self.f) {
                heap.push(make((a as u32).min(r), (a as u32).max(r), &self.v, &q, &area, &stamp));
            }
        }
        let mut keep = alive.iter();
        self.f.retain(|_| *keep.next().unwrap());
        self.compact();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::Bounds;
    fn ball() -> Field {
        Field::from_fn(Bounds::new(v3(-12., -12., -12.), v3(12., 12., 12.)), 0.7, |p| p.len() - 9.)
    }
    #[test]
    fn extraction_is_closed_outward_and_exact() {
        let m = Mesh::extract(&ball(), |p| p.len() - 9.);
        assert_eq!(m.open_edges(), 0);
        let want = 4. / 3. * std::f32::consts::PI * 729.;
        assert!((m.volume() / want - 1.).abs() < 0.01, "{}", m.volume());
        assert!(m.v.iter().all(|p| (p.len() - 9.).abs() < 1e-3));
    }
    #[test]
    fn simplifying_respects_the_error_limit() {
        let mut m = Mesh::extract(&ball(), |p| p.len() - 9.);
        let before = m.f.len();
        m.simplify(0.05, 1e9, |_| 1.);
        assert!(m.f.len() * 4 < before, "{} of {before}", m.f.len());
        assert_eq!(m.open_edges(), 0);
        assert!(m.v.iter().all(|p| (p.len() - 9.).abs() < 0.12));
        // The middle of every triangle is close to the ball too.
        assert!(m.f.iter().all(|f| {
            let c = f.iter().fold(V3::ZERO, |s, &i| s + m.v[i as usize]) * (1. / 3.);
            (c.len() - 9.).abs() < 0.3
        }));
    }
}
