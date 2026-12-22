//! Triangle meshes: smooth refinement, error-limited simplification and normals.
use crate::{bvh::Bvh, geom::*};
use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap, HashSet},
};

#[derive(Clone, Default)]
pub struct Tri {
    pub pos: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    /// One tag per triangle. Borders between tags survive simplification.
    pub tag: Vec<u8>,
}

fn edge(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Edges in sorted order with the triangles on each. Flat arrays: there are millions.
struct Edges {
    keys: Vec<(u32, u32)>,
    first: Vec<u32>,
    tris: Vec<u32>,
}

impl Edges {
    fn new(tris: &[[u32; 3]]) -> Self {
        let mut all: Vec<(u32, u32, u32)> = tris
            .iter()
            .enumerate()
            .flat_map(|(i, t)| {
                (0..3).map(move |k| {
                    let e = edge(t[k], t[(k + 1) % 3]);
                    (e.0, e.1, i as u32)
                })
            })
            .collect();
        all.sort_unstable();
        let (mut keys, mut first) = (vec![], vec![]);
        for (i, e) in all.iter().enumerate() {
            if keys.last() != Some(&(e.0, e.1)) {
                keys.push((e.0, e.1));
                first.push(i as u32);
            }
        }
        first.push(all.len() as u32);
        Self {
            keys,
            first,
            tris: all.into_iter().map(|e| e.2).collect(),
        }
    }

    fn iter(&self) -> impl Iterator<Item = ((u32, u32), &[u32])> {
        self.keys.iter().enumerate().map(|(i, e)| (*e, self.on(i)))
    }

    /// Triangles on the edge with this number.
    fn on(&self, i: usize) -> &[u32] {
        &self.tris[self.first[i] as usize..self.first[i + 1] as usize]
    }

    fn number(&self, a: u32, b: u32) -> usize {
        self.keys
            .binary_search(&edge(a, b))
            .expect("edge of this mesh")
    }
}

/// Neighbours of each vertex, all and along sharp lines.
struct Rings {
    all: Vec<Vec<u32>>,
    line: Vec<Vec<u32>>,
}

impl Rings {
    fn new(mesh: &Tri, sharp: &HashSet<(u32, u32)>) -> Self {
        let mut all = vec![vec![]; mesh.pos.len()];
        let mut line = all.clone();
        for t in &mesh.tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                all[a as usize].push(b);
                all[b as usize].push(a);
            }
        }
        for (a, b) in sharp {
            line[*a as usize].push(*b);
            line[*b as usize].push(*a);
        }
        for r in all.iter_mut().chain(&mut line) {
            r.sort_unstable();
            r.dedup();
        }
        Self { all, line }
    }

    /// Smooth vertices mix with all neighbours, vertices on a line with the two along it.
    /// Where more lines meet, the vertex stays.
    fn mix(&self, p: &[V3], smooth: impl Fn(f64) -> f64, line: f64) -> Vec<V3> {
        (0..p.len())
            .map(|v| {
                let (ring, k) = match self.line[v].len() {
                    0 => (&self.all[v], smooth(self.all[v].len() as f64)),
                    2 => (&self.line[v], line),
                    _ => return p[v],
                };
                let s = ring.iter().fold([0.0; 3], |s, &i| add(s, p[i as usize]));
                add(mul(p[v], 1.0 - k * ring.len() as f64), mul(s, k))
            })
            .collect()
    }

    /// Weight of one neighbour in a Loop step (Warren's variant).
    fn beta(n: f64) -> f64 {
        if n == 3.0 {
            3.0 / 16.0
        } else {
            3.0 / (8.0 * n)
        }
    }

    fn even(&self, p: &[V3]) -> Vec<V3> {
        self.mix(p, Self::beta, 1.0 / 8.0)
    }

    fn limit(&self, p: &[V3]) -> Vec<V3> {
        self.mix(p, |n| 1.0 / (3.0 / (8.0 * Self::beta(n)) + n), 1.0 / 6.0)
    }
}

fn area_normal(p: [V3; 3]) -> V3 {
    mul(cross(sub(p[1], p[0]), sub(p[2], p[0])), 0.5)
}

fn corner_angle(p: [V3; 3], k: usize) -> f64 {
    let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
    dot(unit(sub(b, a)), unit(sub(c, a)))
        .clamp(-1.0, 1.0)
        .acos()
}

impl Tri {
    pub fn corners(&self, t: [u32; 3]) -> [V3; 3] {
        t.map(|v| self.pos[v as usize])
    }

    fn edges(&self) -> Edges {
        Edges::new(&self.tris)
    }

    /// Merge equal positions, then drop degenerate and repeated triangles and unused vertices.
    pub fn clean(&mut self) {
        let mut weld: HashMap<[i64; 3], u32> = HashMap::new();
        let to: Vec<u32> = self
            .pos
            .iter()
            .enumerate()
            .map(|(i, p)| {
                *weld
                    .entry(p.map(|x| (x * 1e7).round() as i64))
                    .or_insert(i as u32)
            })
            .collect();
        let mut seen = HashSet::new();
        let (mut tris, mut tag) = (vec![], vec![]);
        for (t, g) in self.tris.iter().zip(&self.tag) {
            let t = t.map(|v| to[v as usize]);
            let mut key = t;
            key.sort_unstable();
            let flat = len(area_normal(self.corners(t))) < 1e-14;
            if key[0] != key[1] && key[1] != key[2] && !flat && seen.insert(key) {
                tris.push(t);
                tag.push(*g);
            }
        }
        (self.tris, self.tag) = (tris, tag);
        self.drop_unused();
    }

    pub fn drop_unused(&mut self) {
        let mut to = vec![u32::MAX; self.pos.len()];
        let mut pos = vec![];
        for v in self.tris.iter_mut().flatten() {
            if to[*v as usize] == u32::MAX {
                to[*v as usize] = pos.len() as u32;
                pos.push(self.pos[*v as usize]);
            }
            *v = to[*v as usize];
        }
        self.pos = pos;
    }

    /// Average a value per vertex with its neighbours, `times` times.
    pub fn soften(&self, value: &mut [f64], times: usize) {
        let rings = Rings::new(self, &HashSet::new());
        for _ in 0..times {
            let old = value.to_vec();
            for (v, ring) in value.iter_mut().zip(&rings.all) {
                let sum: f64 = ring.iter().map(|i| old[*i as usize]).sum();
                *v = 0.5 * *v + 0.5 * sum / ring.len().max(1) as f64;
            }
        }
    }

    /// Even out the vertices. Open borders stay.
    pub fn relax(&mut self, times: usize) {
        let open = self
            .edges()
            .iter()
            .filter(|(_, f)| f.len() == 1)
            .map(|(e, _)| e)
            .collect();
        let rings = Rings::new(self, &open);
        for _ in 0..times {
            let now = rings.mix(&self.pos, |n| 0.5 / n, 0.0);
            self.pos = now;
        }
    }

    pub fn open_edges(&self) -> usize {
        self.edges().iter().filter(|(_, f)| f.len() == 1).count()
    }

    /// Closed outlines of the open borders.
    pub fn rims(&self) -> Vec<Vec<u32>> {
        let mut next: HashMap<u32, u32> = HashMap::new();
        let edges = self.edges();
        for t in &self.tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if edges.on(edges.number(a, b)).len() == 1 {
                    next.insert(a, b);
                }
            }
        }
        let mut out = vec![];
        while let Some(&start) = next.keys().min() {
            let (mut ring, mut at) = (vec![start], start);
            while let Some(n) = next.remove(&at) {
                if n == start {
                    out.push(ring);
                    break;
                }
                ring.push(n);
                at = n;
            }
        }
        out
    }

    /// Triangle indices of each connected piece.
    pub fn pieces(&self) -> Vec<Vec<u32>> {
        let mut root: Vec<u32> = (0..self.pos.len() as u32).collect();
        fn find(r: &mut [u32], mut a: u32) -> u32 {
            while r[a as usize] != a {
                r[a as usize] = r[r[a as usize] as usize];
                a = r[a as usize];
            }
            a
        }
        for t in &self.tris {
            let a = find(&mut root, t[0]);
            for v in [t[1], t[2]] {
                let b = find(&mut root, v);
                root[b as usize] = a;
            }
        }
        let mut out: HashMap<u32, usize> = HashMap::new();
        let mut list: Vec<Vec<u32>> = vec![];
        for (i, t) in self.tris.iter().enumerate() {
            let r = find(&mut root, t[0]);
            let k = *out.entry(r).or_insert_with(|| {
                list.push(vec![]);
                list.len() - 1
            });
            list[k].push(i as u32);
        }
        list
    }

    pub fn subset(&self, tris: &[u32]) -> Tri {
        let mut t = Tri {
            pos: self.pos.clone(),
            tris: tris.iter().map(|&i| self.tris[i as usize]).collect(),
            tag: tris.iter().map(|&i| self.tag[i as usize]).collect(),
        };
        t.drop_unused();
        t
    }

    pub fn append(&mut self, o: &Tri) {
        let base = self.pos.len() as u32;
        self.pos.extend(&o.pos);
        self.tris.extend(o.tris.iter().map(|t| t.map(|v| v + base)));
        self.tag.extend(&o.tag);
    }

    pub fn area(&self) -> f64 {
        self.tris
            .iter()
            .map(|t| len(area_normal(self.corners(*t))))
            .sum()
    }

    /// Signed volume. Only meaningful for a closed surface.
    pub fn volume(&self) -> f64 {
        let o = self.pos.first().copied().unwrap_or_default();
        self.tris
            .iter()
            .map(|t| {
                let [a, b, c] = self.corners(*t).map(|p| sub(p, o));
                dot(a, cross(b, c)) / 6.0
            })
            .sum()
    }

    /// How far flat triangles stay from the smooth surface they stand for: the 90th percentile
    /// of (width across the edge * dihedral angle / 8), leaving out real creases. The width, not
    /// the length: a long edge along a thin tube is no reason to subdivide.
    pub fn facet_error(&self, crease: f64) -> f64 {
        let mut d: Vec<f64> = self
            .edges()
            .iter()
            .filter(|(_, f)| f.len() == 2)
            .filter_map(|(e, f)| {
                let n = |i: u32| unit(area_normal(self.corners(self.tris[i as usize])));
                let a = dot(n(f[0]), n(f[1])).clamp(-1.0, 1.0).acos();
                let area = |i: u32| len(area_normal(self.corners(self.tris[i as usize])));
                let l = dist(self.pos[e.0 as usize], self.pos[e.1 as usize]).max(1e-12);
                (a < crease).then_some((area(f[0]) + area(f[1])) / l * a / 8.0)
            })
            .collect();
        if d.is_empty() {
            return 0.0;
        }
        let k = d.len() * 9 / 10;
        *d.select_nth_unstable_by(k, f64::total_cmp).1
    }

    /// Border, crease, tag and non-manifold edges. Refinement keeps their line.
    fn sharp_edges(&self, crease: f64) -> HashSet<(u32, u32)> {
        let normal = |i: u32| unit(area_normal(self.corners(self.tris[i as usize])));
        self.edges()
            .iter()
            .filter(|(_, f)| {
                f.len() != 2
                    || self.tag[f[0] as usize] != self.tag[f[1] as usize]
                    || dot(normal(f[0]), normal(f[1])) < crease.cos()
            })
            .map(|(e, _)| e)
            .collect()
    }

    /// Loop subdivision. Plain subdivision would shrink the shape, so the control points are first
    /// moved to bring the smooth surface back to the original. What a point misses is shared with
    /// its neighbours: the surface follows the shape, but not each single vertex, which would bring
    /// back the facets.
    pub fn refine(&mut self, levels: usize, crease: f64) {
        if levels == 0 {
            return;
        }
        let mut sharp = self.sharp_edges(crease);
        let want = self.pos.clone();
        let rings = Rings::new(self, &sharp);
        for _ in 0..5 {
            let now = rings.limit(&self.pos);
            let miss: Vec<V3> = want.iter().zip(now).map(|(w, n)| sub(*w, n)).collect();
            let miss = rings.mix(&miss, |n| 0.5 / n, 0.25);
            for (q, m) in self.pos.iter_mut().zip(miss) {
                *q = add(*q, m);
            }
        }
        for _ in 0..levels {
            self.split(&mut sharp);
        }
        self.pos = Rings::new(self, &sharp).limit(&self.pos);
    }

    fn split(&mut self, sharp: &mut HashSet<(u32, u32)>) {
        let rings = Rings::new(self, sharp);
        let mut pos = rings.even(&self.pos);
        let edges = self.edges();
        let mut next = HashSet::with_capacity(sharp.len() * 2);
        let first = pos.len() as u32;
        for (e, f) in edges.iter() {
            let (a, b) = (self.pos[e.0 as usize], self.pos[e.1 as usize]);
            let m = pos.len() as u32;
            if sharp.contains(&e) {
                pos.push(lerp(a, b, 0.5));
                next.extend([edge(e.0, m), edge(e.1, m)]);
            } else {
                let far = f.iter().fold([0.0; 3], |s, &i| {
                    let t = self.tris[i as usize];
                    let o = t.iter().find(|v| **v != e.0 && **v != e.1).unwrap();
                    add(s, self.pos[*o as usize])
                });
                pos.push(add(mul(add(a, b), 0.375), mul(far, 0.125)));
            }
        }
        let (mut tris, mut tag) = (vec![], vec![]);
        for (t, g) in self.tris.iter().zip(&self.tag) {
            let [a, b, c] = *t;
            let mid = |a, b| first + edges.number(a, b) as u32;
            let (x, y, z) = (mid(a, b), mid(b, c), mid(c, a));
            tris.extend([[a, x, z], [x, b, y], [z, y, c], [x, y, z]]);
            tag.extend([*g; 4]);
        }
        *sharp = next;
        *self = Tri { pos, tris, tag };
    }

    /// Corner normals. Faces more than `crease` apart do not blend.
    pub fn corner_normals(&self, crease: f64) -> Vec<[V3; 3]> {
        let normal: Vec<V3> = self
            .tris
            .iter()
            .map(|t| unit(area_normal(self.corners(*t))))
            .collect();
        let mut fan: Vec<Vec<(u32, f64)>> = vec![vec![]; self.pos.len()];
        for (i, t) in self.tris.iter().enumerate() {
            let p = self.corners(*t);
            for k in 0..3 {
                fan[t[k] as usize].push((i as u32, corner_angle(p, k)));
            }
        }
        let limit = crease.cos();
        self.tris
            .iter()
            .enumerate()
            .map(|(i, t)| {
                t.map(|v| {
                    let s = fan[v as usize]
                        .iter()
                        .filter(|(j, _)| dot(normal[*j as usize], normal[i]) >= limit)
                        .fold([0.0; 3], |s, (j, a)| mad(s, normal[*j as usize], *a));
                    let s = unit(s);
                    if dot(s, s) > 0.5 { s } else { normal[i] }
                })
            })
            .collect()
    }
}

/// Symmetric 4x4 quadric plus its total weight.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10], f64);

impl Quadric {
    fn plane(n: V3, at: V3, w: f64) -> Self {
        let d = -dot(n, at);
        let [a, b, c] = n;
        Self(
            [
                a * a,
                a * b,
                a * c,
                a * d,
                b * b,
                b * c,
                b * d,
                c * c,
                c * d,
                d * d,
            ]
            .map(|x| x * w),
            w,
        )
    }

    fn sum(mut self, o: &Self) -> Self {
        for (a, b) in self.0.iter_mut().zip(o.0) {
            *a += b;
        }
        self.1 += o.1;
        self
    }

    /// Weighted mean square distance to the planes.
    fn error(&self, [x, y, z]: V3) -> f64 {
        let q = &self.0;
        let e = q[0] * x * x
            + q[4] * y * y
            + q[7] * z * z
            + 2.0 * (q[1] * x * y + q[2] * x * z + q[5] * y * z)
            + 2.0 * (q[3] * x + q[6] * y + q[8] * z)
            + q[9];
        (e / self.1.max(1e-300)).max(0.0)
    }

    fn best(&self) -> Option<V3> {
        let q = &self.0;
        let m = [[q[0], q[1], q[2]], [q[1], q[4], q[5]], [q[2], q[5], q[7]]];
        let r = [-q[3], -q[6], -q[8]];
        let det = dot(m[0], cross(m[1], m[2]));
        let scale = (q[0] + q[4] + q[7]).max(1e-300);
        // Flat or straight regions have no unique optimum.
        if det.abs() < 1e-6 * scale.powi(3) {
            return None;
        }
        Some([
            dot(r, cross(m[1], m[2])) / det,
            dot(r, cross(m[2], m[0])) / det,
            dot(r, cross(m[0], m[1])) / det,
        ])
    }
}

/// How many replaced points a vertex remembers: the farthest ones.
const WITNESSES: usize = 10;
/// Most neighbours a vertex may get. Keeps triangles compact.
const NEIGHBOURS: usize = 14;

struct Move {
    cost: f64,
    a: u32,
    b: u32,
    stamp: u32,
    to: V3,
}

impl PartialEq for Move {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Move {}
impl PartialOrd for Move {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Move {
    fn cmp(&self, o: &Self) -> Ordering {
        // Smallest cost first. Vertex numbers make the order repeatable.
        o.cost
            .total_cmp(&self.cost)
            .then_with(|| (o.a, o.b).cmp(&(self.a, self.b)))
    }
}

#[derive(Clone, Copy)]
pub struct Limit {
    /// Allowed mean distance in metres. No replaced point may end up more than twice as far.
    pub error: f64,
    /// Longest edge a collapse may create.
    pub edge: f64,
    /// Share of a piece's own thickness that may be lost.
    pub thin: f64,
}

/// Collapse edges while the surface stays within `limit.error`. Works piece by piece: thin
/// pieces get a tighter limit, so a 0.5 mm nerve does not turn into a sliver.
pub fn simplify(mesh: &Tri, limit: Limit) -> Tri {
    let mut out = Tri::default();
    for piece in mesh.pieces() {
        let part = mesh.subset(&piece);
        let area = part.area();
        // For a tube 2V/A is its radius, for a plate its thickness.
        let thick = 2.0 * part.volume().abs() / area.max(1e-300);
        let open = part.edges().iter().any(|(_, f)| f.len() == 1);
        let size = if open { area.sqrt() * 0.2 } else { thick };
        let error = limit.error.min(size * limit.thin);
        out.append(&collapse(&part, Limit { error, ..limit }));
    }
    out
}

fn collapse(mesh: &Tri, limit: Limit) -> Tri {
    let mut pos = mesh.pos.clone();
    let mut tris = mesh.tris.clone();
    let mut dead = vec![false; tris.len()];
    let mut fan: Vec<Vec<u32>> = vec![vec![]; pos.len()];
    let mut q = vec![Quadric::default(); pos.len()];
    // A mean hides a lost ridge, so each vertex checks the original points it stands for.
    let mut witness: Vec<Vec<V3>> = pos.iter().map(|p| vec![*p]).collect();
    for (i, t) in tris.iter().enumerate() {
        let n = area_normal(mesh.corners(*t));
        let (a, n) = (len(n), unit(n));
        for v in t {
            fan[*v as usize].push(i as u32);

            q[*v as usize] = q[*v as usize].sum(&Quadric::plane(n, pos[*v as usize], a / 3.0));
        }
    }
    let edges = mesh.edges();
    let mut border = vec![false; pos.len()];
    let mut fixed = vec![false; pos.len()];
    for (e, f) in edges.iter() {
        let (a, b) = (pos[e.0 as usize], pos[e.1 as usize]);
        let seam = f.len() == 2 && mesh.tag[f[0] as usize] != mesh.tag[f[1] as usize];
        if f.len() == 2 && !seam {
            continue;
        }
        let w = dot(sub(b, a), sub(b, a)) * if seam { 0.5 } else { 4.0 };
        for i in f {
            let n = unit(area_normal(mesh.corners(mesh.tris[*i as usize])));
            let side = unit(cross(n, sub(b, a)));
            for v in [e.0, e.1] {
                q[v as usize] = q[v as usize].sum(&Quadric::plane(side, a, w));
            }
        }
        for v in [e.0, e.1] {
            border[v as usize] |= f.len() == 1;
            fixed[v as usize] |= f.len() > 2;
        }
    }
    let mut stamp = vec![0u32; pos.len()];
    let bound = limit.error * limit.error;
    let plan = |a: u32, b: u32, pos: &[V3], q: &[Quadric], stamp: &[u32]| -> Option<Move> {
        let (pa, pb) = (pos[a as usize], pos[b as usize]);
        let l = dist(pa, pb);
        let s = q[a as usize].sum(&q[b as usize]);
        let mid = lerp(pa, pb, 0.5);
        let mut to = [pa, pb, mid]
            .into_iter()
            .chain(s.best().filter(|p| dist(*p, mid) < l))
            .map(|p| (s.error(p), p))
            .min_by(|x, y| x.0.total_cmp(&y.0))?;
        // On flat ground any point is as good: the middle gives even triangles.
        if s.error(mid) <= to.0 + bound * 1e-4 {
            to = (s.error(mid), mid);
        }
        (to.0 <= bound).then(|| Move {
            cost: to.0 + l * l * 1e-6,
            a,
            b,
            stamp: stamp[a as usize].wrapping_add(stamp[b as usize]),
            to: to.1,
        })
    };
    let mut heap: BinaryHeap<Move> = edges
        .keys
        .iter()
        .filter_map(|e| plan(e.0, e.1, &pos, &q, &stamp))
        .collect();
    drop(edges);
    // Neighbours of a vertex, sorted. The buffers are reused: this runs for every candidate.
    let around = |v: u32, fan: &[Vec<u32>], tris: &[[u32; 3]], out: &mut Vec<u32>| {
        out.clear();
        for t in &fan[v as usize] {
            out.extend(tris[*t as usize].iter().filter(|x| **x != v));
        }
        out.sort_unstable();
        out.dedup();
    };
    let (mut ra, mut rb, mut near, mut seen) = (vec![], vec![], vec![], vec![]);
    while let Some(m) = heap.pop() {
        let (a, b) = (m.a, m.b);
        if fan[a as usize].is_empty()
            || fan[b as usize].is_empty()
            || m.stamp != stamp[a as usize].wrapping_add(stamp[b as usize])
            || (fixed[a as usize] || fixed[b as usize])
        {
            continue;
        }
        let mut shared = [0u32; 3];
        let mut count = 0;
        for t in fan[a as usize]
            .iter()
            .filter(|t| tris[**t as usize].contains(&b))
        {
            shared[count.min(2)] = *t;
            count += 1;
        }
        // Two border vertices joined by an inner edge would pinch the sheet.
        if count == 0 || count > 2 || (border[a as usize] && border[b as usize] && count == 2) {
            continue;
        }
        let shared = &shared[..count];
        around(a, &fan, &tris, &mut ra);
        around(b, &fan, &tris, &mut rb);
        let common = ra.iter().filter(|v| rb.binary_search(v).is_ok()).count();
        // Link condition: the collapse must not weld separate parts of the surface.
        let after = ra.len() + rb.len() - 2 - common;
        if common != count || ra.len() + rb.len() < 8 || after > NEIGHBOURS {
            continue;
        }
        if ra
            .iter()
            .chain(&rb)
            .any(|v| *v != a && *v != b && dist(pos[*v as usize], m.to) > limit.edge)
        {
            continue;
        }
        let bad = [a, b].iter().any(|v| {
            fan[*v as usize].iter().any(|t| {
                let t = tris[*t as usize];
                if t.contains(&a) && t.contains(&b) {
                    return false;
                }
                let old = t.map(|x| pos[x as usize]);
                let new = t.map(|x| if x == *v { m.to } else { pos[x as usize] });
                let (n0, n1) = (area_normal(old), area_normal(new));
                let longest = (0..3)
                    .map(|k| dist(new[k], new[(k + 1) % 3]))
                    .fold(0.0, f64::max);
                let before = (0..3)
                    .map(|k| dist(old[k], old[(k + 1) % 3]))
                    .fold(0.0, f64::max);
                // Needle: height below 1/25 of the longest side. Along a thin tube they are right,
                // so one may get up to twice as long at a time.
                let thin = |n: V3, l: f64| 2.0 * len(n) / (l * l).max(1e-300);
                let needle = thin(n1, longest);
                dot(unit(n0), unit(n1)) < 0.5
                    || needle < 0.008
                    || (needle < 0.04 && needle < 0.5 * thin(n0, before))
            })
        });
        if bad {
            continue;
        }
        near.clear();
        for v in [a, b] {
            for t in &fan[v as usize] {
                let t = tris[*t as usize];
                if !(t.contains(&a) && t.contains(&b)) {
                    let t = t.map(|x| if x == v { m.to } else { pos[x as usize] });
                    near.push((t, unit(area_normal(t))));
                }
            }
        }
        let off = |p: V3| {
            near.iter()
                .fold(f64::INFINITY, |best, (t, n): &([V3; 3], V3)| {
                    // The plane is never farther than the triangle.
                    if dot(sub(p, t[0]), *n).abs() >= best {
                        return best;
                    }
                    best.min(dist(p, crate::bvh::closest_on(p, *t)))
                })
        };
        seen.clear();
        for p in witness[a as usize].iter().chain(&witness[b as usize]) {
            let d = off(*p);
            if d > limit.error * 2.0 {
                break;
            }
            seen.push((d, *p));
        }
        if seen.len() < witness[a as usize].len() + witness[b as usize].len() {
            continue;
        }
        seen.sort_unstable_by(|x, y| y.0.total_cmp(&x.0));
        seen.truncate(WITNESSES);
        for t in shared {
            dead[*t as usize] = true;
            for v in tris[*t as usize] {
                fan[v as usize].retain(|x| x != t);
            }
        }
        let moved = std::mem::take(&mut fan[b as usize]);
        for t in &moved {
            for v in &mut tris[*t as usize] {
                if *v == b {
                    *v = a;
                }
            }
        }
        fan[a as usize].extend(moved);
        pos[a as usize] = m.to;
        witness[a as usize].clear();
        witness[a as usize].extend(seen.iter().map(|s| s.1));
        witness[b as usize] = vec![];
        q[a as usize] = q[a as usize].sum(&q[b as usize]);
        border[a as usize] |= border[b as usize];
        stamp[a as usize] += 1;
        // Neighbours keep their own quadric, so only the edges at `a` need a new plan.
        around(a, &fan, &tris, &mut ra);
        heap.extend(ra.iter().filter_map(|v| plan(a, *v, &pos, &q, &stamp)));
    }
    let mut out = Tri {
        pos,
        ..Default::default()
    };
    for (i, t) in tris.iter().enumerate() {
        if !dead[i] {
            out.tris.push(*t);
            out.tag.push(mesh.tag[i]);
        }
    }
    out.drop_unused();
    out
}

/// A mesh ready to pack: vertices split at creases, one normal each.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Shaded {
    pub pos: Vec<V3>,
    pub normal: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    pub tag: Vec<u8>,
}

/// Normals for a simplified mesh. Smooth places take the normal of the detailed surface, so the
/// light does not show the coarser triangles.
pub fn shade(mesh: &Tri, detailed: &Tri, crease: f64) -> Shaded {
    let own = mesh.corner_normals(crease);
    let fine = detailed.corner_normals(crease);
    let tree = Bvh::new(&detailed.pos, &detailed.tris);
    let mut out = Shaded {
        tag: mesh.tag.clone(),
        ..Default::default()
    };
    let mut made: Vec<Vec<(V3, u32)>> = vec![vec![]; mesh.pos.len()];
    // First collect the distinct normals of every vertex, then replace the single ones.
    for (t, n) in mesh.tris.iter().zip(&own) {
        let ids = std::array::from_fn(|k| {
            let v = t[k] as usize;
            if let Some((_, id)) = made[v].iter().find(|(m, _)| dot(*m, n[k]) > 0.98) {
                return *id;
            }
            let id = out.pos.len() as u32;
            out.pos.push(mesh.pos[v]);
            out.normal.push(n[k]);
            made[v].push((n[k], id));
            id
        });
        out.tris.push(ids);
    }
    for m in made.iter().filter(|m| m.len() == 1) {
        let (n, id) = m[0];
        let p = out.pos[id as usize];
        let Some(h) = tree.closest(p, 0.01) else {
            continue;
        };
        let t = detailed.tris[h.triangle as usize];
        let c = detailed.corners(t);
        let whole = len(area_normal(c)).max(1e-300);
        let s = (0..3).fold([0.0; 3], |s, k| {
            let w = len(area_normal([h.point, c[(k + 1) % 3], c[(k + 2) % 3]])) / whole;
            mad(s, fine[h.triangle as usize][k], w)
        });
        let s = unit(s);
        if dot(s, n) > 0.8 {
            out.normal[id as usize] = s;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn sphere(r: f64, n: usize) -> Tri {
        // Octahedron subdivided and pushed out to the sphere.
        let mut t = Tri {
            pos: vec![
                [r, 0.0, 0.0],
                [-r, 0.0, 0.0],
                [0.0, r, 0.0],
                [0.0, -r, 0.0],
                [0.0, 0.0, r],
                [0.0, 0.0, -r],
            ],
            tris: vec![
                [0, 2, 4],
                [2, 1, 4],
                [1, 3, 4],
                [3, 0, 4],
                [2, 0, 5],
                [1, 2, 5],
                [3, 1, 5],
                [0, 3, 5],
            ],
            tag: vec![0; 8],
        };
        for _ in 0..n {
            t.refine(1, PI);
            t.pos.iter_mut().for_each(|p| *p = mul(unit(*p), r));
        }
        t
    }

    #[test]
    fn refining_a_coarse_sphere_keeps_its_size() {
        let coarse = sphere(0.02, 2);
        let mut fine = coarse.clone();
        fine.refine(2, PI);
        let want = 4.0 / 3.0 * PI * 0.02f64.powi(3);
        // Flat facets lose volume. The refined surface must get closer, not shrink.
        assert!(
            (fine.volume() / want - 1.0).abs() < 0.01,
            "{}",
            fine.volume() / want
        );
        let off = |p: &V3| (len(*p) - 0.02).abs();
        assert!(fine.pos.iter().map(off).fold(0.0, f64::max) < 0.0002);
        assert!(coarse.volume() / want < 0.95);
    }

    #[test]
    fn simplifying_respects_the_error_and_stays_closed() {
        let fine = sphere(0.02, 6);
        let limit = Limit {
            error: 0.0001,
            edge: 1.0,
            thin: 0.12,
        };
        let small = simplify(&fine, limit);
        assert!(
            small.tris.len() * 5 < fine.tris.len(),
            "{}",
            small.tris.len()
        );
        assert!(small.edges().iter().all(|(_, f)| f.len() == 2));
        let tree = Bvh::new(&small.pos, &small.tris);
        let worst = fine
            .pos
            .iter()
            .map(|p| tree.closest(*p, 1.0).unwrap().distance)
            .fold(0.0, f64::max);
        assert!(worst < 0.0003, "{worst}");
        assert!(small.volume() > 0.0);
    }

    #[test]
    fn a_sheet_keeps_its_border_and_tag_line() {
        // A 20 x 20 grid of 1 mm cells; the right half has another tag.
        let n = 21u32;
        let mut t = Tri::default();
        for i in 0..n * n {
            t.pos
                .push([f64::from(i % n) * 0.001, f64::from(i / n) * 0.001, 0.0]);
        }
        for y in 0..n - 1 {
            for x in 0..n - 1 {
                let a = y * n + x;
                t.tris
                    .extend([[a, a + 1, a + n + 1], [a, a + n + 1, a + n]]);
                t.tag.extend([u8::from(x >= 10); 2]);
            }
        }
        let s = simplify(
            &t,
            Limit {
                error: 0.0002,
                edge: 1.0,
                thin: 0.12,
            },
        );
        assert!(s.tris.len() < 60, "{}", s.tris.len());
        assert!((s.area() - 0.0004).abs() < 2e-6);
        let right: f64 = s
            .tris
            .iter()
            .zip(&s.tag)
            .filter(|(_, g)| **g == 1)
            .map(|(t, _)| len(area_normal(s.corners(*t))))
            .sum();
        assert!((right - 0.0002).abs() < 5e-6, "{right}");
    }

    #[test]
    fn a_box_keeps_hard_edges_and_a_sphere_does_not_split() {
        let round = sphere(0.02, 4);
        let s = shade(&round, &round, 1.0);
        assert_eq!(s.pos.len(), round.pos.len());
        assert!(
            s.pos
                .iter()
                .zip(&s.normal)
                .all(|(p, n)| dot(unit(*p), *n) > 0.999)
        );
        let mut cube = Tri {
            pos: (0..8)
                .map(|i| std::array::from_fn(|k| f64::from(i >> k & 1) * 0.01))
                .collect(),
            tris: vec![
                [0, 2, 3],
                [0, 3, 1],
                [4, 5, 7],
                [4, 7, 6],
                [0, 1, 5],
                [0, 5, 4],
                [2, 6, 7],
                [2, 7, 3],
                [0, 4, 6],
                [0, 6, 2],
                [1, 3, 7],
                [1, 7, 5],
            ],
            tag: vec![0; 12],
        };
        cube.clean();
        assert_eq!(shade(&cube, &cube, 1.0).pos.len(), 24);
    }
}
