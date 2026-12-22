//! Signed distance fields on a regular grid: negative inside, in mm.
//!
//! Tissues come from labelled MRI slices, so shapes are built and combined here, where a union,
//! a cut or an offset is exact and always gives a closed surface.
use oculum_scene::math::{V3, v3};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub min: V3,
    pub max: V3,
}
impl Bounds {
    pub fn new(min: V3, max: V3) -> Self {
        Bounds { min, max }
    }
    pub fn grow(self, by: f32) -> Self {
        Bounds { min: self.min - v3(by, by, by), max: self.max + v3(by, by, by) }
    }
    pub fn union(self, o: Bounds) -> Self {
        Bounds { min: self.min.min(o.min), max: self.max.max(o.max) }
    }
    pub fn clip(self, o: Bounds) -> Self {
        Bounds { min: self.min.max(o.min), max: self.max.min(o.max) }
    }
}

#[derive(Clone)]
pub struct Field {
    pub n: [usize; 3],
    pub origin: V3,
    pub h: f32,
    pub d: Vec<f32>,
}

impl Field {
    pub fn from_fn(b: Bounds, h: f32, f: impl Fn(V3) -> f32 + Sync) -> Field {
        let size = b.max - b.min;
        let n = [size.x, size.y, size.z].map(|s| (s / h).ceil().max(1.) as usize + 1);
        let mut d = vec![0.; n[0] * n[1] * n[2]];
        d.par_chunks_mut(n[0]).enumerate().for_each(|(row, out)| {
            let (j, k) = (row % n[1], row / n[1]);
            for (i, o) in out.iter_mut().enumerate() {
                *o = f(b.min + v3(i as f32, j as f32, k as f32) * h);
            }
        });
        Field { n, origin: b.min, h, d }
    }
    pub fn bounds(&self) -> Bounds {
        let s = v3((self.n[0] - 1) as f32, (self.n[1] - 1) as f32, (self.n[2] - 1) as f32) * self.h;
        Bounds { min: self.origin, max: self.origin + s }
    }
    pub fn idx(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.n[0] * (j + self.n[1] * k)
    }
    /// Trilinear value. Outside the grid the distance keeps growing, so it stays "outside".
    pub fn at(&self, p: V3) -> f32 {
        let b = self.bounds();
        let q = p.max(b.min).min(b.max);
        let beyond = (p - q).len();
        let g = (q - self.origin) * (1. / self.h);
        let c = [g.x, g.y, g.z];
        let i: [usize; 3] = std::array::from_fn(|a| (c[a].floor().max(0.) as usize).min(self.n[a].saturating_sub(2)));
        let f: [f32; 3] = std::array::from_fn(|a| (c[a] - i[a] as f32).clamp(0., 1.));
        let step = |a: usize| usize::from(self.n[a] > 1);
        let v = |x: usize, y: usize, z: usize| self.d[self.idx(i[0] + x * step(0), i[1] + y * step(1), i[2] + z * step(2))];
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let plane = |z: usize| mix(mix(v(0, 0, z), v(1, 0, z), f[0]), mix(v(0, 1, z), v(1, 1, z), f[0]), f[1]);
        let inside = mix(plane(0), plane(1), f[2]);
        if beyond > 0. { inside.max(0.) + beyond } else { inside }
    }
    /// For fields that hold a share or an amount instead of a distance: outside, the edge counts.
    pub fn value(&self, p: V3) -> f32 {
        let b = self.bounds();
        self.at(p.max(b.min).min(b.max))
    }
    pub fn map(mut self, f: impl Fn(V3, f32) -> f32 + Sync) -> Field {
        let (n, o, h) = (self.n, self.origin, self.h);
        self.d.par_chunks_mut(n[0]).enumerate().for_each(|(row, out)| {
            let (j, k) = (row % n[1], row / n[1]);
            for (i, v) in out.iter_mut().enumerate() {
                *v = f(o + v3(i as f32, j as f32, k as f32) * h, *v);
            }
        });
        self
    }
    /// Gaussian smoothing, `sigma` in mm.
    pub fn blur(mut self, sigma: f32) -> Field {
        let s = sigma / self.h;
        if s < 0.2 {
            return self;
        }
        let r = (s * 3.).ceil() as i64;
        let k: Vec<f32> = (-r..=r).map(|i| (-0.5 * (i as f32 / s).powi(2)).exp()).collect();
        let sum: f32 = k.iter().sum();
        let k: Vec<f32> = k.iter().map(|v| v / sum).collect();
        for axis in 0..3 {
            let n = self.n;
            let stride = [1, n[0], n[0] * n[1]][axis];
            let src = &self.d;
            let mut out = vec![0.; src.len()];
            out.par_iter_mut().enumerate().for_each(|(at, o)| {
                let c = (at / stride % n[axis]) as i64;
                let base = at as i64 - c * stride as i64;
                let last = n[axis] as i64 - 1;
                *o = k.iter().enumerate().map(|(q, w)| {
                    let i = (c + q as i64 - r).clamp(0, last);
                    w * src[(base + i * stride as i64) as usize]
                }).sum();
            });
            self.d = out;
        }
        self
    }
    /// Rebuilds true distances from the zero surface (first-order fast sweeping).
    pub fn redistance(self) -> Field {
        let n = self.n;
        let far = 1e6;
        let near: Vec<f32> = (0..self.d.len()).into_par_iter().map(|at| {
            let c = [at % n[0], at / n[0] % n[1], at / (n[0] * n[1])];
            let v = self.d[at];
            let mut inv = 0.;
            for a in 0..3 {
                let stride = [1, n[0], n[0] * n[1]][a];
                let mut best = far;
                if c[a] > 0 {
                    let w = self.d[at - stride];
                    if (w < 0.) != (v < 0.) {
                        best = f32::min(best, v / (v - w));
                    }
                }
                if c[a] + 1 < n[a] {
                    let w = self.d[at + stride];
                    if (w < 0.) != (v < 0.) {
                        best = f32::min(best, v / (v - w));
                    }
                }
                if best < far {
                    inv += 1. / (best * self.h).max(1e-4).powi(2);
                }
            }
            if inv > 0. { inv.sqrt().recip() } else { far }
        }).collect();
        let fixed: Vec<bool> = near.iter().map(|&v| v < far).collect();
        let mut u = near;
        let h = self.h;
        for sweep in 0..8 {
            let order = |a: usize| -> Vec<usize> {
                if sweep >> a & 1 == 0 { (0..n[a]).collect() } else { (0..n[a]).rev().collect() }
            };
            let (ix, iy, iz) = (order(0), order(1), order(2));
            for &k in &iz {
                for &j in &iy {
                    for &i in &ix {
                        let at = i + n[0] * (j + n[1] * k);
                        if fixed[at] {
                            continue;
                        }
                        let mut m = [far; 3];
                        for (a, (c, stride)) in [(i, 1), (j, n[0]), (k, n[0] * n[1])].into_iter().enumerate() {
                            if c > 0 {
                                m[a] = m[a].min(u[at - stride]);
                            }
                            if c + 1 < n[a] {
                                m[a] = m[a].min(u[at + stride]);
                            }
                        }
                        m.sort_by(f32::total_cmp);
                        let mut x = m[0] + h;
                        if x > m[1] {
                            let d = 2. * h * h - (m[0] - m[1]).powi(2);
                            x = 0.5 * (m[0] + m[1] + d.max(0.).sqrt());
                            if x > m[2] {
                                let s = m[0] + m[1] + m[2];
                                let q = m[0] * m[0] + m[1] * m[1] + m[2] * m[2];
                                x = (s + (s * s - 3. * (q - h * h)).max(0.).sqrt()) / 3.;
                            }
                        }
                        u[at] = u[at].min(x);
                    }
                }
            }
        }
        let d = self.d.iter().zip(&u).map(|(&s, &d)| if s < 0. { -d } else { d }).collect();
        Field { d, ..self }
    }
    /// Keeps only the largest connected inside region.
    pub fn largest(mut self) -> Field {
        let n = self.n;
        let mut seen = vec![0u32; self.d.len()];
        let (mut best, mut best_size, mut id) = (0, 0, 0);
        let mut stack = vec![];
        for start in 0..self.d.len() {
            if self.d[start] >= 0. || seen[start] != 0 {
                continue;
            }
            id += 1;
            let mut size = 0;
            seen[start] = id;
            stack.push(start);
            while let Some(at) = stack.pop() {
                size += 1;
                let c = [at % n[0], at / n[0] % n[1], at / (n[0] * n[1])];
                for (a, stride) in [1, n[0], n[0] * n[1]].into_iter().enumerate() {
                    for next in [(c[a] > 0).then(|| at - stride), (c[a] + 1 < n[a]).then(|| at + stride)].into_iter().flatten() {
                        if self.d[next] < 0. && seen[next] == 0 {
                            seen[next] = id;
                            stack.push(next);
                        }
                    }
                }
            }
            if size > best_size {
                (best, best_size) = (id, size);
            }
        }
        for (v, s) in self.d.iter_mut().zip(seen) {
            if s != 0 && s != best {
                *v = v.abs().max(self.h * 0.5);
            }
        }
        self
    }
    /// Removes what hangs on by less than `by` mm of thickness on either side.
    pub fn without_flaps(self, by: f32) -> Field {
        let core = self.clone().map(|_, d| d + by).redistance().largest().map(|_, d| d - by - 1.5);
        self.map(|p, d| d.max(core.at(p)))
    }
    /// Everything not connected to the outside point `air` becomes inside. Fills hollow shells,
    /// also where their wall is thinner than a grid cell.
    pub fn filled(self, air: V3) -> Field {
        // Cells this close to the surface count as wall, so the flood cannot leak through.
        let wall = self.h * 0.9;
        let n = self.n;
        let g = (air - self.origin) * (1. / self.h);
        let cell = |v: f32, n: usize| (v.round().max(0.) as usize).min(n - 1);
        let start = self.idx(cell(g.x, n[0]), cell(g.y, n[1]), cell(g.z, n[2]));
        assert!(self.d[start] > 0., "the starting point is inside");
        let mut out = vec![false; self.d.len()];
        let mut stack = vec![start];
        while let Some(at) = stack.pop() {
            if out[at] || self.d[at] <= wall {
                continue;
            }
            out[at] = true;
            let c = [at % n[0], at / n[0] % n[1], at / (n[0] * n[1])];
            for (a, s) in [1, n[0], n[0] * n[1]].into_iter().enumerate() {
                if c[a] > 0 {
                    stack.push(at - s);
                }
                if c[a] + 1 < n[a] {
                    stack.push(at + s);
                }
            }
        }
        // The flood stopped one wall in front of the surface; move the result back by that much.
        let h = self.h;
        let d = self.d.iter().zip(&out).map(|(&d, &o)| if o { (d - wall).max(0.02 * h) } else { -(wall - d).abs().max(0.02 * h) }).collect();
        Field { d, ..self }.redistance().map(|_, d| d + wall)
    }
    /// Enclosed volume in mm³.
    pub fn volume(&self) -> f32 {
        // A soft step across one voxel, so the result does not jump with the grid.
        let sum: f64 = self.d.par_iter().map(|&d| f64::from((0.5 - d / self.h).clamp(0., 1.))).sum();
        sum as f32 * self.h.powi(3)
    }
    /// Bounds of the inside.
    pub fn extent(&self) -> Option<Bounds> {
        let n = self.n;
        (0..self.d.len()).into_par_iter().filter(|&at| self.d[at] < 0.).map(|at| {
            let p = self.origin + v3((at % n[0]) as f32, (at / n[0] % n[1]) as f32, (at / (n[0] * n[1])) as f32) * self.h;
            Bounds { min: p, max: p }
        }).reduce_with(Bounds::union)
    }
}

/// Polynomial smooth minimum: blends within `k` mm.
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.) / k.max(1e-6);
    a.min(b) - h * h * k * 0.25
}
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

/// Exact squared distance transform of one line (Felzenszwalb and Huttenlocher).
fn edt_line(f: &[f32], step: f32, out: &mut [f32], v: &mut Vec<usize>, z: &mut Vec<f32>) {
    let n = f.len();
    v.clear();
    z.clear();
    for q in 0..n {
        if f[q] >= 1e12 {
            continue;
        }
        loop {
            let Some(&p) = v.last() else {
                v.push(q);
                z.push(f32::NEG_INFINITY);
                break;
            };
            let (qs, ps) = (q as f32 * step, p as f32 * step);
            let s = ((f[q] + qs * qs) - (f[p] + ps * ps)) / (2. * (qs - ps));
            if s <= *z.last().unwrap() {
                v.pop();
                z.pop();
            } else {
                v.push(q);
                z.push(s);
                break;
            }
        }
    }
    if v.is_empty() {
        out.fill(1e12);
        return;
    }
    let mut k = 0;
    for (q, o) in out.iter_mut().enumerate() {
        let x = q as f32 * step;
        while k + 1 < v.len() && z[k + 1] < x {
            k += 1;
        }
        let d = x - v[k] as f32 * step;
        *o = d * d + f[v[k]];
    }
}
/// Signed in-plane distance of a binary slice, in mm.
fn slice_distance(mask: &[bool], w: usize, h: usize, step: [f32; 2]) -> Vec<f32> {
    let run = |inside: bool| -> Vec<f32> {
        let mut g: Vec<f32> = mask.iter().map(|&m| if m == inside { 0. } else { 1e12 }).collect();
        let (mut v, mut z) = (vec![], vec![]);
        let mut out = vec![0.; w.max(h)];
        for y in 0..h {
            edt_line(&g[y * w..(y + 1) * w], step[0], &mut out[..w], &mut v, &mut z);
            g[y * w..(y + 1) * w].copy_from_slice(&out[..w]);
        }
        let mut col = vec![0.; h];
        for x in 0..w {
            for y in 0..h {
                col[y] = g[y * w + x];
            }
            edt_line(&col, step[1], &mut out[..h], &mut v, &mut z);
            for y in 0..h {
                g[y * w + x] = out[y];
            }
        }
        g
    };
    let (to_inside, to_outside) = (run(true), run(false));
    // Half a pixel: the boundary lies between pixel centres.
    let half = 0.25 * (step[0] + step[1]);
    mask.iter().enumerate().map(|(i, &m)| {
        if m { half - to_outside[i].min(1e6).sqrt() } else { to_inside[i].min(1e6).sqrt() - half }
    }).collect()
}

/// A stack of labelled slices as a smooth shape. Distances are computed in each slice and
/// interpolated between slices, which follows the shape instead of making 1 mm steps.
pub struct Stack {
    w: usize,
    h: usize,
    slices: Vec<Vec<f32>>,
    step: [f32; 3],
    origin: [f32; 3],
}
impl Stack {
    /// `inside(i, j, k)` tells whether a voxel belongs to the shape. Slices run along `k`.
    pub fn new(size: [usize; 3], step: [f32; 3], origin: [f32; 3], inside: impl Fn(usize, usize, usize) -> bool + Sync) -> Stack {
        let [w, h, n] = size;
        let slices = (0..n).into_par_iter().map(|k| {
            let mask: Vec<bool> = (0..w * h).map(|i| inside(i % w, i / w, k)).collect();
            slice_distance(&mask, w, h, [step[0].abs(), step[1].abs()])
        }).collect();
        Stack { w, h, slices, step, origin }
    }
    /// Distance at a point in the volume's own millimetre axes.
    pub fn at(&self, p: [f32; 3]) -> f32 {
        let g: [f32; 3] = std::array::from_fn(|a| (p[a] - self.origin[a]) / self.step[a]);
        let plane = |k: i64| -> f32 {
            let s = &self.slices[k.clamp(0, self.slices.len() as i64 - 1) as usize];
            let x = g[0].clamp(0., (self.w - 1) as f32 - 1e-3);
            let y = g[1].clamp(0., (self.h - 1) as f32 - 1e-3);
            let (i, j) = (x as usize, y as usize);
            let (fx, fy) = (x - i as f32, y - j as f32);
            let v = |a: usize, b: usize| s[(j + b) * self.w + i + a];
            (v(0, 0) * (1. - fx) + v(1, 0) * fx) * (1. - fy) + (v(0, 1) * (1. - fx) + v(1, 1) * fx) * fy
        };
        let z = g[2];
        let k = z.floor() as i64;
        let t = z - k as f32;
        // Empty slices have a huge distance. Limit it so an end tapers over one slice.
        let [a, b, c, d] = [-1, 0, 1, 2].map(|o| {
            let q = k + o;
            if q < 0 || q >= self.slices.len() as i64 { plane(q).max(self.step[2].abs()) } else { plane(q).min(4. * self.step[2].abs()).max(-12.) }
        });
        // Catmull-Rom between slices, limited so that thin tissue grows no spikes.
        let v = b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)));
        v.clamp(b.min(c) - 0.35, b.max(c) + 0.35)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ball(r: f32, h: f32) -> Field {
        Field::from_fn(Bounds::new(v3(-12., -12., -12.), v3(12., 12., 12.)), h, |p| p.len() - r)
    }
    #[test]
    fn redistancing_restores_a_scaled_field() {
        let f = ball(8., 0.5).map(|_, d| d * 3.7).redistance();
        for (p, tolerance) in [(v3(0., 0., 0.), 0.7), (v3(5., 5., 2.), 0.12), (v3(8., 3., -2.), 0.12), (v3(-4., -9., 5.), 0.3)] {
            assert!((f.at(p) - (p.len() - 8.)).abs() < tolerance, "{p:?}: {}", f.at(p));
        }
    }
    #[test]
    fn volume_matches_the_formula() {
        let want = 4. / 3. * std::f32::consts::PI * 512.;
        assert!((ball(8., 0.5).volume() / want - 1.).abs() < 0.01);
    }
    #[test]
    fn slices_become_a_smooth_shape() {
        // A ball of radius 8 mm sampled like the MRI: 0.28 mm pixels, 1 mm slices.
        let s = Stack::new([90, 90, 25], [0.28, 0.28, 1.], [-12.46, -12.46, -12.], |i, j, k| {
            v3(i as f32 * 0.28 - 12.46, j as f32 * 0.28 - 12.46, k as f32 - 12.).len() < 8.
        });
        let mut worst = 0f32;
        for n in 0..500 {
            let a = n as f32 * 2.4;
            let z = 0.93 * (1. - 2. * (n as f32 + 0.5) / 500.);
            let r = (1. - z * z).sqrt();
            let u = v3(r * a.cos(), r * a.sin(), z);
            // March along the ray to the zero crossing.
            let mut t = 5.;
            while s.at((u * t).arr()) < 0. && t < 12. {
                t += 0.02;
            }
            worst = worst.max((t - 8.).abs());
        }
        assert!(worst < 0.45, "surface error {worst} mm");
    }
    #[test]
    fn a_hollow_shell_is_filled() {
        let f = ball(9., 0.6).map(|_, d| d.max(-d - 2.)).filled(v3(-11., -11., -11.));
        assert!(f.at(V3::ZERO) < -5. && (f.at(v3(0., 0., 9.))).abs() < 0.5 && f.at(v3(0., 0., 11.)) > 1.);
    }
    #[test]
    fn only_the_largest_piece_remains() {
        let f = ball(4., 0.5).map(|p, d| d.min((p - v3(9., 9., 9.)).len() - 1.5)).largest();
        assert!(f.at(V3::ZERO) < 0. && f.at(v3(9., 9., 9.)) > 0.);
    }
}
