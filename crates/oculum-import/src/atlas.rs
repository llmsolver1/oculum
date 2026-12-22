//! The Z-Anatomy scene: every object as a world-space mesh in the app's frame.
use crate::{blend::*, curve, geom::*, poly::*};
use std::collections::HashMap;

/// Blender is Z up with the front towards -Y. The app is Y up with the front towards +Z.
/// Both use metres and X towards the subject's left.
pub const TO_APP: M4 = M4([
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, -1.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
]);

pub struct Object<'a> {
    pub name: String,
    pub rec: Rec<'a>,
    pub kind: Kind,
    /// Full collection paths, separated by `/`.
    pub collections: Vec<String>,
    /// Names from the direct parent up to the root.
    pub parents: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mesh,
    Curve,
}

/// Which subdivision level to build.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The control mesh, without subdivision.
    #[allow(dead_code)]
    Cage,
    Render,
}

/// All anatomy objects. Text labels, their lines and empties are skipped.
pub fn objects(file: &Blend) -> Vec<Object<'_>> {
    let (mut up, mut names) = (HashMap::new(), HashMap::new());
    let groups: Vec<_> = file.all(b"GR").collect();
    for g in &groups {
        names.insert(g.addr(), g.id());
        for c in g.list("children") {
            up.insert(c.ptr("collection"), g.addr());
        }
    }
    let mut member: HashMap<u64, Vec<String>> = HashMap::new();
    for g in &groups {
        let (mut path, mut at) = (g.id(), g.addr());
        while let Some(p) = up.get(&at) {
            path = format!("{}/{path}", names.get(p).map_or("", String::as_str));
            at = *p;
        }
        for o in g.list("gobject") {
            member.entry(o.ptr("ob")).or_default().push(path.clone());
        }
    }
    file.all(b"OB")
        .filter_map(|rec| {
            let kind = match rec.int("type") {
                1 => Kind::Mesh,
                2 => Kind::Curve,
                _ => return None,
            };
            let name = rec.id();
            if [".j", ".i", ".t", ".s", ".g"]
                .iter()
                .any(|s| name.ends_with(s))
            {
                return None;
            }
            let mut parents = vec![];
            let mut at = rec;
            while let Some(p) = at.follow("parent") {
                parents.push(p.id());
                at = p;
            }
            Some(Object {
                name,
                rec,
                kind,
                collections: member.remove(&rec.addr()).unwrap_or_default(),
                parents,
            })
        })
        .collect()
}

fn floats(b: &[u8]) -> impl Iterator<Item = f32> + '_ {
    b.as_chunks().0.iter().map(|c| f32::from_le_bytes(*c))
}

fn int(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Read a mesh datablock. Files up to 3.5 store the MVert, MLoop and MPoly structs.
pub fn mesh(m: &Rec) -> Poly {
    let layer = |domain: &str, kind: i64, name: Option<&str>| {
        m.sub(domain)
            .array("layers")
            .into_iter()
            .find(|l| l.int("type") == kind && name.is_none_or(|n| l.str("name") == n))
            .map(|l| l.bytes("data"))
            .filter(|b| !b.is_empty())
    };
    let (nv, np, nl) = (
        m.int("totvert") as usize,
        m.int("totpoly") as usize,
        m.int("totloop") as usize,
    );
    let mut p = Poly::default();
    if nv == 0 {
        return p;
    }
    let raw = layer("vdata", 0, None).expect("mesh without vertices");
    let stride = raw.len() / nv; // co[3], flag, bevel weight, padding
    assert!(stride >= 12, "{}: vertex stride {stride}", m.id());
    p.pos = raw
        .chunks_exact(stride)
        .take(nv)
        .map(|v| {
            let mut f = floats(&v[..12]);
            std::array::from_fn(|_| f.next().unwrap() as f64)
        })
        .collect();
    if np > 0 {
        let loops = layer("ldata", 26, None).expect("mesh without corners");
        let polys = layer("pdata", 25, None).expect("mesh without polygons");
        assert!(loops.len() >= nl * 8 && polys.len() >= np * 12);
        for q in polys.as_chunks::<12>().0.iter().take(np) {
            let (start, count) = (int(q, 0) as usize, int(q, 4) as usize);
            let f: Vec<u32> = (start..start + count)
                .map(|i| int(loops, i * 8) as u32)
                .collect();
            assert!(
                f.iter().all(|&v| (v as usize) < nv),
                "{}: bad corner",
                m.id()
            );
            p.faces.push(f);
            p.mat.push(u16::from_le_bytes([q[8], q[9]]));
            p.smooth.push(q[10] & 1 == 1);
        }
    }
    // Subdivision creases: a float layer from 3.0.
    if let (Some(e), Some(c)) = (layer("edata", 3, None), layer("edata", 30, None)) {
        let stride = e.len() / m.int("totedge").max(1) as usize;
        for (e, c) in e.chunks_exact(stride).zip(floats(c)) {
            if c > 0.0 {
                p.crease
                    .insert(key(int(e, 0) as u32, int(e, 4) as u32), c.into());
            }
        }
    }
    p
}

/// Edge chains with a skin radius per vertex: how the source models tendon sheaths.
fn skin_lines(m: &Rec) -> Vec<curve::Line> {
    let layers = m.sub("vdata").array("layers");
    let Some(skin) = layers.iter().find(|l| l.int("type") == 36) else {
        return vec![];
    };
    // MVertSkin: radius[3], flag. The square cage smooths to 0.93 of its half width.
    let radius: Vec<f64> = skin
        .bytes("data")
        .as_chunks::<16>()
        .0
        .iter()
        .map(|v| floats(&v[..8]).map(f64::from).sum::<f64>() * 0.5 * 0.93)
        .collect();
    let pos = mesh(m).pos;
    let mut next: Vec<Vec<usize>> = vec![vec![]; pos.len()];
    for e in m
        .sub("edata")
        .array("layers")
        .iter()
        .filter(|l| l.int("type") == 3)
    {
        let data = e.bytes("data");
        for e in data.chunks_exact(data.len() / m.int("totedge").max(1) as usize) {
            let (a, b) = (int(e, 0) as usize, int(e, 4) as usize);
            next[a].push(b);
            next[b].push(a);
        }
    }
    let mut used = std::collections::HashSet::new();
    let mut out = vec![];
    // Start at ends and forks, so every chain is walked once.
    let mut starts: Vec<usize> = (0..pos.len()).filter(|&i| next[i].len() != 2).collect();
    starts.extend(0..pos.len());
    for s in starts {
        for &n in &next[s] {
            let (mut chain, mut a, mut b) = (vec![s], s, n);
            while used.insert(key(a as u32, b as u32)) {
                chain.push(b);
                if next[b].len() != 2 {
                    break;
                }
                let c = next[b][usize::from(next[b][0] == a)];
                (a, b) = (b, c);
            }
            if chain.len() < 2 {
                continue;
            }
            let points: Vec<curve::Point> = chain
                .iter()
                .map(|&i| curve::Point {
                    at: pos[i],
                    radius: radius.get(i).copied().unwrap_or(0.0),
                })
                .collect();
            out.push(
                curve::Line {
                    points,
                    cyclic: false,
                    mat: 0,
                }
                .smooth(6),
            );
        }
    }
    out
}

/// Array modifier with a relative offset, repeated to a fixed length.
fn array(p: &mut Poly, m: &Rec) {
    let size = {
        let b = Bounds::of(&p.pos);
        sub(b.hi, b.lo)
    };
    let scale = m.nums("scale");
    let step: V3 = std::array::from_fn(|i| size[i] * scale[i]);
    let l = len(step);
    if l < 1e-9 {
        return;
    }
    let count = match m.int("fit_type") {
        0 => m.int("count") as usize,
        // As many as fit on a curve.
        2 => m
            .follow("curve_ob")
            .and_then(|c| path(&c))
            .map_or(1, |(line, _)| {
                let length: f64 = line.points.windows(2).map(|w| dist(w[0].at, w[1].at)).sum();
                (length / len(step)).max(1.0) as usize
            }),
        _ => (m.num("length") / l + 1e-6) as usize + 1,
    };
    let one = p.clone();
    let n = one.pos.len() as u32;
    // A slice starts where the one before it ends: use the same vertices there.
    let joined: Vec<Option<u32>> = one
        .pos
        .iter()
        .map(|b| {
            let end = add(*b, step);
            let near = |a: &V3| dist(*a, end) < l * 1e-3;
            one.pos.iter().position(near).map(|a| a as u32)
        })
        .collect();
    for i in 1..count.min(4000) as u32 {
        let mut copy = one.clone();
        for q in &mut copy.pos {
            *q = mad(*q, step, f64::from(i));
        }
        p.append(copy);
    }
    for f in &mut p.faces {
        for v in f {
            while *v >= n
                && let Some(a) = joined[(*v % n) as usize]
            {
                *v = *v / n * n - n + a;
            }
        }
    }
    // The end caps between two slices now appear twice, back to back.
    let set = |f: &Vec<u32>| {
        let mut k = f.clone();
        k.sort_unstable();
        k
    };
    let mut seen: HashMap<Vec<u32>, usize> = HashMap::new();
    p.faces
        .iter()
        .for_each(|f| *seen.entry(set(f)).or_default() += 1);
    let keep: Vec<bool> = p.faces.iter().map(|f| seen[&set(f)] == 1).collect();
    let mut it = keep.iter();
    p.faces.retain(|_| *it.next().unwrap());
    let mut it = keep.iter();
    p.smooth.retain(|_| *it.next().unwrap());
    let mut it = keep.iter();
    p.mat.retain(|_| *it.next().unwrap());
    p.compact();
}

/// The first line of a curve object in its own space, and the width it gives to what follows it.
fn path(object: &Rec) -> Option<(curve::Line, f64)> {
    let data = object.follow("data")?;
    let width = data
        .list("nurb")
        .first()?
        .array("bezt")
        .first()?
        .num("radius");
    Some((curve::lines(&data, 24).into_iter().next()?, width))
}

/// Curve modifier along +X on a ring: the zonule. Z of the slice points away from the centre and
/// -Y to the front.
fn wrap(p: &mut Poly, object: &Rec, ring: &Rec) -> bool {
    let Some((line, width)) = path(ring) else {
        return false;
    };
    let to_curve = M4::from(&ring.nums("obmat"))
        .inverse()
        .times(&M4::from(&object.nums("obmat")));
    let back = to_curve.inverse();
    let pts: Vec<V3> = line.points.iter().map(|p| p.at).collect();
    let n = pts.len();
    let centre = mean(pts.iter().copied());
    let normal = (0..n).fold([0.0; 3], |s, i| {
        add(s, cross(sub(pts[i], centre), sub(pts[(i + 1) % n], centre)))
    });
    let front = mul(unit(normal), if normal[1] > 0.0 { -1.0 } else { 1.0 });
    let local: Vec<V3> = p.pos.iter().map(|q| to_curve.point(*q)).collect();
    let first = local.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min);
    for (q, v) in p.pos.iter_mut().zip(&local) {
        let (mut left, mut i) = (v[0] - first, 0);
        while left > dist(pts[i % n], pts[(i + 1) % n]) {
            left -= dist(pts[i % n], pts[(i + 1) % n]);
            i += 1;
        }
        let (a, b) = (pts[i % n], pts[(i + 1) % n]);
        let at = mad(a, unit(sub(b, a)), left);
        let out = unit(sub(at, centre));
        *q = back.point(mad(mad(at, out, v[2] * width), front, -v[1] * width));
    }
    true
}

/// Curve modifier along +Z. The only curve used this way lies in the median plane, so its frame
/// is fixed by the left-right axis. The path runs down the cord, which turns the cross-section
/// by half a turn: checked by the anterior and posterior horns.
fn bend(p: &mut Poly, object: &Rec, path: &Rec) -> bool {
    let Some(data) = path.follow("data") else {
        return false;
    };
    let lines = curve::lines(&data, 24);
    let Some(line) = lines.first() else {
        return false;
    };
    let to_curve = M4::from(&path.nums("obmat"))
        .inverse()
        .times(&M4::from(&object.nums("obmat")));
    let back = to_curve.inverse();
    let pts = &line.points;
    let mut at = vec![0.0];
    for w in pts.windows(2) {
        at.push(at.last().unwrap() + dist(w[0].at, w[1].at));
    }
    for q in &mut p.pos {
        let v = to_curve.point(*q);
        let i = at.partition_point(|d| *d <= v[2]).clamp(1, pts.len() - 1);
        let (a, b) = (pts[i - 1].at, pts[i].at);
        let along = unit(sub(b, a));
        let centre = mad(a, along, v[2] - at[i - 1]);
        let side = unit(sub([-1.0, 0.0, 0.0], mul(along, -along[0])));
        let front = cross(along, side);
        *q = back.point(mad(mad(centre, side, v[0]), front, v[1]));
    }
    true
}

const REALTIME: i64 = 1;
const RENDER: i64 = 2;

impl Object<'_> {
    pub fn matrix(&self) -> M4 {
        TO_APP.times(&M4::from(&self.rec.nums("obmat")))
    }

    /// Material names by slot. Object slots override mesh slots.
    pub fn materials(&self) -> Vec<String> {
        let own = self.rec.links("mat");
        let bits = self.rec.bytes("matbits");
        let data = self.rec.follow("data").map_or(vec![], |d| d.links("mat"));
        (0..own.len().max(data.len()))
            .map(|i| {
                let object = bits.get(i).is_some_and(|b| *b != 0);
                let slot = if object { own.get(i) } else { data.get(i) };
                slot.copied().flatten().map(|m| m.id()).unwrap_or_default()
            })
            .collect()
    }

    /// Centre lines in app space.
    pub fn lines(&self) -> Vec<curve::Line> {
        if self.kind != Kind::Curve {
            return vec![];
        }
        let c = self.rec.follow("data").expect("curve without data");
        let mut l = curve::lines(&c, c.int("resolu").max(1) as usize);
        let m = self.matrix();
        // The only modifier in use on curves that changes the shape: a mirror through the origin.
        for m in self.rec.list("modifiers") {
            if m.kind() == "MirrorModifierData" && m.int("flag") & 8 != 0 && m.ptr("mirror_ob") == 0
            {
                let mut other = l.clone();
                other
                    .iter_mut()
                    .flat_map(|l| &mut l.points)
                    .for_each(|p| p.at[0] = -p.at[0]);
                l.extend(other);
            }
        }
        l.iter_mut().for_each(|l| l.transform(&m));
        l
    }

    /// The evaluated mesh in app space, and modifiers that could not be applied.
    pub fn mesh(&self, level: Level, tubes: curve::Detail) -> (Poly, Vec<String>) {
        let mut skipped = vec![];
        if self.kind == Kind::Curve {
            let mut out = Poly::default();
            for mut l in self.lines() {
                l.simplify(tubes.error);
                out.append(l.tube(tubes));
            }
            return (out, skipped);
        }
        let mut p = self
            .rec
            .follow("data")
            .map_or_else(Poly::default, |d| mesh(&d));
        let modifiers = self.rec.list("modifiers");
        if modifiers.iter().any(|m| m.kind() == "SkinModifierData") {
            let m = self.matrix();
            for mut l in self.rec.follow("data").map_or(vec![], |d| skin_lines(&d)) {
                l.transform(&m);
                l.simplify(tubes.error);
                p.append(l.tube(tubes));
            }
            p.compact();
            return (p, skipped);
        }
        for m in modifiers {
            let mode = m.sub("modifier").int("mode");
            if mode & (REALTIME | RENDER) == 0 {
                continue;
            }
            match m.kind() {
                "SubsurfModifierData" if m.int("subdivType") == 0 => {
                    if level == Level::Render {
                        let n = m.int("levels").max(m.int("renderLevels")) as usize;
                        let keep = m.int("boundary_smooth") == 1;
                        p.subdivide(n.min(3), keep);
                    }
                }
                "SolidifyModifierData" => {
                    let flag = m.int("flag");
                    p.solidify(
                        m.num("offset"),
                        m.num("offset_fac"),
                        flag & 2 != 0,
                        flag & 1 != 0,
                        true,
                    );
                }
                "MirrorModifierData" => {
                    p.mirror(
                        m.int("flag"),
                        m.num("tolerance"),
                        m.follow("mirror_ob").map(|o| {
                            let world = M4::from(&self.rec.nums("obmat"));
                            M4::from(&o.nums("obmat")).inverse().times(&world)
                        }),
                    );
                }
                "ArrayModifierData" => array(&mut p, &m),
                "CurveModifierData"
                    if m.follow("object").is_some_and(|c| match m.int("defaxis") {
                        1 => wrap(&mut p, &self.rec, &c),
                        _ => bend(&mut p, &self.rec, &c),
                    }) => {}
                "HookModifierData" => {}
                other => skipped.push(other.trim_end_matches("ModifierData").to_string()),
            }
        }
        p.compact();
        p.transform(&self.matrix());
        (p, skipped)
    }
}
