//! Resolve model sources once at build time. Existing catalogues use global pick ids.
//! Add-on catalogues use ids relative to the first part of their own source.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Component, Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    order: u32,
    sources: Vec<Source>,
    /// Files with their own part table (OCS1): the surveys, the middle level and the respiratory bundle.
    #[serde(default)]
    composites: Vec<Composite>,
    /// What only one of the two bodies has.
    #[serde(default)]
    sex: BTreeMap<String, Only>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Only {
    #[serde(default)]
    layers: Vec<usize>,
    parts: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Composite {
    slot: usize,
    #[serde(flatten)]
    asset: Asset,
}

/// A shipped gzip file. `sha256` covers the file, `inflated` its unpacked content.
#[derive(Deserialize, Clone)]
struct Asset {
    file: String,
    bytes: Option<usize>,
    sha256: Option<String>,
    inflated: Option<String>,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum Sidecar {
    Path(String),
    Asset(Asset),
}

impl From<&Sidecar> for Asset {
    fn from(s: &Sidecar) -> Self {
        match s {
            Sidecar::Asset(a) => a.clone(),
            Sidecar::Path(file) => Asset {
                file: file.clone(),
                bytes: None,
                sha256: None,
                inflated: None,
            },
        }
    }
}

/// One piece of a model that is split by region.
#[derive(Deserialize)]
struct Piece {
    #[serde(flatten)]
    asset: Asset,
    surface: Option<Sidecar>,
    region: String,
    priority: u8,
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
    /// The whole model in one file, or `files` for one per region.
    file: Option<String>,
    bytes: Option<usize>,
    sha256: Option<String>,
    inflated: Option<String>,
    surface: Option<Sidecar>,
    #[serde(default)]
    files: Vec<Piece>,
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
    /// Which piece of a split model holds this part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    region: Option<String>,
    #[serde(default)]
    pack: usize,
    /// `male` or `female`, when the other body does not have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sex: Option<String>,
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

fn hash(hex: &Option<String>, file: &str) -> String {
    let Some(hex) = hex else {
        return "None".into();
    };
    assert!(
        hex.len() == 64 && hex.is_ascii(),
        "{file}: a SHA-256 has 64 hex digits"
    );
    let bytes: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex digest"))
        .collect();
    format!("Some({bytes:?})")
}

/// Rust source for an `Asset`. `raw` is the unpacked size.
fn asset(root: &Path, prefix: &str, a: &Asset, extension: &str, raw: usize) -> String {
    let full = checked(root, &a.file);
    assert_eq!(full.extension().unwrap(), extension, "{}", a.file);
    let size = fs::metadata(&full).unwrap().len() as usize;
    if let Some(bytes) = a.bytes {
        assert_eq!(bytes, size, "{}: size differs from models.json", a.file);
    }
    format!(
        "Asset {{path:{:?},bytes:{size},raw:{raw},sha256:{},inflated:{}}}",
        format!("{prefix}/{}", a.file),
        hash(&a.sha256, &a.file),
        hash(&a.inflated, &a.file)
    )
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
    let mut slots = [false; 59]; // slots 59–63 are composite OCS1 files
    let mut defs = String::new();
    let mut files = String::new();
    let mut composites = String::new();
    let mut file_count = 0;
    let mut only = vec![];
    for (dir, manifest) in manifests {
        only.extend(manifest.sex);
        let builtin = manifest.order == 0;
        let root = if builtin { web.join("anatomy") } else { dir };
        let prefix = root
            .strip_prefix(web)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        for c in &manifest.composites {
            assert!(builtin && (59..64).contains(&c.slot), "composite slot");
            let a = asset(&root, &prefix, &c.asset, "mesh", 0);
            composites.push_str(&format!("({}, {a}),\n", c.slot));
        }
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
                let single = model.file.as_ref().map(|file| Piece {
                    asset: Asset {
                        file: file.clone(),
                        bytes: model.bytes,
                        sha256: model.sha256.clone(),
                        inflated: model.inflated.clone(),
                    },
                    surface: model.surface.clone(),
                    region: "body".into(),
                    priority: 1,
                });
                assert!(
                    single.is_some() == model.files.is_empty(),
                    "slot {slot}: give either file or files"
                );
                let pieces: Vec<&Piece> = single.iter().chain(&model.files).collect();
                let mut regions = BTreeSet::new();
                let (mut vertices, mut indices, mut seen) = (0, 0, 0);
                let (mut path, mut sidecar) = (None, None);
                for piece in &pieces {
                    assert!(
                        regions.insert(&piece.region),
                        "slot {slot}: region {} twice",
                        piece.region
                    );
                    let rows: Vec<_> = parts
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.layer == model.layer)
                        .filter(|(_, p)| {
                            single.is_some() || p.region.as_ref() == Some(&piece.region)
                        })
                        .map(|(i, p)| (catalog.parts.len() + i + 1, p.vertex_count, p.index_count))
                        .collect();
                    let (v, i) = rows.iter().fold((0, 0), |(v, i), r| (v + r.1, i + r.2));
                    let name = &piece.asset.file;
                    assert!(v > 0 && i > 0 && i % 3 == 0, "empty or invalid mesh {name}");
                    let mesh = asset(&root, &prefix, &piece.asset, "mesh", v * 24 + i * 4);
                    let surface = piece.surface.as_ref().map(Asset::from);
                    path.get_or_insert_with(|| format!("{prefix}/{name}"));
                    if single.is_some() {
                        sidecar = surface.as_ref().map(|s| format!("{prefix}/{}", s.file));
                    }
                    let surface = surface.map_or("None".into(), |s| {
                        format!("Some({})", asset(&root, &prefix, &s, "surface", v * 4))
                    });
                    files.push_str(&format!(
                        "File {{slot:{slot},region:{:?},priority:{},mesh:{mesh},surface:{surface},vertices:{v},indices:{i},parts:&{rows:?}}},\n",
                        piece.region, piece.priority
                    ));
                    vertices += v;
                    indices += i;
                    seen += rows.len();
                }
                assert_eq!(
                    seen,
                    parts.iter().filter(|p| p.layer == model.layer).count(),
                    "slot {slot}: a part has no file for its region"
                );
                let first = file_count;
                file_count += pieces.len();
                defs.push_str(&format!(
                    "Model {{slot:{slot},layer:{layer},file:{:?},surface:{sidecar:?},files:{first}..{file_count},vertices:{vertices},indices:{indices},primary:{},detail:{},id_base:{base}}},\n",
                    path.unwrap(), model.primary, source.detail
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
    for (sex, own) in &only {
        assert!(sex == "male" || sex == "female", "unknown sex {sex}");
        for id in &own.parts {
            let p = catalog.parts.iter_mut().find(|p| p.id == *id);
            let p = p.unwrap_or_else(|| panic!("no part {id} for the {sex} body"));
            assert!(p.sex.replace(sex.clone()).is_none(), "{id} is listed twice");
        }
    }
    // A part listed by itself is an exception to its layer.
    for (sex, own) in &only {
        for p in &mut catalog.parts {
            if own.layers.contains(&p.layer) && p.sex.is_none() {
                p.sex = Some(sex.clone());
            }
        }
    }
    let defs = format!(
        "pub static MODELS: &[Model] = &[\n{defs}];\npub static FILES: &[File] = &[\n{files}];\npub static COMPOSITES: &[(usize, Asset)] = &[\n{composites}];\n"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("models.rs"), defs).unwrap();
    fs::write(
        out.join("catalog.json"),
        serde_json::to_vec(&catalog).unwrap(),
    )
    .unwrap();
}
