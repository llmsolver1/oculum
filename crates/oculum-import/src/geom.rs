//! Vectors and 4x4 matrices in f64.
use std::{collections, hash};

pub type V3 = [f64; 3];

/// Maps with a fixed hasher. The standard one orders them differently in every run, and sums and
/// ties then change the result: a build must give the same files again.
type Fixed = hash::BuildHasherDefault<hash::DefaultHasher>;
#[allow(clippy::disallowed_types)]
pub type HashMap<K, V> = collections::HashMap<K, V, Fixed>;
#[allow(clippy::disallowed_types)]
pub type HashSet<K> = collections::HashSet<K, Fixed>;

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
/// `a + b * s`
pub fn mad(a: V3, b: V3, s: f64) -> V3 {
    add(a, mul(b, s))
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn dist(a: V3, b: V3) -> f64 {
    len(sub(a, b))
}
/// Zero stays zero.
pub fn unit(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-300 {
        mul(a, 1.0 / l)
    } else {
        [0.0; 3]
    }
}
pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    mad(a, sub(b, a), t)
}
pub fn mean(points: impl IntoIterator<Item = V3>) -> V3 {
    let (mut s, mut n) = ([0.0; 3], 0.0);
    for p in points {
        s = add(s, p);
        n += 1.0;
    }
    mul(s, 1.0 / f64::max(n, 1.0))
}

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub lo: V3,
    pub hi: V3,
}

impl Bounds {
    pub fn of<'a>(points: impl IntoIterator<Item = &'a V3>) -> Self {
        let mut b = Self {
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        };
        for p in points {
            for (i, x) in p.iter().enumerate() {
                b.lo[i] = b.lo[i].min(*x);
                b.hi[i] = b.hi[i].max(*x);
            }
        }
        b
    }
    pub fn centre(&self) -> V3 {
        mul(add(self.lo, self.hi), 0.5)
    }
}

/// Column-major as Blender stores it: `m[column][row]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M4(pub [[f64; 4]; 4]);

impl M4 {
    pub const ID: Self = Self([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    pub fn from(v: &[f64]) -> Self {
        let mut m = Self::ID;
        for (i, x) in v.iter().take(16).enumerate() {
            m.0[i / 4][i % 4] = *x;
        }
        m
    }
    pub fn dir(&self, p: V3) -> V3 {
        std::array::from_fn(|r| (0..3).map(|c| self.0[c][r] * p[c]).sum())
    }
    pub fn point(&self, p: V3) -> V3 {
        let d = self.dir(p);
        std::array::from_fn(|r| d[r] + self.0[3][r])
    }
    /// Self after `b`.
    pub fn times(&self, b: &Self) -> Self {
        let mut m = [[0.0; 4]; 4];
        for (c, col) in m.iter_mut().enumerate() {
            for (r, x) in col.iter_mut().enumerate() {
                *x = (0..4).map(|k| self.0[k][r] * b.0[c][k]).sum();
            }
        }
        Self(m)
    }
    pub fn det(&self) -> f64 {
        let c = |i: usize| [self.0[i][0], self.0[i][1], self.0[i][2]];
        dot(c(0), cross(c(1), c(2)))
    }
    /// Inverse of an affine matrix.
    pub fn inverse(&self) -> Self {
        let c = |i: usize| [self.0[i][0], self.0[i][1], self.0[i][2]];
        let d = 1.0 / self.det();
        let rows = [
            mul(cross(c(1), c(2)), d),
            mul(cross(c(2), c(0)), d),
            mul(cross(c(0), c(1)), d),
        ];
        let mut m = Self::ID;
        for (r, row) in rows.iter().enumerate() {
            for (k, x) in row.iter().enumerate() {
                m.0[k][r] = *x;
            }
            m.0[3][r] = -dot(*row, c(3));
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_undoes_a_mirrored_scaled_matrix() {
        let m = M4([
            [-2.0, 0.1, 0.0, 0.0],
            [0.3, 1.0, 0.2, 0.0],
            [0.0, 0.4, 0.5, 0.0],
            [3.0, -4.0, 5.0, 1.0],
        ]);
        assert!(m.det() < 0.0);
        let p = [1.0, 2.0, 3.0];
        assert!(dist(m.inverse().point(m.point(p)), p) < 1e-12);
        assert!(dist(m.times(&m.inverse()).point(p), p) < 1e-12);
    }
}
