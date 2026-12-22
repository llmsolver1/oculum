//! Validates the OCULUM element shaders with naga so a broken shader fails CI instead of
//! shipping. Rune prepends its prelude at runtime; the parts the shaders use are stubbed here.
use std::fs;
#[path = "../../oculum/src/picking/shader.rs"]
mod shader;
#[path = "../../oculum-scene/src/gpu/shaders.rs"]
mod scene;
#[path = "../../oculum/src/body/zoom/sources.rs"]
mod sources;

const PRELUDE: &str = r#"
struct RuneShaderIn { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> }
fn rune_param(i: u32) -> f32 { return f32(i) * 0.0; }
fn rune_tex0(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, 0., 1.); }
fn rune_tex0_srgb(uv: vec2<f32>) -> vec4<f32> { return rune_tex0(uv); }
fn rune_tex1(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, 0., 1.); }
fn rune_sample(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, 0., 1.); }
fn rune_from_srgb(c: vec4<f32>) -> vec4<f32> { return c; }
"#;

fn main() {
    let mut paths: Vec<String> = std::env::args().skip(1).collect();
    if paths.is_empty() {
        paths = vec![
            "crates/oculum/src/eye/model.wgsl".into(),
            "crates/oculum/src/eye/preview.wgsl".into(),
            "crates/oculum/src/eye/resample.wgsl".into(),
            "crates/oculum/src/cells/model.wgsl".into(),
            "crates/oculum/src/body/model.wgsl".into(),
            "crates/oculum/src/body/flight.wgsl".into(),
            "crates/oculum/src/body/zoom/photo.wgsl".into(),
            "crates/oculum/src/simulation.wgsl".into(),
            "crates/oculum/src/vision.wgsl".into(),
        ];
        // Explore ladder chains, each checked with the shared ray marcher in front.
        let chains = sources::sources(std::path::Path::new("apps/web/packs")).expect("read pack scenes");
        paths.extend(chains.into_iter().map(|(_, path)| path.display().to_string()));
    }
    let mut failed = false;
    if std::env::args().len() < 2 {
        // The mesh scene renderer composes complete modules; nothing is stubbed.
        for (name, source) in scene::all() {
            failed |= !valid(&format!("scene {name}"), &source);
        }
    }
    for path in paths {
        let mut body = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        let legibility = include_str!("../../oculum/src/body/legibility.wgsl");
        if path.ends_with("body/model.wgsl") || path.ends_with("body/zoom/photo.wgsl") {
            body = format!("{legibility}\n{body}");
        } else if path.contains("/scenes/") || (path.contains("body/zoom/") && !path.ends_with("common.wgsl")) {
            let core = include_str!("../../oculum/src/body/zoom/common.wgsl");
            body = format!("{legibility}\n{core}\n{body}");
        }
        let mut sources = vec![format!("{PRELUDE}\n{body}")];
        if path.contains("/scenes/") {
            let rows = include_str!("../../oculum/src/body/zoom/tiles.wgsl");
            sources.push(format!("{rows}\n{body}"));
            let probes = include_str!("../../oculum/src/body/zoom/probe.wgsl");
            sources.push(format!("{probes}\n{body}"));
        }
        if path.ends_with("eye/model.wgsl")
            || path.ends_with("eye/preview.wgsl")
            || path.ends_with("cells/model.wgsl")
        {
            sources.push(shader::tiles(&body, path.ends_with("eye/preview.wgsl")));
        }
        if body.contains("var<private> tissue:") {
            sources.push(shader::source(&body, path.ends_with("cells/model.wgsl")));
        }
        for src in sources {
            failed |= !valid(&path, &src);
        }
    }
    if failed {
        std::process::exit(1);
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
    let flags = naga::valid::ValidationFlags::all();
    match naga::valid::Validator::new(flags, naga::valid::Capabilities::all()).validate(&module) {
        Ok(_) => {
            println!("WGSL OK: {name} ({})", module.entry_points[0].name);
            true
        }
        Err(e) => {
            eprintln!("VALIDATION ERROR in {name}:\n{}", e.emit_to_string(source));
            false
        }
    }
}
