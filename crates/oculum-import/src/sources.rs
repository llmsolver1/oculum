//! Proves that everything in `apps/web` has a known source: each data file a licence entry, each
//! part a line in `data/parts.tsv`, and each dataset a digest in `detail/sources.json`.
use crate::{
    blend::Result,
    manifest::hex,
    pack::{self, Row},
    shipped::{Part, catalogue},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// Free for any use with credit. Nothing non-commercial and nothing without a licence.
const FREE: [&str; 6] = [
    "CC0-1.0",
    "CC-BY-4.0",
    "CC-BY-SA-3.0",
    "CC-BY-SA-4.0",
    "LicenseRef-PublicDomain",
    "MIT",
];
/// Files that hold data of the atlas. The rest is text and code.
const DATA: [&str; 10] = [
    "mesh", "surface", "bin", "vox", "ctz", "rgb", "idx", "gray", "gz", "glb",
];

/// Paths below `root` with `/`, without build output and hidden files.
fn walk(root: &Path, at: &Path, out: &mut Vec<String>) -> Result<()> {
    for f in fs::read_dir(at)? {
        let path = f?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || name == "dist" {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, out)?;
        } else {
            let rel = path.strip_prefix(root)?.to_str().ok_or("file name")?;
            out.push(rel.replace('\\', "/"));
        }
    }
    Ok(())
}

/// Resolve `..` in a path relative to a folder.
fn resolve(folder: &str, file: &str) -> String {
    let mut at: Vec<&str> = folder.split('/').collect();
    for step in file.split('/') {
        if step == ".." {
            at.pop();
        } else {
            at.push(step);
        }
    }
    at.join("/")
}

/// `*` stands for any part of one file name.
fn matches(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == path,
        Some((a, b)) => {
            path.len() >= a.len() + b.len()
                && path.starts_with(a)
                && path.ends_with(b)
                && !path[a.len()..path.len() - b.len()].contains('/')
        }
    }
}

fn json(path: &Path) -> Result<Value> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(serde_json::from_slice(&data).map_err(|e| format!("{}: {e}", path.display()))?)
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

/// Every data file is covered by a licence entry of a pack, and every mesh is in a manifest.
fn files(web: &Path, bad: &mut Vec<String>) -> Result<usize> {
    let mut all = vec![];
    walk(web, web, &mut all)?;
    let (mut licences, mut listed) = (vec![], BTreeSet::new());
    for path in &all {
        let Some((folder, name)) = path.rsplit_once('/') else {
            continue;
        };
        if name == "pack.json" {
            for l in list(&json(&web.join(path))?, "licences") {
                let spdx = l["spdx"].as_str().unwrap_or("").to_string();
                let named = l["attribution"].as_str().is_some_and(|a| !a.is_empty());
                for f in list(l, "files").filter_map(Value::as_str) {
                    licences.push((resolve(folder, f), spdx.clone(), named));
                }
            }
        }
        if name == "models.json" {
            let doc = json(&web.join(path))?;
            // The first manifest describes the files of the atlas itself.
            let root = if doc["order"] == 0 { "anatomy" } else { folder };
            let models = list(&doc, "sources").flat_map(|s| list(s, "models"));
            for m in models.chain(list(&doc, "composites")) {
                for f in std::iter::once(m).chain(list(m, "files")) {
                    for key in ["file", "surface"] {
                        let name = f[key].as_str().or_else(|| f[key]["file"].as_str());
                        listed.extend(name.map(|n| resolve(root, n)));
                    }
                }
            }
        }
    }
    let mut count = 0;
    for path in &all {
        let kind = path.rsplit('.').next().unwrap_or("");
        if !DATA.contains(&kind) {
            continue;
        }
        count += 1;
        let entry = licences.iter().find(|l| matches(&l.0, path));
        match entry {
            None => bad.push(format!("{path}: no licence entry")),
            Some((_, spdx, _)) if !FREE.contains(&spdx.as_str()) => {
                bad.push(format!("{path}: licence {spdx}"));
            }
            Some((_, _, false)) => bad.push(format!("{path}: nobody is credited")),
            _ => {}
        }
        if ["mesh", "surface"].contains(&kind) && !listed.contains(path) {
            bad.push(format!("{path}: in no manifest"));
        }
    }
    Ok(count)
}

/// The catalogue and the table name the same parts, with the same names and origins.
fn parts(shipped: &[Part], rows: &[&Row], bad: &mut Vec<String>) {
    let mut left: BTreeMap<&str, &Row> = rows.iter().map(|r| (r.id.as_str(), *r)).collect();
    for p in shipped {
        match left.remove(p.id.as_str()) {
            None => bad.push(format!("{} {}: not in parts.tsv", p.id, p.name)),
            Some(r) if r.source == "retired" => {
                bad.push(format!("{} {}: retired, but shipped", p.id, p.name));
            }
            Some(r) => {
                if r.name != p.name {
                    bad.push(format!(
                        "{}: {} is called {} in parts.tsv",
                        p.id, p.name, r.name
                    ));
                }
                if pack::origin(&r.source) != p.concept_id {
                    bad.push(format!("{} {}: credited to {}", p.id, p.name, p.concept_id));
                }
            }
        }
    }
    for r in left.values().filter(|r| r.source != "retired") {
        bad.push(format!("{} {}: missing", r.id, r.name));
    }
}

/// Everything found wrong, and how many files and parts were looked at.
pub fn check(web: &Path, table: &Path) -> Result<(Vec<String>, usize, BTreeMap<String, usize>)> {
    let mut bad = vec![];
    let count = files(web, &mut bad)?;
    let anatomy = web.join("anatomy");
    let rows = pack::table(table)?;
    let (extra, detail): (Vec<&Row>, Vec<&Row>) =
        rows.iter().partition(|r| r.id.starts_with("ZA-X-"));
    let mut origins: BTreeMap<String, usize> = BTreeMap::new();
    for (folder, own) in [("detail", detail), ("extras", extra)] {
        let shipped = catalogue(&anatomy.join(folder).join("catalog.json"))?;
        parts(&shipped, &own, &mut bad);
        for p in shipped {
            *origins.entry(p.concept_id).or_default() += 1;
        }
    }
    for p in catalogue(&anatomy.join("catalog.json"))? {
        let number = p.id.strip_prefix("FJ").map(|n| n.trim_end_matches('M'));
        if !number.is_some_and(|n| n.parse::<u32>().is_ok()) {
            bad.push(format!("{} {}: not a BodyParts3D id", p.id, p.name));
        }
        *origins.entry("BodyParts3D".into()).or_default() += 1;
    }
    let sources = json(&anatomy.join("detail/sources.json"))?;
    for (name, key) in [
        ("Z-Anatomy", "z-anatomy"),
        ("BodyParts3D", "bodyparts3d"),
        ("HuBMAP HRA", "hubmap-female"),
    ] {
        let s = &sources[key];
        let digest = s["sha256"].as_str().unwrap_or("");
        let free = s["license"].as_str().is_some_and(|l| FREE.contains(&l));
        if origins.contains_key(name) && (digest.len() != 64 || !free || s["url"].is_null()) {
            bad.push(format!(
                "sources.json: {key} needs url, sha256 and a free licence"
            ));
        }
    }
    Ok((bad, count, origins))
}

/// Refuse an original that is not the one the attribution names.
pub fn original(web: &Path, key: &str, file: &Path) -> Result<()> {
    let sources = json(&web.join("anatomy/detail/sources.json"))?;
    let s = &sources[key];
    let want = s["unpacked"]["sha256"].as_str().or(s["sha256"].as_str());
    if want != Some(hex(&fs::read(file)?).as_str()) {
        return Err(format!("{} is not the {key} file in sources.json", file.display()).into());
    }
    Ok(())
}

pub fn run(web: &Path, table: &Path) -> Result<()> {
    let (bad, files, origins) = check(web, table)?;
    println!("{files} data files with a licence entry");
    for (name, n) in origins {
        println!("{n} parts from {name}");
    }
    bad.iter().for_each(|b| println!("  {b}"));
    if bad.is_empty() {
        println!("every file and part has a known source");
        return Ok(());
    }
    Err(format!("{} without a known source", bad.len()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_shipped_has_a_known_source() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let web = root.join("../../apps/web");
        let (bad, files, origins) = check(&web, &root.join("data/parts.tsv")).unwrap();
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        assert!(files > 100 && origins["Z-Anatomy"] > 3000 && origins["BodyParts3D"] > 2234);
    }

    #[test]
    fn a_foreign_part_or_file_is_found() {
        assert_eq!(
            resolve("packs/credits", "../../anatomy/a.mesh"),
            "anatomy/a.mesh"
        );
        assert!(matches("anatomy/*.mesh", "anatomy/a.mesh"));
        assert!(!matches("anatomy/*.mesh", "anatomy/detail/a.mesh"));
        let row = |id: &str, source: &str| Row {
            id: id.into(),
            name: "Femur".into(),
            source: source.into(),
            layer: 0,
            concept: None,
        };
        let part = |id: &str| Part {
            id: id.into(),
            name: "Femur".into(),
            concept_id: "Z-Anatomy".into(),
            bounds: [[0.0; 3]; 2],
            layer: 0,
            vertex_count: 0,
            index_count: 0,
            region: None,
        };
        let rows = [
            row("a", "object Femur.l"),
            row("b", "retired"),
            row("c", "hra VH_F_femur"),
            row("d", "object Femur.r"),
        ];
        let rows: Vec<&Row> = rows.iter().collect();
        let mut bad = vec![];
        parts(
            &[part("a"), part("b"), part("c"), part("e")],
            &rows,
            &mut bad,
        );
        let bad = bad.join("\n");
        for say in [
            "b Femur: retired",
            "c Femur: credited",
            "e Femur: not in",
            "d Femur: missing",
        ] {
            assert!(bad.contains(say), "{say}\n{bad}");
        }
        assert_eq!(bad.lines().count(), 4);
    }
}
