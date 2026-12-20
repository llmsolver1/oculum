//! Shared by the app build script and `oculum-wgslcheck`. Every pack may contribute ladder
//! shaders under `scenes/`; its folder and file stem form the source key, e.g. `explore:heart`.
use std::io;
use std::path::{Path, PathBuf};

pub fn sources(root: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut shaders = Vec::new();
    for pack in root.read_dir()? {
        let pack = pack?.path();
        let scenes = pack.join("scenes");
        if !pack.join("pack.json").is_file() || !scenes.is_dir() {
            continue;
        }
        for file in scenes.read_dir()? {
            let file = file?.path();
            if file.extension().is_some_and(|ext| ext == "wgsl") && file.is_file() {
                let folder = pack.file_name().unwrap().to_string_lossy();
                let stem = file.file_stem().unwrap().to_string_lossy();
                shaders.push((format!("{folder}:{stem}"), file));
            }
        }
    }
    shaders.sort();
    Ok(shaders)
}
