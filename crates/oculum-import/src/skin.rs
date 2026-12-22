//! Dermatomes and cutaneous nerve territories on the body skin, from the seed lines in
//! `data/skin.tsv`. Schematic teaching maps: real territories overlap and vary.
use crate::{blend::Result, bvh::Bvh, geom::*, tri::Tri};
use rayon::prelude::*;
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

const SEEDS: &str = include_str!("../data/skin.tsv");
/// The maps lie just outside the skin.
const LIFT: f64 = 0.0006;

pub struct Maps {
    /// The outer skin of the left and the right half.
    halves: [Tri; 2],
    /// Distance from each label's seeds, by (half, label).
    far: HashMap<(usize, String), Vec<f64>>,
}

/// Order of f64 values that are never NaN.
#[derive(PartialEq, PartialOrd)]
struct Num(f64);
impl Eq for Num {}
#[allow(clippy::derive_ord_xor_partial_ord)]
impl Ord for Num {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0)
    }
}

/// Arrival at `c` of a straight front that passed `a` at `da` and `b` at `db`. Falls back to the
/// two edges when the front does not cross the triangle.
fn arrive(c: V3, a: V3, b: V3, da: f64, db: f64) -> f64 {
    let edge = (da + dist(a, c)).min(db + dist(b, c));
    // Place the source in the plane of the triangle, on the far side of ab from c.
    let l = dist(a, b);
    let x = (da * da - db * db + l * l) / (2.0 * l);
    let h2 = da * da - x * x;
    if l < 1e-12 || h2 < 0.0 {
        return edge;
    }
    let u = unit(sub(b, a));
    let ac = sub(c, a);
    let cx = dot(ac, u);
    let cy = (dot(ac, ac) - cx * cx).max(0.0).sqrt();
    let h = h2.sqrt();
    // The straight line must cross the edge between a and b.
    let cross = x + (cx - x) * h / (h + cy).max(1e-300);
    if (0.0..=l).contains(&cross) {
        (cx - x).hypot(cy + h)
    } else {
        edge
    }
}

/// Distance along the surface from the seed points to every vertex.
fn spread(t: &Tri, fan: &[Vec<u32>], tree: &Bvh, seeds: &[V3]) -> Vec<f64> {
    let mut d = vec![f64::INFINITY; t.pos.len()];
    let mut heap = BinaryHeap::new();
    for s in seeds {
        if let Some(h) = tree.closest(*s, 0.1) {
            for v in t.tris[h.triangle as usize] {
                let near = dist(t.pos[v as usize], h.point);
                if near < d[v as usize] {
                    d[v as usize] = near;
                    heap.push(Reverse((Num(near), v)));
                }
            }
        }
    }
    let mut done = vec![false; d.len()];
    while let Some(Reverse((Num(x), v))) = heap.pop() {
        if x > d[v as usize] || std::mem::replace(&mut done[v as usize], true) {
            continue;
        }
        for f in &fan[v as usize] {
            let tri = t.tris[*f as usize];
            for k in 0..3 {
                let (c, a, b) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
                if done[c as usize] || (a != v && b != v) {
                    continue;
                }
                let p = |i: u32| t.pos[i as usize];
                let (da, db) = (d[a as usize], d[b as usize]);
                let new = if da.is_finite() && db.is_finite() {
                    arrive(p(c), p(a), p(b), da, db)
                } else {
                    x + dist(p(c), p(v))
                };
                if new < d[c as usize] {
                    d[c as usize] = new;
                    heap.push(Reverse((Num(new), c)));
                }
            }
        }
    }
    d
}

/// Even out the distances over about a centimetre. All areas get the same treatment, so they
/// still fit together.
fn smooth(t: &Tri, fan: &[Vec<u32>], d: &mut Vec<f64>) {
    for _ in 0..12 {
        let next = (0..d.len())
            .map(|v| {
                let (mut s, mut n) = (0.0, 0.0);
                for w in fan[v].iter().flat_map(|f| t.tris[*f as usize]) {
                    s += d[w as usize];
                    n += 1.0;
                }
                if n > 0.0 { s / n } else { d[v] }
            })
            .collect();
        *d = next;
    }
}

/// The outside of the skin. The source is a shell whose inner surface joins the outer one at the
/// mouth and the eyelids, so only a line of sight tells them apart.
fn outside(skin: &Tri) -> Tri {
    let tree = Bvh::new(&skin.pos, &skin.tris);
    let rays = crate::heart::hemisphere(40);
    let sees: Vec<bool> = skin
        .tris
        .par_iter()
        .map(|t| {
            let [a, b, c] = skin.corners(*t);
            let n = unit(cross(sub(b, a), sub(c, a)));
            let from = mad(mean([a, b, c]), n, 1e-5);
            rays.iter()
                .any(|d| tree.ray(from, crate::heart::around(n, *d), 3.0).is_none())
        })
        .collect();
    let pick = |want: bool| -> Vec<u32> {
        (0..sees.len() as u32)
            .filter(|i| sees[*i as usize] == want)
            .collect()
    };
    let mut keep = pick(true);
    // Folds such as the armpit see nothing but skin. They are small, the inner surface is not.
    let hidden = pick(false);
    let part = skin.subset(&hidden);
    for piece in part.pieces() {
        if part.subset(&piece).area() < 0.02 {
            keep.extend(piece.iter().map(|i| hidden[*i as usize]));
        }
    }
    keep.sort_unstable();
    let whole = skin.subset(&keep);
    let largest = whole
        .pieces()
        .into_iter()
        .max_by_key(Vec::len)
        .unwrap_or_default();
    whole.subset(&largest)
}

/// Keep x > 0 (or x < 0). The cut stays open.
fn half(t: &Tri, sign: f64) -> Tri {
    let side: Vec<f64> = t.pos.iter().map(|p| p[0] * sign).collect();
    crate::recipe::clip(t, &side)
}

fn seeds(line: &str, sign: f64, skin: &Bvh, bound: &Bounds) -> Result<Vec<V3>> {
    let mut out = vec![];
    for chain in line.split(';') {
        let w: Vec<&str> = chain.split_whitespace().collect();
        if w.first() == Some(&"ring") {
            let v: Vec<f64> = w[1..]
                .iter()
                .map(|x| x.parse())
                .collect::<std::result::Result<_, _>>()?;
            let [front, side, back, from, to] = v[..] else {
                return Err(format!("bad ring: {chain}").into());
            };
            let steps = 36;
            for i in 0..=steps {
                let a = from + (to - from) * f64::from(i) / f64::from(steps);
                // Heights run smoothly from front over side to back.
                let ease = |t: f64| (1.0 - (t * std::f64::consts::PI).cos()) / 2.0;
                let y = if a < 90.0 {
                    front + (side - front) * ease(a / 90.0)
                } else {
                    side + (back - side) * ease((a - 90.0) / 90.0)
                };
                let a = a.to_radians();
                let d = [a.sin().max(0.02) * sign, 0.0, a.cos()];
                let o = [0.0, y / 1000.0, -0.01];
                // The trunk wall is the first surface seen from the middle.
                if let Some(t) = skin.ray(o, unit(d), bound.hi[2] - bound.lo[2] + 0.2) {
                    let p = mad(o, unit(d), t);
                    // At the armpit the arm is part of the trunk's outline.
                    if p[0].abs() < 0.165 {
                        out.push(p);
                    }
                }
            }
            continue;
        }
        let points: Vec<V3> = chain
            .split('>')
            .map(|p| {
                let v: Vec<f64> = p
                    .split(',')
                    .map(|x| x.trim().parse())
                    .collect::<std::result::Result<_, _>>()?;
                let [x, y, z] = v[..] else {
                    return Err(format!("bad point: {p}").into());
                };
                Ok(mul([x * sign, y, z], 0.001))
            })
            .collect::<Result<_>>()?;
        out.push(points[0]);
        for w in points.windows(2) {
            let n = (dist(w[0], w[1]) / 0.004).ceil().max(1.0) as usize;
            out.extend((1..=n).map(|i| lerp(w[0], w[1], i as f64 / n as f64)));
        }
    }
    Ok(out)
}

impl Maps {
    pub fn new(skin: &Tri) -> Result<Self> {
        let outer = outside(skin);
        let halves = [half(&outer, 1.0), half(&outer, -1.0)];
        let mut far = HashMap::new();
        for (h, t) in halves.iter().enumerate() {
            let tree = Bvh::new(&t.pos, &t.tris);
            let bound = Bounds::of(&t.pos);
            let mut fan = vec![vec![]; t.pos.len()];
            for (i, tri) in t.tris.iter().enumerate() {
                tri.iter().for_each(|v| fan[*v as usize].push(i as u32));
            }
            let sign = if h == 0 { 1.0 } else { -1.0 };
            for line in SEEDS.lines().filter(|l| !l.starts_with('#')) {
                let (name, chains) = line.split_once('\t').ok_or("bad seed line")?;
                let s = seeds(chains, sign, &tree, &bound)?;
                let mut d = spread(t, &fan, &tree, &s);
                smooth(t, &fan, &mut d);
                far.insert((h, name.to_string()), d);
            }
        }
        Ok(Self { halves, far })
    }

    /// One area by its catalogue name, such as `Left dermatome C6`.
    pub fn area(&self, name: &str) -> Result<Tri> {
        let (side, rest) = name.split_once(' ').ok_or("no side")?;
        let h = usize::from(side == "Right");
        let label = rest.replace("cutaneous territory of", "territory");
        let map = label.split(' ').next().unwrap_or_default();
        let own = self
            .far
            .get(&(h, label.clone()))
            .ok_or_else(|| format!("no seeds for {label}"))?;
        let others: Vec<&Vec<f64>> = self
            .far
            .iter()
            .filter(|((s, l), _)| *s == h && *l != label && l.starts_with(map))
            .map(|(_, d)| d)
            .collect();
        let skin = &self.halves[h];
        let mut t = Tri::default();
        for tri in &skin.tris {
            // Weights of the kept polygon's corners. Clipping against every rival in turn is
            // exact, also where three areas meet.
            let mut ring = vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            let mine = tri.map(|v| own[v as usize]);
            if mine.iter().any(|d| d.is_infinite()) {
                continue;
            }
            for o in &others {
                let gain = [0, 1, 2].map(|k| (o[tri[k] as usize] - mine[k]).min(1.0));
                if gain.iter().all(|g| *g > 0.0) {
                    continue;
                }
                let old = std::mem::take(&mut ring);
                for (i, a) in old.iter().enumerate() {
                    let b = &old[(i + 1) % old.len()];
                    let (ga, gb) = (dot(*a, gain), dot(*b, gain));
                    if ga >= 0.0 {
                        ring.push(*a);
                    }
                    if (ga > 0.0 && gb < 0.0) || (ga < 0.0 && gb > 0.0) {
                        ring.push(lerp(*a, *b, ga / (ga - gb)));
                    }
                }
                if ring.len() < 3 {
                    break;
                }
            }
            if ring.len() < 3 {
                continue;
            }
            let base = t.pos.len() as u32;
            let c = skin.corners(*tri);
            t.pos.extend(
                ring.iter()
                    .map(|w| (0..3).fold([0.0; 3], |s, k| mad(s, c[k], w[k]))),
            );
            for k in 2..ring.len() as u32 {
                t.tris.push([base, base + k - 1, base + k]);
                t.tag.push(0);
            }
        }
        t.clean();
        let mut normal = vec![[0.0; 3]; t.pos.len()];
        for tri in &t.tris {
            let [a, b, c] = t.corners(*tri);
            let n = cross(sub(b, a), sub(c, a));
            tri.iter()
                .for_each(|v| normal[*v as usize] = add(normal[*v as usize], n));
        }
        for (p, n) in t.pos.iter_mut().zip(normal) {
            *p = mad(*p, unit(n), LIFT);
        }
        Ok(t)
    }

    /// Every area of one map, in seed order.
    pub fn all(&self, map: &str) -> Result<Vec<(String, Tri)>> {
        let mut out = vec![];
        for line in SEEDS.lines().filter(|l| l.starts_with(map)) {
            let label = line.split('\t').next().unwrap_or_default();
            for side in ["Left", "Right"] {
                out.push((
                    format!("{side} {label}"),
                    self.area(&format!("{side} {label}"))?,
                ));
            }
        }
        Ok(out)
    }

    /// Share of the skin each map covers, for the checks.
    #[cfg(test)]
    fn size(&self) -> f64 {
        self.halves.iter().map(Tri::area).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_front_crosses_a_triangle_in_a_straight_line() {
        // Source at (0.3, -1): the way to the apex crosses the base.
        let (a, b, c) = ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, 0.8, 0.0]);
        let s = [0.3, -1.0, 0.0];
        let got = arrive(c, a, b, dist(s, a), dist(s, b));
        assert!((got - dist(s, c)).abs() < 1e-12);
        // A source beside the triangle travels along an edge.
        let s = [-3.0, -0.1, 0.0];
        let got = arrive(c, a, b, dist(s, a), dist(s, b));
        assert!((got - (dist(s, a) + dist(a, c))).abs() < 1e-12);
    }

    #[test]
    fn seed_lines_parse_and_cover_both_maps() {
        let names: Vec<&str> = SEEDS
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(|l| l.split('\t').next().unwrap())
            .collect();
        assert_eq!(
            names.iter().filter(|n| n.starts_with("dermatome ")).count(),
            31
        );
        assert_eq!(
            names.iter().filter(|n| n.starts_with("territory ")).count(),
            36
        );
        // A plain cylinder stands in for the body.
        let mut t = Tri::default();
        for y in 0..60u32 {
            for k in 0..48u32 {
                let a = f64::from(k) / 48.0 * std::f64::consts::TAU;
                t.pos
                    .push([0.15 * a.sin(), f64::from(y) * 0.03, 0.12 * a.cos()]);
                if y < 59 {
                    let (p, q) = (y * 48 + k, y * 48 + (k + 1) % 48);
                    t.tris.extend([[p, q, q + 48], [p, q + 48, p + 48]]);
                    t.tag.extend([0; 2]);
                }
            }
        }
        let maps = Maps::new(&t).unwrap();
        for (name, area) in maps.all("dermatome").unwrap() {
            let trunk = name.contains(" T") && !name.ends_with(" T1");
            assert!(!trunk || area.area() > 0.001, "{name} is empty");
        }
        let sum: f64 = ["Left", "Right"]
            .iter()
            .flat_map(|s| names.iter().map(move |n| (s, n)))
            .filter(|(_, n)| n.starts_with("dermatome"))
            .map(|(s, n)| maps.area(&format!("{s} {n}")).map_or(0.0, |t| t.area()))
            .sum();
        // The areas fill the skin without gaps or overlap. Lifted off, they are a little larger.
        let grown = 1.0 + LIFT / 0.135;
        assert!(
            (sum / maps.size() - grown).abs() < 0.001,
            "{}",
            sum / maps.size()
        );
    }
}
