//! Matches shipped parts to objects of the original by name and by distance.
use crate::{atlas::*, blend::Result, bvh::Bvh, curve, geom::*, shipped};
use rayon::prelude::*;
use std::{fmt::Write, fs, path::Path};

pub const LAYERS: [&str; 16] = [
    "skeletal",
    "muscular",
    "connective",
    "arterial",
    "venous",
    "cardiac",
    "nervous",
    "respiratory",
    "digestive",
    "urinary",
    "endocrine",
    "lymphatic",
    "sensory",
    "reproductive",
    "attachments",
    "peripheral",
];
/// File name of a layer, in `detail` below 16 and in `extras` from there.
pub fn layer_name(layer: usize) -> &'static str {
    LAYERS.get(layer).unwrap_or_else(|| &EXTRAS[layer - 16])
}
pub const EXTRAS: [&str; 9] = [
    "dermatomes",
    "territories",
    "female",
    "ear",
    "pelvis",
    "female-skin",
    "female-arteries",
    "female-veins",
    "female-nerves",
];

/// Names compare without case, side suffix, brackets around the whole name or copy numbers.
fn plain(s: &str) -> String {
    let s = s.trim().to_lowercase().replace(['(', ')'], " ");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every catalogue name an object can have.
fn titles(o: &str) -> Vec<String> {
    let (stem, suffix) = o.rsplit_once('.').unwrap_or((o, ""));
    let side = match suffix.chars().last() {
        Some('l') => "left ",
        Some('r') => "right ",
        _ => "",
    };
    let kind = suffix.chars().next();
    match suffix {
        "l" | "r" => vec![plain(&format!("{side}{stem}"))],
        _ if suffix.len() <= 3 && !side.is_empty() && matches!(kind, Some('o' | 'e')) => {
            let word = if kind == Some('o') {
                "origin"
            } else {
                "insertion"
            };
            vec![plain(&format!("{word} · {side}{stem}"))]
        }
        _ => vec![plain(o)],
    }
}

/// Mean and largest distance from `from`'s vertices to the surface `to`, in mm.
pub fn gap(from: &[V3], to: &Bvh, samples: usize) -> (f64, f64) {
    let step = (from.len() / samples).max(1);
    let d: Vec<f64> = from
        .iter()
        .step_by(step)
        .map(|p| to.closest(*p, 0.05).map_or(50.0, |h| h.distance * 1000.0))
        .collect();
    let sum: f64 = d.iter().sum();
    (
        sum / d.len().max(1) as f64,
        d.into_iter().fold(0.0, f64::max),
    )
}

struct Source {
    name: String,
    tree: Bvh,
    pos: Vec<V3>,
    bounds: Bounds,
    tris: usize,
    bone: bool,
}

pub fn run(objects: &[Object], base: &Path, out: &Path) -> Result<()> {
    let tubes = curve::Detail {
        error: 0.000_05,
        min_sides: 8,
        max_sides: 24,
    };
    let sources: Vec<Source> = objects
        .iter()
        .map(|o| {
            let bone = o.collections.iter().any(|c| c.starts_with("1:"));
            (o.name.clone(), bone, o.mesh(Level::Render, tubes).0)
        })
        .collect::<Vec<_>>()
        .into_par_iter()
        .filter(|(_, _, p)| !p.faces.is_empty())
        .map(|(name, bone, p)| {
            let tris = p.triangles();
            Source {
                name,
                tree: Bvh::new(&p.pos, &tris),
                bounds: Bounds::of(&p.pos),
                tris: tris.len(),
                bone,
                pos: p.pos,
            }
        })
        .collect();
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::default();
    for (i, s) in sources.iter().enumerate() {
        for t in titles(&s.name) {
            by_name.entry(t).or_default().push(i);
        }
    }
    let mut rows = String::from(
        "id\tname\ttris\tsource\tsource tris\thow\tto source mean\tmax\tback mean\tmax\n",
    );
    let groups = [("detail", 0usize, &LAYERS[..]), ("extras", 16, &EXTRAS[..])];
    for (folder, first, files) in groups {
        let parts = shipped::catalogue(&base.join(folder).join("catalog.json"))?;
        for (k, file) in files.iter().enumerate() {
            let own: Vec<_> = parts.iter().filter(|p| p.layer == first + k).collect();
            if own.is_empty() {
                continue;
            }
            let path = base.join(folder).join(format!("{file}.mesh"));
            let meshes = shipped::mesh(&path, &own)?;
            let lines: Vec<String> = own
                .par_iter()
                .zip(meshes)
                .map(|(p, g)| {
                    let score = |i: usize| gap(&g.pos, &sources[i].tree, 60).0;
                    let best = |ids: &mut dyn Iterator<Item = usize>| {
                        ids.map(|i| (score(i), i))
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                    };
                    let named = by_name
                        .get(&plain(&p.name))
                        .and_then(|v| best(&mut v.iter().copied()));
                    // Without a good name match, look at everything nearby.
                    let near = || {
                        let b = Bounds::of(&g.pos);
                        best(&mut (0..sources.len()).filter(|&i| {
                            let s = &sources[i].bounds;
                            (0..3).all(|k| s.lo[k] < b.hi[k] + 0.003 && s.hi[k] > b.lo[k] - 0.003)
                        }))
                    };
                    let (how, found) = match named {
                        Some(n) if n.0 < 1.5 => ("name", Some(n)),
                        Some(n) => match near() {
                            Some(m) if m.0 < n.0 * 0.5 => ("moved", Some(m)),
                            _ => ("name-far", Some(n)),
                        },
                        None => ("shape", near()),
                    };
                    // An attachment without an exact original is reported with its bone.
                    let bone = |m: &(f64, usize)| p.layer != 14 || m.0 < 0.03 || sources[m.1].bone;
                    let found = found
                        .filter(bone)
                        .or_else(|| best(&mut (0..sources.len()).filter(|&i| sources[i].bone)));
                    let Some((_, i)) = found else {
                        return format!(
                            "{}\t{}\t{}\t-\t0\tnone\t\t\t\t",
                            p.id,
                            p.name,
                            g.tris.len()
                        );
                    };
                    let s = &sources[i];
                    let to = gap(&g.pos, &s.tree, 400);
                    let back = gap(&s.pos, &Bvh::new(&g.pos, &g.tris), 400);
                    format!(
                        "{}\t{}\t{}\t{}\t{}\t{how}\t{:.2}\t{:.2}\t{:.2}\t{:.2}",
                        p.id,
                        p.name,
                        g.tris.len(),
                        s.name,
                        s.tris,
                        to.0,
                        to.1,
                        back.0,
                        back.1
                    )
                })
                .collect();
            for l in lines {
                writeln!(rows, "{l}")?;
            }
        }
    }
    fs::write(out, rows)?;
    Ok(())
}
