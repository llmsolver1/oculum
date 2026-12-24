//! Moving a finished picture to another camera. A picture keeps the matrix of its camera and
//! a coarse grid of depths; the stage draws that grid as a surface seen by the new camera.
//!
//! All matrices give `clip.z / clip.w` between 0 and 1, larger for what is nearer. 0 is the
//! backdrop, which belongs to the screen and does not move.
/// Uniforms of a scene shader (see the slot table in `zoom/common.wgsl`), 16 vec4.
pub type Params = [[f32; 4]; 16];

/// Mirrors `rotate()` in `body/model.wgsl` so labels track the rendered model.
pub fn rotate_vec(v: [f32; 3], yaw: f32, pitch: f32) -> [f32; 3] {
    let c = yaw.cos();
    let s = yaw.sin();
    let p = pitch.cos();
    let q = pitch.sin();
    let z = v[0] * s + v[2] * c;
    [c * v[0] - s * v[2], p * v[1] - q * z, q * v[1] + p * z]
}

/// Columns first, as in WGSL.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4(pub [[f32; 4]; 4]);
type V3 = [f32; 3];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(v: V3) -> V3 {
    let n = dot(v, v).sqrt().max(1e-12);
    v.map(|x| x / n)
}

impl Mat4 {
    pub const ID: Self = Self([[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]]);
    /// From four rows, each a direction and a constant.
    fn rows(r: [([f32; 3], f32); 4]) -> Self {
        Self(std::array::from_fn(|c| std::array::from_fn(|i| if c < 3 { r[i].0[c] } else { r[i].1 })))
    }
    pub fn apply(&self, p: [f32; 4]) -> [f32; 4] {
        std::array::from_fn(|i| (0..4).map(|c| self.0[c][i] * p[c]).sum())
    }
    pub fn mul(&self, o: &Self) -> Self {
        Self(o.0.map(|column| self.apply(column)))
    }
    /// By elimination with row pivots, in double precision.
    pub fn inverse(&self) -> Option<Self> {
        let mut m: [[f64; 8]; 4] = std::array::from_fn(|r| {
            std::array::from_fn(|c| if c < 4 { f64::from(self.0[c][r]) } else { f64::from(u8::from(c - 4 == r)) })
        });
        for c in 0..4 {
            let pivot = (c..4).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))?;
            m.swap(c, pivot);
            let p = m[c][c];
            if p.abs() < 1e-30 || !p.is_finite() {
                return None;
            }
            m[c].iter_mut().for_each(|v| *v /= p);
            let row = m[c];
            for (r, line) in m.iter_mut().enumerate() {
                if r != c {
                    let f = line[c];
                    line.iter_mut().zip(row).for_each(|(v, k)| *v -= f * k);
                }
            }
        }
        Some(Self(std::array::from_fn(|c| std::array::from_fn(|r| m[r][c + 4] as f32))))
    }
    fn mix(&self, o: &Self, share: f32) -> Self {
        Self(std::array::from_fn(|c| std::array::from_fn(|r| self.0[c][r] + (o.0[c][r] - self.0[c][r]) * share)))
    }
}

/// Parts at the front and at the back of the subject may move against each other by this much
/// (in half stages). It is what a turn by about 15° does. A picture knows nothing about the sides
/// it does not show, so beyond that it would only be torn apart.
pub const PARALLAX: f32 = 0.4;
/// The same while the script moves the camera and the next picture is there within moments.
pub const PARALLAX_BRIEF: f32 = 0.9;
/// From here on a quick picture of the view itself is worth its time: it fills what the last sharp
/// one does not show. About 8°.
pub const TURNED: f32 = 0.2;
/// The same for a device that needs seconds for a picture: its pictures are coarse, and what is
/// out of shape stays for long. About 4°.
pub const PARALLAX_COARSE: f32 = 0.1;

/// A camera, where on the screen it looks, and the depths between which its subject lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub matrix: Mat4,
    pub middle: [f32; 2],
    pub depths: [f32; 2],
}
impl Eye {
    /// How far front and back move apart where the camera looks. A zoom does not do that there, only
    /// a turn does.
    fn parallax(&self, change: &Mat4) -> f32 {
        let [a, b] = self.depths.map(|z| {
            let p = change.apply([self.middle[0], self.middle[1], z, 1.]);
            [p[0] / p[3].max(1e-6), p[1] / p[3].max(1e-6)]
        });
        (a[0] - b[0]).hypot(a[1] - b[1])
    }
    /// How far front and back have moved apart between the picture of `self` and the camera `now`.
    pub fn turned(&self, now: &Self) -> f32 {
        self.matrix.inverse().map_or(f32::INFINITY, |back| self.parallax(&now.matrix.mul(&back)))
    }
    /// The picture of `self` no longer serves the camera `now`: it shows another side, or a part of the
    /// stage at an edge is not on it, after zooming out or moving sideways. Zooming in needs nothing new.
    pub fn misses(&self, now: &Self) -> bool {
        const EDGE: f32 = 1.2;
        let Some(back) = now.matrix.inverse() else { return true };
        let to = self.matrix.mul(&back);
        let z = (now.depths[0] + now.depths[1]) * 0.5;
        let out = [[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]].iter().any(|[x, y]| {
            let p = to.apply([*x, *y, z, 1.]);
            p[3] <= 0. || (p[0] / p[3]).abs().max((p[1] / p[3]).abs()) > EDGE
        });
        out || self.turned(now) > TURNED
    }
    /// A picture of `self` that has hardly begun is not worth its end: the camera `now` needs another
    /// one, or sees everything much larger.
    pub fn outdated(&self, now: &Self) -> bool {
        self.misses(now) || self.matrix.inverse().is_none_or(|back| self.zoom(&now.matrix.mul(&back)) > 1.3)
    }
    /// How much larger `change` makes the subject.
    pub fn zoom(&self, change: &Mat4) -> f32 {
        let z = (self.depths[0] + self.depths[1]) * 0.5;
        let at = |x: f32, y: f32| {
            let p = change.apply([self.middle[0] + x, self.middle[1] + y, z, 1.]);
            [p[0] / p[3].max(1e-6), p[1] / p[3].max(1e-6)]
        };
        let (o, a, b) = (at(0., 0.), at(0.01, 0.), at(0., 0.01));
        // A turn makes one direction shorter. The longer one tells the zoom.
        (a[0] - o[0]).hypot(a[1] - o[1]).max((b[0] - o[0]).hypot(b[1] - o[1])) * 100.
    }
    /// The change from the picture of `self` to the camera `now`, or as much of it as a picture
    /// can bear. `None` when nothing on the screen would move by more than a small part of a pixel.
    pub fn to(&self, now: &Self, [w, h]: [f32; 2], limit: f32) -> Option<Mat4> {
        let back = self.matrix.inverse()?;
        let at = |share: f32| self.matrix.mix(&now.matrix, share).mul(&back);
        let mut change = at(1.);
        if self.parallax(&change) > limit {
            // Halve the way until it fits closely.
            let (mut good, mut bad) = (0., 1.);
            for _ in 0..12 {
                let share = (good + bad) * 0.5;
                if self.parallax(&at(share)) > limit { bad = share } else { good = share }
            }
            change = at(good);
        }
        let still = [-1., 0., 1.].iter().all(|&x| {
            [-1., 0., 1.].iter().all(|&y| {
                [0.2, 0.7].iter().all(|&z| {
                    let p = change.apply([x, y, z, 1.]);
                    p[3] > 0. && (p[0] / p[3] - x).abs() * w < 0.1 && (p[1] / p[3] - y).abs() * h < 0.1
                })
            })
        });
        (!still && change.0.iter().flatten().all(|v| v.is_finite())).then_some(change)
    }
}

/// `DEPTH_CENTRE` and `DEPTH_SCALE` of `model.wgsl`; the picture's depth is `1 - z`.
const BODY_DEPTH: [f32; 2] = [0.75, 0.11];
/// The atlas camera (see `Body::camera`): orthographic.
pub fn body([x, y, z, half, yaw, pitch, px, py]: [f32; 8], aspect: f32) -> Eye {
    let turned = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|axis| rotate_vec(axis, yaw, pitch));
    let row = |i: usize, scale: f32, at: f32| {
        let v = [turned[0][i], turned[1][i], turned[2][i]].map(|v| v * scale);
        (v, at - dot(v, [x, y, z]))
    };
    let half = half.max(1e-6);
    let matrix = Mat4::rows([
        row(0, 1. / (half * aspect.max(1e-3)), px),
        row(1, 1. / half, py),
        row(2, BODY_DEPTH[1], BODY_DEPTH[0]),
        ([0.; 3], 1.),
    ]);
    // The body is at most 40 cm deep; a close-up shows something about as deep as high.
    let deep = BODY_DEPTH[1] * (half * 0.8).min(0.2);
    Eye { matrix, middle: [px, py], depths: [BODY_DEPTH[0] - deep, BODY_DEPTH[0] + deep] }
}

/// A pinhole camera. `scale`: what one unit sideways at distance one covers, in half screens;
/// `shift`: where the middle of the view is on the screen. Depth is `near / distance`.
#[derive(Clone, Copy, Debug)]
pub struct Lens {
    pub eye: V3,
    pub right: V3,
    pub up: V3,
    pub forward: V3,
    pub scale: [f32; 2],
    pub shift: [f32; 2],
    pub near: f32,
    /// Distance of the point looked at.
    pub distance: f32,
}
impl Lens {
    pub fn eye(&self) -> Eye {
        let middle = self.near / self.distance.max(self.near);
        Eye { matrix: self.matrix(), middle: self.shift, depths: [middle / 1.25, (middle / 0.75).min(1.)] }
    }
    fn matrix(&self) -> Mat4 {
        let row = |axis: V3, scale: f32, shift: f32| {
            let v: V3 = std::array::from_fn(|i| axis[i] * scale + self.forward[i] * shift);
            (v, -dot(v, self.eye))
        };
        Mat4::rows([
            row(self.right, self.scale[0], self.shift[0]),
            row(self.up, self.scale[1], self.shift[1]),
            ([0.; 3], self.near),
            row(self.forward, 1., 0.),
        ])
    }
}
/// Nothing in an explore scene is nearer to the eye.
pub const MARCH_NEAR: f32 = 0.01;
/// The camera of an explore scene, from its uniforms (slots in `zoom/common.wgsl`).
pub fn march(p: &Params) -> Eye {
    let u = |i: usize| p[i / 4][i % 4];
    let aspect = u(0).max(0.2);
    let height = if u(31) > 0. { u(31) } else { aspect.min(1.) };
    let eye = [u(8), u(9), u(10)];
    let ahead = [u(11) - eye[0], u(12) - eye[1], u(13) - eye[2]];
    let forward = unit(ahead);
    let right = unit(cross(forward, [0., 1., 0.]));
    Lens {
        eye,
        right,
        up: cross(right, forward),
        forward,
        scale: [u(7) * height / aspect, u(7) * height],
        shift: [u(21) + 2. * u(36), u(32) - 2. * u(37)],
        near: MARCH_NEAR,
        distance: dot(ahead, ahead).sqrt(),
    }
    .eye()
}

/// Sub-pixel offset of sample `n` (from 1), in pixels from the centre. Any number of samples
/// covers the pixel evenly.
pub fn jitter(n: u32) -> [f32; 2] {
    if n <= 1 {
        return [0.; 2];
    }
    let part = |base: u32| {
        let (mut i, mut f, mut r) = (n - 1, 1f32, 0f32);
        while i > 0 {
            f /= base as f32;
            r += f * (i % base) as f32;
            i /= base;
        }
        r - 0.5
    };
    [part(2), part(3)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_and_zoom_are_told_apart() {
        let eye = |half: f32, yaw: f32| body([0., 0.9, 0., half, yaw, 0., 0., 0.], 1.5);
        let from = eye(0.5, 0.);
        let change = |to: &Eye| to.matrix.mul(&from.matrix.inverse().unwrap());
        assert!(from.turned(&eye(0.2, 0.)) < 1e-3, "a zoom is no turn");
        assert!((from.zoom(&change(&eye(0.25, 0.))) - 2.).abs() < 0.01);
        assert!((from.zoom(&change(&eye(0.5, 0.6))) - 1.).abs() < 0.01, "a turn is no zoom");
        // Zoomed in it still shows everything, but a new one should have the new size.
        assert!(!from.misses(&eye(0.25, 0.)) && from.outdated(&eye(0.25, 0.)));
        assert!(!from.outdated(&eye(0.45, 0.02)) && from.misses(&eye(0.7, 0.)) && from.misses(&eye(0.5, 0.6)));
        let aside = body([0.2, 0.9, 0., 0.5, 0., 0., 0., 0.], 1.5);
        assert!(from.misses(&aside), "moved sideways by a quarter of the stage");
        assert!(from.turned(&eye(0.5, 0.6)) > from.turned(&eye(0.5, 0.2)) && from.turned(&eye(0.5, 0.2)) > 0.);
    }

    fn screen(m: &Eye, p: V3) -> [f32; 3] {
        let c = m.matrix.apply([p[0], p[1], p[2], 1.]);
        [c[0] / c[3], c[1] / c[3], c[2] / c[3]]
    }
    fn near(a: [f32; 3], b: [f32; 3], by: f32) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < by)
    }

    #[test]
    fn a_picture_moved_to_a_new_camera_shows_every_point_where_that_camera_sees_it() {
        let organs = [[0.02, 1.3, 0.05], [-0.1, 1.0, -0.06], [0.3, 1.6, 0.1]];
        let a = body([0., 1.1, 0., 0.6, 0.3, 0.1, 0.05, 0.], 1.5);
        let b = body([0.03, 1.2, 0.01, 0.4, 0.2, 0.2, 0., -0.1], 1.5);
        let change = a.to(&b, [900., 600.], PARALLAX).unwrap();
        for p in organs {
            let [x, y, z] = screen(&a, p);
            let c = change.apply([x, y, z, 1.]);
            assert!(near([c[0] / c[3], c[1] / c[3], c[2] / c[3]], screen(&b, p), 1e-4), "{p:?}");
            assert!((0.0..1.).contains(&z));
        }
        // Larger is nearer to the viewer, who looks along -z.
        assert!(screen(&body([0., 1., 0., 1., 0., 0., 0., 0.], 1.), [0., 1., 0.2])[2] > screen(&body([0., 1., 0., 1., 0., 0., 0., 0.], 1.), [0., 1., -0.2])[2]);
        assert!(a.to(&a, [900., 600.], PARALLAX).is_none());
        let hardly = body([0., 1.1, 0., 0.6, 0.30001, 0.1, 0.05, 0.], 1.5);
        assert!(a.to(&hardly, [900., 600.], PARALLAX).is_none(), "less than a tenth of a pixel");
    }

    fn uniforms(yaw: f32, dist: f32, pan: [f32; 2]) -> Params {
        let mut p = [[0.; 4]; 16];
        let mut set = |i: usize, v: f32| p[i / 4][i % 4] = v;
        set(0, 1.45);
        set(7, 1. / 17f32.to_radians().tan());
        for (i, v) in [0.1 + dist * yaw.sin(), 0.08 * dist, dist * yaw.cos(), 0.1, 0., 0.].into_iter().enumerate() {
            set(8 + i, v);
        }
        set(21, -0.12);
        set(36, pan[0]);
        set(37, pan[1]);
        p
    }

    #[test]
    fn the_scene_camera_agrees_with_the_shader() {
        let p = uniforms(0.4, 5., [0.05, -0.02]);
        let u = |i: usize| p[i / 4][i % 4];
        let m = march(&p);
        // The steps of `shade` and `render` for one pixel, followed for some distance.
        for (frag, t) in [([0.31f32, 0.6f32], 4.2f32), ([0.75, 0.2], 5.5)] {
            let aspect = u(0);
            let mut uv = [(frag[0] * 2. - 1.) * aspect, 1. - frag[1] * 2.];
            uv[0] -= (u(21) + 2. * u(36)) * aspect;
            uv[1] += 2. * u(37) - u(32);
            uv = uv.map(|v| v / aspect.min(1.));
            let eye = [u(8), u(9), u(10)];
            let fw = unit([u(11) - eye[0], u(12) - eye[1], u(13) - eye[2]]);
            let rt = unit(cross(fw, [0., 1., 0.]));
            let up = cross(rt, fw);
            let rd = unit(std::array::from_fn(|i| fw[i] * u(7) + rt[i] * uv[0] + up[i] * uv[1]));
            let point: V3 = std::array::from_fn(|i| eye[i] + rd[i] * t);
            let at = screen(&m, point);
            assert!((at[0] - (frag[0] * 2. - 1.)).abs() < 1e-4 && (at[1] - (1. - frag[1] * 2.)).abs() < 1e-4, "{at:?}");
            assert!((at[2] - MARCH_NEAR / (t * dot(rd, fw))).abs() < 1e-6);
        }
        let b = march(&uniforms(0.55, 4., [0.; 2]));
        let change = m.to(&b, [900., 620.], PARALLAX).unwrap();
        let point = [0.2, -0.3, 0.6];
        let [x, y, z] = screen(&m, point);
        let c = change.apply([x, y, z, 1.]);
        assert!(near([c[0] / c[3], c[1] / c[3], c[2] / c[3]], screen(&b, point), 1e-3));
    }

    #[test]
    fn a_picture_is_turned_only_as_far_as_it_can_bear() {
        let stage = [900., 620.];
        let from = march(&uniforms(0., 5., [0.; 2]));
        let turned = |yaw: f32| from.to(&march(&uniforms(yaw, 5., [0.; 2])), stage, PARALLAX).unwrap();
        let shift = |m: &Mat4, z: f32| {
            let p = m.apply([from.middle[0], from.middle[1], z, 1.]);
            p[0] / p[3]
        };
        let [back, front] = from.depths;
        // A small turn is followed exactly, a large one up to the limit, and it stays there.
        let exact = march(&uniforms(0.1, 5., [0.; 2])).matrix.mul(&from.matrix.inverse().unwrap());
        assert!(turned(0.1).0.iter().flatten().zip(exact.0.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-4));
        let apart: Vec<f32> = [0.1, 0.2, 0.6, 1.2].iter().map(|&y| (shift(&turned(y), front) - shift(&turned(y), back)).abs()).collect();
        assert!(apart[0] < apart[1] && apart[2..].iter().all(|a| *a <= PARALLAX + 1e-3 && *a > PARALLAX * 0.5), "{apart:?}");
        // Moving and zooming have no limit: there is nothing hidden to see.
        let far = from.to(&march(&uniforms(0., 1.8, [0.4, 0.3])), stage, PARALLAX).unwrap();
        let b = march(&uniforms(0., 1.8, [0.4, 0.3]));
        let [x, y, z] = screen(&from, [0.1, 0., 0.]);
        let c = far.apply([x, y, z, 1.]);
        assert!(near([c[0] / c[3], c[1] / c[3], c[2] / c[3]], screen(&b, [0.1, 0., 0.]), 0.02), "{c:?}");
    }

    #[test]
    fn samples_spread_over_the_pixel() {
        assert_eq!(jitter(1), [0., 0.]);
        let mut sum = [0f32; 2];
        for n in 1..=8 {
            let j = jitter(n);
            assert!(j.iter().all(|v| v.abs() <= 0.5));
            sum = [sum[0] + j[0], sum[1] + j[1]];
        }
        assert!(sum.iter().all(|v| (v / 8.).abs() < 0.08), "{sum:?}");
    }
}
