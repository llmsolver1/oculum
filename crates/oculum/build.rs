#[path = "src/body/zoom/sources.rs"]
mod sources;

use std::fmt::Write as _;
use std::path::Path;

fn main() -> std::io::Result<()> {
    notices();
    let root = Path::new("../../apps/web/packs");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut code = String::from("const SHADERS: &[(&str, &str)] = &[\n");
    let mut sizes =
        String::from("#[cfg(target_arch=\"wasm32\")] const SHADER_BYTES: &[(&str, usize)] = &[\n");
    for (key, path) in sources::sources(root)? {
        let url = path
            .strip_prefix("../../apps/web")
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        writeln!(
            code,
            "    #[cfg(not(target_arch=\"wasm32\"))] ({key:?}, include_str!({:?})),",
            path.canonicalize()?
        )
        .unwrap();
        writeln!(
            code,
            "    #[cfg(target_arch=\"wasm32\")] ({key:?}, {url:?}),"
        )
        .unwrap();
        writeln!(sizes, "    ({key:?}, {}),", path.metadata()?.len()).unwrap();
    }
    code.push_str("];\n");
    code.push_str(&sizes);
    code.push_str("];\n");
    std::fs::write(
        Path::new(&std::env::var_os("OUT_DIR").unwrap()).join("shaders.rs"),
        code,
    )
}
// Embed the notices (Markdown) and licence texts (plain text) listed by packs.
// `Registry::licences()` determines display order.
use std::collections::BTreeMap;
use std::path::PathBuf;

fn notices() {
    // Read when the script runs. `env!` keeps the folder it was compiled in, which is another
    // checkout when several share one target folder.
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("../..")
        .canonicalize()
        .unwrap();
    let packs = root.join("apps/web/packs");
    println!("cargo:rerun-if-changed={}", packs.display());
    let allowed = [
        packs.clone(),
        root.join("apps/web/anatomy"),
        root.join("crates/oculum/assets"),
    ];
    let mut notes = BTreeMap::new();
    for entry in std::fs::read_dir(&packs).into_iter().flatten().flatten() {
        let dir = entry.path();
        let Some(pack) = std::fs::read(dir.join("pack.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        else {
            continue;
        };
        let Some(id) = pack["id"].as_str() else {
            continue;
        };
        let files = pack["licences"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|l| l["files"].as_array().into_iter().flatten())
            .filter_map(|f| f.as_str())
            .filter(|f| f.ends_with(".md") || f.ends_with(".txt"));
        for file in files {
            let path = dir.join(file);
            if let Ok(path) = path.canonicalize()
                && allowed.iter().any(|base| path.starts_with(base))
                && path.extension().is_some_and(|ext| ext == "md" || ext == "txt")
                && std::fs::read_to_string(&path).is_ok()
            {
                notes.insert((id.to_owned(), file.to_owned()), path);
            }
        }
    }
    let mut out = String::from("&[\n");
    for ((id, file), path) in notes {
        writeln!(out, "    ({id:?}, {file:?}, include_str!({path:?})),").unwrap();
    }
    out.push_str("]\n");
    let dest = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("notices.rs");
    std::fs::write(dest, out).unwrap();
}
