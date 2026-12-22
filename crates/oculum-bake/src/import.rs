//! Reads OBJ surfaces and turns closed ones into distance fields; aligns one shape to another.
use crate::field::{Bounds, Field};
use crate::surface::Mesh;
use oculum_scene::math::{Quat, Rigid, V3, v3};
use rayon::prelude::*;
use std::{fs, path::Path};

pub fn obj(path: impl AsRef<Path>) -> Mesh {
    let path = path.as_ref();
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut m = Mesh::default();
    for line in text.lines() {
        let mut t = line.split_ascii_whitespace();
        match t.next() {
            Some("v") => {
                let mut n = || t.next().and_then(|v| v.parse().ok()).unwrap_or(0.);
                m.v.push(v3(n(), n(), n()));
            }
            Some("f") => {
                let i: Vec<u32> = t.filter_map(|v| v.split('/').next()?.parse::<u32>().ok()).map(|i| i - 1).collect();
                for k in 1..i.len().saturating_sub(1) {
                    m.f.push([i[0], i[k], i[k + 1]]);
                }
            }
            _ => {}
        }
    }
    assert!(m.f.iter().flatten().all(|&i| (i as usize) < m.v.len()), "{}: bad index", path.display());
    m
}

/// Only the faces drawn with a material whose name contains `name`; `None` if there are none.
pub fn obj_material(path: impl AsRef<Path>, name: &str) -> Option<Mesh> {
    let text = fs::read_to_string(path.as_ref()).ok()?;
    let mut m = obj(path);
    let mut on = false;
    let mut keep = vec![];
    for line in text.lines() {
        if let Some(used) = line.strip_prefix("usemtl ") {
            on = used.contains(name);
        } else if let Some(face) = line.strip_prefix("f ") {
            keep.extend(std::iter::repeat_n(on, face.split_ascii_whitespace().count().saturating_sub(2)));
        }
    }
    let mut k = keep.into_iter();
    m.f.retain(|_| k.next() == Some(true));
    (!m.f.is_empty()).then_some(m)
}

fn to_triangle(p: V3, [a, b, c]: [V3; 3]) -> f32 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return ap.len();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return bp.len();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return (ap - ab * (d1 / (d1 - d3))).len();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return cp.len();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return (ap - ac * (d2 / (d2 - d6))).len();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        return (bp - (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)))).len();
    }
    let n = ab.cross(ac).unit();
    ap.dot(n).abs()
}

/// Signed distance of a closed surface, sampled every `h` mm. Exact near the surface.
pub fn field(m: &Mesh, region: Option<Bounds>, h: f32) -> Field {
    sampled(m, region, h, true).redistance()
}
/// Like [`field`], for a surface that is a thin hollow shell: all it encloses counts as inside.
/// `air` is a point outside.
pub fn filled(m: &Mesh, region: Option<Bounds>, h: f32, air: V3) -> Field {
    // Without signs, because a wall thinner than a grid cell would lose them.
    sampled(m, region, h, false).filled(air)
}
/// A sheet without thickness becomes a solid of thickness `t`.
pub fn sheet(m: &Mesh, h: f32, t: f32) -> Field {
    sampled(m, None, h, false).map(|_, d| d.min(2.4 * h) - 0.5 * t).redistance()
}
/// Distance to a surface, whether closed or not; far away it only says "far".
pub fn near(m: &Mesh, h: f32) -> Field {
    sampled(m, None, h, false).map(|_, d| d.min(4. * h))
}
/// Distances near the surface, and more than 2.5 cells everywhere else.
fn sampled(m: &Mesh, region: Option<Bounds>, h: f32, signed: bool) -> Field {
    let mut b = m.v.iter().fold(Bounds::new(m.v[0], m.v[0]), |b, &p| b.union(Bounds::new(p, p))).grow(4. * h);
    if let Some(r) = region {
        b = b.clip(r);
    }
    let mut f = Field::from_fn(b, h, |_| f32::MAX);
    let n = f.n;
    let origin = f.origin;
    let tri = |t: &[u32; 3]| t.map(|i| m.v[i as usize]);
    let reach = 2.5 * h;
    // Distances in a band, slab by slab.
    f.d.par_chunks_mut(n[0] * n[1]).enumerate().for_each(|(k, slab)| {
        let z = origin.z + k as f32 * h;
        for t in &m.f {
            let t = tri(t);
            let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            if z < lo.z - reach || z > hi.z + reach {
                continue;
            }
            let cell = |v: f32, o: f32, top: usize| (((v - o) / h).max(0.) as usize).min(top);
            for j in cell(lo.y - reach, origin.y, n[1])..=cell(hi.y + reach, origin.y, n[1] - 1) {
                for i in cell(lo.x - reach, origin.x, n[0])..=cell(hi.x + reach, origin.x, n[0] - 1) {
                    if i < n[0] && j < n[1] {
                        let p = v3(origin.x + i as f32 * h, origin.y + j as f32 * h, z);
                        let v = &mut slab[j * n[0] + i];
                        *v = v.min(to_triangle(p, t));
                    }
                }
            }
        }
        if !signed {
            return;
        }
        // Inside or outside by counting crossings along X. A tiny offset avoids hitting edges.
        let (oy, oz) = (h * 0.00137, h * 0.00213);
        let mut hits: Vec<Vec<f32>> = vec![vec![]; n[1]];
        for t in &m.f {
            let [a, b, c] = tri(t);
            let zz = z + oz;
            if (a.z > zz) == (b.z > zz) && (b.z > zz) == (c.z > zz) {
                continue;
            }
            let (lo, hi) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
            let area = (b.y - a.y) * (c.z - a.z) - (b.z - a.z) * (c.y - a.y);
            if area == 0. {
                continue;
            }
            let from = (((lo - origin.y) / h).floor().max(0.)) as usize;
            for (j, row) in hits.iter_mut().enumerate().skip(from) {
                let y = origin.y + j as f32 * h + oy;
                if y > hi {
                    break;
                }
                let u = ((b.y - y) * (c.z - zz) - (b.z - zz) * (c.y - y)) / area;
                let v = ((c.y - y) * (a.z - zz) - (c.z - zz) * (a.y - y)) / area;
                let w = 1. - u - v;
                if u >= 0. && v >= 0. && w >= 0. {
                    row.push(a.x * u + b.x * v + c.x * w);
                }
            }
        }
        for (j, row) in hits.iter_mut().enumerate() {
            row.sort_by(f32::total_cmp);
            for i in 0..n[0] {
                let x = origin.x + i as f32 * h;
                if row.iter().filter(|&&q| q < x).count() % 2 == 1 {
                    let v = &mut slab[j * n[0] + i];
                    *v = -*v;
                }
            }
        }
    });
    f
}

/// Rotation, scale and shift that carry one shape onto another.
#[derive(Clone, Copy, Debug)]
pub struct Similar {
    pub r: Rigid,
    pub scale: f32,
}
impl Similar {
    pub fn apply(self, p: V3) -> V3 {
        self.r.apply(p * self.scale)
    }
    pub fn undo(self, p: V3) -> V3 {
        self.r.inverse().apply(p) * (1. / self.scale)
    }
}
/// Finds the similarity that puts `target` (a field in its own frame) onto `points`: after it,
/// `target.at(undo(p))` is close to 0. Several starts about Y avoid local minima. Returns the
/// transform and the median distance in mm.
pub fn align(points: &[V3], target: &Field, start: Similar, starts: &[f32]) -> (Similar, f32) {
    let cost = |s: Similar, limit: f32| -> f32 {
        let each: Vec<f32> = points.par_iter().map(|&p| {
            let d = target.at(s.undo(p)) * s.scale;
            // Robust: far points count, but do not dominate.
            let q = (d / limit).powi(2);
            q / (1. + q)
        }).collect();
        // Added up in a fixed order, so that every run finds the same fit.
        each.iter().sum::<f32>() / points.len() as f32
    };
    let centre = points.iter().fold(V3::ZERO, |s, &p| s + p) * (1. / points.len() as f32);
    let nudge = |s: Similar, k: usize, d: f32| -> Similar {
        match k {
            0..=2 => {
                let a = [V3::X, V3::Y, V3::Z][k];
                Similar { r: Rigid::about(centre, Quat::axis_deg(a, d), V3::ZERO).then_inner(s.r), ..s }
            }
            3..=5 => Similar { r: Rigid { p: s.r.p + [V3::X, V3::Y, V3::Z][k - 3] * d, ..s.r }, ..s },
            _ => {
                // Scale about the centre of the points.
                let f = (d * 0.01).exp();
                let p = centre + (s.r.p - centre) * f;
                Similar { r: Rigid { p, ..s.r }, scale: s.scale * f }
            }
        }
    };
    let mut best = (start, f32::MAX);
    for &yaw in starts {
        let mut s = nudge(start, 1, yaw);
        for limit in [12., 5., 2.5] {
            let mut step = [6., 6., 6., 4., 4., 4., 4.];
            let mut c = cost(s, limit);
            for _ in 0..60 {
                let mut any = false;
                for k in 0..7 {
                    for d in [step[k], -step[k]] {
                        let t = nudge(s, k, d);
                        let ct = cost(t, limit);
                        if ct < c {
                            (s, c, any) = (t, ct, true);
                            step[k] *= 1.3;
                            break;
                        }
                    }
                }
                if !any {
                    step = step.map(|v| v * 0.5);
                    if step[0] < 0.02 {
                        break;
                    }
                }
            }
        }
        let c = cost(s, 2.5);
        if c < best.1 {
            best = (s, c);
        }
    }
    let mut d: Vec<f32> = points.iter().map(|&p| (target.at(best.0.undo(p)) * best.0.scale).abs()).collect();
    d.sort_by(f32::total_cmp);
    (best.0, d[d.len() / 2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::Solid;
    fn shape() -> Solid {
        Solid::block(v3(14., 22., 9.), 3.).join(Solid::ball(v3(10., 14., 8.), 9.), 4.)
    }
    #[test]
    fn a_mesh_becomes_the_field_it_came_from() {
        let s = shape();
        let f = field(&s.mesh(0.8, 0.03), None, 1.);
        for i in 0..400 {
            let a = i as f32;
            let p = v3((a * 1.7).sin() * 18., (a * 0.9).cos() * 26., (a * 2.3).sin() * 14.);
            if s.at(p).abs() < 3. {
                assert!((f.at(p) - s.at(p)).abs() < 0.6, "{p:?} {} {}", f.at(p), s.at(p));
            }
        }
    }
    #[test]
    fn alignment_recovers_a_known_move() {
        let s = shape();
        let f = field(&s.mesh(0.8, 0.03), None, 1.);
        let truth = Similar { r: Rigid::about(V3::ZERO, Quat::axis_deg(v3(0.2, 1., 0.1), 24.), v3(6., -4., 3.)), scale: 1.07 };
        let pts: Vec<V3> = s.mesh(1.5, 0.05).v.iter().map(|&p| truth.apply(p)).collect();
        let (found, median) = align(&pts, &f, Similar { r: Rigid::ID, scale: 1. }, &[-25., 0., 25.]);
        assert!(median < 0.25, "{median}");
        assert!((found.scale - 1.07).abs() < 0.01, "{}", found.scale);
        assert!((found.apply(v3(10., 14., 8.)) - truth.apply(v3(10., 14., 8.))).len() < 0.6);
    }
}
