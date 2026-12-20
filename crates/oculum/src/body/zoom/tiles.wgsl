// A short row range of the same four-sample shader. Coordinates and pixel
// footprints are always relative to the complete image, including at a seam.
struct RuneShaderIn { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@group(0) @binding(0) var<uniform> scene_params: array<vec4f,16>;
@group(0) @binding(1) var<storage,read_write> scene_pixels: array<u32>;
fn rune_param(i:u32) -> f32 { return scene_params[i/4u][i%4u]; }
fn rune_from_srgb(c:vec4f) -> vec4f { return c; }

@compute @workgroup_size(8,8)
fn render_rows(@builtin(global_invocation_id) id:vec3u) {
    let size = scene_params[15];
    if (id.x>=u32(size.x) || id.y>=u32(size.w)) { return; }
    let pos = vec2f(id.xy) + vec2f(0.5, size.z + 0.5);
    let fw = 1. / size.xy;
    let colour = scene_colour(pos*fw,fw,pos);
    // Transport the last visible sample's material in the otherwise opaque
    // alpha byte. The CPU restores opacity before publishing the image.
    let alpha = select(1.,f32(surface_id)/255.,scene_params[14].w>0.5);
    scene_pixels[id.y*u32(size.x)+id.x] = pack4x8unorm(vec4f(colour.rgb,alpha));
}
