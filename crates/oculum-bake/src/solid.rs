//! Solids as exact functions: negative inside, about 1 mm per mm near the surface.
//! Tissue fields, saw cuts, implants and instruments combine freely and mesh with sharp edges.
use crate::field::{Bounds, Field, smax, smin};
use crate::surface::Mesh;
use oculum_scene::math::{Quat, Rigid, V3, v3};
use rayon::prelude::*;
use std::sync::Arc;

type Sdf = Arc<dyn Fn(V3) -> f32 + Send + Sync>;

#[derive(Clone)]
pub struct Solid {
    pub b: Bounds,
    pub f: Sdf,
}

/// A plane with its normal pointing to the side that is removed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub n: V3,
    pub d: f32,
}
impl Plane {
    pub fn through(p: V3, n: V3) -> Plane {
        let n = n.unit();
        Plane { n, d: n.dot(p) }
    }
    pub fn at(self, p: V3) -> f32 {
        self.n.dot(p) - self.d
    }
    pub fn flip(self) -> Plane {
        Plane { n: -self.n, d: -self.d }
    }
    /// Moves along the normal.
    pub fn moved(self, by: f32) -> Plane {
        Plane { d: self.d + by, ..self }
    }
    pub fn project(self, p: V3) -> V3 {
        p - self.n * self.at(p)
    }
}

impl From<Field> for Solid {
    fn from(f: Field) -> Solid {
        let b = f.extent().unwrap_or(f.bounds()).grow(f.h);
        Solid::new(b, move |p| f.at(p))
    }
}
impl Solid {
    pub fn new(b: Bounds, f: impl Fn(V3) -> f32 + Send + Sync + 'static) -> Solid {
        Solid { b, f: Arc::new(f) }
    }
    pub fn at(&self, p: V3) -> f32 {
        (self.f)(p)
    }
    pub fn normal(&self, p: V3) -> V3 {
        self.grad(p, 0.05).unit_or(V3::Y)
    }
    pub fn grad(&self, p: V3, e: f32) -> V3 {
        let d = |a: V3| (self.at(p + a * e) - self.at(p - a * e)) * (0.5 / e);
        v3(d(V3::X), d(V3::Y), d(V3::Z))
    }

    /// First point of the surface met from `from` along `dir`, within `reach` mm.
    pub fn hit(&self, from: V3, dir: V3, reach: f32) -> Option<V3> {
        let dir = dir.unit();
        let mut t = 0.;
        while t < reach {
            let d = self.at(from + dir * t);
            if d < 0.03 {
                return Some(from + dir * t);
            }
            t += (d * 0.7).clamp(0.03, 4.);
        }
        None
    }

    // ---- primitives, centred on the origin unless stated
    pub fn ball(at: V3, r: f32) -> Solid {
        Solid::new(Bounds::new(at, at).grow(r), move |p| (p - at).len() - r)
    }
    /// Box with half-sizes `s` and rounded edges.
    pub fn block(s: V3, round: f32) -> Solid {
        Solid::new(Bounds::new(-s, s), move |p| {
            let q = v3(p.x.abs(), p.y.abs(), p.z.abs()) - s + v3(round, round, round);
            q.max(V3::ZERO).len() + q.x.max(q.y).max(q.z).min(0.) - round
        })
    }
    /// Cylinder from `a` to `b` with rounded rims.
    pub fn rod(a: V3, b: V3, r: f32, round: f32) -> Solid {
        Solid::cone(a, b, r, r, round)
    }
    /// Cone frustum from `a` (radius `ra`) to `b` (radius `rb`).
    pub fn cone(a: V3, b: V3, ra: f32, rb: f32, round: f32) -> Solid {
        let axis = b - a;
        let len = axis.len();
        let u = axis.unit();
        Solid::new(Bounds::new(a.min(b), a.max(b)).grow(ra.max(rb)), move |p| {
            let y = (p - a).dot(u);
            let x = (p - a - u * y).len();
            let r = ra + (rb - ra) * (y / len).clamp(0., 1.);
            let slope = ((rb - ra) / len).hypot(1.);
            let (dx, dy) = ((x - r) / slope + round, (y - len * 0.5).abs() - len * 0.5 + round);
            dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - round
        })
    }
    pub fn capsule(a: V3, b: V3, r: f32) -> Solid {
        Solid::new(Bounds::new(a.min(b), a.max(b)).grow(r), move |p| {
            let (pa, ba) = (p - a, b - a);
            let t = (pa.dot(ba) / ba.dot(ba).max(1e-9)).clamp(0., 1.);
            (pa - ba * t).len() - r
        })
    }
    /// A tube of radius `r` through points.
    pub fn wire(points: Vec<V3>, r: f32) -> Solid {
        let b = points.iter().skip(1).fold(Bounds::new(points[0], points[0]), |b, &p| b.union(Bounds::new(p, p))).grow(r);
        Solid::new(b, move |p| {
            points.windows(2).map(|w| {
                let (pa, ba) = (p - w[0], w[1] - w[0]);
                let t = (pa.dot(ba) / ba.dot(ba).max(1e-9)).clamp(0., 1.);
                (pa - ba * t).len()
            }).fold(f32::MAX, f32::min) - r
        })
    }
    /// The outline `f(x, y)` (signed distance in the XY plane) extruded over `z` from `lo` to `hi`.
    pub fn extrude(b: Bounds, round: f32, f: impl Fn(f32, f32) -> f32 + Send + Sync + 'static) -> Solid {
        let (lo, hi) = (b.min.z, b.max.z);
        Solid::new(b, move |p| {
            let dx = f(p.x, p.y) + round;
            let dz = (p.z - (lo + hi) * 0.5).abs() - (hi - lo) * 0.5 + round;
            dx.max(0.).hypot(dz.max(0.)) + dx.max(dz).min(0.) - round
        })
    }

    // ---- combinations
    pub fn or(self, o: Solid) -> Solid {
        self.join(o, 0.)
    }
    /// Union with a fillet of about `k` mm.
    pub fn join(self, o: Solid, k: f32) -> Solid {
        let (a, b) = (self.f, o.f);
        Solid { b: self.b.union(o.b), f: Arc::new(move |p| if k > 0. { smin(a(p), b(p), k) } else { a(p).min(b(p)) }) }
    }
    pub fn all(list: impl IntoIterator<Item = Solid>) -> Solid {
        let list: Vec<Solid> = list.into_iter().collect();
        let b = list.iter().skip(1).fold(list[0].b, |b, s| b.union(s.b));
        Solid::new(b, move |p| list.iter().map(|s| s.at(p)).fold(f32::MAX, f32::min))
    }
    pub fn and(self, o: &Solid) -> Solid {
        let (a, b) = (self.f, o.f.clone());
        Solid { b: self.b.clip(o.b), f: Arc::new(move |p| a(p).max(b(p))) }
    }
    pub fn minus(self, o: &Solid) -> Solid {
        self.carve(o, 0.)
    }
    /// Difference with edges broken by about `k` mm.
    pub fn carve(self, o: &Solid, k: f32) -> Solid {
        let (a, b) = (self.f, o.f.clone());
        Solid { b: self.b, f: Arc::new(move |p| if k > 0. { smax(a(p), -b(p), k) } else { a(p).max(-b(p)) }) }
    }
    /// Keeps the side the normal points away from.
    pub fn cut(self, plane: Plane) -> Solid {
        let a = self.f;
        Solid { b: self.b, f: Arc::new(move |p| a(p).max(plane.at(p))) }
    }
    pub fn grow(self, by: f32) -> Solid {
        let a = self.f;
        Solid { b: self.b.grow(by.max(0.)), f: Arc::new(move |p| a(p) - by) }
    }
    /// Changes the distance point by point.
    pub fn shift(self, extra: f32, by: impl Fn(V3) -> f32 + Send + Sync + 'static) -> Solid {
        let a = self.f;
        Solid { b: self.b.grow(extra), f: Arc::new(move |p| a(p) + by(p)) }
    }
    /// The layer from the surface inward by `t`.
    pub fn shell(self, t: f32) -> Solid {
        let a = self.f;
        Solid { b: self.b, f: Arc::new(move |p| { let d = a(p); d.max(-d - t) }) }
    }
    pub fn placed(self, r: Rigid) -> Solid {
        let mut b = Bounds::new(v3(1e9, 1e9, 1e9), v3(-1e9, -1e9, -1e9));
        for c in 0..8 {
            let pick = |bit: usize, lo: f32, hi: f32| if c >> bit & 1 == 0 { lo } else { hi };
            let p = r.apply(v3(pick(0, self.b.min.x, self.b.max.x), pick(1, self.b.min.y, self.b.max.y), pick(2, self.b.min.z, self.b.max.z)));
            b = b.union(Bounds::new(p, p));
        }
        let (a, inv) = (self.f, r.inverse());
        Solid { b, f: Arc::new(move |p| a(inv.apply(p))) }
    }
    pub fn moved(self, by: V3) -> Solid {
        self.placed(Rigid { q: Quat::ID, p: by })
    }
    /// Cuts to a box, leaving closed ends.
    pub fn within(self, b: Bounds) -> Solid {
        let (c, s) = ((b.min + b.max) * 0.5, (b.max - b.min) * 0.5);
        self.and(&Solid::block(s, 0.).moved(c))
    }
    /// Samples the solid once so later evaluations are cheap.
    pub fn baked(self, h: f32) -> Solid {
        let f = Field::from_fn(self.b.grow(3. * h), h, |p| self.at(p));
        Solid { b: self.b, f: Arc::new(move |p| f.at(p)) }
    }
    pub fn volume(&self, h: f32) -> f32 {
        Field::from_fn(self.b.grow(h), h, |p| self.at(p)).volume()
    }

    /// Closed triangle surface with cell size `h`, simplified within `error` mm.
    pub fn mesh(&self, h: f32, error: f32) -> Mesh {
        let mut m = self.dual(h);
        m.simplify(error, f32::MAX, |_| 1.);
        m
    }
    /// Dual contouring: each vertex is placed where the tangent planes around it meet, so flat
    /// faces stay flat and edges stay sharp.
    pub fn dual(&self, h: f32) -> Mesh {
        // An irrational offset avoids grid points lying exactly on flat faces.
        let mut b = self.b.grow(2.2 * h);
        b.min = b.min + v3(0.0137, 0.0291, 0.0373) * h;
        let grid = Field::from_fn(b, h, |p| self.at(p));
        let mut m = Mesh::extract_raw(&grid);
        let e = h * 0.08;
        let v = std::mem::take(&mut m.v);
        m.v = v.into_par_iter().map(|c| {
            // Points on the surface around the cell, with their normals.
            let mut at = [V3::ZERO; 9];
            let mut n = [V3::ZERO; 9];
            let mut count = 0;
            for q in 0..9 {
                let start = if q == 8 { c } else {
                    c + v3(if q & 1 == 0 { -1. } else { 1. }, if q & 2 == 0 { -1. } else { 1. }, if q & 4 == 0 { -1. } else { 1. }) * (h * 0.42)
                };
                let mut p = start;
                let mut ok = false;
                for _ in 0..4 {
                    let g = self.grad(p, e);
                    let l = g.dot(g);
                    if l < 0.05 {
                        break;
                    }
                    let d = self.at(p);
                    p = p - g * (d / l).clamp(-h, h);
                    if d.abs() < h * 1e-3 {
                        ok = true;
                        break;
                    }
                }
                if (ok || self.at(p).abs() < h * 0.02) && (p - c).len() < h * 1.6 {
                    let g = self.grad(p, e);
                    if g.len() > 0.3 {
                        at[count] = p;
                        n[count] = g.unit();
                        count += 1;
                    }
                }
            }
            if count == 0 {
                return c;
            }
            let mean = at[..count].iter().fold(V3::ZERO, |s, &p| s + p) * (1. / count as f32);
            // Least squares on the tangent planes, pulled gently to the mean.
            let mut a = [[0f64; 3]; 3];
            let mut r = [0f64; 3];
            for i in 0..count {
                let k = n[i].arr();
                let d = f64::from(n[i].dot(at[i] - mean));
                for x in 0..3 {
                    for y in 0..3 {
                        a[x][y] += f64::from(k[x] * k[y]);
                    }
                    r[x] += f64::from(k[x]) * d;
                }
            }
            for (x, row) in a.iter_mut().enumerate() {
                row[x] += 0.012 * count as f64;
            }
            let det = |m: &[[f64; 3]; 3]| {
                m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
            };
            let d = det(&a);
            let col = |c: usize| {
                let mut m = a;
                for i in 0..3 {
                    m[i][c] = r[i];
                }
                (det(&m) / d) as f32
            };
            let p = mean + v3(col(0), col(1), col(2));
            let p = if (p - c).len() < h * 1.4 { p } else { mean };
            // Smooth places: sit exactly on the surface.
            let flat = n[..count].iter().all(|k| k.dot(n[0]) > 0.94);
            if flat {
                let g = self.grad(p, e);
                p - g * (self.at(p) / g.dot(g).max(0.1)).clamp(-h, h)
            } else {
                p
            }
        }).collect();
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_box_keeps_sharp_edges_and_its_volume() {
        let s = Solid::block(v3(10., 6., 4.), 0.).placed(Rigid::about(V3::ZERO, Quat::axis_deg(v3(1., 2., 0.5), 27.), v3(1., 2., 3.)));
        let m = s.mesh(0.7, 0.03);
        assert_eq!(m.open_edges(), 0);
        assert!((m.volume() / 1920. - 1.).abs() < 0.004, "{}", m.volume());
        assert!(m.f.len() < 400, "{}", m.f.len());
    }
    #[test]
    fn a_saw_cut_is_flat_and_both_pieces_fill_the_whole() {
        let bone = Solid::ball(V3::ZERO, 20.);
        let plane = Plane::through(v3(0., -8., 0.), v3(0.1, -1., 0.05));
        let (keep, slab) = (bone.clone().cut(plane), bone.clone().cut(plane.flip()));
        let (a, b) = (keep.mesh(0.8, 0.04), slab.mesh(0.8, 0.04));
        assert_eq!((a.open_edges(), b.open_edges()), (0, 0));
        let whole = 4. / 3. * std::f32::consts::PI * 8000.;
        assert!(((a.volume() + b.volume()) / whole - 1.).abs() < 0.006);
        let on_plane = a.v.iter().filter(|p| plane.at(**p).abs() < 0.01).count();
        assert!(on_plane > 20, "{on_plane}");
        assert!(a.v.iter().all(|p| plane.at(*p) < 0.05));
    }
}
