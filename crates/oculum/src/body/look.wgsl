// Small copies of what a picture shows: a depth grid for moving it to another camera, and the
// structures for labels and picking.
struct Screen { @builtin(position) at: vec4f, @location(0) uv: vec2f }

@vertex
fn screen(@builtin(vertex_index) i: u32) -> Screen {
    var corners = array<vec2f, 3>(vec2f(0.0, 0.0), vec2f(2.0, 0.0), vec2f(0.0, 2.0));
    let uv = corners[i];
    return Screen(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

// ---- atlas meshes: ids and depth of the shaded picture
@group(0) @binding(0) var ids: texture_2d<u32>;
@group(0) @binding(1) var depth: texture_depth_2d;

// A cell takes the structure at its middle, or the first one found around it, so a vessel
// thinner than a cell stays reachable.
@fragment
fn ids_fs(in: Screen) -> @location(0) u32 {
    let size = vec2f(textureDimensions(ids));
    let cell = fwidth(in.uv) * size;
    for (var k = 0; k < 9; k++) {
        // Middle, then the four sides, then the corners.
        var step = vec2f(0.0);
        if (k > 0) {
            let turn = f32(k) * 1.5707963 + select(0.0, 0.7853982, k > 4);
            step = vec2f(cos(turn), sin(turn)) * 0.34;
        }
        let at = clamp(in.uv * size + step * cell, vec2f(0.0), size - 1.0);
        let id = textureLoad(ids, vec2i(at), 0).r;
        if (id != 0u) { return id; }
    }
    return 0u;
}

// `reproject.rs`: larger is nearer, 0 is the backdrop. Regional context is drawn half the depth
// range further away (see `DEPTH_CENTRE` in model.wgsl).
@fragment
fn depth_fs(in: Screen) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(depth));
    let z = textureLoad(depth, vec2i(clamp(in.uv * size, vec2f(0.0), size - 1.0)), 0);
    if (z >= 1.0) { return vec4f(0.0); }
    return vec4f(1.0 - select(z, z - 0.5, z > 0.5), 0.0, 0.0, 1.0);
}

// ---- explore scenes: positions and materials
struct Eye { eye: vec4f, forward: vec4f }
@group(0) @binding(2) var surface: texture_2d<f32>;
@group(0) @binding(3) var<uniform> camera: Eye; // eye and `MARCH_NEAR`; direction of view

fn surface_at(uv: vec2f) -> vec4f {
    let size = vec2f(textureDimensions(surface));
    return textureLoad(surface, vec2i(clamp(uv * size, vec2f(0.0), size - 1.0)), 0);
}
@fragment
fn surface_fs(in: Screen) -> @location(0) vec4f { return surface_at(in.uv); }
@fragment
fn distance_fs(in: Screen) -> @location(0) vec4f {
    let s = surface_at(in.uv);
    if (s.w < 0.5) { return vec4f(0.0); }
    return vec4f(clamp(camera.eye.w / max(dot(s.xyz - camera.eye.xyz, camera.forward.xyz), 1e-4), 0.0, 1.0), 0.0, 0.0, 1.0);
}
