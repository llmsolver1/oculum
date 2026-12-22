//! HuBMAP Human Reference Atlas, Visible Human Female: a plain binary glTF file.
use crate::{
    blend::{Error, Result},
    bvh::Bvh,
    geom::*,
    tri::Tri,
};
use serde_json::Value;
use std::path::Path;

pub struct Atlas {
    doc: Value,
    data: Vec<u8>,
    /// World matrix per node.
    world: Vec<M4>,
    /// Places the model on our skeleton.
    pub place: M4,
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect()
}

fn local(node: &Value) -> M4 {
    let m = floats(&node["matrix"]);
    if m.len() == 16 {
        return M4::from(&m);
    }
    let (t, q, s) = (
        floats(&node["translation"]),
        floats(&node["rotation"]),
        floats(&node["scale"]),
    );
    let at = |v: &[f64], i: usize, or: f64| v.get(i).copied().unwrap_or(or);
    let q = [
        at(&q, 0, 0.0),
        at(&q, 1, 0.0),
        at(&q, 2, 0.0),
        at(&q, 3, 1.0),
    ];
    let mut m = turn(q);
    for c in 0..3 {
        for r in 0..3 {
            m.0[c][r] *= at(&s, c, 1.0);
        }
        m.0[3][c] = at(&t, c, 0.0);
    }
    m
}

/// Rotation of a unit quaternion (x, y, z, w).
fn turn([x, y, z, w]: [f64; 4]) -> M4 {
    M4([
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
            0.0,
        ],
        [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
            0.0,
        ],
        [
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
            0.0,
        ],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

impl Atlas {
    pub fn open(path: &Path) -> Result<Self> {
        let raw = std::fs::read(path)?;
        let word = |at: usize| -> Result<usize> {
            let b = raw.get(at..at + 4).ok_or("truncated file")?;
            Ok(u32::from_le_bytes(b.try_into()?) as usize)
        };
        if raw.get(..4) != Some(b"glTF") || word(4)? != 2 {
            return Err("expected binary glTF 2".into());
        }
        let n = word(12)?;
        let doc: Value = serde_json::from_slice(raw.get(20..20 + n).ok_or("truncated file")?)?;
        let start = 28 + n;
        let data = raw
            .get(start..start + word(20 + n)?)
            .ok_or("truncated file")?
            .to_vec();
        let nodes = doc["nodes"].as_array().ok_or("no nodes")?.len();
        let mut a = Self {
            doc,
            data,
            world: vec![M4::ID; nodes],
            place: M4::ID,
        };
        let scene = a.doc["scene"].as_u64().unwrap_or(0) as usize;
        let mut stack: Vec<(usize, M4)> = floats(&a.doc["scenes"][scene]["nodes"])
            .into_iter()
            .map(|i| (i as usize, M4::ID))
            .collect();
        while let Some((i, parent)) = stack.pop() {
            let m = parent.times(&local(&a.doc["nodes"][i]));
            a.world[i] = m;
            for c in floats(&a.doc["nodes"][i]["children"]) {
                stack.push((c as usize, m));
            }
        }
        Ok(a)
    }

    /// Bytes of an accessor's elements, one slice each.
    fn accessor(&self, i: &Value, size: usize) -> Result<Vec<&[u8]>> {
        let a = &self.doc["accessors"][i.as_u64().ok_or("no accessor")? as usize];
        let view = &self.doc["bufferViews"][a["bufferView"].as_u64().ok_or("sparse")? as usize];
        let num = |v: &Value| v.as_u64().unwrap_or(0) as usize;
        let start = num(&view["byteOffset"]) + num(&a["byteOffset"]);
        let step = num(&view["byteStride"]).max(size);
        (0..num(&a["count"]))
            .map(|k| {
                let at = start + k * step;
                self.data
                    .get(at..at + size)
                    .ok_or("truncated buffer".into())
            })
            .collect()
    }

    /// The meshes of a node and everything below it.
    pub fn mesh(&self, name: &str) -> Result<Tri> {
        let nodes = self.doc["nodes"].as_array().ok_or("no nodes")?;
        let first = nodes
            .iter()
            .position(|n| n["name"] == name)
            .ok_or_else(|| Error::from(format!("no node {name}")))?;
        let mut out = Tri::default();
        let mut stack = vec![first];
        while let Some(i) = stack.pop() {
            stack.extend(floats(&nodes[i]["children"]).iter().map(|c| *c as usize));
            let Some(m) = nodes[i]["mesh"].as_u64() else {
                continue;
            };
            let to = self.place.times(&self.world[i]);
            let primitives = &self.doc["meshes"][m as usize]["primitives"];
            for p in primitives.as_array().into_iter().flatten() {
                let base = out.pos.len() as u32;
                for v in self.accessor(&p["attributes"]["POSITION"], 12)? {
                    let f = |k: usize| {
                        f64::from(f32::from_le_bytes([v[k], v[k + 1], v[k + 2], v[k + 3]]))
                    };
                    out.pos.push(to.point([f(0), f(4), f(8)]));
                }
                let kind = &self.doc["accessors"][p["indices"].as_u64().unwrap_or(0) as usize]["componentType"];
                let size = if *kind == 5125 { 4 } else { 2 };
                let ids: Vec<u32> = self
                    .accessor(&p["indices"], size)?
                    .iter()
                    .map(|b| b.iter().rev().fold(0u32, |n, x| n << 8 | u32::from(*x)))
                    .collect();
                for t in ids.as_chunks::<3>().0 {
                    let mut t = t.map(|v| v + base);
                    if to.det() < 0.0 {
                        t.swap(1, 2);
                    }
                    out.tris.push(t);
                    out.tag.push(0);
                }
            }
        }
        if out.tris.is_empty() {
            return Err(format!("{name} has no mesh").into());
        }
        out.clean();
        Ok(out)
    }
}

/// Best rotation, shift and, if asked, size from paired points (Horn 1987).
fn fit(from: &[V3], to: &[V3], resize: bool) -> M4 {
    let (a, b) = (mean(from.iter().copied()), mean(to.iter().copied()));
    let spread = |p: &[V3], c: V3| p.iter().map(|p| dist(*p, c).powi(2)).sum::<f64>();
    let size = if resize {
        (spread(to, b) / spread(from, a)).sqrt()
    } else {
        1.0
    };
    let mut s = [[0.0; 3]; 3];
    for (p, q) in from.iter().zip(to) {
        let (p, q) = (sub(*p, a), sub(*q, b));
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += p[i] * q[j];
            }
        }
    }
    let trace = s[0][0] + s[1][1] + s[2][2];
    // Order (w, x, y, z).
    let n = [
        [
            trace,
            s[1][2] - s[2][1],
            s[2][0] - s[0][2],
            s[0][1] - s[1][0],
        ],
        [
            s[1][2] - s[2][1],
            2.0 * s[0][0] - trace,
            s[0][1] + s[1][0],
            s[2][0] + s[0][2],
        ],
        [
            s[2][0] - s[0][2],
            s[0][1] + s[1][0],
            2.0 * s[1][1] - trace,
            s[1][2] + s[2][1],
        ],
        [
            s[0][1] - s[1][0],
            s[2][0] + s[0][2],
            s[1][2] + s[2][1],
            2.0 * s[2][2] - trace,
        ],
    ];
    // Largest eigenvector by shifted power iteration.
    let shift: f64 = n.iter().flatten().map(|x| x.abs()).sum();
    let mut q = [1.0, 0.01, 0.02, 0.03];
    for _ in 0..2000 {
        let r: [f64; 4] =
            std::array::from_fn(|i| (0..4).map(|j| n[i][j] * q[j]).sum::<f64>() + shift * q[i]);
        let l = r.iter().map(|x| x * x).sum::<f64>().sqrt();
        q = r.map(|x| x / l);
    }
    let mut m = turn([q[1], q[2], q[3], q[0]]);
    m.0[..3].iter_mut().flatten().for_each(|x| *x *= size);
    let at = sub(b, m.dir(a));
    m.0[3] = [at[0], at[1], at[2], 1.0];
    m
}

/// Register one bone set on another: closest points in both directions, refitted until stable.
/// The worst fifth is left out each time, because a female and a male pelvis differ in shape.
/// `resize` is for two models of one body. Two bodies keep their true sizes.
pub fn register(from: &Tri, to: &Tri, resize: bool) -> (M4, f64) {
    let (a, b) = (Bounds::of(&from.pos), Bounds::of(&to.pos));
    let mut m = M4::ID;
    for i in 0..3 {
        m.0[3][i] = b.centre()[i] - a.centre()[i];
    }
    let tree = |t: &Tri| Bvh::new(&t.pos, &t.tris);
    let (here, there) = (tree(from), tree(to));
    let sample = |t: &Tri| -> Vec<V3> {
        let step = (t.pos.len() / 3000).max(1);
        t.pos.iter().step_by(step).copied().collect()
    };
    let (own, other) = (sample(from), sample(to));
    let mut rms = 0.0;
    for _ in 0..60 {
        let back = m.inverse();
        let mut pairs: Vec<(f64, V3, V3)> = own
            .iter()
            .filter_map(|p| {
                let h = there.closest(m.point(*p), 0.1)?;
                Some((h.distance, *p, h.point))
            })
            .chain(other.iter().filter_map(|q| {
                let h = here.closest(back.point(*q), 0.1)?;
                Some((h.distance, h.point, *q))
            }))
            .collect();
        pairs.sort_by(|x, y| x.0.total_cmp(&y.0));
        pairs.truncate(pairs.len() * 4 / 5);
        rms = (pairs.iter().map(|p| p.0 * p.0).sum::<f64>() / pairs.len().max(1) as f64).sqrt();
        let (f, t): (Vec<V3>, Vec<V3>) = pairs.iter().map(|p| (p.1, p.2)).unzip();
        m = fit(&f, &t, resize);
    }
    (m, rms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_finds_the_place() {
        // A dented ball, so that no rotation maps it onto itself.
        let mut t = Tri::default();
        for i in 0..24u32 {
            for j in 0..12u32 {
                let (a, b) = (
                    f64::from(i) * 0.2618,
                    f64::from(j) * 0.2856 - std::f64::consts::FRAC_PI_2,
                );
                let r = 0.1 * (1.0 + 0.25 * (2.0 * a).sin() * b.cos() + 0.2 * b.sin());
                t.pos.push([
                    r * b.cos() * a.cos(),
                    r * b.sin(),
                    1.3 * r * b.cos() * a.sin(),
                ]);
                if j < 11 {
                    let (p, q) = (i * 12 + j, (i + 1) % 24 * 12 + j);
                    t.tris.extend([[p, p + 1, q + 1], [p, q + 1, q]]);
                    t.tag.extend([0; 2]);
                }
            }
        }
        t.clean();
        let mut target = t.clone();
        for p in &mut target.pos {
            *p = add(*p, [0.4, 0.9, -0.05]);
        }
        let (m, rms) = register(&t, &target, false);
        assert!((m.det() - 1.0).abs() < 1e-9);
        assert!(dist(m.point([0.0; 3]), [0.4, 0.9, -0.05]) < 0.0005);
        assert!(rms < 0.0005, "{rms}");
        // The same body, five percent larger.
        for (p, q) in target.pos.iter_mut().zip(&t.pos) {
            *p = add(mul(*q, 1.05), [0.4, 0.9, -0.05]);
        }
        let (m, rms) = register(&t, &target, true);
        assert!((m.det().cbrt() - 1.05).abs() < 0.002, "{}", m.det().cbrt());
        assert!(rms < 0.0005, "{rms}");
    }

    #[test]
    fn a_known_motion_is_recovered() {
        let points: Vec<V3> = (0..60)
            .map(|i| {
                let i = f64::from(i);
                [
                    (i * 0.7).sin(),
                    (i * 1.3).cos() * 0.6,
                    (i * 0.31).sin() * 0.4 + i * 0.01,
                ]
            })
            .collect();
        let half = 0.4f64;
        let axis = unit([0.2, 1.0, -0.4]);
        let q = mul(axis, half.sin());
        let mut m = turn([q[0], q[1], q[2], half.cos()]);
        m.0[3] = [0.1, -0.2, 0.3, 1.0];
        let moved: Vec<V3> = points.iter().map(|p| m.point(*p)).collect();
        let found = fit(&points, &moved, false);
        for p in &points {
            assert!(dist(found.point(*p), m.point(*p)) < 1e-9);
        }
    }
}
