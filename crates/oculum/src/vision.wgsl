// 0 half field of view (deg) | 1 half width of the picture (deg) | 2..4 colour around the picture.
// Field map and picture share one scale: a scotoma covers the same squares at every field of view.
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let field = rune_tex1(clamp(in.uv, vec2<f32>(0.001), vec2<f32>(0.999)));
    let infield = field.a;
    let trans = clamp(field.r, 0.0, 1.0);
    let glow = clamp(field.g, 0.0, 1.0) * 3.0;
    let distort = clamp(field.b, 0.0, 1.0);
    var deg = (in.uv - 0.5) * 2.0 * rune_param(0u);
    deg += 0.21 * distort * vec2<f32>(sin(deg.y * 0.8 + distort * 4.0), cos(deg.x * 0.67 + distort * 5.0));
    let at = deg / (2.0 * rune_param(1u)) + 0.5;
    let picture = rune_tex0(clamp(at, vec2<f32>(0.002), vec2<f32>(0.998))).rgb;
    let outside = max(max(-at.x, at.x - 1.0), max(-at.y, at.y - 1.0)) * rune_param(1u);
    let around = vec3<f32>(rune_param(2u), rune_param(3u), rune_param(4u));
    var rgb = mix(picture, around, smoothstep(0.0, 0.3, outside)) * trans;
    let ga = min(1.7, glow);
    rgb += vec3<f32>(1.0, 0.83, 0.48) * (ga * 0.95);
    rgb *= infield;
    let vg = length(in.uv * 2.0 - 1.0);
    rgb *= 1.0 - 0.20 * smoothstep(0.72, 1.42, vg);
    return rune_from_srgb(vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
