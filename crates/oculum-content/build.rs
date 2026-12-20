//! Embeds every content pack under `apps/web/packs/<id>/` into the binary.
//!
//! A pack is a folder with a `pack.json` and optional `text/<lang>.json` files. Adding a folder
//! is all it takes to ship a pack: this script finds it, and `oculum_content::registry()` loads
//! it at first use. Packs load in `index.json` order when that file exists, then by folder name.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../apps/web/packs");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut out = String::from("pub(crate) static EMBEDDED: &[crate::pack::Embedded] = &[\n");
    for dir in pack_dirs(&root) {
        let id = dir.file_name().unwrap().to_string_lossy().into_owned();
        let mut texts: Vec<PathBuf> = std::fs::read_dir(dir.join("text"))
            .map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect())
            .unwrap_or_default();
        texts.retain(|p| p.extension().is_some_and(|e| e == "json"));
        texts.sort();
        let texts = texts
            .iter()
            .map(|p| {
                let lang = p.file_stem().unwrap().to_string_lossy();
                format!("({lang:?}, include_str!({:?}))", path(p))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(
            out,
            "    crate::pack::Embedded {{ folder: {id:?}, pack: include_str!({:?}), texts: &[{texts}] }},",
            path(&dir.join("pack.json"))
        );
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("embedded.rs");
    std::fs::write(dest, out).unwrap();
}

/// Pack folders in load order: `index.json` (a JSON array of folder names) first, then the rest.
fn pack_dirs(root: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    all.retain(|p| p.join("pack.json").is_file());
    all.sort();
    let order: Vec<String> = std::fs::read_to_string(root.join("index.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let rank = |p: &PathBuf| {
        let name = p.file_name().unwrap().to_string_lossy();
        order.iter().position(|o| *o == name).unwrap_or(usize::MAX)
    };
    all.sort_by_key(|p| rank(p));
    all
}

fn path(p: &Path) -> String {
    p.canonicalize().unwrap().to_string_lossy().into_owned()
}
