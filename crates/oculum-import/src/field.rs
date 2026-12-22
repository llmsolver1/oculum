//! Closed surfaces from distance fields (naive surface nets).
use crate::{bvh::Bvh, geom::*, tri::Tri};
use rayon::prelude::*;

/// A closed mesh as a signed distance: negative inside.
pub struct Solid {
    tree: Bvh,
    tris: Vec<[V3; 3]>,
    pub bounds: Bounds,
}

/// Lines close together: one may run along an edge or through a hole.
const NEAR: [[f64; 2]; 3] = [[0.0, 0.0], [3e-5, 1e-5], [-1e-5, 3e-5]];

impl Solid {
    pub fn new(t: &Tri) -> Self {
        Self {
            tree: Bvh::new(&t.pos, &t.tris),
            tris: t.tris.iter().map(|c| t.corners(*c)).collect(),
            bounds: Bounds::of(&t.pos),
        }
    }

    pub fn distance(&self, p: V3) -> f64 {
        self.tree
            .closest(p, f64::INFINITY)
            .map_or(1.0, |h| h.distance)
    }

    pub fn contains(&self, p: V3) -> bool {
        if !(0..3).all(|k| p[k] >= self.bounds.lo[k] && p[k] <= self.bounds.hi[k]) {
            return false;
        }
        // A line through a hole in the surface crosses it an odd number of times: try another.
        for [x, z] in NEAR {
            let c = self.crossings(p[0] + x, p[2] + z);
            if c.len().is_multiple_of(2) {
                return c.iter().filter(|y| **y > p[1]).count() % 2 == 1;
            }
        }
        self.behind(p)
    }

    /// Whether the nearest triangle faces away from the point.
    fn behind(&self, p: V3) -> bool {
        self.tree.closest(p, f64::INFINITY).is_some_and(|h| {
            let [a, b, c] = self.tris[h.triangle as usize];
            dot(cross(sub(b, a), sub(c, a)), sub(p, h.point)) < 0.0
        })
    }

    /// Distance to the surface, positive inside.
    pub fn depth(&self, p: V3) -> f64 {
        let d = self.distance(p);
        if self.contains(p) { d } else { -d }
    }

    /// Heights where the vertical line through (x, z) crosses the surface. A point is inside
    /// when an odd number lies above it.
    fn crossings(&self, x: f64, z: f64) -> Vec<f64> {
        // A tiny shift avoids lines that run exactly through an edge.
        let (x, z) = (x + 1.3e-7, z + 0.7e-7);
        let mut out: Vec<f64> = self
            .tris
            .iter()
            .filter_map(|[a, b, c]| {
                let e = |p: &V3, q: &V3| (q[0] - p[0]) * (z - p[2]) - (q[2] - p[2]) * (x - p[0]);
                let (u, v, w) = (e(b, c), e(c, a), e(a, b));
                let same = (u > 0.0 && v > 0.0 && w > 0.0) || (u < 0.0 && v < 0.0 && w < 0.0);
                same.then(|| (u * a[1] + v * b[1] + w * c[1]) / (u + v + w))
            })
            .collect();
        out.sort_unstable_by(f64::total_cmp);
        out
    }
}

/// The surface where `f(p, inside)` is zero, with `f` positive inside. `inside` tells for each
/// solid whether the point lies in it.
pub fn surface(
    solids: &[&Solid],
    margin: f64,
    cell: f64,
    f: impl Fn(V3, &[bool]) -> f64 + Sync,
) -> Tri {
    let lo: V3 = std::array::from_fn(|k| {
        solids
            .iter()
            .map(|s| s.bounds.lo[k])
            .fold(f64::INFINITY, f64::min)
            - margin
            - 2.0 * cell
    });
    let hi: V3 = std::array::from_fn(|k| {
        solids
            .iter()
            .map(|s| s.bounds.hi[k])
            .fold(f64::NEG_INFINITY, f64::max)
            + margin
            + 2.0 * cell
    });
    let n: [usize; 3] = std::array::from_fn(|k| ((hi[k] - lo[k]) / cell).ceil() as usize + 1);
    let at = |i: usize, j: usize, k: usize| -> V3 {
        [
            lo[0] + i as f64 * cell,
            lo[1] + j as f64 * cell,
            lo[2] + k as f64 * cell,
        ]
    };
    // One slice per z, columns along y.
    let value: Vec<f64> = (0..n[2])
        .into_par_iter()
        .flat_map_iter(|k| {
            let mut slice = vec![0.0; n[0] * n[1]];
            for i in 0..n[0] {
                let p = at(i, 0, k);
                let cross: Vec<[Vec<f64>; 3]> = solids
                    .iter()
                    .map(|s| NEAR.map(|[x, z]| s.crossings(p[0] + x, p[2] + z)))
                    .collect();
                for j in 0..n[1] {
                    let p = at(i, j, k);
                    let inside: Vec<bool> = cross
                        .iter()
                        .map(|c| {
                            let odd = |c: &&Vec<f64>| {
                                (c.len() - c.partition_point(|y| *y < p[1])) % 2 == 1
                            };
                            c.iter().filter(odd).count() >= 2
                        })
                        .collect();
                    slice[j * n[0] + i] = f(p, &inside);
                }
            }
            slice
        })
        .collect();
    nets(&value, n, |p| std::array::from_fn(|k| lo[k] + p[k] * cell))
}

/// The surface between positive and other values on a grid, x fastest. `place` turns grid
/// coordinates into positions.
pub fn nets(value: &[f64], n: [usize; 3], place: impl Fn(V3) -> V3) -> Tri {
    let at = |i: usize, j: usize, k: usize| place([i as f64, j as f64, k as f64]);
    let id = |i: usize, j: usize, k: usize| (k * n[1] + j) * n[0] + i;
    let mut vertex = vec![u32::MAX; value.len()];
    let mut out = Tri::default();
    for k in 0..n[2] - 1 {
        for j in 0..n[1] - 1 {
            for i in 0..n[0] - 1 {
                let c: [usize; 8] =
                    std::array::from_fn(|c| id(i + (c & 1), j + (c >> 1 & 1), k + (c >> 2)));
                let (mut sum, mut count) = ([0.0; 3], 0.0);
                for a in 0..8usize {
                    for bit in [1usize, 2, 4] {
                        let b = a | bit;
                        if a & bit != 0 || (value[c[a]] > 0.0) == (value[c[b]] > 0.0) {
                            continue;
                        }
                        let t = value[c[a]] / (value[c[a]] - value[c[b]]);
                        let p = |c: usize| at(i + (c & 1), j + (c >> 1 & 1), k + (c >> 2));
                        sum = add(sum, lerp(p(a), p(b), t));
                        count += 1.0;
                    }
                }
                if count > 0.0 {
                    vertex[id(i, j, k)] = out.pos.len() as u32;
                    out.pos.push(mul(sum, 1.0 / count));
                }
            }
        }
    }
    // Each crossed grid edge gets one quad from the four cells around it.
    for k in 1..n[2] - 1 {
        for j in 1..n[1] - 1 {
            for i in 1..n[0] - 1 {
                let v = value[id(i, j, k)] > 0.0;
                for axis in 0..3 {
                    let next = [id(i + 1, j, k), id(i, j + 1, k), id(i, j, k + 1)][axis];
                    if v == (value[next] > 0.0) {
                        continue;
                    }
                    let q = match axis {
                        0 => [
                            id(i, j, k),
                            id(i, j - 1, k),
                            id(i, j - 1, k - 1),
                            id(i, j, k - 1),
                        ],
                        1 => [
                            id(i, j, k),
                            id(i, j, k - 1),
                            id(i - 1, j, k - 1),
                            id(i - 1, j, k),
                        ],
                        _ => [
                            id(i, j, k),
                            id(i - 1, j, k),
                            id(i - 1, j - 1, k),
                            id(i, j - 1, k),
                        ],
                    }
                    .map(|c| vertex[c]);
                    if q.contains(&u32::MAX) {
                        continue;
                    }
                    // The surface faces the empty side.
                    let q = if v { q } else { [q[0], q[3], q[2], q[1]] };
                    out.tris.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
                }
            }
        }
    }
    out.tag = vec![0; out.tris.len()];
    out.drop_unused();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(size: f64) -> Tri {
        Tri {
            pos: (0..8)
                .map(|i| std::array::from_fn(|k| f64::from(i >> k & 1) * size))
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
        }
    }

    #[test]
    fn halving_a_cube_gives_closed_outward_halves() {
        let solid = Solid::new(&cube(0.02));
        let part = |sign: f64| {
            surface(&[&solid], 0.0, 0.001, |p, inside| {
                let d = solid.distance(p) * if inside[0] { 1.0 } else { -1.0 };
                d.min((p[0] - 0.01) * sign)
            })
        };
        let (a, b) = (part(1.0).volume(), part(-1.0).volume());
        // 4 cm3 each. Surface nets round the edges a little.
        assert!(
            (a - 4e-6).abs() < 2e-7 && (b - 4e-6).abs() < 2e-7,
            "{a} {b}"
        );
    }
}
