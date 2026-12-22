// The stage: finished pictures, moved to the camera of now.
struct Look {
    // From the picture's screen to the stage's.
    change: mat4x4f,
    // Share of the second picture, opacity, brightness, dither.
    mixing: vec4f,
    // Cells of the grid across and down, nearest distance if the depths are distances, 1 with depths.
    grid: vec4f,
}
@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var one: texture_2d<f32>;
@group(0) @binding(2) var two: texture_2d<f32>;
@group(0) @binding(3) var depths: texture_2d<f32>;
@group(0) @binding(4) var linear: sampler;

struct Point { @builtin(position) at: vec4f, @location(0) uv: vec2f }

@vertex fn whole(@builtin(vertex_index) i: u32) -> Point {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Point(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

fn depth_at(uv: vec2f) -> f32 {
    if (look.grid.w < 0.5) { return 0.0; }
    let size = vec2f(textureDimensions(depths));
    let last = vec2i(size) - 1;
    let p = vec2i(floor(uv * size - 0.5));
    // The nearest surface around the point: a silhouette moves with the thing in front.
    var z = 0.0;
    for (var k = 0; k < 4; k++) {
        let d = textureLoad(depths, clamp(p + vec2i(k & 1, k >> 1), vec2i(0), last), 0).r;
        z = max(z, select(d, look.grid.z / max(d, 1e-3), look.grid.z > 0.0 && d > 0.0));
    }
    return z;
}

// The picture as a sheet over its depth grid. The backdrop stays where it is, and an extra ring
// of cells reaches the edge of the stage, so a gap is always bridged by stretching.
@vertex fn moved(@builtin(vertex_index) i: u32) -> Point {
    let n = vec2i(look.grid.xy);
    let cell = i32(i / 6u);
    let corners = array<vec2i, 6>(vec2i(0, 0), vec2i(0, 1), vec2i(1, 0), vec2i(1, 0), vec2i(0, 1), vec2i(1, 1));
    let p = vec2i(cell % (n.x + 2), cell / (n.x + 2)) + corners[i % 6u] - 1;
    let q = clamp(p, vec2i(0), n);
    let uv = vec2f(q) / vec2f(n);
    let here = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    var z = depth_at(uv);
    if (z <= 0.0) {
        // The backdrop beside the subject moves with it. What is stretched is then only smooth
        // backdrop further out, and no spikes grow from the silhouette.
        for (var k = 0; k < 8; k++) {
            let turn = f32(k) * 0.7853982;
            z = max(z, depth_at(uv + vec2f(cos(turn), sin(turn)) * 1.6 / vec2f(n)));
        }
    }
    if (any(p != q) || z <= 0.0) { return Point(here, uv); }
    let there = look.change * vec4f(here.xy, z, 1.0);
    if (there.w <= 1e-6) { return Point(here, uv); }
    return Point(vec4f(there.xy, clamp(there.z, 0.0, there.w), there.w), uv);
}

@fragment fn show(in: Point) -> @location(0) vec4f {
    var color = textureSampleLevel(one, linear, in.uv, 0.0).rgb;
    if (look.mixing.x > 0.0) {
        color = mix(color, textureSampleLevel(two, linear, in.uv, 0.0).rgb, look.mixing.x);
    }
    color *= look.mixing.z;
    // The stored pictures have more bits than the screen.
    let noise = fract(52.982 * fract(dot(floor(in.at.xy), vec2f(0.06711, 0.005838)))) - 0.5;
    return vec4f(color + noise * look.mixing.w / 255.0, look.mixing.y);
}
