// The scene occupies only the top-left portion of this offscreen layer.
// Magnify it with the linear sampler; keep labels and UI at native resolution.
@fragment
fn fs_main(in:RuneShaderIn)->@location(0) vec4f {
    let size=vec2f(rune_param(0u),rune_param(1u));
    let edge=0.5*fwidth(in.uv);
    return rune_sample(clamp(in.uv*size,edge,size-edge));
}
