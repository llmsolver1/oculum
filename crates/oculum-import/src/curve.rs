//! Bevelled Bezier curves: vessels, nerves and ducts.
use crate::{blend::*, geom::*, poly::Poly};

#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub at: V3,
    pub radius: f64,
}

/// A centre line with a radius per point.
#[derive(Clone, Debug)]
pub struct Line {
    pub points: Vec<Point>,
    pub cyclic: bool,
    pub mat: u16,
}

/// How finely to tessellate, in the units of the curve.
#[derive(Clone, Copy)]
pub struct Detail {
    /// Largest distance between the true surface and the mesh.
    pub error: f64,
    pub min_sides: usize,
    pub max_sides: usize,
}

struct Knot {
    left: V3,
    at: V3,
    right: V3,
    radius: f64,
}

fn knots(nurb: &Rec) -> Vec<Knot> {
    nurb.array("bezt")
        .iter()
        .map(|b| {
            let v = b.nums("vec");
            let p = |i: usize| [v[i], v[i + 1], v[i + 2]];
            Knot {
                left: p(0),
                at: p(3),
                right: p(6),
                radius: b.num("radius"),
            }
        })
        .collect()
}

fn bezier(a: &Knot, b: &Knot, t: f64) -> V3 {
    let s = 1.0 - t;
    let w = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
    let p = [a.at, a.right, b.left, b.at];
    std::array::from_fn(|k| (0..4).map(|i| w[i] * p[i][k]).sum())
}

/// Centre lines of a curve object in its own space. `resolution` is samples per segment.
pub fn lines(curve: &Rec, resolution: usize) -> Vec<Line> {
    sample(curve, resolution, curve.num("ext2"))
}

/// The same for a path that other objects follow: its radius is the factor for their width.
pub fn paths(curve: &Rec, resolution: usize) -> Vec<Line> {
    sample(curve, resolution, 1.0)
}

fn sample(curve: &Rec, resolution: usize, depth: f64) -> Vec<Line> {
    curve
        .list("nurb")
        .iter()
        .filter_map(|n| {
            let k = knots(n);
            if k.len() < 2 {
                return None;
            }
            let cyclic = n.int("flagu") & 1 == 1;
            let last = if cyclic { k.len() } else { k.len() - 1 };
            let mut points = vec![];
            for i in 0..last {
                let (a, b) = (&k[i], &k[(i + 1) % k.len()]);
                for s in 0..resolution {
                    let t = s as f64 / resolution as f64;
                    points.push(Point {
                        at: bezier(a, b, t),
                        radius: depth * (a.radius + (b.radius - a.radius) * t),
                    });
                }
            }
            if !cyclic {
                let e = k.last().unwrap();
                points.push(Point {
                    at: e.at,
                    radius: depth * e.radius,
                });
            }
            Some(Line {
                points,
                cyclic,
                mat: n.int("mat_nr") as u16,
            })
        })
        .collect()
}

impl Line {
    /// The pieces above a height.
    pub fn above(&self, y: f64) -> Vec<Line> {
        let mut out: Vec<Vec<Point>> = vec![vec![]];
        let mut points = self.points.clone();
        if self.cyclic {
            points.extend(self.points.first());
        }
        for (i, p) in points.iter().enumerate() {
            if let Some(b) = i.checked_sub(1).map(|k| &points[k])
                && (b.at[1] - y) * (p.at[1] - y) < 0.0
            {
                let t = (y - b.at[1]) / (p.at[1] - b.at[1]);
                let edge = Point {
                    at: lerp(b.at, p.at, t),
                    radius: b.radius + (p.radius - b.radius) * t,
                };
                out.last_mut().unwrap().push(edge);
                if p.at[1] > y {
                    out.push(vec![edge]);
                }
            }
            if p.at[1] >= y {
                out.last_mut().unwrap().push(*p);
            }
        }
        out.retain(|p| p.len() > 1);
        out.into_iter()
            .map(|points| Line {
                points,
                cyclic: false,
                mat: self.mat,
            })
            .collect()
    }

    pub fn transform(&mut self, m: &M4) {
        // Vessels use uniform scale, so the mean scale is the radius scale.
        let s = m.det().abs().cbrt();
        for p in &mut self.points {
            p.at = m.point(p.at);
            p.radius *= s;
        }
    }

    /// Pass a smooth curve through the points, with `n` samples per segment.
    pub fn smooth(self, n: usize) -> Self {
        let p = &self.points;
        let mut points = vec![];
        for i in 0..p.len() - 1 {
            let (b, c) = (p[i], p[i + 1]);
            let a = if i > 0 { p[i - 1].at } else { b.at };
            let d = p.get(i + 2).map_or(c.at, |q| q.at);
            // Catmull-Rom tangents as Bezier handles.
            let from = Knot {
                left: b.at,
                at: b.at,
                right: mad(b.at, sub(c.at, a), 1.0 / 6.0),
                radius: b.radius,
            };
            let to = Knot {
                left: mad(c.at, sub(d, b.at), -1.0 / 6.0),
                at: c.at,
                right: c.at,
                radius: c.radius,
            };
            points.extend((0..n).map(|s| {
                let t = s as f64 / n as f64;
                Point {
                    at: bezier(&from, &to, t),
                    radius: b.radius + (c.radius - b.radius) * t,
                }
            }));
        }
        points.push(p[p.len() - 1]);
        Self { points, ..self }
    }

    /// The part between two shares of the length, 0 to 1.
    pub fn span(&self, from: f64, to: f64) -> Self {
        let p = &self.points;
        let mut at = vec![0.0];
        for w in p.windows(2) {
            at.push(at.last().unwrap() + dist(w[0].at, w[1].at));
        }
        let total = at[at.len() - 1];
        let point = |d: f64| {
            let i = at.partition_point(|x| *x <= d).clamp(1, p.len() - 1);
            let t = ((d - at[i - 1]) / (at[i] - at[i - 1]).max(1e-300)).clamp(0.0, 1.0);
            Point {
                at: lerp(p[i - 1].at, p[i].at, t),
                radius: p[i - 1].radius + (p[i].radius - p[i - 1].radius) * t,
            }
        };
        let (a, b) = (from * total, to * total);
        let mut points = vec![point(a)];
        points.extend(
            p.iter()
                .zip(&at)
                .filter(|(_, d)| **d > a && **d < b)
                .map(|x| *x.0),
        );
        points.push(point(b));
        Self {
            points,
            cyclic: false,
            mat: self.mat,
        }
    }

    /// Drop samples that change neither the path nor the radius by more than `error`.
    pub fn simplify(&mut self, error: f64) {
        let p = &self.points;
        if p.len() < 3 {
            return;
        }
        let mut keep = vec![false; p.len()];
        keep[0] = true;
        *keep.last_mut().unwrap() = true;
        let mut stack = vec![(0, p.len() - 1)];
        if self.cyclic {
            let mid = p.len() / 2;
            keep[mid] = true;
            stack = vec![(0, mid), (mid, p.len() - 1)];
        }
        while let Some((a, b)) = stack.pop() {
            let axis = sub(p[b].at, p[a].at);
            let l2 = dot(axis, axis);
            let worst = (a + 1..b)
                .map(|i| {
                    let t = if l2 > 0.0 {
                        (dot(sub(p[i].at, p[a].at), axis) / l2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let off = dist(p[i].at, mad(p[a].at, axis, t));
                    let r = p[a].radius + (p[b].radius - p[a].radius) * t;
                    (off + (p[i].radius - r).abs(), i)
                })
                .max_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((e, i)) = worst
                && e > error
            {
                keep[i] = true;
                stack.extend([(a, i), (i, b)]);
            }
        }
        let mut it = keep.iter();
        self.points.retain(|_| *it.next().unwrap());
    }

    /// A closed tube with rounded ends.
    pub fn tube(&self, d: Detail) -> Poly {
        let mut pts: Vec<Point> = vec![];
        for p in &self.points {
            if pts.last().is_none_or(|q| dist(q.at, p.at) > 1e-9) {
                pts.push(*p);
            }
        }
        if self.cyclic && pts.len() > 2 && dist(pts[0].at, pts[pts.len() - 1].at) < 1e-9 {
            pts.pop();
        }
        let mut out = Poly::default();
        let n = pts.len();
        if n < 2 {
            return out;
        }
        let widest = pts.iter().map(|p| p.radius).fold(0.0, f64::max);
        if widest <= 0.0 {
            return out;
        }
        // Sagitta of a regular polygon with radius r: r * (1 - cos(pi / sides)).
        let c = (1.0 - d.error / widest).clamp(-1.0, 1.0).acos();
        let sides = if c > 0.0 {
            (std::f64::consts::PI / c).ceil() as usize
        } else {
            d.max_sides
        }
        .clamp(d.min_sides, d.max_sides);
        let step = |i: usize| -> V3 {
            let (a, b) = match (self.cyclic, i) {
                (true, i) => ((i + n - 1) % n, (i + 1) % n),
                (false, 0) => (0, 1),
                (false, i) if i == n - 1 => (n - 2, n - 1),
                (false, i) => (i - 1, i + 1),
            };
            // Bisect the two directions, so a bend keeps its width.
            let (u, v) = (
                unit(sub(pts[i].at, pts[a].at)),
                unit(sub(pts[b].at, pts[i].at)),
            );
            let t = unit(add(u, v));
            if dot(t, t) > 0.5 {
                t
            } else {
                unit(sub(pts[b].at, pts[a].at))
            }
        };
        let axes: Vec<V3> = (0..n).map(step).collect();
        let seed = {
            let a = axes[0].map(f64::abs);
            let k = (0..3).min_by(|&i, &j| a[i].total_cmp(&a[j])).unwrap();
            let mut e = [0.0; 3];
            e[k] = 1.0;
            unit(cross(axes[0], e))
        };
        // Carry the frame along without twist.
        let mut frame = vec![seed];
        for i in 1..n {
            let u = frame[i - 1];
            let next = unit(sub(u, mul(axes[i], dot(u, axes[i]))));
            frame.push(if dot(next, next) > 0.5 { next } else { u });
        }
        if self.cyclic {
            // Spread the closing twist over the loop.
            let end = unit(sub(frame[n - 1], mul(axes[0], dot(frame[n - 1], axes[0]))));
            let twist = dot(cross(end, frame[0]), axes[0]).atan2(dot(end, frame[0]));
            for i in 0..n {
                let a = twist * i as f64 / n as f64;
                let v = cross(axes[i], frame[i]);
                frame[i] = add(mul(frame[i], a.cos()), mul(v, a.sin()));
            }
        }
        // An open tube gets two rings per rounded end.
        let mut rings: Vec<(V3, usize, f64)> = vec![];
        let cap = |i: usize, sign: f64, k: f64| {
            let r = pts[i].radius;
            let a = k * std::f64::consts::FRAC_PI_2;
            (mad(pts[i].at, axes[i], sign * r * a.sin()), i, r * a.cos())
        };
        let round = sides >= 8;
        if !self.cyclic && round {
            rings.push(cap(0, -1.0, 0.5));
        }
        rings.extend((0..n).map(|i| (pts[i].at, i, pts[i].radius)));
        if !self.cyclic && round {
            rings.push(cap(n - 1, 1.0, 0.5));
        }
        for (centre, i, r) in &rings {
            let v = cross(axes[*i], frame[*i]);
            for s in 0..sides {
                let a = s as f64 / sides as f64 * std::f64::consts::TAU;
                let o = add(mul(frame[*i], a.cos()), mul(v, a.sin()));
                out.pos.push(mad(*centre, o, *r));
            }
        }
        let m = rings.len();
        let id = |ring: usize, s: usize| ((ring % m) * sides + s % sides) as u32;
        for ring in 0..if self.cyclic { m } else { m - 1 } {
            for s in 0..sides {
                out.faces.push(vec![
                    id(ring, s),
                    id(ring, s + 1),
                    id(ring + 1, s + 1),
                    id(ring + 1, s),
                ]);
            }
        }
        if !self.cyclic {
            for (ring, i, sign) in [(0, 0, -1.0), (m - 1, n - 1, 1.0)] {
                let tip = out.pos.len() as u32;
                out.pos.push(cap(i, sign, if round { 1.0 } else { 0.6 }).0);
                for s in 0..sides {
                    let (a, b) = (id(ring, s), id(ring, s + 1));
                    out.faces.push(if sign < 0.0 {
                        vec![tip, b, a]
                    } else {
                        vec![tip, a, b]
                    });
                }
            }
        }
        out.smooth = vec![true; out.faces.len()];
        out.mat = vec![self.mat; out.faces.len()];
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poly::edge_faces;

    const FINE: Detail = Detail {
        error: 0.001,
        min_sides: 6,
        max_sides: 64,
    };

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
    fn a_straight_tube_is_closed_outward_and_has_the_right_volume() {
        let line = Line {
            points: (0..5)
                .map(|i| Point {
                    at: [0.0, 0.0, i as f64 * 5.0],
                    radius: 1.0,
                })
                .collect(),
            cyclic: false,
            mat: 0,
        };
        let t = line.tube(FINE);
        assert!(edge_faces(&t.faces).values().all(|f| f.len() == 2));
        let want = std::f64::consts::PI * (20.0 + 4.0 / 3.0);
        assert!((volume(&t) / want - 1.0).abs() < 0.02, "{}", volume(&t));
        let mut s = line.clone();
        s.simplify(1e-6);
        assert_eq!(s.points.len(), 2);
    }

    #[test]
    fn a_ring_closes_without_a_seam() {
        let line = Line {
            points: (0..64)
                .map(|i| {
                    let a = i as f64 / 64.0 * std::f64::consts::TAU;
                    Point {
                        at: [10.0 * a.cos(), 10.0 * a.sin(), a.sin()],
                        radius: 1.0,
                    }
                })
                .collect(),
            cyclic: true,
            mat: 0,
        };
        let t = line.tube(FINE);
        assert!(edge_faces(&t.faces).values().all(|f| f.len() == 2));
        let want = 2.0 * std::f64::consts::PI.powi(2) * 10.0;
        assert!((volume(&t) / want - 1.0).abs() < 0.02, "{}", volume(&t));
    }
}
