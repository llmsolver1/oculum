//! Validates every WGSL module the app compiles, so a broken shader fails CI instead of shipping.
//!
//! A module is put together here as the app does it. Then every `.wgsl` file under `crates` and
//! `apps/web` has to be part of a module that was checked: a new, renamed or forgotten file fails.
//!
//! `oculum-wgslcheck [TEXT..]` checks only modules whose name contains one of the texts.
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};
#[path = "../../oculum-scene/src/gpu/shaders.rs"]
mod scene;
#[path = "../../oculum/src/picking/shader.rs"]
mod shader;
#[path = "../../oculum/src/body/zoom/sources.rs"]
mod sources;
#[path = "../../oculum/src/body/atlas_shader.rs"]
mod atlas;

/// What Rune puts before an element shader, as far as our shaders use it.
const PRELUDE: &str = r#"
struct RuneShaderIn { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> }
fn rune_param(i: u32) -> f32 { return f32(i) * 0.0; }
fn rune_tex0(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, 0., 1.); }
fn rune_tex0_srgb(uv: vec2<f32>) -> vec4<f32> { return rune_tex0(uv); }
fn rune_tex1(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, 0., 1.); }
fn rune_sample(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, 0., 1.); }
fn rune_from_srgb(c: vec4<f32>) -> vec4<f32> { return c; }
"#;

/// Name and source of every module.
fn modules() -> Vec<(String, String)> {
    let app = |file: &str| read(&Path::new("crates/oculum/src").join(file));
    let mut all = Vec::new();
    let mut add = |name: &str, parts: &[&str]| all.push((name.to_owned(), parts.join("\n")));

    // Element shaders, drawn by Rune.
    let (eye, preview, cells) = (app("eye/model.wgsl"), app("eye/preview.wgsl"), app("cells/model.wgsl"));
    let front = app("eye/front.wgsl");
    let [eye, preview] = [eye, preview].map(|part| format!("{front}\n{part}"));
    let legibility = app("body/legibility.wgsl");
    add("eye model", &[PRELUDE, &eye]);
    add("eye preview", &[PRELUDE, &preview]);
    add("eye resample", &[PRELUDE, &app("eye/resample.wgsl")]);
    add("cells", &[PRELUDE, &cells]);
    add("simulation", &[PRELUDE, &app("simulation.wgsl")]);
    add("vision", &[PRELUDE, &app("vision.wgsl")]);
    add("photo", &[PRELUDE, &legibility, &app("body/zoom/photo.wgsl")]);
    // Their compute versions: tiles in the eye worker, and picking.
    add("eye model, tiles", &[&shader::tiles(&eye, false)]);
    add("eye preview, tiles", &[&shader::tiles(&preview, true)]);
    add("cells, tiles", &[&shader::tiles(&cells, false)]);
    add("eye model, picking", &[&shader::source(&eye, false)]);
    add("cells, picking", &[&shader::source(&cells, true)]);

    // The stage, in the render worker (body/gpu.rs, worker.rs, screen.rs, march.rs).
    let _ = atlas::EDGE_SAMPLES;
    let (model, look) = (app("body/model.wgsl"), app("body/look.wgsl"));
    add("stage body", &[&legibility, &model]);
    add("stage body, one sample", &[&legibility, &atlas::variant(&model, false)]);
    add("stage look", &[&look]);
    add("stage look, several samples", &[&atlas::variant(&look, true)]);
    add("stage screen", &[&app("body/screen.wgsl")]);
    let (frame, common) = (app("body/zoom/frame.wgsl"), app("body/zoom/common.wgsl"));
    for (key, path) in sources::sources(Path::new("apps/web/packs")).expect("read pack scenes") {
        add(&format!("stage scene {key}"), &[&frame, &legibility, &common, &read(&path)]);
    }
    // Mesh scenes, at every quality.
    for (name, source) in scene::all() {
        add(&format!("mesh scene {name}"), &[&source]);
    }
    all
}

fn main() -> ExitCode {
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let modules = modules();
    let mut failed = 0;
    let mut checked = 0;
    for (name, source) in &modules {
        if wanted.is_empty() || wanted.iter().any(|w| name.contains(w)) {
            checked += 1;
            failed += usize::from(!valid(name, source));
        }
    }
    let mut files = Vec::new();
    for root in ["crates", "apps/web"] {
        shaders(Path::new(root), &mut files);
    }
    for file in &files {
        let text = read(file);
        if !modules.iter().any(|(_, source)| source.contains(text.trim())) {
            eprintln!("NOT CHECKED: {} is in no module. Add the module that uses it, or delete it.", file.display());
            failed += 1;
        }
    }
    println!("{checked} of {} modules from {} files, {failed} problems", modules.len(), files.len());
    if failed > 0 || checked == 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// Every shader file below `folder`, without build output.
fn shaders(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap_or_else(|e| panic!("read {}: {e}", folder.display())) {
        let path = entry.expect("folder entry").path();
        if path.is_dir() {
            if !["dist", "target"].iter().any(|skip| path.ends_with(skip)) {
                shaders(&path, found);
            }
        } else if path.extension().is_some_and(|ext| ext == "wgsl") {
            found.push(path);
        }
    }
}

fn valid(name: &str, source: &str) -> bool {
    let module = match naga::front::wgsl::parse_str(source) {
        Ok(module) => module,
        Err(e) => {
            eprintln!("PARSE ERROR in {name}:\n{}", e.emit_to_string(source));
            return false;
        }
    };
    if module.entry_points.is_empty() {
        eprintln!("NO ENTRY POINT in {name}");
        return false;
    }
    // No optional capability: the app asks browsers for none.
    let flags = naga::valid::ValidationFlags::all();
    match naga::valid::Validator::new(flags, naga::valid::Capabilities::empty()).validate(&module) {
        Ok(_) => {
            let entries: Vec<&str> = module.entry_points.iter().map(|e| e.name.as_str()).collect();
            println!("WGSL OK: {name} ({})", entries.join(", "));
            true
        }
        Err(e) => {
            eprintln!("VALIDATION ERROR in {name}:\n{}", e.emit_to_string(source));
            false
        }
    }
}
