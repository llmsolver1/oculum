// Reproject the last completed texture between asynchronous mesh frames.
// The background outside the previous camera is feathered, never repeated.
@fragment
fn fs_main(in:RuneShaderIn) -> @location(0) vec4f {
    let centre=vec2f(rune_param(0u),rune_param(1u));
    let destination=vec2f(rune_param(2u),rune_param(3u));
    let uv=centre+(in.uv-destination)*rune_param(4u);
    let edge=min(uv,1.-uv);
    let fade=smoothstep(-0.02,0.06,min(edge.x,edge.y));
    let bg=vec4f(0.005,0.0055,0.007,1.);
    return mix(bg,rune_tex0(clamp(uv,vec2f(0.),vec2f(1.))),fade);
}
