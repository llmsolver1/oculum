//! Resolve model sources once at build time. Existing catalogues use global pick ids.
//! Add-on catalogues use ids relative to the first part of their own source.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Component, Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    order: u32,
    sources: Vec<Source>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    catalog: String,
    credit: String,
    #[serde(default)]
    detail: bool,
    models: Vec<Model>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Model {
    slot: usize,
    layer: usize,
    visible_as: Option<usize>,
    file: String,
    surface: Option<String>,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Part {
    id: String,
    name: String,
    concept_id: String,
    bounds: [[f32; 3]; 2],
    layer: usize,
    vertex_count: usize,
    index_count: usize,
    #[serde(default)]
    pack: usize,
}

#[derive(Serialize)]
struct Catalog {
    parts: Vec<Part>,
    concepts: Vec<Value>,
}

fn checked(root: &Path, path: &str) -> PathBuf {
    assert!(
        Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    );
    let full = root.join(path);
    assert!(full.is_file(), "missing model asset {}", full.display());
    println!("cargo:rerun-if-changed={}", full.display());
    full
}

fn main() {
    let web = Path::new("../../apps/web");
    let packs = web.join("packs");
    println!("cargo:rerun-if-changed={}", packs.display());
    let mut manifests = vec![];
    for folder in fs::read_dir(&packs).unwrap() {
        let dir = folder.unwrap().path();
        let file = dir.join("models.json");
        if file.is_file() {
            let manifest: Manifest = serde_json::from_slice(&fs::read(&file).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            assert_eq!(manifest.schema, 1, "unsupported model schema");
            manifests.push((dir, manifest));
        }
    }
    manifests.sort_by_key(|(dir, m)| (m.order, dir.clone()));
    assert_eq!(manifests.iter().filter(|(_, m)| m.order == 0).count(), 1);
    let mut catalog = Catalog {
        parts: vec![],
        concepts: vec![],
    };
    let mut keys = BTreeSet::new();
    let mut slots = [false; 61]; // slots 61–63 are composite OCS1 files
    let mut defs = String::from("pub static MODELS: &[Model] = &[\n");
    for (dir, manifest) in manifests {
        let builtin = manifest.order == 0;
        let root = if builtin { web.join("anatomy") } else { dir };
        let prefix = root
            .strip_prefix(web)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        for source in manifest.sources {
            checked(&root, &source.credit);
            let path = checked(&root, &source.catalog);
            let mut raw: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            if raw.is_object() {
                assert!(
                    builtin && catalog.parts.is_empty(),
                    "only the base catalogue owns the concept tree"
                );
                catalog.concepts = serde_json::from_value(raw["concepts"].take()).unwrap();
                raw = raw["parts"].take();
            }
            let mut parts: Vec<Part> = serde_json::from_value(raw).unwrap();
            let base = if builtin { 0 } else { catalog.parts.len() };
            let mut layers = BTreeSet::new();
            for model in &source.models {
                let slot = model.slot;
                assert!(
                    slot < slots.len() && !slots[slot],
                    "invalid or duplicate mesh slot {slot}"
                );
                slots[slot] = true;
                assert!(layers.insert(model.layer), "ambiguous source layer");
                let layer = model.visible_as.unwrap_or(model.layer);
                assert!(layer < 19);
                let mesh = checked(&root, &model.file);
                assert_eq!(mesh.extension().unwrap(), "mesh");
                let file = format!("{prefix}/{}", model.file);
                let surface = model.surface.as_ref().map(|s| {
                    assert_eq!(checked(&root, s).extension().unwrap(), "surface");
                    format!("{prefix}/{s}")
                });
                let (vertices, indices) = parts
                    .iter()
                    .filter(|p| p.layer == model.layer)
                    .fold((0, 0), |(v, i), p| (v + p.vertex_count, i + p.index_count));
                assert!(
                    vertices > 0 && indices > 0 && indices % 3 == 0,
                    "empty or invalid mesh {file}"
                );
                defs.push_str(&format!(
                    "Model {{slot:{slot},layer:{layer},file:{file:?},surface:{surface:?},vertices:{vertices},indices:{indices},primary:{},detail:{},id_base:{base}}},\n",
                    model.primary, source.detail
                ));
            }
            for p in &mut parts {
                assert!(
                    !p.id.is_empty() && keys.insert(p.id.clone()),
                    "duplicate part {}",
                    p.id
                );
                let model = source
                    .models
                    .iter()
                    .find(|m| m.layer == p.layer)
                    .unwrap_or_else(|| panic!("no model for part {}", p.id));
                p.pack = model.slot;
                p.layer = model.visible_as.unwrap_or(p.layer);
            }
            catalog.parts.extend(parts);
        }
    }
    defs.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("models.rs"), defs).unwrap();
    fs::write(
        out.join("catalog.json"),
        serde_json::to_vec(&catalog).unwrap(),
    )
    .unwrap();
}
