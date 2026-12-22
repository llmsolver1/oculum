//! Builds the detail packs, their catalogue and the manifest entries.
use crate::{
    atlas,
    blend::{Blend, Result},
    bp3d::Archive,
    compare::layer_name,
    curve,
    geom::*,
    hra::Atlas,
    manifest::gunzip,
    recipe::{CREASE, Library, Made, TENDON},
    shipped::{self, Geometry, Part, STRIDE},
    tri::{Limit, Shaded, Tri, shade, simplify},
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write as _, fs, io::Write, path::Path};

/// One part, ready to write.
#[derive(Clone, Serialize, Deserialize)]
pub struct Ready {
    pub part: Part,
    pub mesh: Shaded,
    /// 0 to 1 per vertex.
    pub tendon: Vec<f32>,
    /// Largest distance from an original point to the packed surface, in mm.
    pub off: f64,
    pub detailed: usize,
}

pub struct Row {
    pub id: String,
    pub name: String,
    pub source: String,
    pub layer: usize,
    /// Replaces the name of the dataset in the catalogue.
    pub concept: Option<String>,
}

/// ZA-<layer>-<n>, or ZA-X-<layer>-<n> for the extras.
fn layer_of(id: &str) -> Result<usize> {
    let at = if id.starts_with("ZA-X-") { 2 } else { 1 };
    Ok(id.split('-').nth(at).ok_or("bad part id")?.parse()?)
}

fn recipes(rows: &[Row]) -> std::collections::HashMap<String, String> {
    rows.iter()
        .map(|r| (r.id.clone(), r.source.clone()))
        .collect()
}

pub fn table(path: &Path) -> Result<Vec<Row>> {
    fs::read_to_string(path)?
        .lines()
        .skip(1)
        .map(|l| {
            let w: Vec<&str> = l.split('\t').collect();
            let [id, name, source, ..] = w[..] else {
                return Err(format!("bad row: {l}").into());
            };
            Ok(Row {
                id: id.into(),
                name: name.into(),
                source: source.into(),
                layer: layer_of(id)?,
                concept: None,
            })
        })
        .collect()
}

/// How far a packed surface may lie from the detailed one, in metres.
#[derive(Clone, Copy, PartialEq)]
struct Fineness {
    /// Share of the part's size. An opened part fills the screen, so 0.0005 is half a pixel.
    share: f64,
    least: f64,
    most: f64,
    /// Share of a thin piece's own thickness.
    thin: f64,
}

const FINE: Fineness = Fineness {
    share: 0.0004,
    least: 0.000_015,
    most: 0.000_12,
    thin: 0.1,
};

fn fineness(row: &Row) -> Fineness {
    let base = !row.id.starts_with("ZA-");
    match row.layer {
        // Reference copies, shown only in the library. Skin and urinary organs are the real ones.
        l if base && l != 9 && l != 14 => Fineness {
            share: 0.0014,
            least: 0.000_06,
            most: 0.0004,
            thin: 0.25,
        },
        _ if base => FINE,
        1 => Fineness {
            share: 0.0005,
            least: 0.000_03,
            most: 0.000_15,
            thin: 0.12,
        },
        // Gyri and nuclei are seen together, not one by one.
        // The tracts of the cord are thin and long: there the thickness decides.
        6 if !row.name.contains("lens") => Fineness {
            share: 0.001,
            least: 0.000_04,
            most: 0.000_12,
            thin: 0.05,
        },
        // The eye is shown larger than anything else.
        12 | 6 => Fineness {
            least: 0.000_005,
            ..FINE
        },
        14 => Fineness {
            share: 0.0008,
            least: 0.000_05,
            most: 0.000_12,
            thin: 0.25,
        },
        _ => FINE,
    }
}

fn body(made: &Made, lit: bool, fine: Fineness) -> (Tri, Tri) {
    let Fineness {
        share,
        least,
        most,
        thin,
    } = fine;
    let b = Bounds::of(&made.mesh.pos);
    let error = (dist(b.lo, b.hi) * share).clamp(least, most);
    if !made.lines.is_empty() {
        let mut t = Tri::default();
        for l in &made.lines {
            let widest = l.points.iter().map(|p| p.radius).fold(0.0, f64::max);
            let detail = curve::Detail {
                // Small vessels need a tighter limit to stay round, down to 30 micrometres.
                error: error.min((widest * 0.2).max(0.000_03)),
                min_sides: if widest < 0.0003 { 5 } else { 6 },
                max_sides: 28,
            };
            let mut l = l.clone();
            l.simplify(detail.error * 0.5);
            t.append(&crate::recipe::to_tri(&l.tube(detail), |_| 0));
        }
        return (t, made.mesh.clone());
    }
    let mut fine = made.mesh.clone();
    let mut facets = fine.facet_error(CREASE);
    let mut levels = 0;
    while facets > error && levels < 2 && fine.tris.len() << (2 * levels + 2) < 600_000 {
        levels += 1;
        facets /= 4.0;
    }
    fine.refine(levels, CREASE);
    let coarse = simplify(
        &fine,
        Limit {
            error,
            // The heart carries its lighting per vertex.
            edge: if lit { 0.003 } else { 0.03 },
            thin,
        },
    );
    (coarse, fine)
}

/// Tendon share per vertex, with a soft change over a few millimetres at the junction.
fn tendon(mesh: &Shaded) -> Vec<f32> {
    let is = |t: usize| mesh.tag[t] == TENDON;
    let (mut any, mut all) = (vec![false; mesh.pos.len()], vec![true; mesh.pos.len()]);
    for (i, t) in mesh.tris.iter().enumerate() {
        for v in t {
            any[*v as usize] |= is(i);
            all[*v as usize] &= is(i);
        }
    }
    let line: Vec<V3> = (0..mesh.pos.len())
        .filter(|&v| any[v] && !all[v])
        .map(|v| mesh.pos[v])
        .collect();
    if line.is_empty() {
        return any.iter().map(|a| f32::from(u8::from(*a))).collect();
    }
    let points: Vec<[u32; 3]> = (0..line.len() as u32).map(|i| [i; 3]).collect();
    let tree = crate::bvh::Bvh::new(&line, &points);
    (0..mesh.pos.len())
        .map(|v| {
            let d = tree.closest(mesh.pos[v], 0.02).map_or(0.02, |h| h.distance);
            let d = if any[v] { d } else { -d };
            let t = (d / 0.008 + 0.5).clamp(0.0, 1.0);
            (t * t * (3.0 - 2.0 * t)) as f32
        })
        .collect()
}

/// Body region by position. The arms hang beside the trunk.
fn region(b: &Bounds, heart: bool) -> &'static str {
    let c = b.centre();
    let side = c[0].abs();
    if heart {
        "heart"
    } else if c[1] > 1.425 {
        "head"
    } else if side > 0.19 && c[1] < 0.885 {
        "hand"
    } else if side > 0.155 && c[1] > 0.8 {
        "arm"
    } else if c[1] < 0.1 {
        "foot"
    } else if c[1] < 0.9 && b.hi[1] < 1.0 && b.lo[1] < 0.8 {
        "leg"
    } else {
        "trunk"
    }
}

/// Order triangles so neighbours follow each other, then number vertices by first use.
/// Both the GPU cache and gzip profit.
fn order(m: &mut Shaded, tendon: &mut Vec<f32>) {
    let mut fan = vec![vec![]; m.pos.len()];
    for (i, t) in m.tris.iter().enumerate() {
        for v in t {
            fan[*v as usize].push(i as u32);
        }
    }
    let mut done = vec![false; m.tris.len()];
    let mut tris = Vec::with_capacity(m.tris.len());
    let mut tag = Vec::with_capacity(m.tris.len());
    for seed in 0..m.tris.len() {
        let mut queue = std::collections::VecDeque::from([seed as u32]);
        while let Some(t) = queue.pop_front() {
            if std::mem::replace(&mut done[t as usize], true) {
                continue;
            }
            tris.push(m.tris[t as usize]);
            tag.push(m.tag[t as usize]);
            for v in m.tris[t as usize] {
                queue.extend(fan[v as usize].iter().filter(|n| !done[**n as usize]));
            }
        }
    }
    let mut to = vec![u32::MAX; m.pos.len()];
    let (mut pos, mut normal, mut paint) = (vec![], vec![], vec![]);
    for v in tris.iter_mut().flatten() {
        let i = *v as usize;
        if to[i] == u32::MAX {
            to[i] = pos.len() as u32;
            pos.push(m.pos[i]);
            normal.push(m.normal[i]);
            paint.push(tendon[i]);
        }
        *v = to[i];
    }
    *m = Shaded {
        pos,
        normal,
        tris,
        tag,
    };
    *tendon = paint;
}

/// Positions on a grid of 2^-16 m (15 micrometres). The unused bits compress away.
fn grid(x: f64) -> f64 {
    (x * 65536.0).round() / 65536.0
}

/// Where a part's shape comes from, as the catalogue names it.
pub fn origin(recipe: &str) -> &'static str {
    match recipe.split(' ').next() {
        Some("bp3d" | "skin") => "BodyParts3D",
        Some("hra") => "HuBMAP HRA",
        // Modelled here, because no open source has them.
        Some("strip" | "drape" | "tube") => "OCULUM",
        _ => "Z-Anatomy",
    }
}

fn concept(row: &Row) -> String {
    let own = row.concept.clone();
    own.unwrap_or_else(|| origin(&row.source).into())
}

pub fn finish(row: &Row, made: Made, heart: bool) -> Result<Ready> {
    let layer = row.layer;
    let (coarse, fine) = body(&made, crate::heart::drawn(&row.id), fineness(row));
    let mut mesh = shade(&coarse, &fine, CREASE);
    let off = {
        let tree = crate::bvh::Bvh::new(&coarse.pos, &coarse.tris);
        crate::compare::gap(&made.mesh.pos, &tree, 4000).1
    };
    let mut w = if layer == 1 {
        tendon(&mesh)
    } else {
        vec![0.0; mesh.pos.len()]
    };
    mesh.pos.iter_mut().for_each(|p| *p = p.map(grid));
    order(&mut mesh, &mut w);
    let b = Bounds::of(&mesh.pos);
    Ok(Ready {
        part: Part {
            id: row.id.clone(),
            name: row.name.clone(),
            concept_id: concept(row),
            bounds: [b.lo, b.hi],
            layer,
            vertex_count: mesh.pos.len(),
            index_count: mesh.tris.len() * 3,
            region: Some(region(&b, heart).into()),
        },
        mesh,
        tendon: w,
        off,
        detailed: fine.tris.len(),
    })
}

pub fn gzip(data: &[u8]) -> Result<Vec<u8>> {
    let mut e = flate2::GzBuilder::new()
        .mtime(0)
        .write(vec![], flate2::Compression::best());
    e.write_all(data)?;
    Ok(e.finish()?)
}

/// The 24-byte vertex: position, normal with the tendon share in w, pick id.
pub fn vertex(p: V3, n: V3, w: f32, id: u32, out: &mut Vec<u8>) {
    for x in p {
        out.extend((x as f32).to_le_bytes());
    }
    // 11 of 16 bits: finer than the light can show, and it compresses.
    let q = |x: f64| ((x * 1023.0).round() * 32.0) as i16;
    for x in n {
        out.extend(q(x).to_le_bytes());
    }
    let w = (f64::from(w) * 255.0).round() / 255.0;
    out.extend(((w * 32767.0).round() as i16).to_le_bytes());
    out.extend(id.to_le_bytes());
}

fn encode(parts: &[(u32, &Ready)]) -> Result<Vec<u8>> {
    let (mut vs, mut is, mut base) = (vec![], vec![], 0u32);
    for (id, r) in parts {
        for i in 0..r.mesh.pos.len() {
            vertex(r.mesh.pos[i], r.mesh.normal[i], r.tendon[i], *id, &mut vs);
        }
        for v in r.mesh.tris.iter().flatten() {
            is.extend((v + base).to_le_bytes());
        }
        base += r.mesh.pos.len() as u32;
    }
    vs.extend(is);
    gzip(&vs)
}

fn priority(layer: usize, region: &str) -> u8 {
    match (layer, region) {
        (14, _) => 3,
        (_, "head" | "trunk" | "heart" | "body") => 0,
        (_, "arm" | "leg") => 1,
        _ => 2,
    }
}

/// Give a pack that follows the detail parts in the catalogue its new pick ids.
fn renumber(path: &Path, vertices: usize, first: usize) -> Result<()> {
    let mut data = gunzip(&fs::read(path)?)?;
    let now = u32::from_le_bytes([data[20], data[21], data[22], data[23]]);
    let shift = first as i64 - i64::from(now);
    if shift == 0 {
        return Ok(());
    }
    for v in data[..vertices * STRIDE].as_chunks_mut::<STRIDE>().0 {
        let id = u32::from_le_bytes([v[20], v[21], v[22], v[23]]);
        let id = u32::try_from(i64::from(id) + shift)?;
        v[20..].copy_from_slice(&id.to_le_bytes());
    }
    Ok(fs::write(path, gzip(&data)?)?)
}

/// Part of the cache key. Raise it when the geometry code changes.
const VERSION: u32 = 4;

/// Finished parts by recipe, so a rebuild only repeats what changed. The folder is optional.
struct Cache(Option<std::path::PathBuf>);

impl Cache {
    fn path(&self, row: &Row, heart: bool, code: &str) -> Option<std::path::PathBuf> {
        use sha2::{Digest, Sha256};
        let mut key = format!("{VERSION}|{}|{}|{}|{heart}", row.id, row.name, row.source);
        key.push_str(code);
        let f = fineness(row);
        if f != FINE {
            key.push_str(&format!("|{},{},{},{}", f.share, f.least, f.most, f.thin));
        }
        let hash: String = Sha256::digest(key)[..10]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Some(self.0.as_ref()?.join(format!("{hash}.json.gz")))
    }

    fn get(&self, row: &Row, heart: bool, code: &str) -> Option<Ready> {
        let data = fs::read(self.path(row, heart, code)?).ok()?;
        serde_json::from_slice(&gunzip(&data).ok()?).ok()
    }

    fn put(&self, row: &Row, heart: bool, code: &str, ready: &Ready) -> Result<()> {
        if let Some(path) = self.path(row, heart, code) {
            let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
            e.write_all(&serde_json::to_vec(ready)?)?;
            fs::write(path, e.finish()?)?;
        }
        Ok(())
    }
}

/// The original datasets.
pub struct Sources<'a> {
    pub blend: &'a Path,
    pub bp3d: &'a Path,
    pub hra: &'a Path,
}

/// Make single parts, for tuning: prints times and sizes and returns the packed parts.
pub fn try_parts(from: &Sources, parts: &Path, ids: &[&str]) -> Result<Vec<(Part, Geometry)>> {
    let file = Blend::open(from.blend)?;
    let objects = atlas::objects(&file);
    let archive = Archive::open(from.bp3d)?;
    let rows = table(parts)?;
    let library = Library::new(&objects, &archive, Atlas::open(from.hra)?, recipes(&rows))?;
    let mut out = vec![];
    for row in rows.iter().filter(|r| ids.contains(&r.id.as_str())) {
        let start = std::time::Instant::now();
        let made = library.make(&row.source)?;
        let (source, made_in) = (made.mesh.tris.len(), start.elapsed().as_millis());
        let r = finish(row, made, false)?;
        println!(
            "{} {}: source {source} in {made_in} ms, detailed {}, packed {} in {} ms, off {:.3} mm, {}",
            row.id,
            row.name,
            r.detailed,
            r.mesh.tris.len(),
            start.elapsed().as_millis() - made_in,
            r.off,
            r.part.region.as_deref().unwrap_or_default()
        );
        let g = Geometry {
            pos: r.mesh.pos,
            normal: r.mesh.normal,
            tendon: r.tendon,
            tris: r.mesh.tris,
        };
        out.push((r.part, g));
    }
    Ok(out)
}

/// Every part of the table that is not retired, and a line per part that failed.
fn make_all(from: &Sources, rows: &[Row]) -> Result<(Vec<Ready>, String)> {
    let file = Blend::open(from.blend)?;
    let objects = atlas::objects(&file);
    let archive = Archive::open(from.bp3d)?;
    let library = Library::new(&objects, &archive, Atlas::open(from.hra)?, recipes(rows))?;
    let hearts: std::collections::HashSet<&str> = objects
        .iter()
        .filter(|o| {
            o.collections
                .iter()
                .any(|c| c.contains("Cardiovascular system/Heart") || c.contains("Cardiac vessels"))
        })
        .map(|o| o.name.as_str())
        .collect();
    let cache = Cache(std::env::var_os("OCULUM_IMPORT_CACHE").map(Into::into));
    if let Some(folder) = &cache.0 {
        fs::create_dir_all(folder)?;
    }
    let one = |r: &Row| -> Result<Ready> {
        let name = r.source.strip_prefix("object ").unwrap_or("");
        let heart =
            hearts.contains(name.split("; ").next().unwrap_or("")) || r.id.starts_with("ZA-5-");
        let mut code = library
            .version(name.split("; ").next().unwrap_or(""))
            .to_string();
        // A part that uses another one changes with it.
        if let Some(other) = library.refers(&r.source) {
            code.push_str(other);
        }
        let code = code.as_str();
        let mut ready = match cache.get(r, heart, code) {
            Some(done) => done,
            None => {
                let ready = finish(r, library.make(&r.source)?, heart)?;
                cache.put(r, heart, code, &ready)?;
                ready
            }
        };
        ready.part.concept_id = concept(r);
        Ok(ready)
    };
    let results: Vec<(&Row, Result<Ready>)> = rows
        .par_iter()
        .filter(|r| r.source != "retired")
        .map(|r| (r, one(r)))
        .collect();
    let (mut ready, mut failed) = (vec![], String::new());
    for (row, r) in results {
        match r {
            Ok(r) => ready.push(r),
            Err(e) => writeln!(failed, "{}\t{}\t{}\t{e}", row.id, row.name, row.source)?,
        }
    }
    Ok((ready, failed))
}

pub fn run(from: &Sources, parts: &Path, web: &Path, report: &Path) -> Result<()> {
    for (key, file) in [
        ("z-anatomy", from.blend),
        ("bodyparts3d", from.bp3d),
        ("hubmap-female", from.hra),
    ] {
        crate::sources::original(web, key, file)?;
    }
    let rows = table(parts)?;
    let anatomy = web.join("anatomy");
    // The base layers are BodyParts3D as published. Their catalogue keeps its names and systems.
    let mut whole: Value = serde_json::from_slice(&fs::read(anatomy.join("catalog.json"))?)?;
    let old: Vec<Part> = serde_json::from_value(whole["parts"].take())?;
    let base = old.len();
    let mut all: Vec<Row> = old
        .iter()
        .map(|p| Row {
            id: p.id.clone(),
            name: p.name.clone(),
            source: format!("bp3d {}", p.id),
            layer: p.layer,
            concept: Some(p.concept_id.clone()),
        })
        .collect();
    all.extend(rows);
    let (mut plain, failed) = make_all(from, &all)?;
    let mut ready = plain.split_off(plain.partition_point(|r| !r.part.id.starts_with("ZA-")));
    if plain.len() != base {
        return Err(format!("a base part failed:\n{failed}").into());
    }
    let light = crate::heart::bake(&ready);
    // The table lists the detail parts first, then the extras.
    let mut extras = ready.split_off(ready.partition_point(|r| !r.part.id.starts_with("ZA-X-")));
    write_layers(&mut plain, &light, 0, 0, web)?;
    whole["parts"] = serde_json::to_value(plain.iter().map(|r| &r.part).collect::<Vec<_>>())?;
    fs::write(anatomy.join("catalog.json"), serde_json::to_vec(&whole)?)?;
    write_layers(&mut ready, &light, base, 1, web)?;
    crate::fibres::write(&ready, base, &anatomy.join("detail/fibres.bin"))?;
    let eye = shipped::catalogue(&anatomy.join("mr-eye.json"))?;
    let next = base + ready.len();
    let count = eye.iter().map(|p| p.vertex_count).sum();
    renumber(&anatomy.join("mr-eye.mesh"), count, next + 1)?;
    write_layers(&mut extras, &light, next + eye.len(), 3, web)?;
    let mut text = String::from("id\tname\ttriangles\tdetailed\toff mm\tregion\n");
    for (folder, list) in [("detail", &ready), ("extras", &extras)] {
        let catalogue: Vec<&Part> = list.iter().map(|r| &r.part).collect();
        let path = anatomy.join(folder).join("catalog.json");
        fs::write(path, serde_json::to_vec(&catalogue)?)?;
        for r in list {
            writeln!(
                text,
                "{}\t{}\t{}\t{}\t{:.3}\t{}",
                r.part.id,
                r.part.name,
                r.mesh.tris.len(),
                r.detailed,
                r.off,
                r.part.region.as_deref().unwrap_or("body")
            )?;
        }
    }
    fs::write(report, text)?;
    println!(
        "{} parts and {} extras, {} failed\n{failed}",
        ready.len(),
        extras.len(),
        failed.lines().count()
    );
    Ok(())
}

/// Regions below this many bytes join the layer's main file.
const SMALL: usize = 120_000;

fn write_layers(
    ready: &mut [Ready],
    light: &std::collections::HashMap<String, Vec<[u8; 4]>>,
    base: usize,
    source: usize,
    web: &Path,
) -> Result<()> {
    let folder = ["", "detail/", "", "extras/"][source];
    let detail = &web.join("anatomy").join(folder);
    let manifest = web.join("packs/geometry/models.json");
    let mut doc: Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    let models = doc["sources"][source]["models"]
        .as_array_mut()
        .ok_or("sources: base, detail, MR eye, extras")?;
    for m in models.iter_mut() {
        let layer = m["layer"].as_u64().ok_or("no layer")? as usize;
        // Layer 14 of the base source is the skin.
        let name = match (source, layer) {
            (0, 14) => "integumentary",
            _ => layer_name(layer),
        };
        // Join small regions first, so the file list is stable.
        let mut size: BTreeMap<String, usize> = BTreeMap::new();
        for r in ready.iter().filter(|r| r.part.layer == layer) {
            let bytes = r.mesh.pos.len() * 11 + r.mesh.tris.len() * 5;
            *size
                .entry(r.part.region.clone().unwrap_or_default())
                .or_default() += bytes;
        }
        let Some(main) = size.iter().max_by_key(|s| s.1).map(|s| s.0.clone()) else {
            return Err(format!("{name}: no parts").into());
        };
        for r in ready.iter_mut().filter(|r| r.part.layer == layer) {
            if size[r.part.region.as_deref().unwrap_or("")] < SMALL {
                r.part.region = Some(main.clone());
            }
        }
        size.retain(|_, s| *s >= SMALL);
        // The extras are views of their own: one file each.
        if size.len() < 2 || source != 1 {
            size = BTreeMap::from([(main.clone(), 0)]);
        }
        let whole = size.len() == 1;
        // Remove the files of the previous build of this layer.
        for f in fs::read_dir(detail)? {
            let path = f?.path();
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let ours = stem == name
                || source == 1 && stem.strip_prefix(name).is_some_and(|r| r.starts_with('-'));
            if ours
                && matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("mesh" | "surface")
                )
            {
                fs::remove_file(path)?;
            }
        }
        let mut files = vec![];
        for region in size.keys() {
            let own: Vec<(u32, &Ready)> = ready
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    r.part.layer == layer && (whole || r.part.region.as_ref() == Some(region))
                })
                .map(|(i, r)| ((base + i + 1) as u32, r))
                .collect();
            let file = if whole {
                format!("{name}.mesh")
            } else {
                format!("{name}-{region}.mesh")
            };
            let data = encode(&own)?;
            println!(
                "{file}: {} parts, {} triangles, {} bytes",
                own.len(),
                own.iter().map(|r| r.1.mesh.tris.len()).sum::<usize>(),
                data.len()
            );
            fs::write(detail.join(&file), data)?;
            let mut entry = json!({
                "file": format!("{folder}{file}"),
                "region": region,
                "priority": priority(layer, region),
            });
            // Lighting sidecar, in the vertex order of the mesh file.
            if own.iter().any(|(_, r)| light.contains_key(&r.part.id)) {
                let data: Vec<u8> = own
                    .iter()
                    .flat_map(|(_, r)| match light.get(&r.part.id) {
                        Some(l) => l.concat(),
                        None => [255, 0, 0, 0].repeat(r.mesh.pos.len()),
                    })
                    .collect();
                let file = file.replace(".mesh", ".surface");
                fs::write(detail.join(&file), gzip(&data)?)?;
                entry["surface"] = format!("{folder}{file}").into();
            }
            files.push(entry);
        }
        let mut row = json!({"slot": m["slot"], "layer": layer});
        if !m["visible_as"].is_null() {
            row["visible_as"] = m["visible_as"].clone();
        }
        if whole {
            row["file"] = files[0]["file"].clone();
            if let Some(s) = files[0].get("surface") {
                row["surface"] = s.clone();
            }
            for r in ready.iter_mut().filter(|r| r.part.layer == layer) {
                r.part.region = None;
            }
        } else {
            row["files"] = files.into();
        }
        if m["primary"] == true {
            row["primary"] = true.into();
        }
        *m = row;
    }
    fs::write(&manifest, serde_json::to_vec(&doc)?)?;
    Ok(())
}
