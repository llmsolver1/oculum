//! Small `f32` vector maths shared by the baker, the pose code and the renderer.
use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f32; 3]", into = "[f32; 3]")]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}
impl From<[f32; 3]> for V3 {
    fn from([x, y, z]: [f32; 3]) -> Self {
        v3(x, y, z)
    }
}
impl From<V3> for [f32; 3] {
    fn from(v: V3) -> Self {
        [v.x, v.y, v.z]
    }
}
impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}
impl Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, s: f32) -> V3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl V3 {
    pub const ZERO: V3 = v3(0., 0., 0.);
    pub const X: V3 = v3(1., 0., 0.);
    pub const Y: V3 = v3(0., 1., 0.);
    pub const Z: V3 = v3(0., 0., 1.);
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    /// Unit vector, or `fallback` when the length is close to zero.
    pub fn unit_or(self, fallback: V3) -> V3 {
        let l = self.len();
        if l > 1e-12 { self * (1. / l) } else { fallback }
    }
    pub fn unit(self) -> V3 {
        self.unit_or(V3::Y)
    }
    pub fn min(self, o: V3) -> V3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: V3) -> V3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn lerp(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }
    pub fn arr(self) -> [f32; 3] {
        self.into()
    }
}

/// Unit quaternion, `[x, y, z, w]` in files.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f32; 4]", into = "[f32; 4]")]
pub struct Quat {
    pub v: V3,
    pub w: f32,
}
impl From<[f32; 4]> for Quat {
    fn from([x, y, z, w]: [f32; 4]) -> Self {
        Quat { v: v3(x, y, z), w }.unit()
    }
}
impl From<Quat> for [f32; 4] {
    fn from(q: Quat) -> Self {
        [q.v.x, q.v.y, q.v.z, q.w]
    }
}
impl Default for Quat {
    fn default() -> Self {
        Quat::ID
    }
}
impl Mul for Quat {
    type Output = Quat;
    fn mul(self, o: Quat) -> Quat {
        Quat {
            v: self.v.cross(o.v) + o.v * self.w + self.v * o.w,
            w: self.w * o.w - self.v.dot(o.v),
        }
    }
}
impl Quat {
    pub const ID: Quat = Quat { v: V3::ZERO, w: 1. };
    /// Right-handed rotation by `degrees` about `axis`.
    pub fn axis_deg(axis: V3, degrees: f32) -> Quat {
        let (s, c) = (degrees.to_radians() * 0.5).sin_cos();
        Quat { v: axis.unit() * s, w: c }
    }
    pub fn unit(self) -> Quat {
        let l = (self.v.dot(self.v) + self.w * self.w).sqrt();
        if l > 1e-12 {
            Quat { v: self.v * (1. / l), w: self.w / l }
        } else {
            Quat::ID
        }
    }
    /// From the columns of a rotation matrix.
    pub fn from_columns([a, b, c]: [V3; 3]) -> Quat {
        // The largest of the four sums keeps the division safe.
        let sums = [a.x + b.y + c.z, a.x - b.y - c.z, b.y - a.x - c.z, c.z - a.x - b.y];
        let i = (0..4).max_by(|&i, &j| sums[i].total_cmp(&sums[j])).unwrap();
        let r = (sums[i] + 1.).max(0.).sqrt();
        let k = 0.5 / r.max(1e-9);
        let (v, w) = match i {
            0 => (v3(b.z - c.y, c.x - a.z, a.y - b.x) * k, r * 0.5),
            1 => (v3(r * 0.5, (a.y + b.x) * k, (c.x + a.z) * k), (b.z - c.y) * k),
            2 => (v3((a.y + b.x) * k, r * 0.5, (b.z + c.y) * k), (c.x - a.z) * k),
            _ => (v3((c.x + a.z) * k, (b.z + c.y) * k, r * 0.5), (a.y - b.x) * k),
        };
        Quat { v, w }.unit()
    }
    pub fn inverse(self) -> Quat {
        Quat { v: -self.v, w: self.w }
    }
    pub fn rotate(self, p: V3) -> V3 {
        let t = self.v.cross(p) * 2.;
        p + t * self.w + self.v.cross(t)
    }
    /// Shortest-path spherical interpolation.
    pub fn slerp(self, mut o: Quat, t: f32) -> Quat {
        let mut d = self.v.dot(o.v) + self.w * o.w;
        if d < 0. {
            o = Quat { v: -o.v, w: -o.w };
            d = -d;
        }
        let (a, b) = if d > 0.9995 {
            (1. - t, t)
        } else {
            let angle = d.clamp(-1., 1.).acos();
            let s = angle.sin();
            (((1. - t) * angle).sin() / s, (t * angle).sin() / s)
        };
        Quat { v: self.v * a + o.v * b, w: self.w * a + o.w * b }.unit()
    }
}

/// Rotation, then translation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rigid {
    #[serde(default)]
    pub q: Quat,
    #[serde(default)]
    pub p: V3,
}
impl Rigid {
    pub const ID: Rigid = Rigid { q: Quat::ID, p: V3::ZERO };
    /// Rotates about `pivot`, then moves by `shift`.
    pub fn about(pivot: V3, q: Quat, shift: V3) -> Rigid {
        Rigid { q, p: pivot + shift - q.rotate(pivot) }
    }
    pub fn apply(self, v: V3) -> V3 {
        self.q.rotate(v) + self.p
    }
    /// `self` after `inner`.
    pub fn then_inner(self, inner: Rigid) -> Rigid {
        Rigid { q: (self.q * inner.q).unit(), p: self.apply(inner.p) }
    }
    pub fn inverse(self) -> Rigid {
        let q = self.q.inverse();
        Rigid { q, p: -q.rotate(self.p) }
    }
}

/// Symmetric 3x3 matrix: a stretch along three perpendicular axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    /// xx, yy, zz.
    pub diagonal: V3,
    /// xy, xz, yz.
    pub off: V3,
}
impl Default for Stretch {
    fn default() -> Self {
        Stretch::NONE
    }
}
impl Stretch {
    pub const NONE: Stretch = Stretch { diagonal: v3(1., 1., 1.), off: V3::ZERO };
    /// By `factors` along the x, y and z axes turned by `axes`.
    pub fn along(axes: Quat, factors: V3) -> Stretch {
        let a = [V3::X, V3::Y, V3::Z].map(|v| axes.rotate(v));
        let f = factors.arr();
        let sum = |g: fn(V3) -> f32| (0..3).map(|i| g(a[i]) * f[i]).sum::<f32>();
        Stretch {
            diagonal: v3(sum(|a| a.x * a.x), sum(|a| a.y * a.y), sum(|a| a.z * a.z)),
            off: v3(sum(|a| a.x * a.y), sum(|a| a.x * a.z), sum(|a| a.y * a.z)),
        }
    }
    fn columns(self) -> [V3; 3] {
        let (d, o) = (self.diagonal, self.off);
        [v3(d.x, o.x, o.y), v3(o.x, d.y, o.z), v3(o.y, o.z, d.z)]
    }
    pub fn apply(self, v: V3) -> V3 {
        let [a, b, c] = self.columns();
        a * v.x + b * v.y + c * v.z
    }
    /// Direction of a surface normal after the stretch. Not unit length.
    pub fn normal(self, n: V3) -> V3 {
        let [a, b, c] = self.columns();
        b.cross(c) * n.x + c.cross(a) * n.y + a.cross(b) * n.z
    }
    pub fn undo(self, v: V3) -> V3 {
        let [a, b, c] = self.columns();
        let volume = a.dot(b.cross(c));
        v3(v.dot(b.cross(c)), v.dot(c.cross(a)), v.dot(a.cross(b))) * (1. / volume)
    }
}

/// Stretch about the origin, then rotation, then translation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Affine {
    pub q: Quat,
    pub s: Stretch,
    pub p: V3,
}
impl From<Rigid> for Affine {
    fn from(r: Rigid) -> Self {
        Affine { q: r.q, s: Stretch::NONE, p: r.p }
    }
}
impl Affine {
    pub const ID: Affine = Affine { q: Quat::ID, s: Stretch::NONE, p: V3::ZERO };
    /// Stretches and rotates about `pivot`, then moves by `shift`.
    pub fn about(pivot: V3, q: Quat, s: Stretch, shift: V3) -> Affine {
        Affine { q, s, p: pivot + shift - q.rotate(s.apply(pivot)) }
    }
    pub fn apply(self, v: V3) -> V3 {
        self.direction(v) + self.p
    }
    /// A direction in the surface, such as a tangent. Not unit length.
    pub fn direction(self, v: V3) -> V3 {
        self.q.rotate(self.s.apply(v))
    }
    /// Unit normal of a surface that had the normal `n`.
    pub fn normal(self, n: V3) -> V3 {
        self.q.rotate(self.s.normal(n)).unit_or(n)
    }
    /// The point that `apply` moves to `v`.
    pub fn undo(self, v: V3) -> V3 {
        self.s.undo(self.q.inverse().rotate(v - self.p))
    }
    /// `self` after `inner`.
    pub fn then_inner(self, inner: Affine) -> Affine {
        let p = self.apply(inner.p);
        if self.s == Stretch::NONE {
            return Affine { q: (self.q * inner.q).unit(), s: inner.s, p };
        }
        let (q, s) = polar([V3::X, V3::Y, V3::Z].map(|v| self.direction(inner.direction(v))));
        Affine { q, s, p }
    }
}
/// Splits a matrix, given by columns, into a rotation after a stretch.
fn polar(m: [V3; 3]) -> (Quat, Stretch) {
    let mut r = m;
    // Averages the matrix with its inverse transpose until it is a rotation.
    for _ in 0..12 {
        let [a, b, c] = r;
        let k = 0.5 / a.dot(b.cross(c));
        r = [a * 0.5 + b.cross(c) * k, b * 0.5 + c.cross(a) * k, c * 0.5 + a.cross(b) * k];
    }
    let q = Quat::from_columns(r);
    let back = m.map(|c| q.inverse().rotate(c));
    let s = Stretch {
        diagonal: v3(back[0].x, back[1].y, back[2].z),
        off: v3((back[0].y + back[1].x) * 0.5, (back[0].z + back[2].x) * 0.5, (back[1].z + back[2].y) * 0.5),
    };
    (q, s)
}

/// Smooth 0 to 1 ramp.
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Octahedral unit vector in two signed 16-bit values.
pub fn oct_encode(n: V3) -> [i16; 2] {
    let s = (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-12);
    let (mut x, mut y) = (n.x / s, n.y / s);
    if n.z < 0. {
        (x, y) = ((1. - y.abs()) * x.signum(), (1. - x.abs()) * y.signum());
    }
    [x, y].map(|v| (v.clamp(-1., 1.) * 32767.).round() as i16)
}
pub fn oct_decode([x, y]: [i16; 2]) -> V3 {
    let (x, y) = (x as f32 / 32767., y as f32 / 32767.);
    let z = 1. - x.abs() - y.abs();
    if z >= 0. {
        v3(x, y, z).unit()
    } else {
        v3((1. - y.abs()) * x.signum(), (1. - x.abs()) * y.signum(), z).unit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn close(a: V3, b: V3) -> bool {
        (a - b).len() < 1e-4
    }
    #[test]
    fn quaternions_rotate_right_handed_and_compose() {
        assert!(close(Quat::axis_deg(V3::Z, 90.).rotate(V3::X), V3::Y));
        let (a, b) = (Quat::axis_deg(V3::X, 33.), Quat::axis_deg(v3(1., 2., 3.), -71.));
        let p = v3(4., -5., 6.);
        assert!(close((a * b).rotate(p), a.rotate(b.rotate(p))));
        assert!(close(a.inverse().rotate(a.rotate(p)), p));
    }
    #[test]
    fn a_pivot_does_not_move_and_inverse_undoes() {
        let pivot = v3(10., 20., -30.);
        let r = Rigid::about(pivot, Quat::axis_deg(V3::X, 90.), V3::ZERO);
        assert!(close(r.apply(pivot), pivot));
        assert!(close(r.inverse().apply(r.apply(v3(1., 2., 3.))), v3(1., 2., 3.)));
    }
    #[test]
    fn a_stretched_joint_keeps_its_pivot_and_its_children_follow() {
        let axes = Quat::axis_deg(v3(1., 1., 0.), 40.);
        let pivot = v3(10., 20., -5.);
        let s = Stretch::along(axes, v3(0.8, 0.9, 1.3));
        let wall = Affine::about(pivot, Quat::axis_deg(V3::Z, 25.), s, v3(1., 0., 0.));
        assert!(close(wall.apply(pivot), pivot + V3::X));
        // Along its own axis a length changes by that factor.
        let along = axes.rotate(V3::Z);
        assert!((wall.direction(along).len() - 1.3).abs() < 1e-5);
        assert!(close(wall.undo(wall.apply(v3(3., -7., 11.))), v3(3., -7., 11.)));
        let child = Affine::about(v3(-4., 2., 8.), Quat::axis_deg(V3::Y, 70.), Stretch::along(Quat::ID, v3(1.1, 0.7, 1.)), V3::ZERO);
        let both = wall.then_inner(child);
        for p in [v3(1., 2., 3.), v3(-30., 5., 60.), V3::ZERO] {
            assert!(close(both.apply(p), wall.apply(child.apply(p))), "{p:?}");
        }
    }
    #[test]
    fn normals_stay_square_to_the_surface_when_it_stretches() {
        let a = Affine::about(V3::ZERO, Quat::axis_deg(v3(1., 2., 3.), 50.), Stretch::along(Quat::axis_deg(V3::X, 30.), v3(0.5, 1., 2.)), V3::ZERO);
        for i in 0..50 {
            let n = v3((i as f32).sin(), (i as f32 * 1.7).cos(), (i as f32 * 0.6).sin()).unit();
            let t = n.cross(v3(0.3, 0.8, 0.5)).unit();
            assert!(a.normal(n).dot(a.direction(t).unit()).abs() < 1e-5);
            assert!(a.normal(n).dot(a.q.rotate(n)) > 0., "still points outwards");
        }
    }
    #[test]
    fn octahedral_normals_survive_packing() {
        for i in 0..2000 {
            let a = i as f32 * 2.399963;
            let z = 1. - 2. * (i as f32 + 0.5) / 2000.;
            let r = (1. - z * z).sqrt();
            let n = v3(r * a.cos(), r * a.sin(), z);
            assert!(oct_decode(oct_encode(n)).dot(n) > 0.999_999);
        }
    }
}
