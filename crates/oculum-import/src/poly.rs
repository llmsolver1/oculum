//! Polygon meshes and the Blender modifiers the atlas relies on.
use crate::geom::*;
use std::collections::HashMap;

#[derive(Clone, Default)]
pub struct Poly {
    pub pos: Vec<V3>,
    pub faces: Vec<Vec<u32>>,
    pub smooth: Vec<bool>,
    pub mat: Vec<u16>,
    /// Semi-sharp edges, 0 to 1, keyed by the sorted vertex pair.
    pub crease: HashMap<(u32, u32), f64>,
    /// Weights per vertex group.
    pub groups: Vec<Vec<(u32, f64)>>,
}

pub fn key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Faces that use each edge.
pub fn edge_faces(faces: &[Vec<u32>]) -> HashMap<(u32, u32), Vec<u32>> {
    let mut m: HashMap<_, Vec<u32>> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        for (k, &a) in f.iter().enumerate() {
            m.entry(key(a, f[(k + 1) % f.len()]))
                .or_default()
                .push(i as u32);
        }
    }
    m
}

fn face_normal(pos: &[V3], f: &[u32]) -> V3 {
    // Newell's method: exact for planar polygons, stable for bent ones.
    let mut n = [0.0; 3];
    for (i, &a) in f.iter().enumerate() {
        let (p, q) = (pos[a as usize], pos[f[(i + 1) % f.len()] as usize]);
        n = add(n, cross(p, q));
    }
    unit(n)
}

impl Poly {
    pub fn transform(&mut self, m: &M4) {
        for p in &mut self.pos {
            *p = m.point(*p);
        }
        if m.det() < 0.0 {
            self.flip();
        }
    }

    pub fn flip(&mut self) {
        for f in &mut self.faces {
            f.reverse();
        }
    }

    /// Angle-weighted vertex normals.
    pub fn normals(&self) -> Vec<V3> {
        let mut out = vec![[0.0; 3]; self.pos.len()];
        for f in &self.faces {
            let n = face_normal(&self.pos, f);
            for (i, &v) in f.iter().enumerate() {
                let p = self.pos[v as usize];
                let a = self.pos[f[(i + 1) % f.len()] as usize];
                let b = self.pos[f[(i + f.len() - 1) % f.len()] as usize];
                let c = dot(unit(sub(a, p)), unit(sub(b, p))).clamp(-1.0, 1.0);
                out[v as usize] = mad(out[v as usize], n, c.acos());
            }
        }
        out.into_iter().map(unit).collect()
    }

    /// Drop faces that repeat a vertex and vertices no face uses.
    pub fn compact(&mut self) {
        let keep: Vec<bool> = self
            .faces
            .iter()
            .map(|f| {
                f.len() >= 3 && {
                    let mut s = f.clone();
                    s.sort_unstable();
                    s.windows(2).all(|w| w[0] != w[1])
                }
            })
            .collect();
        let mut it = keep.iter();
        self.faces.retain(|_| *it.next().unwrap());
        let mut it = keep.iter();
        self.smooth.retain(|_| *it.next().unwrap());
        let mut it = keep.iter();
        self.mat.retain(|_| *it.next().unwrap());
        let mut remap = vec![u32::MAX; self.pos.len()];
        let mut pos = vec![];
        for v in self.faces.iter_mut().flatten() {
            let r = &mut remap[*v as usize];
            if *r == u32::MAX {
                *r = pos.len() as u32;
                pos.push(self.pos[*v as usize]);
            }
            *v = *r;
        }
        self.pos = pos;
        self.crease = std::mem::take(&mut self.crease)
            .into_iter()
            .filter_map(|((a, b), c)| {
                let (a, b) = (remap[a as usize], remap[b as usize]);
                (a != u32::MAX && b != u32::MAX).then_some((key(a, b), c))
            })
            .collect();
        for g in &mut self.groups {
            g.retain_mut(|(v, _)| {
                *v = remap[*v as usize];
                *v != u32::MAX
            });
        }
    }

    pub fn append(&mut self, other: Poly) {
        let base = self.pos.len() as u32;
        self.pos.extend(other.pos);
        self.faces.extend(
            other
                .faces
                .into_iter()
                .map(|f| f.into_iter().map(|v| v + base).collect()),
        );
        self.smooth.extend(other.smooth);
        self.mat.extend(other.mat);
        self.crease.extend(
            other
                .crease
                .into_iter()
                .map(|((a, b), c)| ((a + base, b + base), c)),
        );
        if self.groups.len() < other.groups.len() {
            self.groups.resize(other.groups.len(), vec![]);
        }
        for (g, o) in self.groups.iter_mut().zip(other.groups) {
            g.extend(o.into_iter().map(|(v, w)| (v + base, w)));
        }
    }

    /// Catmull-Clark subdivision with semi-sharp creases. The final vertices lie on
    /// the limit surface, as Blender places them.
    pub fn subdivide(&mut self, levels: usize, keep_corners: bool) {
        for _ in 0..levels {
            self.catmull_clark(keep_corners);
        }
        if levels > 0 {
            self.project_to_limit(keep_corners);
        }
    }

    fn catmull_clark(&mut self, keep_corners: bool) {
        let nv = self.pos.len();
        let edges = edge_faces(&self.faces);
        let mut order: Vec<_> = edges.keys().copied().collect();
        order.sort_unstable();
        let edge_id: HashMap<_, _> = order
            .iter()
            .enumerate()
            .map(|(i, e)| (*e, (nv + i) as u32))
            .collect();
        let centre: Vec<V3> = self
            .faces
            .iter()
            .map(|f| mean(f.iter().map(|&v| self.pos[v as usize])))
            .collect();
        let sharp = |e: &(u32, u32)| {
            let c = self.crease.get(e).copied().unwrap_or(0.0);
            // Blender squares the 0 to 1 crease and scales it to 10 levels.
            if edges[e].len() != 2 || c >= 1.0 {
                f64::INFINITY
            } else {
                c * c * 10.0
            }
        };
        let mut pos = vec![[0.0; 3]; nv + order.len() + self.faces.len()];
        let mut faces_of = vec![vec![]; nv];
        for (i, f) in self.faces.iter().enumerate() {
            for &v in f {
                faces_of[v as usize].push(i);
            }
        }
        let mut edges_of = vec![vec![]; nv];
        for e in &order {
            edges_of[e.0 as usize].push(*e);
            edges_of[e.1 as usize].push(*e);
            let mid = lerp(self.pos[e.0 as usize], self.pos[e.1 as usize], 0.5);
            let s = sharp(e);
            pos[edge_id[e] as usize] = if s >= 1.0 {
                mid
            } else {
                let f = &edges[e];
                let soft = lerp(
                    mid,
                    lerp(centre[f[0] as usize], centre[f[1] as usize], 0.5),
                    0.5,
                );
                lerp(soft, mid, s)
            };
        }
        for v in 0..nv {
            let p = self.pos[v];
            let sharps: Vec<_> = edges_of[v]
                .iter()
                .map(|e| (*e, sharp(e)))
                .filter(|(_, s)| *s > 0.0)
                .collect();
            let other =
                |e: &(u32, u32)| self.pos[(if e.0 as usize == v { e.1 } else { e.0 }) as usize];
            let smooth = || {
                let n = faces_of[v].len() as f64;
                let f = mean(faces_of[v].iter().map(|&i| centre[i]));
                let r = mean(edges_of[v].iter().map(|e| lerp(p, other(e), 0.5)));
                mul(add(add(f, mul(r, 2.0)), mul(p, n - 3.0)), 1.0 / n)
            };
            let corner = keep_corners && faces_of[v].len() == 1;
            pos[v] = if faces_of[v].is_empty() || corner || sharps.len() > 2 {
                p
            } else if sharps.len() == 2 {
                let fold = add(
                    mul(p, 0.75),
                    mul(add(other(&sharps[0].0), other(&sharps[1].0)), 0.125),
                );
                let s = (sharps[0].1 + sharps[1].1) / 2.0;
                if s >= 1.0 {
                    fold
                } else {
                    lerp(smooth(), fold, s)
                }
            } else {
                smooth()
            };
        }
        let (mut faces, mut smooth, mut mat) = (vec![], vec![], vec![]);
        for (i, f) in self.faces.iter().enumerate() {
            let c = (nv + order.len() + i) as u32;
            pos[c as usize] = centre[i];
            for (k, &v) in f.iter().enumerate() {
                let next = edge_id[&key(v, f[(k + 1) % f.len()])];
                let prev = edge_id[&key(f[(k + f.len() - 1) % f.len()], v)];
                faces.push(vec![v, next, c, prev]);
                smooth.push(self.smooth[i]);
                mat.push(self.mat[i]);
            }
        }
        let mut crease = HashMap::new();
        for e in &order {
            let c = self.crease.get(e).copied().unwrap_or(0.0);
            if c > 0.0 {
                let s = (c * c * 10.0 - 1.0).max(0.0) / 10.0;
                let c = if c >= 1.0 { 1.0 } else { s.sqrt() };
                crease.insert(key(e.0, edge_id[e]), c);
                crease.insert(key(e.1, edge_id[e]), c);
            }
        }
        for g in &mut self.groups {
            let w: HashMap<u32, f64> = g.iter().copied().collect();
            let at = |v: u32| w.get(&v).copied().unwrap_or(0.0);
            for e in &order {
                let x = (at(e.0) + at(e.1)) / 2.0;
                if x > 0.0 {
                    g.push((edge_id[e], x));
                }
            }
            for (i, f) in self.faces.iter().enumerate() {
                let x = f.iter().map(|&v| at(v)).sum::<f64>() / f.len() as f64;
                if x > 0.0 {
                    g.push(((nv + order.len() + i) as u32, x));
                }
            }
        }
        *self = Self {
            pos,
            faces,
            smooth,
            mat,
            crease,
            groups: std::mem::take(&mut self.groups),
        };
    }

    fn project_to_limit(&mut self, keep_corners: bool) {
        let nv = self.pos.len();
        let edges = edge_faces(&self.faces);
        let mut faces_of = vec![0usize; nv];
        let mut diagonal = vec![[0.0; 3]; nv];
        for f in &self.faces {
            for (k, &v) in f.iter().enumerate() {
                faces_of[v as usize] += 1;
                diagonal[v as usize] = add(diagonal[v as usize], self.pos[f[(k + 2) % 4] as usize]);
            }
        }
        let (mut ring, mut border) = (vec![[0.0; 3]; nv], vec![[0.0; 3]; nv]);
        let (mut valence, mut borders) = (vec![0usize; nv], vec![0usize; nv]);
        let mut fixed = vec![false; nv];
        for (e, f) in &edges {
            for (a, b) in [(e.0 as usize, e.1 as usize), (e.1 as usize, e.0 as usize)] {
                ring[a] = add(ring[a], self.pos[b]);
                valence[a] += 1;
                if f.len() != 2 || self.crease.get(e).is_some_and(|c| *c >= 1.0) {
                    border[a] = add(border[a], self.pos[b]);
                    borders[a] += 1;
                } else if self.crease.get(e).is_some_and(|c| *c > 0.0) {
                    fixed[a] = true; // A crease still fading: leave the refined point.
                }
            }
        }
        for v in 0..nv {
            let n = faces_of[v] as f64;
            if fixed[v] || faces_of[v] == 0 || (keep_corners && faces_of[v] == 1) {
                continue;
            }
            match borders[v] {
                0 if valence[v] == faces_of[v] => {
                    let s = add(add(mul(self.pos[v], n * n), mul(ring[v], 4.0)), diagonal[v]);
                    self.pos[v] = mul(s, 1.0 / (n * (n + 5.0)));
                }
                2 => self.pos[v] = mul(add(mul(self.pos[v], 4.0), border[v]), 1.0 / 6.0),
                _ => {}
            }
        }
    }

    /// Give an open sheet a thickness. `offset` runs from -1 (inwards) to 1 (outwards).
    pub fn solidify(&mut self, thickness: f64, offset: f64, even: bool, rim: bool, fill: bool) {
        let mut normal = self.normals();
        if even {
            // Shell factor: keep the distance between the two faces constant.
            let mut sum = vec![(0.0, 0.0); self.pos.len()];
            for f in &self.faces {
                let n = face_normal(&self.pos, f);
                for (i, &v) in f.iter().enumerate() {
                    let p = self.pos[v as usize];
                    let a = self.pos[f[(i + 1) % f.len()] as usize];
                    let b = self.pos[f[(i + f.len() - 1) % f.len()] as usize];
                    let angle = dot(unit(sub(a, p)), unit(sub(b, p)))
                        .clamp(-1.0, 1.0)
                        .acos();
                    let c = dot(n, normal[v as usize]).abs();
                    let s = &mut sum[v as usize];
                    s.0 += angle * if c < 1e-5 { 1.0 } else { 1.0 / c };
                    s.1 += angle;
                }
            }
            for (n, (a, b)) in normal.iter_mut().zip(sum) {
                if b > 0.0 {
                    *n = mul(*n, (a / b).min(4.0));
                }
            }
        }
        // Same split as the modifier: offset_fac shifts the pair along the normal.
        let outer = thickness * (offset + 1.0) / 2.0;
        let inner = outer - thickness;
        let nv = self.pos.len() as u32;
        let border: Vec<_> = {
            let shared = edge_faces(&self.faces);
            self.faces
                .iter()
                .enumerate()
                .flat_map(|(i, f)| (0..f.len()).map(move |k| (i, f[k], f[(k + 1) % f.len()])))
                .filter(|(_, a, b)| shared[&key(*a, *b)].len() == 1)
                .collect()
        };
        let source = self.clone();
        let shift = |d: f64| -> Vec<V3> {
            source
                .pos
                .iter()
                .zip(&normal)
                .map(|(p, n)| mad(*p, *n, d))
                .collect()
        };
        let (a, b) = if thickness >= 0.0 {
            (outer, inner)
        } else {
            (inner, outer)
        };
        self.pos = shift(a);
        if fill {
            self.pos.extend(shift(b));
            for (i, f) in source.faces.iter().enumerate() {
                self.faces.push(f.iter().rev().map(|v| v + nv).collect());
                self.smooth.push(source.smooth[i]);
                self.mat.push(source.mat[i]);
            }
            if rim {
                for (i, a, b) in border {
                    self.faces.push(vec![b, a, a + nv, b + nv]);
                    self.smooth.push(source.smooth[i]);
                    self.mat.push(source.mat[i]);
                }
            }
            for g in &mut self.groups {
                let extra: Vec<_> = g.iter().map(|(v, w)| (v + nv, *w)).collect();
                g.extend(extra);
            }
        }
    }

    /// Mirror modifier. `frame` maps object space to the mirror object's space.
    pub fn mirror(&mut self, flag: i64, tolerance: f64, frame: Option<M4>) {
        let (to, back) = match frame {
            Some(m) => (m, m.inverse()),
            None => (M4::ID, M4::ID),
        };
        for axis in 0..3 {
            if flag & (8 << axis) == 0 {
                continue;
            }
            let side = |p: V3| to.point(p)[axis];
            if flag & (1 << (8 + axis)) != 0 {
                // Bisect: keep one side. The flip bit keeps the other.
                let keep = if flag & (1 << (11 + axis)) != 0 {
                    -1.0
                } else {
                    1.0
                };
                self.cut(|p| side(p) * keep);
            }
            let mut other = self.clone();
            for p in &mut other.pos {
                let mut q = to.point(*p);
                q[axis] = -q[axis];
                *p = back.point(q);
            }
            other.flip();
            let n = self.pos.len() as u32;
            // Weld the seam unless merging is off (bit 7).
            let seam: Vec<bool> = self
                .pos
                .iter()
                .map(|p| flag & 128 == 0 && 2.0 * side(*p).abs() <= tolerance)
                .collect();
            self.append(other);
            for (i, _) in seam.iter().enumerate().filter(|(_, s)| **s) {
                self.pos[i] = lerp(self.pos[i], self.pos[i + n as usize], 0.5);
            }
            for v in self.faces.iter_mut().flatten() {
                if *v >= n && seam[(*v - n) as usize] {
                    *v -= n;
                }
            }
            self.compact();
        }
    }

    /// Cut the mesh along `side(p) = 0` and keep the positive part. New edges stay open.
    pub fn cut(&mut self, side: impl Fn(V3) -> f64) {
        let d: Vec<f64> = self.pos.iter().map(|p| side(*p)).collect();
        let mut made: HashMap<(u32, u32), u32> = HashMap::new();
        let old = std::mem::take(&mut self.faces);
        let (smooth, mat) = (
            std::mem::take(&mut self.smooth),
            std::mem::take(&mut self.mat),
        );
        for (i, f) in old.into_iter().enumerate() {
            let mut g = vec![];
            for (k, &a) in f.iter().enumerate() {
                let b = f[(k + 1) % f.len()];
                let (da, db) = (d[a as usize], d[b as usize]);
                if da >= 0.0 {
                    g.push(a);
                }
                if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                    let (lo, hi) = key(a, b);
                    g.push(*made.entry((lo, hi)).or_insert_with(|| {
                        let t = d[lo as usize] / (d[lo as usize] - d[hi as usize]);
                        let p = lerp(self.pos[lo as usize], self.pos[hi as usize], t);
                        self.pos.push(p);
                        self.pos.len() as u32 - 1
                    }));
                }
            }
            if g.len() >= 3 {
                self.faces.push(g);
                self.smooth.push(smooth[i]);
                self.mat.push(mat[i]);
            }
        }
        self.compact();
    }

    pub fn triangles(&self) -> Vec<[u32; 3]> {
        let mut out = vec![];
        for f in &self.faces {
            triangulate(&self.pos, f, &mut out);
        }
        out
    }
}

/// Quads split along the better diagonal, larger polygons by ear clipping.
pub fn triangulate(pos: &[V3], f: &[u32], out: &mut Vec<[u32; 3]>) {
    let p = |i: u32| pos[i as usize];
    if f.len() == 3 {
        out.push([f[0], f[1], f[2]]);
        return;
    }
    let n = face_normal(pos, f);
    let area = |a: u32, b: u32, c: u32| dot(cross(sub(p(b), p(a)), sub(p(c), p(a))), n);
    if f.len() == 4 {
        let [a, b, c, d] = [f[0], f[1], f[2], f[3]];
        // Reject a diagonal that would fold a concave quad over.
        let ac = area(a, b, c).min(area(a, c, d)) > 0.0;
        let bd = area(a, b, d).min(area(b, c, d)) > 0.0;
        let short = dist(p(a), p(c)) <= dist(p(b), p(d));
        if ac && (short || !bd) || !bd {
            out.extend([[a, b, c], [a, c, d]]);
        } else {
            out.extend([[a, b, d], [b, c, d]]);
        }
        return;
    }
    let mut ring = f.to_vec();
    while ring.len() > 3 {
        let m = ring.len();
        let ear = (0..m)
            .filter(|&i| {
                let (a, b, c) = (ring[(i + m - 1) % m], ring[i], ring[(i + 1) % m]);
                area(a, b, c) > 0.0
                    && ring.iter().all(|&q| {
                        q == a
                            || q == b
                            || q == c
                            || area(a, b, q) < 0.0
                            || area(b, c, q) < 0.0
                            || area(c, a, q) < 0.0
                    })
            })
            // Prefer the ear with the shortest new edge.
            .min_by(|&i, &j| {
                let d = |i: usize| dist(p(ring[(i + m - 1) % m]), p(ring[(i + 1) % m]));
                d(i).total_cmp(&d(j))
            })
            .unwrap_or(1);
        out.push([ring[(ear + m - 1) % m], ring[ear], ring[(ear + 1) % m]]);
        ring.remove(ear);
    }
    out.push([ring[0], ring[1], ring[2]]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Poly {
        let pos = (0..8)
            .map(|i| std::array::from_fn(|k| if i >> k & 1 == 1 { 1.0 } else { -1.0 }))
            .collect();
        let faces: Vec<Vec<u32>> = vec![
            vec![0, 2, 3, 1],
            vec![4, 5, 7, 6],
            vec![0, 1, 5, 4],
            vec![2, 6, 7, 3],
            vec![0, 4, 6, 2],
            vec![1, 3, 7, 5],
        ];
        Poly {
            pos,
            smooth: vec![true; 6],
            mat: vec![0; 6],
            faces,
            ..Default::default()
        }
    }

    fn volume(p: &Poly) -> f64 {
        p.triangles()
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| p.pos[i as usize]);
                dot(a, cross(b, c)) / 6.0
            })
            .sum()
    }

    #[test]
    fn subdividing_a_cube_reaches_the_known_limit() {
        let mut c = cube();
        assert!((volume(&c) - 8.0).abs() < 1e-12);
        c.subdivide(1, true);
        // Limit of a valence-3 corner: (9v + 4*edge points + face points) / 24.
        let edge = [0.75, 0.75, 0.0];
        let first = {
            // One Catmull-Clark step moves the corner to 5/9.
            let v = 5.0 / 9.0;
            (9.0 * v + 4.0 * (edge[0] * 2.0) + 1.0) / 24.0
        };
        assert!((c.pos[7][0] - first).abs() < 1e-12, "{:?}", c.pos[7]);
        let once = volume(&c);
        let mut d = cube();
        d.subdivide(3, true);
        assert_eq!(d.faces.len(), 6 * 64);
        assert!(volume(&d) > 0.0 && (volume(&d) - once).abs() < 0.8);
    }

    #[test]
    fn a_full_crease_keeps_the_cube_edges() {
        let mut c = cube();
        for f in c.faces.clone() {
            for k in 0..4 {
                c.crease.insert(key(f[k], f[(k + 1) % 4]), 1.0);
            }
        }
        c.subdivide(2, true);
        assert!((volume(&c) - 8.0).abs() < 1e-9);
    }

    #[test]
    fn solidify_closes_a_sheet_with_the_requested_thickness() {
        let mut p = Poly {
            pos: vec![
                [0.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 3.0, 0.0],
                [0.0, 3.0, 0.0],
            ],
            faces: vec![vec![0, 1, 2, 3]],
            smooth: vec![true],
            mat: vec![0],
            ..Default::default()
        };
        p.solidify(0.1, -1.0, true, true, true);
        assert_eq!(p.faces.len(), 6);
        assert!((volume(&p) - 0.6).abs() < 1e-12, "{}", volume(&p));
        assert!(edge_faces(&p.faces).values().all(|f| f.len() == 2));
        let b = Bounds::of(&p.pos);
        assert_eq!((b.lo[2], b.hi[2]), (-0.1, 0.0));
    }

    #[test]
    fn concave_polygons_triangulate_without_overlap() {
        let pos: Vec<V3> = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [2.0, 1.0], [0.0, 4.0]]
            .map(|[x, y]| [x, y, 0.0])
            .to_vec();
        let mut out = vec![];
        triangulate(&pos, &[0, 1, 2, 3, 4], &mut out);
        let area: f64 = out
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| pos[i as usize]);
                cross(sub(b, a), sub(c, a))[2] / 2.0
            })
            .sum();
        assert_eq!(out.len(), 3);
        assert!((area - 10.0).abs() < 1e-12);
    }
}
