//! Cords and bands (ligaments, tendons, vessels, nerves) fitted to a labelled tissue.
//!
//! A 1 mm slice stack shows where a ligament runs but not its smooth surface. The fit keeps the
//! measured course, width and thickness at every station and removes the voxel noise.
use crate::field::{Bounds, Field};
use oculum_scene::math::{V3, v3};

/// One cross-section: an ellipse with half-axes `wide` along `side` and `thin` across it.
#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub at: V3,
    pub side: V3,
    pub wide: f32,
    pub thin: f32,
}
#[derive(Clone, Debug)]
pub struct Band {
    pub s: Vec<Station>,
}

fn sym_eigen(m: [[f32; 3]; 3]) -> [(f32, V3); 3] {
    // Jacobi rotations; the matrix is small and well scaled.
    let mut a = m.map(|r| r.map(f64::from));
    let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..24 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-12 {
                continue;
            }
            let t = 0.5 * (2. * a[p][q]).atan2(a[q][q] - a[p][p]);
            let (s, c) = t.sin_cos();
            for k in 0..3 {
                let (x, y) = (a[k][p], a[k][q]);
                a[k][p] = c * x - s * y;
                a[k][q] = s * x + c * y;
            }
            for k in 0..3 {
                let (x, y) = (a[p][k], a[q][k]);
                a[p][k] = c * x - s * y;
                a[q][k] = s * x + c * y;
            }
            for r in &mut v {
                let (x, y) = (r[p], r[q]);
                r[p] = c * x - s * y;
                r[q] = s * x + c * y;
            }
        }
    }
    let mut out = [0, 1, 2].map(|i| (a[i][i] as f32, v3(v[0][i] as f32, v[1][i] as f32, v[2][i] as f32)));
    out.sort_by(|x, y| y.0.total_cmp(&x.0));
    out
}
/// Mean and principal axes, largest spread first.
pub fn principal(points: &[V3]) -> (V3, [(f32, V3); 3]) {
    let n = points.len().max(1) as f32;
    let mean = points.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / n);
    let mut m = [[0.; 3]; 3];
    for &p in points {
        let d = (p - mean).arr();
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += d[i] * d[j] / n;
            }
        }
    }
    (mean, sym_eigen(m))
}

impl Band {
    /// Follows `points` (samples inside the tissue) along `axis`, or along their longest
    /// direction. `smooth` is the smoothing length in mm.
    pub fn fit(points: &[V3], axis: Option<V3>, smooth: f32) -> Band {
        let (mean, axes) = principal(points);
        let mut dir = axis.unwrap_or(axes[0].1).unit();
        if dir.y < 0. {
            dir = -dir;
        }
        let t = |p: V3| (p - mean).dot(dir);
        let (lo, hi) = points.iter().fold((f32::MAX, f32::MIN), |(a, b), &p| (a.min(t(p)), b.max(t(p))));
        let step = 1.5;
        let n = ((hi - lo) / step).ceil().max(2.) as usize;
        let mut s: Vec<Station> = vec![];
        let mut side = axes[1].1;
        for i in 0..=n {
            let c = lo + (hi - lo) * i as f32 / n as f32;
            // Gaussian window along the course.
            let near: Vec<(V3, f32)> = points.iter().filter_map(|&p| {
                let w = (-0.5 * ((t(p) - c) / smooth).powi(2)).exp();
                (w > 0.02).then_some((p, w))
            }).collect();
            let sum: f32 = near.iter().map(|n| n.1).sum();
            if near.len() < 12 {
                continue;
            }
            // A local line fit keeps the ends from being pulled inward.
            let (mut st, mut stt) = (0., 0.);
            let (mut sp, mut stp) = (V3::ZERO, V3::ZERO);
            for &(p, w) in &near {
                let u = t(p) - c;
                st += w * u;
                stt += w * u * u;
                sp = sp + p * w;
                stp = stp + p * (w * u);
            }
            let det = sum * stt - st * st;
            let at = if det > 1e-3 { (sp * stt - stp * st) * (1. / det) } else { sp * (1. / sum) };
            let slope = if det > 1e-3 { (stp * sum - sp * st) * (1. / det) } else { dir };
            let along = slope.unit_or(dir);
            let u = side - along * side.dot(along);
            let u = u.unit_or(axes[1].1);
            let w2 = along.cross(u);
            let (mut a, mut b, mut ab) = (0., 0., 0.);
            for &(p, w) in &near {
                let d = p - (at + slope * (t(p) - c));
                let (x, y) = (d.dot(u), d.dot(w2));
                a += w * x * x / sum;
                b += w * y * y / sum;
                ab += w * x * y / sum;
            }
            let angle = 0.5 * (2. * ab).atan2(a - b);
            let new = u * angle.cos() + w2 * angle.sin();
            side = if new.dot(side) < 0. { -new } else { new };
            let mid = (a + b) * 0.5;
            let r = (((a - b) * 0.5).powi(2) + ab * ab).sqrt();
            // A filled ellipse has a variance of a quarter of its squared half-axis.
            s.push(Station { at, side, wide: 2. * (mid + r).sqrt(), thin: 2. * (mid - r).max(0.01).sqrt() });
        }
        Band { s }.smoothed(3)
    }
    pub fn smoothed(mut self, rounds: usize) -> Band {
        for _ in 0..rounds {
            let old = self.s.clone();
            for i in 1..old.len().saturating_sub(1) {
                let (a, b, c) = (old[i - 1], old[i], old[i + 1]);
                self.s[i] = Station {
                    at: (a.at + b.at * 2. + c.at) * 0.25,
                    side: (a.side + b.side * 2. + c.side).unit(),
                    wide: (a.wide + 2. * b.wide + c.wide) * 0.25,
                    thin: (a.thin + 2. * b.thin + c.thin) * 0.25,
                };
            }
        }
        self
    }
    /// Changes stations by their position along the band: 0 at the lower end, 1 at the upper.
    pub fn shape(mut self, f: impl Fn(f32, Station) -> Station) -> Band {
        let n = (self.s.len() - 1).max(1) as f32;
        for (i, s) in self.s.iter_mut().enumerate() {
            *s = f(i as f32 / n, *s);
        }
        self
    }
    /// Adds a straight run at one end (`up` or down) towards `to`.
    pub fn extend(mut self, up: bool, to: V3) -> Band {
        let end = if up { *self.s.last().unwrap() } else { self.s[0] };
        let n = ((to - end.at).len() / 1.5).ceil() as usize;
        for i in 1..=n {
            let st = Station { at: end.at.lerp(to, i as f32 / n as f32), ..end };
            if up { self.s.push(st) } else { self.s.insert(0, st) }
        }
        self.smoothed(4)
    }
    /// Drops stations at the lower end until the band is at most `most` mm long.
    pub fn no_longer(mut self, most: f32) -> Band {
        while self.length() > most && self.s.len() > 4 {
            self.s.remove(0);
        }
        self
    }
    pub fn bounds(&self) -> Bounds {
        self.s.iter().fold(Bounds::new(v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9)), |b, s| {
            let r = s.wide.max(s.thin);
            b.union(Bounds::new(s.at, s.at).grow(r))
        })
    }
    /// Distance to the band's surface, the position along it (0 to 1), and the local direction.
    pub fn at(&self, p: V3) -> (f32, f32, V3) {
        let mut best = (f32::MAX, 0., V3::Y);
        let n = (self.s.len() - 1).max(1) as f32;
        for (i, w) in self.s.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let ab = b.at - a.at;
            let t = ((p - a.at).dot(ab) / ab.dot(ab).max(1e-9)).clamp(0., 1.);
            let c = a.at + ab * t;
            let along = ab.unit();
            let side = a.side.lerp(b.side, t);
            let side = (side - along * side.dot(along)).unit_or(V3::X);
            let d = p - c;
            let (x, y, z) = (d.dot(side), d.dot(along.cross(side)), d.dot(along));
            let (wide, thin) = (a.wide + (b.wide - a.wide) * t, a.thin + (b.thin - a.thin) * t);
            // Rounded slab: closer to a real band than an ellipse, with exact flat distances.
            let r = thin.min(wide);
            let flat = (x.abs() - (wide - r)).max(0.);
            let dist = (flat * flat + y * y + z * z).sqrt() - r;
            if dist < best.0 {
                best = (dist, (i as f32 + t) / n, along);
            }
        }
        best
    }
    pub fn field(&self, h: f32) -> Field {
        Field::from_fn(self.bounds().grow(4. * h + 2.), h, |p| self.at(p).0)
    }
    pub fn length(&self) -> f32 {
        self.s.windows(2).map(|w| (w[1].at - w[0].at).len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_noisy_strap_is_recovered() {
        // A curved strap 12 mm wide and 4 mm thick.
        let mut pts = vec![];
        let mut r = 1u32;
        let mut rnd = || {
            r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            r as f32 / u32::MAX as f32 * 2. - 1.
        };
        for _ in 0..9000 {
            let y = rnd() * 30.;
            let (a, b) = (rnd(), rnd());
            if a * a + b * b < 1. {
                pts.push(v3(a * 6. + 0.2 * rnd(), y, b * 2. + y * y / 90.));
            }
        }
        let b = Band::fit(&pts, None, 3.);
        assert!((b.length() - 62.).abs() < 4., "{}", b.length());
        let m = b.s[b.s.len() / 2];
        assert!((m.wide - 6.).abs() < 0.7 && (m.thin - 2.).abs() < 0.6, "{m:?}");
        assert!(m.side.x.abs() > 0.98);
        assert!(b.at(v3(0., 0., 0.)).0 < -1.5 && b.at(v3(0., 0., 6.)).0 > 3.);
    }
}
