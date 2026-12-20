@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let field = rune_tex1(clamp(in.uv, vec2<f32>(0.001), vec2<f32>(0.999)));
    let infield = field.a;
    let trans = clamp(field.r, 0.0, 1.0);
    let glow = clamp(field.g, 0.0, 1.0) * 3.0;
    let distort = clamp(field.b, 0.0, 1.0);
    var uv2 = in.uv;
    if (distort > 0.01) {
        uv2 += vec2<f32>(
            sin(in.uv.y * 24.0 + distort * 4.0),
            cos(in.uv.x * 20.0 + distort * 5.0)
        ) * (0.007 * distort);
    }
    let base = rune_tex0(clamp(uv2, vec2<f32>(0.002), vec2<f32>(0.998)));
    var rgb = base.rgb * trans;
    let ga = min(1.7, glow);
    rgb += vec3<f32>(1.0, 0.83, 0.48) * (ga * 0.95);
    rgb *= infield;
    let vg = length(in.uv * 2.0 - 1.0);
    rgb *= 1.0 - 0.20 * smoothstep(0.72, 1.42, vg);
    return rune_from_srgb(vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
