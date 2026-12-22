// Off-screen drawing of an explore scene: the colour, and beside it where each pixel's surface
// is and what it is made of. Both come from the same ray, so labels, picking and depth cost
// nothing extra. The scene and `common.wgsl` are appended to this file.
struct RuneShaderIn { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@group(0) @binding(0) var<uniform> scene_params: array<vec4f,16>;
fn rune_param(i:u32) -> f32 { return scene_params[i/4u][i%4u]; }
fn rune_from_srgb(c:vec4f) -> vec4f { return c; }

@vertex
fn frame_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    var corners = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
    return vec4f(corners[i], 0.0, 1.0);
}

struct Traced { @location(0) color: vec4f, @location(1) surface: vec4f }

@fragment
fn frame_fs(@builtin(position) pos: vec4f) -> Traced {
    let size = vec2f(scene_params[15].z, scene_params[15].w);
    let uv = pos.xy / size;
    let colour = scene_colour(uv, vec2f(1.0) / size, pos.xy);
    // `render()` fills these private globals for the last evaluated scene ray.
    return Traced(vec4f(colour.rgb, 1.0), vec4f(surface_position, f32(surface_id)));
}
