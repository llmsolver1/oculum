//! The regional models: cropped specimens from open atlases, and our own teaching
//! reconstructions of lids, nail, thoracic duct and renal fascia. Coordinates here are
//! millimetres. `packs/regional/SOURCES.md` has the sources and how far to trust the shapes.
use crate::{
    blend::Result,
    bp3d,
    fetch::keep_or_write,
    geom::*,
    hra::Atlas,
    manifest::{gunzip, hex},
    pack::gzip,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    f64::consts::{PI, TAU},
    fs,
    path::Path,
};

#[derive(Clone, Default)]
struct Mesh {
    pos: Vec<V3>,
    tris: Vec<[usize; 3]>,
}

struct Part {
    key: String,
    name: String,
    concept: &'static str,
    mesh: Mesh,
}

const OURS: &str = "Illustration";

fn part(
    key: impl Into<String>,
    name: impl Into<String>,
    concept: &'static str,
    mesh: Mesh,
) -> Part {
    let (key, name) = (key.into(), name.into());
    Part {
        key,
        name,
        concept,
        mesh,
    }
}

fn linspace(a: f64, b: f64, n: usize) -> impl Iterator<Item = f64> + Clone {
    (0..n).map(move |i| a + (b - a) * i as f64 / (n - 1) as f64)
}

/// A sheet over a grid of parameters, `u` along the rows.
fn grid(
    u: impl Iterator<Item = f64> + Clone,
    v: impl Iterator<Item = f64>,
    flip: bool,
    f: impl Fn(f64, f64) -> V3,
) -> Mesh {
    let n = u.clone().count();
    let pos: Vec<V3> = v
        .flat_map(|v| u.clone().map(move |u| (u, v)))
        .map(|(u, v)| f(u, v))
        .collect();
    Mesh {
        tris: weave(n, pos.len() / n, flip),
        pos,
    }
}

fn weave(n: usize, rows: usize, flip: bool) -> Vec<[usize; 3]> {
    let cells = |k: usize| {
        (0..rows - 1)
            .flat_map(move |j| (0..n - 1).map(move |i| j * n + i))
            .map(move |a| match k {
                0 => [a, a + 1, a + n + 1],
                _ => [a, a + n + 1, a + n],
            })
    };
    let turn = |t: [usize; 3]| if flip { [t[2], t[1], t[0]] } else { t };
    cells(0).chain(cells(1)).map(turn).collect()
}

fn crop(m: &Mesh, keep: impl Fn(usize, V3) -> bool) -> Mesh {
    let mut index = vec![usize::MAX; m.pos.len()];
    let inside: Vec<bool> = m.pos.iter().enumerate().map(|(i, p)| keep(i, *p)).collect();
    let mut out = Mesh::default();
    for t in m.tris.iter().filter(|t| t.iter().all(|v| inside[*v])) {
        out.tris.push(t.map(|v| {
            if index[v] == usize::MAX {
                index[v] = out.pos.len();
                out.pos.push(m.pos[v]);
            }
            index[v]
        }));
    }
    out
}

fn moved(mut m: Mesh, by: V3) -> Mesh {
    m.pos.iter_mut().for_each(|p| *p = add(*p, by));
    m
}

fn join(all: Vec<Mesh>) -> Mesh {
    let mut out = Mesh::default();
    for m in all {
        let base = out.pos.len();
        out.pos.extend(m.pos);
        out.tris
            .extend(m.tris.into_iter().map(|t| t.map(|v| v + base)));
    }
    out
}

fn tube(line: &[V3], radius: impl Fn(usize) -> f64, sides: usize) -> Mesh {
    let last = line.len() - 1;
    let along: Vec<V3> = (0..=last)
        .map(|i| unit(sub(line[(i + 1).min(last)], line[i.saturating_sub(1)])))
        .collect();
    // Measure angles from the axis the line follows least.
    let most = |k: usize| along.iter().map(|a| a[k].abs()).fold(0.0, f64::max);
    let least = (0..3)
        .min_by(|a, b| most(*a).total_cmp(&most(*b)))
        .unwrap_or(0);
    let mut e = [0.0; 3];
    e[least] = 1.0;
    let mut pos = vec![];
    for (i, p) in line.iter().enumerate() {
        let u = unit(cross(along[i], e));
        let v = cross(along[i], u);
        for a in linspace(0.0, TAU, sides + 1) {
            pos.push(mad(*p, add(mul(u, a.cos()), mul(v, a.sin())), radius(i)));
        }
    }
    Mesh {
        tris: weave(sides + 1, line.len(), false),
        pos,
    }
}

fn ball(centre: V3, axes: V3) -> Mesh {
    grid(
        linspace(0.0, TAU, 49),
        linspace(-PI / 2.0, PI / 2.0, 26),
        false,
        |u, v| {
            let p = [u.cos() * v.cos(), u.sin() * v.cos(), v.sin()];
            std::array::from_fn(|k| p[k] * axes[k] + centre[k])
        },
    )
}

/// Average with a bell curve of two cells, mirrored at the borders.
fn blur(z: &mut [f64], n: usize) {
    const REACH: isize = 8;
    let bell: Vec<f64> = (-REACH..=REACH)
        .map(|k| (-(k * k) as f64 / 8.0).exp())
        .collect();
    let sum: f64 = bell.iter().sum();
    let rows = z.len() / n;
    let mut pass = |count: usize, step: usize, lines: usize, next: usize| {
        for l in 0..lines {
            let line: Vec<f64> = (0..count).map(|i| z[l * next + i * step]).collect();
            for i in 0..count {
                let at = |k: isize| {
                    let (j, c) = (i as isize + k, count as isize);
                    line[if j < 0 {
                        -1 - j
                    } else if j >= c {
                        2 * c - 1 - j
                    } else {
                        j
                    } as usize]
                };
                let v: f64 = (-REACH..=REACH).zip(&bell).map(|(k, b)| at(k) * b).sum();
                z[l * next + i * step] = v / sum;
            }
        }
    };
    pass(rows, n, n, 1);
    pass(n, 1, rows, n);
}

/// Left hand and index fingertip of the BodyParts3D skin, with a nail fitted to that finger.
fn hand(skin: &Mesh) -> Result<Vec<Part>> {
    let hand = crop(skin, |_, p| p[0] > 195.0 && p[1] < 891.0 && p[1] > 700.0);
    // The frame of the last index phalanx: y follows the bone, z looks at the nail.
    let mid = [306.0, 747.0, 79.0];
    let along = unit([0.22, -0.54, 0.812]);
    let across = unit(cross(along, [0.0, -0.8, -0.52]));
    let up = cross(across, along);
    let mut local = skin.clone();
    for p in &mut local.pos {
        let d = sub(*p, mid);
        *p = [dot(d, across), dot(d, along), dot(d, up)];
    }
    let tip = crop(&local, |_, [u, v, w]| {
        u > -12.0 && u < 15.0 && v > -16.0 && v < 29.0 && w.abs() < 16.0
    });
    // Height of the finger's back below each point of the nail, so the nail does not float.
    const N: usize = 55;
    let uv: Vec<(f64, f64)> = linspace(0.0, 1.0, 72)
        .flat_map(|y| linspace(-1.0, 1.0, N).map(move |x| (x, y)))
        .collect();
    let at = |(x, y): (f64, f64)| {
        let wide = 5.55 - 0.8 * (2.0 * y - 1.0).powi(4);
        [1.65 + wide * x, -3.0 + 20.0 * y + (1.45 - 3.1 * y) * x * x]
    };
    let mut z = vec![f64::NEG_INFINITY; uv.len()];
    for t in &tip.tris {
        let [a, b, c] = t.map(|v| tip.pos[v]);
        let (r, s) = (sub(b, a), sub(c, a));
        let det = r[0] * s[1] - r[1] * s[0];
        if det.abs() < 1e-8 {
            continue;
        }
        for (z, uv) in z.iter_mut().zip(&uv) {
            let [x, y] = at(*uv);
            let i = ((x - a[0]) * s[1] - (y - a[1]) * s[0]) / det;
            let j = ((y - a[1]) * r[0] - (x - a[0]) * r[1]) / det;
            if i >= -1e-6 && j >= -1e-6 && i + j <= 1.000_001 {
                *z = z.max(a[2] + i * r[2] + j * s[2]);
            }
        }
    }
    if z.iter().any(|z| !z.is_finite()) {
        return Err("the nail reaches past the finger".into());
    }
    blur(&mut z, N);
    let plate = |lift: f64, arch: f64| Mesh {
        tris: weave(N, uv.len() / N, false),
        pos: uv
            .iter()
            .zip(&z)
            .map(|(uv, z)| {
                let [x, y] = at(*uv);
                add([x, y, z + lift + arch * (1.0 - uv.0 * uv.0)], mid)
            })
            .collect(),
    };
    let matrix = plate(0.46, 0.44);
    let lunula = crop(&matrix, |i, _| uv[i].1 < 0.24 * (1.0 - uv[i].0.powi(2)));
    let edge = crop(&matrix, |i, _| uv[i].1 > 0.906 - 0.036 * uv[i].0.powi(2));
    Ok(vec![
        part("hand", "Left hand surface", "FMA7163", hand),
        part("tip", "Left index fingertip", "FMA7163", moved(tip, mid)),
        part("plate", "Nail plate", OURS, plate(0.39, 0.42)),
        part("bed", "Nail bed", OURS, plate(0.05, 0.16)),
        part("lunula", "Lunula", OURS, lunula),
        part("edge", "Free edge of nail", OURS, edge),
    ])
}

/// Repeatable random numbers (SplitMix64), for the small irregularities of the lashes.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ z >> 31) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }

    fn normal(&mut self, spread: f64) -> f64 {
        spread * (-2.0 * (1.0 - self.next()).ln()).sqrt() * (TAU * self.next()).cos()
    }
}

/// Height of the lid margin at `x`, which is positive towards the nose.
fn rim(x: f64, upper: bool) -> f64 {
    let u = (x / 12.55).clamp(-1.0, 1.0);
    let curve = (1.0 - u * u).max(0.0).powf(0.78);
    let depth = if upper {
        5.32 - 0.47 * u
    } else {
        -3.69 - 0.15 * u
    };
    -0.75 - 0.64 * u + curve * depth
}

/// Skin over the globe and the cornea, blended into the face around them.
fn depth(x: f64, y: f64) -> f64 {
    let r2 = x * x + y * y;
    let mut z = 13.0 - 0.0025 * r2 + 1.15 * ((x - 15.0) / 4.5).tanh();
    for (r, centre) in [(14.3, 0.0), (8.82, 6.93)] {
        let front = centre + (r * r - r2).max(0.0).sqrt();
        let (a, b) = (z * 2.7, front * 2.7);
        z = (f64::max(a, b) + (-(a - b).abs()).exp().ln_1p()) / 2.7;
    }
    z
}

/// Upper and lower lid of one eye, fitted to the globe and cornea of the atlas.
fn lids(side: &str) -> Vec<Part> {
    let sign = if side == "R" { 1.0 } else { -1.0 };
    let prefix = if side == "R" { "Right" } else { "Left" };
    let mut chance = Chance(413);
    let place = |x: f64, y: f64, z: f64| [sign * (x - 31.175), 1591.395 + y, 63.4 + z];
    let mut out = vec![];
    for upper in [true, false] {
        let label = if upper { "upper" } else { "lower" };
        let way = if upper { 1.0 } else { -1.0 };
        let skin = grid(
            linspace(-45.0, 45.0, 301),
            linspace(0.0, 1.0, 75),
            sign * way < 0.0,
            |x, t| {
                let d = t.powf(1.62) * 34.0;
                let mut y = rim(x, upper) + way * d;
                let mut z = depth(x, y);
                let bell = |x: f64| (-x * x).exp();
                let fold = if upper { 1.07 } else { 0.39 };
                z += (-(x / 14.0).powi(4)).exp()
                    * (0.36 * bell((d - 1.6) / 1.5)
                        - fold * bell((d - 5.4 + 0.006 * x * x) / 0.82));
                z -= 0.29 * (-d * d / 0.11).exp() * ((12.55 - x.abs()) / 1.85).clamp(0.0, 1.0);
                y -= way * 0.08 * ((x.abs() - 12.33) / 0.38).clamp(0.0, 1.0);
                place(x, y, z)
            },
        );
        let name = |what: &str| format!("{prefix} {label} {what}");
        out.push(part(format!("{label}-{side}"), name("eyelid"), OURS, skin));
        let edge = |x: f64| {
            let y = rim(x, upper);
            place(x, y, depth(x, y) - 0.25)
        };
        let line: Vec<V3> = linspace(-12.55, 12.55, 118).map(edge).collect();
        out.push(part(
            format!("rim-{label}-{side}"),
            name("lid margin"),
            OURS,
            tube(&line, |_| 0.17, 10),
        ));
        let mut lashes = vec![];
        for row in 0..if upper { 2 } else { 1 } {
            let row = f64::from(row);
            for x in linspace(-12.33, 10.03, if upper { 76 } else { 54 }) {
                let x = x + chance.between(-0.09, 0.09);
                let root = add(edge(x), [0.0, way * (0.24 + 0.22 * row), 0.28 + 0.45 * row]);
                let long = if upper {
                    chance.between(3.9, 7.1)
                } else {
                    chance.between(1.7, 3.8)
                };
                let long = long * (1.0 - 0.58 * ((x + 1.85) / 12.0).powi(2));
                let sweep = (x / 16.0 - 0.21 + chance.normal(0.12)) * sign;
                let at = |t: f64| {
                    let p = [
                        t * sweep,
                        way * (0.31 * t + 0.61 * t * t),
                        0.94 * t - 0.47 * t * t,
                    ];
                    mad(root, p, long)
                };
                let path: Vec<V3> = linspace(0.0, 1.0, 10).map(at).collect();
                let thick = chance.between(0.038, 0.072);
                lashes.push(tube(&path, |i| thick * (1.0 - 0.94 * i as f64 / 9.0), 6));
            }
        }
        out.push(part(
            format!("lash-{label}-{side}"),
            name("eyelashes"),
            OURS,
            join(lashes),
        ));
    }
    let caruncle = ball(place(11.65, -1.21, 10.8), [1.61, 0.87, 1.45]);
    out.push(part(
        format!("corner-{side}"),
        format!("{prefix} lacrimal caruncle"),
        OURS,
        caruncle,
    ));
    out
}

/// A smooth curve through points at whole parameters, with the same cubic on both sides of the
/// second and the last but one.
fn spline(p: &[V3], t: f64) -> V3 {
    let n = p.len();
    let bend = |i: usize| add(sub(p[i - 1], mul(p[i], 2.0)), p[i + 1]);
    // Second derivatives: a tridiagonal system between the two known ones.
    let mut m = vec![[0.0; 3]; n];
    m[1] = bend(1);
    m[n - 2] = bend(n - 2);
    let mut share = vec![0.0; n];
    for i in 2..n - 2 {
        let below = if i == 2 { m[1] } else { m[i - 1] };
        let mut rhs = sub(mul(bend(i), 6.0), below);
        if i == n - 3 {
            rhs = sub(rhs, m[n - 2]);
        }
        let d = 4.0 - share[i - 1];
        share[i] = 1.0 / d;
        m[i] = mul(rhs, 1.0 / d);
    }
    for i in (2..n - 3).rev() {
        m[i] = mad(m[i], m[i + 1], -share[i]);
    }
    m[0] = sub(mul(m[1], 2.0), m[2]);
    m[n - 1] = sub(mul(m[n - 2], 2.0), m[n - 3]);
    let i = (t as usize).min(n - 2);
    let (b, a) = (t - i as f64, 1.0 - (t - i as f64));
    std::array::from_fn(|k| {
        a * p[i][k]
            + b * p[i + 1][k]
            + ((a * a * a - a) * m[i][k] + (b * b * b - b) * m[i + 1][k]) / 6.0
    })
}

/// The usual course: up on the right between azygos vein and aorta, across to the left at the
/// middle of the thorax, and in an arch into the left venous angle.
fn lymph() -> Vec<Part> {
    const LINE: [V3; 14] = [
        [-6.0, 1106.0, -23.0],
        [-6.0, 1132.0, -24.0],
        [-5.0, 1170.0, -26.0],
        [-4.0, 1210.0, -31.0],
        [-4.0, 1255.0, -35.0],
        [-2.0, 1291.0, -39.0],
        [4.0, 1322.0, -42.0],
        [12.0, 1345.0, -38.0],
        [16.0, 1385.0, -24.0],
        [19.0, 1421.0, -12.0],
        [24.0, 1440.0, -6.0],
        [34.0, 1442.0, -4.0],
        [39.0, 1425.0, 0.0],
        [29.0, 1412.0, 9.0],
    ];
    let t: Vec<f64> = linspace(0.0, 13.0, 215).collect();
    let line: Vec<V3> = t.iter().map(|t| spline(&LINE, *t)).collect();
    let duct = tube(&line, |i| 1.65 + 0.12 * (17.0 * t[i]).cos(), 18);
    let mut out = vec![
        part("duct", "Thoracic duct", OURS, duct),
        part(
            "cistern",
            "Cisterna chyli",
            OURS,
            ball(LINE[0], [3.3, 12.0, 3.1]),
        ),
    ];
    for (i, side, name) in [(0, -1.0, "Right"), (1, 1.0, "Left")] {
        let v: Vec<f64> = linspace(0.0, 1.0, 42).collect();
        let at = |v: &f64| {
            [
                -6.0 + side * (17.0 * v + 1.7 * (5.0 * v).sin()),
                1100.0 - 32.0 * v,
                -23.0 + 7.0 * v,
            ]
        };
        let path: Vec<V3> = v.iter().map(at).collect();
        let trunk = tube(&path, |i| 1.3 - 0.35 * v[i], 10);
        out.push(part(
            format!("trunk-{i}"),
            format!("{name} lumbar lymphatic trunk"),
            OURS,
            trunk,
        ));
    }
    out
}

/// Envelopes round the kidneys, open below. Part of the front leaf on the right is left out, so
/// the kidney stays visible in its space.
fn fascia() -> Vec<Part> {
    let mut out = vec![];
    for (side, label) in [(-1.0, "Right"), (1.0, "Left")] {
        for front in [true, false] {
            let (a, b) = if front { (0.0, PI) } else { (-PI, 0.0) };
            let us: Vec<f64> = linspace(a, b, 95).collect();
            let vs: Vec<f64> = linspace(-1.07, 1.5, 102).collect();
            let right = side < 0.0;
            let mut m = grid(us.iter().copied(), vs.iter().copied(), !right, |u, v| {
                [
                    (58.0 + 43.0 * v.cos() * u.cos() + 7.0 * v.sin()) * side,
                    if right { 1105.0 } else { 1124.0 } + 78.0 * v.sin(),
                    if right { -12.0 } else { -22.0 }
                        + 36.0 * v.cos() * u.sin()
                        + 1.2 * (4.0 * u + v).sin(),
                ]
            });
            if front && right {
                m = crop(&m, |i, _| {
                    let (u, v) = (us[i % us.len()], vs[i / us.len()]);
                    !(0.75..=2.65).contains(&u) || v > 0.91
                });
            }
            let leaf = if front { "anterior" } else { "posterior" };
            out.push(part(
                format!("{leaf}-{}", &label[..1]),
                format!("{label} {leaf} renal fascia"),
                OURS,
                m,
            ));
        }
    }
    out
}

/// Merge equal points, drop empty and repeated triangles, and find the normals.
fn tidy(m: &Mesh) -> (Vec<V3>, Vec<V3>, Vec<[usize; 3]>) {
    let key = |p: &V3| p.map(|x| (x * 1e5).round_ties_even() as i64);
    let mut ids: BTreeMap<[i64; 3], usize> = m.pos.iter().map(|p| (key(p), 0)).collect();
    ids.values_mut().enumerate().for_each(|(i, v)| *v = i);
    let pos: Vec<V3> = ids.keys().map(|k| k.map(|x| x as f64 / 1e5)).collect();
    let face = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|v| pos[v]);
        cross(sub(b, a), sub(c, a))
    };
    // Some sheets of the atlas repeat a triangle turned round, which would cancel its normal.
    let mut seen = HashSet::new();
    let tris: Vec<[usize; 3]> = m
        .tris
        .iter()
        .map(|t| t.map(|v| ids[&key(&m.pos[v])]))
        .filter(|t| len(face(t)) > 1e-9)
        .filter(|t| {
            let mut k = *t;
            k.sort_unstable();
            seen.insert(k)
        })
        .collect();
    let mut normal = vec![[0.0; 3]; pos.len()];
    let mut widest = vec![[0.0; 3]; pos.len()];
    let mut used = vec![false; pos.len()];
    for t in &tris {
        let d = face(t);
        for v in t {
            normal[*v] = add(normal[*v], d);
            used[*v] = true;
            if len(d) > len(widest[*v]) {
                widest[*v] = d;
            }
        }
    }
    let mut to = vec![0; pos.len()];
    let (mut p, mut n) = (vec![], vec![]);
    for i in (0..pos.len()).filter(|i| used[*i]) {
        to[i] = p.len();
        p.push(pos[i]);
        n.push(unit(if len(normal[i]) < 1e-12 {
            widest[i]
        } else {
            normal[i]
        }));
    }
    (p, n, tris.iter().map(|t| t.map(|v| to[v])).collect())
}

fn bake(web: &Path, stem: &str, layer: usize, parts: &[Part]) -> Result<()> {
    let (mut vs, mut is, mut rows, mut base) = (vec![], vec![], Vec::<Value>::new(), 0);
    for (id, part) in (1u32..).zip(parts) {
        let (pos, normal, tris) = tidy(&part.mesh);
        if tris.is_empty() {
            return Err(format!("{} is empty", part.name).into());
        }
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for (p, n) in pos.iter().zip(&normal) {
            let p = p.map(|x| (x / 1000.0) as f32);
            lo = std::array::from_fn(|k| lo[k].min(p[k]));
            hi = std::array::from_fn(|k| hi[k].max(p[k]));
            vs.extend(p.iter().flat_map(|x| x.to_le_bytes()));
            let n = n.map(|x| (x * 32767.0).round_ties_even() as i16);
            vs.extend(n.iter().flat_map(|x| x.to_le_bytes()));
            vs.extend([0; 2]);
            vs.extend(id.to_le_bytes());
        }
        is.extend(
            tris.iter()
                .flatten()
                .flat_map(|v| ((v + base) as u32).to_le_bytes()),
        );
        base += pos.len();
        let bounds = [lo, hi].map(|b| b.map(|x| (f64::from(x) * 1e8).round() / 1e8));
        rows.push(json!({
            "id": format!("REG-{}", part.key),
            "name": part.name,
            "conceptId": part.concept,
            "layer": layer,
            "bounds": bounds,
            "vertexCount": pos.len(),
            "indexCount": tris.len() * 3,
        }));
    }
    vs.extend(is);
    let digest = hex(&vs);
    println!(
        "{stem}: {} parts, {base} vertices, {}",
        rows.len(),
        &digest[..12]
    );
    keep_or_write(&web.join(format!("{stem}.mesh")), &gzip(&vs)?, gunzip)?;
    Ok(fs::write(
        web.join(format!("{stem}.json")),
        serde_json::to_string_pretty(&rows)? + "\n",
    )?)
}

pub fn run(hra: &Path, bp3d: &Path, web: &Path) -> Result<()> {
    let web = web.join("packs/regional");
    let organ = |file: &str, node: &str| -> Result<Mesh> {
        let t = Atlas::open(&hra.join(file))?.mesh(node)?;
        Ok(Mesh {
            pos: t.pos.iter().map(|p| mul(*p, 1000.0)).collect(),
            tris: t.tris.iter().map(|t| t.map(|v| v as usize)).collect(),
        })
    };
    let head = organ("skin-male/v1.4/3d-vh-m-skin.glb", "VH_M_skin")?;
    let face = crop(&head, |_, p| p[1] > 680.0 && p[2] > -25.0);
    let face = moved(face, [0.0, 819.0, -20.0]);
    let body = bp3d::Archive::open(bp3d)?.mesh("FJ2810")?;
    let body = Mesh {
        pos: body.pos.iter().map(|p| mul(*p, 1000.0)).collect(),
        tris: body
            .triangles()
            .iter()
            .map(|t| t.map(|v| v as usize))
            .collect(),
    };
    let mut skin = vec![part("face", "Facial skin", "UBERON:0002097", face)];
    skin.extend(hand(&body)?);
    bake(&web, "skin", 14, &skin)?;
    bake(
        &web,
        "lids",
        12,
        &lids("R").into_iter().chain(lids("L")).collect::<Vec<_>>(),
    )?;
    bake(&web, "fascia", 2, &fascia())?;
    bake(&web, "lymph", 11, &lymph())?;
    let mut gland = vec![];
    for (key, name, concept) in [
        ("mammary_lobes", "Mammary lobes", "UBERON:0018140"),
        (
            "main_lactiferous_ducts",
            "Lactiferous ducts",
            "UBERON:0015134",
        ),
        (
            "main_lactiferous_sinuses",
            "Lactiferous sinuses",
            "FMA:58088",
        ),
        (
            "suspensory_ligaments",
            "Suspensory ligaments of breast",
            "FMA:73119",
        ),
    ] {
        let file = "mammary-gland-female-left/v1.1/3d-vh-f-mammary-gland-l.glb";
        let m = moved(organ(file, &format!("VH_F_{key}_L"))?, [0.0, 859.0, 44.0]);
        gland.push(part(key, name, concept, m));
    }
    bake(&web, "mammary", 13, &gland)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spline_repeats_a_cubic() {
        let f = |t: f64| [t * t * t - 4.0 * t, 2.0 * t * t, 5.0 - t];
        let p: Vec<V3> = (0..9).map(|i| f(f64::from(i))).collect();
        for t in linspace(0.0, 8.0, 33) {
            assert!(dist(spline(&p, t), f(t)) < 1e-9, "{t}");
        }
    }

    #[test]
    fn lids_mirror_each_other_and_leave_the_eye_open() {
        let (r, l) = (lids("R"), lids("L"));
        for (r, l) in r
            .iter()
            .zip(&l)
            .filter(|(r, _)| ["upper-R", "lower-R"].contains(&r.key.as_str()))
        {
            let same = |(a, b): (&V3, &V3)| dist(*a, [-b[0], b[1], b[2]]) < 1e-9;
            assert!(r.mesh.pos.iter().zip(&l.mesh.pos).all(same), "{}", r.key);
        }
        assert!((9.0..10.0).contains(&(rim(0.0, true) - rim(0.0, false))));
        assert!((rim(12.55, true) - rim(12.55, false)).abs() < 1e-9);
    }
}
