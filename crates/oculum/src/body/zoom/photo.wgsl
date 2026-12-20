// A diagnostic photograph stays in its supplied orientation. Only the marker
// and the interface margins are composited onto the original sRGB pixels.
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4f {
    let area=vec4f(rune_param(0u),rune_param(1u),rune_param(2u),rune_param(3u));
    let size=vec2f(rune_param(4u),rune_param(5u));
    let origin=vec2f(rune_param(6u),rune_param(7u));
    let side=rune_param(8u);
    let uv=(in.uv*size-origin)/side;
    let r=length(uv-vec2f(0.5));
    let bg=vec3f(0.054,0.041,0.052)+vec3f(0.115,0.055,0.033)*exp(-3.1*r*r);
    var rgb=bg;
    if(all(uv>=vec2f(0.)) && all(uv<=vec2f(1.))){
        rgb=rune_tex0_srgb(uv).rgb;
        let marker=vec2f(rune_param(9u),rune_param(10u));
        let radius=rune_param(11u);
        if(radius>0.){
            let d=abs(length(uv-marker)-radius)*side;
            rgb=mix(rgb,vec3f(0.046,0.021,0.014),1.-smoothstep(1.5,2.7,d));
            rgb=mix(rgb,vec3f(1.,0.906,0.694),1.-smoothstep(0.5,1.3,d));
        }
    }
    return rune_from_srgb(vec4f(atlas_contrast(rgb,in.uv,area),1.));
}
