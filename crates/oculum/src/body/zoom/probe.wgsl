// Off-screen fragment probe for fixed annotation labels. It renders the same
// ray-marched scene as the direct element shader into a tiny RGBA16F target
// and returns each pixel's world-space surface position and material id.
// Fragment rendering is used (rather than a compute probe) because it is fast
// on both hardware GPUs and software WebGPU fallbacks, and it needs no second
// ray-march pass for world positions.
struct RuneShaderIn { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@group(0) @binding(0) var<uniform> scene_params: array<vec4f,16>;
fn rune_param(i:u32) -> f32 { return scene_params[i/4u][i%4u]; }
fn rune_from_srgb(c:vec4f) -> vec4f { return c; }

@vertex
fn probe_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    var corners = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
    return vec4f(corners[i], 0.0, 1.0);
}

@fragment
fn probe_fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let size = vec2f(scene_params[15].z, scene_params[15].w);
    let uv = pos.xy / size;
    let colour = scene_colour(uv, vec2f(1.0) / size, pos.xy);
    // `render()` fills these private globals for the last evaluated scene ray.
    return vec4f(surface_position, f32(surface_id) + colour.a * 0.0);
}

@fragment
fn frame_fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let size = vec2f(scene_params[15].z, scene_params[15].w);
    let uv = pos.xy / size;
    let colour = scene_colour(uv, vec2f(1.0) / size, pos.xy);
    return vec4f(colour.rgb, 1.0);
}
