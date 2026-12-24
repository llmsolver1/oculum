//! The two overview meshes and the respiratory bundle, built from the shipped packs.
use crate::{
    blend::Result,
    bvh::Bvh,
    geom::*,
    pack::{gzip, vertex},
    shipped::{self, Geometry, Part, STRIDE},
    tri::{Limit, Tri, shade, simplify},
};
use rayon::prelude::*;
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path};

/// Layers of the first body view; `OVERVIEW_MASK` in the app.
const OVERVIEW: [usize; 11] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 14, 15];

pub struct Item {
    /// Global pick id.
    pub id: u32,
    pub part: Part,
    pub layer: usize,
    pub geometry: Geometry,
}

/// Parts of every pack, numbered as `oculum-mesh/build.rs` numbers them. Without `all`, only
/// the models that are part of a normal view.
pub fn parts(web: &Path, all: bool) -> Result<Vec<Item>> {
    let mut manifests = vec![];
    for dir in fs::read_dir(web.join("packs"))? {
        let dir = dir?.path();
        if let Ok(data) = fs::read(dir.join("models.json")) {
            let doc: Value = serde_json::from_slice(&data)?;
            manifests.push((doc["order"].as_u64().ok_or("no order")?, dir, doc));
        }
    }
    manifests.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let (mut out, mut offset) = (vec![], 0u32);
    for (order, dir, doc) in manifests {
        let root = if order == 0 { web.join("anatomy") } else { dir };
        for source in doc["sources"].as_array().ok_or("no sources")? {
            let parts =
                shipped::catalogue(&root.join(source["catalog"].as_str().ok_or("no catalogue")?))?;
            for m in source["models"].as_array().ok_or("no models")? {
                if !all && m["primary"] != true {
                    continue;
                }
                let layer = m["layer"].as_u64().ok_or("no layer")? as usize;
                let shown = m["visible_as"].as_u64().map_or(layer, |l| l as usize);
                let whole = std::slice::from_ref(m);
                for f in m["files"].as_array().map_or(whole, |f| &f[..]) {
                    let own: Vec<(usize, &Part)> = parts
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.layer == layer)
                        .filter(|(_, p)| {
                            f["region"].is_null() || p.region.as_deref() == f["region"].as_str()
                        })
                        .collect();
                    let list: Vec<&Part> = own.iter().map(|p| p.1).collect();
                    let path = root.join(f["file"].as_str().ok_or("no file")?);
                    for ((i, p), geometry) in own.iter().zip(shipped::mesh(&path, &list)?) {
                        out.push(Item {
                            id: offset + *i as u32 + 1,
                            part: (*p).clone(),
                            layer: shown,
                            geometry,
                        });
                    }
                }
            }
            offset += parts.len() as u32;
        }
    }
    out.sort_by_key(|i| i.id);
    Ok(out)
}

/// The parts of a mesh group of the geometry pack.
fn group(web: &Path, key: &str) -> Result<BTreeSet<String>> {
    let pack: Value = serde_json::from_slice(&fs::read(web.join("packs/geometry/pack.json"))?)?;
    let parts = (pack["mesh_groups"].as_array().into_iter().flatten())
        .find(|g| g["key"] == key)
        .and_then(|g| g["parts"].as_array())
        .ok_or_else(|| format!("no mesh group {key}"))?;
    Ok(parts
        .iter()
        .filter_map(Value::as_str)
        .map(Into::into)
        .collect())
}

/// Whether a part belongs to the first body view: `Part::overview` in the app.
fn first(item: &Item, hers: &BTreeSet<String>) -> bool {
    OVERVIEW.contains(&item.layer) || hers.contains(&item.part.id)
}

struct Small {
    id: u32,
    pos: Vec<V3>,
    normal: Vec<V3>,
    tendon: Vec<f32>,
    tris: Vec<[u32; 3]>,
}

/// Steps per metre of the position grid. Half a millimetre is below a pixel when the whole body is
/// in view.
const GRID: f64 = 2048.0;

/// How much the points fall short of the bounds, on the worst side.
fn shorter(whole: &Bounds, pos: &[V3]) -> f64 {
    let b = Bounds::of(pos);
    (0..3)
        .map(|i| (whole.hi[i] - b.hi[i]).max(b.lo[i] - whole.lo[i]))
        .fold(0.0, f64::max)
}

/// `steps`: of the position grid, per metre.
fn reduce(item: &Item, error: f64, steps: f64) -> Small {
    let g = &item.geometry;
    let mut full = Tri {
        pos: g.pos.clone(),
        tris: g.tris.clone(),
        tag: vec![0; g.tris.len()],
    };
    full.clean();
    // The skin covers most of the picture: finer, and without its inner side, which would show
    // through where the two come closer than the error.
    let skin = item.part.name == "Skin";
    if item.part.id == "FJ2810" {
        full = crate::check::outer(&full);
        full.clean();
    }
    // The female skin is a second one in the first download, seen only after a switch: coarser, still
    // below a pixel.
    let error = match item.part.id.as_str() {
        "FJ2810" => error * 0.45,
        _ if skin => error * 0.9,
        _ => error,
    };
    let whole = Bounds::of(&full.pos);
    let size = dist(whole.lo, whole.hi);
    // Specks below a pixel only cost bytes, as long as the part has more than specks.
    let mut keep = vec![];
    for piece in full.pieces() {
        let b = Bounds::of(&full.subset(&piece).pos);
        // Nearer than the overview they can be seen.
        if error <= MIDDLE[0].2 || dist(b.lo, b.hi) > 0.0015_f64.min(size * 0.2) {
            keep.extend(piece);
        }
    }
    let base = if keep.is_empty() {
        full.clone()
    } else {
        full.subset(&keep)
    };
    // A thin part can lose its ends: then try again, finer.
    let (mut error, mut thin, mut steps) = (error, 0.7, steps);
    let mut small = loop {
        let limit = Limit {
            error,
            edge: 0.12,
            thin,
        };
        let mut small = simplify(&base, limit);
        for x in small.pos.iter_mut().flatten() {
            *x = (*x * steps).round() / steps;
        }
        small.clean();
        if small.tris.is_empty() || shorter(&whole, &small.pos) < 0.0025 || error < 0.000_1 {
            break small;
        }
        (error, thin, steps) = (error * 0.5, thin * 0.5, steps * 2.0);
    };
    if small.tris.is_empty() {
        small = base.clone();
    }
    // No creases: at a pixel per millimetre nobody sees them, and each one doubles vertices.
    let s = shade(&small, &full, std::f64::consts::PI);
    let tree = Bvh::new(
        &g.pos,
        &(0..g.pos.len() as u32).map(|i| [i; 3]).collect::<Vec<_>>(),
    );
    let tendon = s
        .pos
        .iter()
        .map(|p| {
            tree.closest(*p, 1.0)
                .map_or(0.0, |h| g.tendon[h.triangle as usize])
        })
        .collect();
    Small {
        id: item.id,
        pos: s.pos,
        normal: s.normal,
        tendon,
        tris: s.tris,
    }
}

/// OCS1: magic, part count, (id, vertices, indices) per part, vertices, indices.
fn encode(parts: &[Small]) -> Vec<u8> {
    let mut out = b"OCS1".to_vec();
    out.extend((parts.len() as u32).to_le_bytes());
    for p in parts {
        for x in [p.id, p.pos.len() as u32, p.tris.len() as u32 * 3] {
            out.extend(x.to_le_bytes());
        }
    }
    for p in parts {
        for i in 0..p.pos.len() {
            // Coarse normals and tendon shares are enough here, and they compress.
            let n = p.normal[i].map(|x| (x * 63.0).round() / 63.0);
            let w = (p.tendon[i] * 15.0).round() / 15.0;
            vertex(p.pos[i], n, w, p.id, &mut out);
        }
    }
    let mut base = 0u32;
    for p in parts {
        for v in p.tris.iter().flatten() {
            out.extend((v + base).to_le_bytes());
        }
        base += p.pos.len() as u32;
    }
    out
}

/// The parts of an overview file with their pick ids, for a picture of it.
pub fn read(path: &Path) -> Result<Vec<(u32, Geometry)>> {
    let data = crate::manifest::gunzip(&fs::read(path)?)?;
    let word = |at: usize| -> Result<usize> {
        let b = data.get(at..at + 4).ok_or("short overview file")?;
        Ok(u32::from_le_bytes(b.try_into()?) as usize)
    };
    if data.get(..4) != Some(b"OCS1") {
        return Err("not an overview file".into());
    }
    let count = word(4)?;
    let sizes: Vec<[usize; 3]> = (0..count)
        .map(|k| Ok([word(8 + k * 12)?, word(12 + k * 12)?, word(16 + k * 12)?]))
        .collect::<Result<_>>()?;
    let mut v = 8 + count * 12;
    let mut i = v + sizes.iter().map(|s| s[1] * STRIDE).sum::<usize>();
    let (mut out, mut base) = (vec![], 0);
    for [id, vertices, indices] in sizes {
        let mut g = Geometry::default();
        for x in data[v..v + vertices * STRIDE].as_chunks::<STRIDE>().0 {
            let f = |k: usize| f64::from(f32::from_le_bytes([x[k], x[k + 1], x[k + 2], x[k + 3]]));
            let n = |k: usize| f64::from(i16::from_le_bytes([x[k], x[k + 1]])) / 32767.0;
            g.pos.push([f(0), f(4), f(8)]);
            g.normal.push([n(12), n(14), n(16)]);
            g.tendon.push(n(18) as f32);
        }
        for k in (i..i + indices * 4).step_by(12) {
            let t = [word(k)?, word(k + 4)?, word(k + 8)?];
            g.tris.push(t.map(|x| (x - base) as u32));
        }
        v += vertices * STRIDE;
        i += indices * 4;
        base += vertices;
        out.push((id as u32, g));
    }
    Ok(out)
}

/// Every survey vertex must lie on its own part, and every part must keep its extent.
fn check(items: &[&Item], data: &[u8], error: f64) -> Result<()> {
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let count = word(4);
    if count != items.len() {
        return Err(format!("{count} parts, expected {}", items.len()).into());
    }
    let mut at = 8 + count * 12;
    for (k, item) in items.iter().enumerate() {
        let (id, vertices) = (word(8 + k * 12), word(12 + k * 12));
        if id != item.id as usize {
            return Err(format!("part {id} is out of order").into());
        }
        let g = &item.geometry;
        let tree = Bvh::new(&g.pos, &g.tris);
        let mut pos = vec![];
        for v in data[at..at + vertices * STRIDE].as_chunks::<STRIDE>().0 {
            let f = |i: usize| f64::from(f32::from_le_bytes([v[i], v[i + 1], v[i + 2], v[i + 3]]));
            let p = [f(0), f(4), f(8)];
            let d = tree.closest(p, 1.0).map_or(1.0, |h| h.distance);
            if word(at + pos.len() * STRIDE + 20) != id || d > error * 4.0 + 0.0005 {
                return Err(format!(
                    "{}: a vertex lies {:.2} mm from its part",
                    item.part.id,
                    d * 1000.0
                )
                .into());
            }
            pos.push(p);
        }
        let [lo, hi] = item.part.bounds;
        let lost = shorter(&Bounds { lo, hi }, &pos);
        if lost > 0.004 {
            return Err(format!("{}: {:.1} mm shorter", item.part.id, lost * 1000.0).into());
        }
        at += vertices * STRIDE;
    }
    Ok(())
}

/// Name, whether it holds the layers of the first view, and the error limit in metres.
const TIERS: [(&str, bool, f64); 2] = [("home", true, 0.0011), ("systems", false, 0.001)];

/// The level between the overview and the full models: file, layer, and metres that the outline may
/// be off, half a pixel where the whole body fills a sharp screen. `MIDDLE` in `oculum-mesh`.
/// Then the metres that 99 % of the points of each single part have to keep.
const MIDDLE: [(&str, usize, f64, f64); 2] = [("bones", 0, 0.000_5, 0.000_57), ("muscles", 1, 0.000_5, 0.000_7)];

/// Distances of the full model from a reduced one, in metres, smallest first.
fn lost(item: &Item, small: &Small) -> Vec<f64> {
    let tree = Bvh::new(&small.pos, &small.tris);
    let step = (item.geometry.pos.len() / 2_000).max(1);
    let mut far: Vec<f64> = item.geometry.pos.iter().step_by(step).map(|p| tree.closest(*p, 0.05).map_or(0.05, |h| h.distance)).collect();
    far.sort_by(f64::total_cmp);
    far
}
fn at(sorted: &[f64], share: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * share) as usize] * 1000.0
}

/// How much of a surface is tendon: the mean, and the share of the area where it is more than half.
fn tendon(pos: &[V3], tendon: &[f32], tris: &[[u32; 3]]) -> [f64; 2] {
    let (mut area, mut mean, mut most) = (0.0, 0.0, 0.0);
    for t in tris {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let size = len(cross(sub(b, a), sub(c, a)));
        let share = t.iter().map(|&i| f64::from(tendon[i as usize])).sum::<f64>() / 3.0;
        area += size;
        mean += size * share;
        if share > 0.5 {
            most += size;
        }
    }
    [mean / area.max(1e-30), most / area.max(1e-30)]
}
/// Both shares of a reduced muscle may differ by so much from the full model.
const TENDON: f64 = 0.05;
fn pale(item: &Geometry, small: (&[V3], &[f32], &[[u32; 3]])) -> f64 {
    let (a, b) = (tendon(&item.pos, &item.tendon, &item.tris), tendon(small.0, small.1, small.2));
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

pub fn middle(web: &Path) -> Result<()> {
    let items = parts(web, false)?;
    for (name, layer, error, most) in MIDDLE {
        let own: Vec<&Item> = items.iter().filter(|i| i.layer == layer).collect();
        // Small and thin parts lose more than the limit says: these again, finer, until 99 % of
        // their points are right.
        let made: Vec<(Small, Vec<f64>, f64, u32)> = own
            .par_iter()
            .map(|i| {
                let (mut limit, mut rounds, mut first) = (error, 0, None);
                loop {
                    let small = reduce(i, limit, GRID * 4.0);
                    let far = lost(i, &small);
                    let worst = at(&far, 0.99);
                    let before = *first.get_or_insert(worst);
                    let right = worst <= most * 1000.0 && pale(&i.geometry, (&small.pos, &small.tendon, &small.tris)) <= TENDON * 0.9;
                    if right || rounds == 8 {
                        if !right {
                            // It cannot be reduced: as it is.
                            let g = &i.geometry;
                            let whole = Small { id: i.id, pos: g.pos.clone(), normal: g.normal.clone(), tendon: g.tendon.clone(), tris: g.tris.clone() };
                            break (whole, vec![0.0], before, rounds);
                        }
                        break (small, far, before, rounds);
                    }
                    (limit, rounds) = (limit * 0.8, rounds + 1);
                }
            })
            .collect();
        let mut order: Vec<usize> = (0..own.len()).collect();
        order.sort_by(|a, b| made[*b].2.total_cmp(&made[*a].2));
        println!("{name}: {} of {} parts made finer; the worst at first, mm at 99 %, then now:", made.iter().filter(|m| m.3 > 0).count(), own.len());
        for &k in order.iter().take(12) {
            println!("  {:.2} -> {:.2}  {}", made[k].2, at(&made[k].1, 0.99), own[k].part.name);
        }
        let mut far: Vec<f64> = made.iter().flat_map(|m| m.1.iter().copied()).collect();
        far.sort_by(f64::total_cmp);
        let small: Vec<Small> = made.into_iter().map(|m| m.0).collect();
        let data = encode(&small);
        check(&own, &data, error)?;
        let packed = gzip(&data)?;
        println!(
            "middle-{name}: {} triangles of {}, {} bytes, off {:.2} / {:.2} / {:.2} / {:.2} mm (half, 90 %, 99 %, all)",
            small.iter().map(|s| s.tris.len()).sum::<usize>(),
            own.iter().map(|i| i.geometry.tris.len()).sum::<usize>(),
            packed.len(),
            at(&far, 0.5),
            at(&far, 0.9),
            at(&far, 0.99),
            at(&far, 1.0)
        );
        fs::write(web.join(format!("anatomy/middle-{name}.mesh")), packed)?;
    }
    Ok(())
}

pub fn run(web: &Path) -> Result<()> {
    let items = parts(web, false)?;
    let anatomy = web.join("anatomy");
    let hers = group(web, "urinary:female")?;
    for (name, home, error) in TIERS {
        let own: Vec<&Item> = items.iter().filter(|i| first(i, &hers) == home).collect();
        let small: Vec<Small> = own.par_iter().map(|i| reduce(i, error, GRID)).collect();
        let data = encode(&small);
        check(&own, &data, error)?;
        let packed = gzip(&data)?;
        println!(
            "survey-{name}: {} parts, {} vertices, {} triangles, {} bytes",
            small.len(),
            small.iter().map(|s| s.pos.len()).sum::<usize>(),
            small.iter().map(|s| s.tris.len()).sum::<usize>(),
            packed.len()
        );
        fs::write(anatomy.join(format!("survey-{name}.mesh")), packed)?;
    }
    // The lungs' neighbours at full detail, so that view does not need whole layers.
    let wanted = group(web, "lung:context")?;
    let full: Vec<Small> = items
        .iter()
        .filter(|i| wanted.contains(&i.part.id))
        .map(|i| Small {
            id: i.id,
            pos: i.geometry.pos.clone(),
            normal: i.geometry.normal.clone(),
            tendon: i.geometry.tendon.clone(),
            tris: i.geometry.tris.clone(),
        })
        .collect();
    if full.len() != wanted.len() {
        return Err("a part of lung:context is missing".into());
    }
    let mut data = encode(&full);
    // Same vertices as the packs, byte for byte: undo the coarse normals of `encode`.
    let mut at = 8 + full.len() * 12;
    for s in &full {
        for i in 0..s.pos.len() {
            let mut v = vec![];
            vertex(s.pos[i], s.normal[i], s.tendon[i], s.id, &mut v);
            data[at..at + STRIDE].copy_from_slice(&v);
            at += STRIDE;
        }
    }
    fs::write(anatomy.join("respiratory-context.mesh"), gzip(&data)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_level_is_as_pale_as_the_full_muscles() {
        let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web");
        let items = parts(&web, false).unwrap();
        let small = read(&web.join("anatomy/middle-muscles.mesh")).unwrap();
        let mut pure = 0;
        for (id, g) in &small {
            let item = items.iter().find(|i| i.id == *id).unwrap();
            let off = pale(&item.geometry, (&g.pos, &g.tendon, &g.tris));
            assert!(off <= TENDON, "{}: tendon off by {off:.3}", item.part.name);
            pure += usize::from(tendon(&g.pos, &g.tendon, &g.tris)[0] > 0.95);
        }
        assert!(pure > 40, "only {pure} pure tendons");
        // Without the tendons it fails.
        let bare = small.iter().filter(|(id, g)| {
            let item = items.iter().find(|i| i.id == *id).unwrap();
            pale(&item.geometry, (&g.pos, &vec![0.0; g.pos.len()], &g.tris)) > TENDON
        });
        assert!(bare.count() > 200);
    }

    #[test]
    fn the_shipped_overviews_show_the_shipped_parts() {
        let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web");
        let items = parts(&web, false).unwrap();
        let hers = group(&web, "urinary:female").unwrap();
        for (name, home, error) in TIERS {
            let own: Vec<&Item> = items.iter().filter(|i| first(i, &hers) == home).collect();
            let file = web.join(format!("anatomy/survey-{name}.mesh"));
            let mut data = crate::manifest::gunzip(&fs::read(file).unwrap()).unwrap();
            check(&own, &data, error).unwrap();
            // A vertex 2 cm away belongs to another version of the part.
            let x = 8 + own.len() * 12;
            let moved = f32::from_le_bytes(data[x..x + 4].try_into().unwrap()) + 0.02;
            data[x..x + 4].copy_from_slice(&moved.to_le_bytes());
            assert!(check(&own, &data, error).is_err());
        }
    }
}
