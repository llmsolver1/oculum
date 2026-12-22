//! Triangle tree for closest points and rays.
use crate::geom::*;

struct Node {
    lo: V3,
    hi: V3,
    /// Leaf: first triangle and count. Branch: right child and 0. The left child follows its parent.
    at: u32,
    count: u32,
}

pub struct Bvh {
    nodes: Vec<Node>,
    tris: Vec<[V3; 3]>,
    /// Original triangle index.
    pub index: Vec<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub distance: f64,
    pub point: V3,
    pub triangle: u32,
}

const LEAF: usize = 4;

/// Closest point on a triangle (Ericson, Real-Time Collision Detection, 5.1.5).
pub fn closest_on(p: V3, [a, b, c]: [V3; 3]) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return mad(a, ab, d1 / (d1 - d3).max(1e-300));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return mad(a, ac, d2 / (d2 - d6).max(1e-300));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let t = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-300);
        return mad(b, sub(c, b), t);
    }
    let k = 1.0 / (va + vb + vc);
    add(a, add(mul(ab, vb * k), mul(ac, vc * k)))
}

impl Bvh {
    pub fn new(pos: &[V3], tris: &[[u32; 3]]) -> Self {
        let mut items: Vec<(V3, u32)> = tris
            .iter()
            .enumerate()
            .map(|(i, t)| (mean(t.map(|v| pos[v as usize])), i as u32))
            .collect();
        let corners = |i: u32| tris[i as usize].map(|v| pos[v as usize]);
        let mut nodes = vec![];
        if !items.is_empty() {
            let n = items.len();
            build(&mut nodes, &mut items, 0, n, &corners);
        }
        Self {
            nodes,
            tris: items.iter().map(|i| corners(i.1)).collect(),
            index: items.iter().map(|i| i.1).collect(),
        }
    }

    /// Distance along `d` (unit length) to the first triangle within `limit`.
    pub fn ray(&self, o: V3, d: V3, limit: f64) -> Option<f64> {
        let inv = d.map(|x| 1.0 / x);
        let enter = |n: &Node, best: f64| -> Option<f64> {
            let (mut near, mut far) = (0.0f64, best);
            for k in 0..3 {
                let (a, b) = ((n.lo[k] - o[k]) * inv[k], (n.hi[k] - o[k]) * inv[k]);
                // `min` and `max` skip the NaN of a ray that lies in a face of the box.
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
            (near <= far).then_some(near)
        };
        let mut best = limit;
        let mut found = false;
        let mut stack = vec![];
        if let Some(t) = self.nodes.first().and_then(|n| enter(n, best)) {
            stack.push((t, 0usize));
        }
        while let Some((t, i)) = stack.pop() {
            if t > best {
                continue;
            }
            let n = &self.nodes[i];
            if n.count > 0 {
                for [a, b, c] in &self.tris[n.at as usize..(n.at + n.count) as usize] {
                    // Moeller-Trumbore, both sides.
                    let (e, f) = (sub(*b, *a), sub(*c, *a));
                    let q = cross(d, f);
                    let det = dot(e, q);
                    if det.abs() < 1e-18 {
                        continue;
                    }
                    let s = sub(o, *a);
                    let u = dot(s, q) / det;
                    let w = cross(s, e);
                    let v = dot(d, w) / det;
                    let t = dot(f, w) / det;
                    if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 1e-9 && t < best {
                        (best, found) = (t, true);
                    }
                }
            } else {
                let (l, r) = (i + 1, n.at as usize);
                let mut next: Vec<_> = [l, r]
                    .into_iter()
                    .filter_map(|c| Some((enter(&self.nodes[c], best)?, c)))
                    .collect();
                next.sort_by(|a, b| b.0.total_cmp(&a.0));
                stack.extend(next);
            }
        }
        found.then_some(best)
    }

    /// The closest point within `limit`.
    pub fn closest(&self, p: V3, limit: f64) -> Option<Hit> {
        let mut best = limit * limit;
        let mut hit = None;
        let gap = |n: &Node| -> f64 {
            (0..3)
                .map(|i| (n.lo[i] - p[i]).max(p[i] - n.hi[i]).max(0.0).powi(2))
                .sum()
        };
        let mut stack = vec![];
        if let Some(n) = self.nodes.first() {
            stack.push((gap(n), 0usize));
        }
        while let Some((d, i)) = stack.pop() {
            if d >= best {
                continue;
            }
            let n = &self.nodes[i];
            if n.count > 0 {
                for k in n.at as usize..(n.at + n.count) as usize {
                    let q = closest_on(p, self.tris[k]);
                    let d = dot(sub(q, p), sub(q, p));
                    if d < best {
                        best = d;
                        hit = Some((q, self.index[k]));
                    }
                }
            } else {
                let (l, r) = (i + 1, n.at as usize);
                let (dl, dr) = (gap(&self.nodes[l]), gap(&self.nodes[r]));
                if dl < dr {
                    stack.extend([(dr, r), (dl, l)]);
                } else {
                    stack.extend([(dl, l), (dr, r)]);
                }
            }
        }
        hit.map(|(point, triangle)| Hit {
            distance: best.sqrt(),
            point,
            triangle,
        })
    }
}

fn build(
    nodes: &mut Vec<Node>,
    items: &mut [(V3, u32)],
    first: usize,
    count: usize,
    corners: &impl Fn(u32) -> [V3; 3],
) {
    let all: Vec<V3> = items.iter().flat_map(|i| corners(i.1)).collect();
    let b = Bounds::of(&all);
    let me = nodes.len();
    nodes.push(Node {
        lo: b.lo,
        hi: b.hi,
        at: first as u32,
        count: count as u32,
    });
    if count <= LEAF {
        return;
    }
    let size = sub(b.hi, b.lo);
    let axis = (0..3)
        .max_by(|&i, &j| size[i].total_cmp(&size[j]))
        .unwrap_or(0);
    let half = count / 2;
    items.select_nth_unstable_by(half, |x, y| x.0[axis].total_cmp(&y.0[axis]));
    let (l, r) = items.split_at_mut(half);
    build(nodes, l, first, half, corners);
    nodes[me].at = nodes.len() as u32;
    nodes[me].count = 0;
    build(nodes, r, first + half, count - half, corners);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_matches_a_brute_force_search() {
        // A small deterministic generator is enough here.
        let mut s = 1u64;
        let mut rnd = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 33) as f64 / (1u64 << 31) as f64
        };
        let pos: Vec<V3> = (0..300).map(|_| [rnd(), rnd(), rnd()]).collect();
        let tris: Vec<[u32; 3]> = (0..100).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
        let tree = Bvh::new(&pos, &tris);
        for _ in 0..200 {
            let p = [rnd() * 2.0 - 0.5, rnd() * 2.0 - 0.5, rnd() * 2.0 - 0.5];
            let want = tris
                .iter()
                .map(|t| dist(p, closest_on(p, t.map(|v| pos[v as usize]))))
                .fold(f64::INFINITY, f64::min);
            let got = tree.closest(p, f64::INFINITY).unwrap();
            assert!((got.distance - want).abs() < 1e-12);
            let t = tris[got.triangle as usize].map(|v| pos[v as usize]);
            assert!(dist(closest_on(p, t), got.point) < 1e-12);
        }
        assert!(tree.closest([9.0; 3], 1.0).is_none());
        // Rays, also along an axis: compare with every triangle on its own.
        let single: Vec<Bvh> = tris.iter().map(|t| Bvh::new(&pos, &[*t])).collect();
        let mut hits = 0;
        for i in 0..300 {
            let o = [rnd() * 1.4 - 0.2, rnd() * 1.4 - 0.2, -1.0];
            let d = if i % 3 == 0 {
                [0.0, 0.0, 1.0]
            } else {
                unit([rnd() - 0.5, rnd() - 0.5, 1.0])
            };
            let want = single
                .iter()
                .filter_map(|t| t.ray(o, d, 10.0))
                .reduce(f64::min);
            assert_eq!(tree.ray(o, d, 10.0), want);
            if let Some(t) = want {
                assert!(tree.closest(mad(o, d, t), 1e-6).is_some());
                hits += 1;
            }
        }
        assert!(hits > 100, "{hits}");
    }
}
