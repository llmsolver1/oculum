/// Run the actual camera, clipping and tissue classification for just the pointer ray.
/// The compute pass discards lighting; the fragment pass never needs a readback.
pub fn source(body: &str, cells: bool) -> String {
    let (scene, _) = body.split_once("@fragment").unwrap();
    let (scene, render) = if cells {
        (scene, "_ = c_render(uv, u(66u));")
    } else {
        // Only Section uses a pointer ray. One SDF lookup, with exactly the
        // plane and classification used by the section branch of oc_render.
        let (scene, _) = scene.split_once("fn oc_render(").unwrap();
        (
            scene,
            r#"
    oc_front_setup();
    let half_height = max(u(4u), 1.);
    let x = ((2.*uv.x-1.)*u(0u)-u(5u))*half_height;
    let y = (1.-2.*uv.y-u(34u))*half_height;
    let axis = vec2f(cos(u(2u)),sin(u(2u)));
    var p = vec3f(axis*y + vec2f(-axis.y,axis.x)*u(6u), u(7u)-x);
    if (u(3u)>0.5) { p = vec3f(-x,y,u(6u)); }
    let hit = oc_map(p);
    _ = oc_slice_color(hit.id,p,hit.d,u(66u)*half_height);"#,
        )
    };
    format!(
        r#"
@group(0) @binding(0) var<storage, read> params: array<f32>;
@group(0) @binding(1) var<storage, read_write> result: i32;
fn rune_param(i: u32) -> f32 {{ return params[i]; }}
{scene}
@compute @workgroup_size(1)
fn pick() {{
    let uv = vec2<f32>(u(64u), u(65u));
    {render}
    result = tissue;
}}"#
    )
}

/// The analytic hull has a separate preview pipeline. Keep both the detailed
/// 3D model and the physical 2D slice in the shared worker pipeline.
fn tile_scene(mut scene: &str) -> String {
    let mut out = String::with_capacity(scene.len());
    while let Some((keep, rest)) = scene.split_once("// @raster-begin") {
        out.push_str(keep);
        scene = rest
            .split_once("// @raster-end")
            .expect("unclosed raster block")
            .1;
    }
    out.push_str(scene);
    out
}

/// Reuse the fragment renderer, supplying the pixel footprint explicitly.
pub fn tiles(body: &str, preview: bool) -> String {
    let (scene, _) = body.split_once("@fragment").unwrap();
    let scene = tile_scene(scene);
    if !preview && !scene.contains("fn cell_pixel(") {
        assert!(
            scene.contains("return oc_slice_color("),
            "missing 2D render path"
        );
    }
    let sample = if scene.contains("fn cell_pixel(") {
        "let rgb=cell_pixel(uv, 1.0/dimensions()); let id=tissue;"
    } else if preview {
        "let hit=preview_hit(uv); let rgb=hit.color; let id=hit.id;"
    } else {
        "let rgb=oc_pixel(uv, 1.0/dimensions()); let id=tissue;"
    };
    format!(
        r#"
@group(0) @binding(0) var<storage,read> params:array<f32>;
@group(0) @binding(1) var<storage,read_write> pixels:array<u32>;
fn rune_param(i:u32)->f32{{return params[i];}}
fn dimensions()->vec2f{{return vec2f(params[64],params[65]);}}
{scene}
@compute @workgroup_size(8,8)
fn render_tile(@builtin(global_invocation_id) xy:vec3u){{
    if(xy.x>=u32(params[64]) || xy.y>=u32(params[67])){{return;}}
    let uv=(vec2f(xy.xy)+vec2f(0.5,0.5+params[66]))/dimensions();
    {sample}
    pixels[xy.y*u32(params[64])+xy.x]=pack4x8unorm(vec4f(rgb,0.)) | (u32(id+1)<<24u);
}}"#
    )
}
