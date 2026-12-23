// Screen-space light control shared by mesh presentation and exploration.
// The measured viewport and rail edges are in CSS points, independent of DPR.
// Protect only the space beneath text; fade smoothly into the specimen.
fn atlas_contrast(rgb:vec3f,uv:vec2f,area:vec4f) -> vec3f {
    if (area.x<=0.0) { return rgb; }
    let p=uv*area.xy;
    let compact=area.x<760.0;
    let margin=clamp(area.x*0.168,103.,260.);
    // The header has text on both sides. Between them a head stays clear, below the menus.
    let sides=1.-smoothstep(320.,460.,p.x)*(1.-smoothstep(area.x-520.,area.x-400.,p.x));
    let deep=1.-smoothstep(64.,clamp(area.y*0.33,105.,245.),p.y);
    let header=select(max(deep*sides,1.-smoothstep(40.,72.,p.y)),1.-smoothstep(64.,130.,p.y),compact);
    let left=select(0.,1.-smoothstep(area.z+5.,area.z+margin,p.x),area.z>0.);
    let right=select(0.,smoothstep(area.w-margin,area.w-5.,p.x),area.w<area.x);
    let controls=smoothstep(area.x-352.,area.x-223.,p.x)*smoothstep(area.y-232.,area.y-119.,p.y);
    // One line above the lower edge. Feet stand just over it.
    let caption=smoothstep(area.y-80.,area.y-56.,p.y);
    let lower=select(max(controls,caption),smoothstep(area.y-165.,area.y-119.,p.y),compact);
    let mask=1.-(1.-left)*(1.-right)*(1.-header)*(1.-lower);
    if (mask<=0.) { return rgb; }
    let linear=pow(max(rgb,vec3f(0.)),vec3f(2.2));
    let l=dot(linear,vec3f(0.2126,0.7152,0.0722));
    // L/(1+L/0.046) bounds bright reflections without flattening dark scenes.
    let gain=pow(1.+l/0.046,-1./2.2);
    return rgb*mix(1.,gain,mask);
}
