// BodyParts3D and Z-Anatomy: metres, +Y superior.
struct View {
    centre: vec4f, // xyz pivot, w half-height
    angles: vec4f, // yaw, pitch, aspect, clip position
    options: vec4f, // section axis, hover, selection, shading mode
    pan: vec4f,
    motion: vec4f, // preset, phase, angle in radians, reserved
    idle: vec4f, // clock seconds, breath value, female variant, breathing enabled
    frame: vec4f, // shaded width, shaded height, delivered height, thin-structure growth (px)
    mood: vec4f, // organ close-up: surround tint (linear RGB), strength (0 = studio)
    cardiac: vec4f, // oblique cut normal in rest space (zero for ordinary cuts), cycles/sec
}
@group(0) @binding(0) var<uniform> camera: View;
@group(0) @binding(1) var<storage, read> parts: array<u32>;
const GHOST = 0x80000000u;
const SECTION = 0x40000000u;
const INTACT_CORNEA = 0x9caeb4u;
const LID_SKIN = 0xcf8061u;
const LASH = 0x321e18u;
const LID_MARGIN = 0xc36f64u;
// Separate depth ranges keep all opaque anatomy in front of regional
// context, while retaining nearest-surface depth testing within each range.
const DEPTH_CENTRE = 0.25;
const DEPTH_SCALE = 0.11;
struct FascicleFrame { origin: vec4f, axis: vec4f }
@group(0) @binding(5) var<storage, read> frames: array<FascicleFrame>;
struct Vertex {
    @builtin(position) pos: vec4f,
    @location(0) normal: vec3f,
    @location(1) world: vec3f,
    @location(2) @interpolate(flat) id: u32,
    @location(3) tendon: f32,
    @location(4) fibre: vec4f, // transverse pair, longitudinal, fan radius
    // Baked surface terms from the pack's sidecar: AO, fat, contact, spare (neutral 1,0,0,0).
    @location(5) surface: vec4f,
}
fn fibrous(paint: u32) -> bool {
    return paint==0xd56855u || paint==0xe7d8c5u;
}
fn rotate(v: vec3f) -> vec3f {
    let c = cos(camera.angles.x);
    let s = sin(camera.angles.x);
    let p = cos(camera.angles.y);
    let q = sin(camera.angles.y);
    let z = v.x*s + v.z*c;
    return vec3f(c*v.x-s*v.z, p*v.y-q*z, q*v.y+p*z);
}
fn joint(p:vec3f,centre:vec3f,axis:vec3f,a:f32)->vec3f{
    let d=p-centre;
    return centre+d*cos(a)+cross(axis,d)*sin(a)+axis*dot(axis,d)*(1.0-cos(a));
}
// Distal-to-proximal pose chain. Right side is negative X. Smooth envelopes
// across joints avoid separating the soft tissues at the pivot.
fn pose(src:vec3f,segment:u32)->vec3f{
    let k=i32(camera.motion.x);
    if(k==0){return src;}
    let a=camera.motion.z;
    let t=camera.motion.y*6.2831853;
    let cycle=(1.0-cos(t))*0.5;
    let side=select(-1.0,1.0,src.x>0.0);
    let x=abs(src.x);
    let y=src.y;
    let X=vec3f(1,0,0);let Y=vec3f(0,1,0);let Z=vec3f(0,0,1);
    let shoulder=vec3f(side*0.17,1.373,-0.027);
    let elbow=vec3f(side*0.221,1.098,-0.026);
    let wrist=vec3f(side*0.259,0.86,-0.01);
    let hip=vec3f(side*0.081,0.859,-0.002);
    let knee=vec3f(side*0.077,0.435,-0.028);
    let ankle=vec3f(side*0.081,0.075,-0.028);
    var arm=select(0.0,1.0,segment>=1u && segment<=3u);
    var forearm=select(0.0,1.0,segment==2u || segment==3u);
    var hand=select(0.0,1.0,segment==3u);
    var leg=select(0.0,1.0,segment>=4u && segment<=6u);
    var shin=select(0.0,1.0,segment==5u || segment==6u);
    var foot=select(0.0,1.0,segment==6u);
    if(segment==7u){
        arm=smoothstep(0.123,0.188,x)*(1.0-smoothstep(1.37,1.48,y));
        forearm=arm*(1.0-smoothstep(1.066,1.128,y));
        hand=arm*(1.0-smoothstep(0.84,0.89,y));
    }
    if(segment==8u){
        leg=1.0-smoothstep(0.81,0.92,y);
        shin=1.0-smoothstep(0.40,0.47,y);
        foot=1.0-smoothstep(0.055,0.103,y);
    }
    var p=src;
    if(k<=2){
        let stride=sin(t)*side;
        let run=select(1.0,1.65,k==2);
        p=joint(p,knee,X,shin*run*(0.14+0.98*max(0.0,cos(t)*side)));
        p=joint(p,hip,X,-leg*run*(0.12+stride*0.45));
        p=joint(p,elbow,X,-forearm*run*0.53);
        p=joint(p,shoulder,X,arm*stride*0.48);
        p.y+=0.025*run*sin(2.0*t);
    }else if(k<=4){
        let phase=camera.motion.y;
        let crouch=smoothstep(0.0,0.24,phase)*(1.0-smoothstep(0.24,0.38,phase));
        let landing=smoothstep(0.62,0.73,phase)*(1.0-smoothstep(0.73,1.0,phase));
        let bend=select(cycle,crouch+0.78*landing,k==3);
        // Cancel the net shin rotation at the ankle to keep the soles level.
        p=joint(p,ankle,X,-foot*0.48*bend);
        p=joint(p,knee,X,shin*1.52*bend);
        p=joint(p,hip,X,-leg*1.04*bend);
        p=joint(p,shoulder,X,-arm*1.46);
        p.y-=0.424*(1.0-cos(1.04*bend))+0.36*(1.0-cos(0.48*bend));
        p.z-=0.424*sin(1.04*bend)-0.36*sin(0.48*bend);
        if(k==3){p.y+=0.21*sin(3.14159265*clamp((phase-0.38)/0.24,0.0,1.0));}
    }else if(k<=6){
        p=joint(p,elbow,X,-forearm*1.54*cycle);
        p=joint(p,shoulder,X,arm*(0.77*cycle-select(0.0,1.57,k==5)));
        if(k==5){p=joint(p,vec3f(0.,0.87,0.),X,1.46);}
        p.y-=0.18*cycle;
    }else if(k<=12){
        if(k==7){p=joint(p,shoulder,Z,side*arm*a*0.91);}
        if(k==8){p=joint(p,shoulder,X,-0.42*arm);p=joint(p,shoulder,Z,-side*arm*a);}
        if(k==9||k==10){p=joint(p,shoulder,X,arm*select(a,-a,k==9));}
        if(k>=11){
            p=joint(p,elbow,X,-forearm*1.57);
            p=joint(p,shoulder,Y,arm*side*select(-a,a,k==11));
        }
    }else if(k<=17){
        if(k==15||k==16){
            p=joint(p,elbow,normalize(wrist-elbow),forearm*side*select(a,-a,k==15));
            p=joint(p,elbow,X,-1.57*forearm);
        }else{p=joint(p,elbow,X,-forearm*select(a,2.26893-a,k==14));}
    }else if(k<=21){
        if(k<=19){p=joint(p,wrist,X,hand*select(a,-a,k==18));}
        else{p=joint(p,wrist,Z,hand*side*select(-a,a,k==20));}
    }else if(k<=27){
        if(k<=23){
            // Flex the knee in the local limb frame before rotating about the hip.
            if(k==22){p=joint(p,knee,X,shin*min(1.57,a*0.8));}
            p=joint(p,hip,X,leg*select(a,-a,k==22));
        }
        else if(k<=25){p=joint(p,hip,Z,leg*side*select(-a,a,k==24));}
        else{p=joint(p,hip,Y,leg*side*select(-a,a,k==26));}
    }else if(k<=31){
        if(k<=29){p=joint(p,knee,X,shin*select(a,2.26893-a,k==29));}
        else{
            p=joint(p,knee,Y,shin*side*select(-a,a,k==30));
            p=joint(p,knee,X,shin*1.2);
        }
    }else if(k<=33){p=joint(p,ankle,X,foot*select(a,-a,k==32));}
    else{p=joint(p,ankle,Z,foot*side*select(-a,a,k==34));}
    return p;
}
// Reference atlas living body: female reference proportions and breathing/cardiac deformation,
// evaluated on rest coordinates so every layer (skin, organs, vessels, nerves) moves coherently.
fn atlas_shape(src: vec3f, id: u32) -> vec3f {
    var q=src;
    let paint=parts[id]&0xffffffu;
    if (camera.idle.w>0.5 && camera.idle.w<1.5 && (paint==LID_SKIN || paint==LASH || paint==LID_MARGIN)) {
        // The soft lid margins travel over the curved anterior globe. Keep the
        // canthi fixed and taper the displacement into the surrounding skin.
        let u=(abs(src.x)-0.031175)/0.01255;
        let y=src.y-1.591395;
        let centre=-0.00075+0.00064*u;
        let aperture=pow(max(0.,1.0-u*u),0.78);
        let phase=fract((camera.idle.x+0.77)/5.65);
        let blink=smoothstep(0.0,0.023,phase)*(1.0-smoothstep(0.024,0.064,phase));
        let weight=blink*aperture*(1.-smoothstep(0.007,0.020,abs(y)));
        q.y+=weight*select(0.00155,-0.00755,y>centre);
        let lift=0.07895-0.000046*(u*u*157.5+pow(abs(q.y-1.591395)*1000.,2.));
        q.z+=max(0.,lift-q.z)*min(1.,weight*3.);
    }
    let fem=camera.idle.z;
    if (fem>0.001) {
        let shoulder=smoothstep(1.24,1.36,q.y)*(1.0-smoothstep(1.46,1.56,q.y));
        let hips=smoothstep(0.72,0.84,q.y)*(1.0-smoothstep(0.90,1.00,q.y));
        let waist=smoothstep(0.98,1.06,q.y)*(1.0-smoothstep(1.12,1.20,q.y));
        let chest=smoothstep(1.18,1.27,q.y)*(1.0-smoothstep(1.34,1.42,q.y));
        q.x*=1.0+fem*(-0.075*shoulder+0.09*hips-0.055*waist+0.012*chest);
        q.z*=1.0+fem*(0.035*hips-0.02*waist);
        let bx=exp(-(q.x*q.x)/0.0056);
        let by=exp(-((q.y-1.255)*(q.y-1.255))/0.0032);
        let front=smoothstep(0.015,0.11,q.z);
        q.z+=fem*0.018*bx*by*front;
    }
    if (camera.idle.w>0.5) {
        let t=camera.idle.x;
        let m=camera.idle.y-0.32;
        // A period that is drawn once and then repeated (idle.w 2) has only the breath and the
        // heartbeat; slow swaying would jump when it starts again.
        let sway=select(1.0,0.0,camera.idle.w>1.5);
        let chest=smoothstep(1.08,1.24,q.y)*(1.0-smoothstep(1.42,1.56,q.y));
        let upper=smoothstep(1.38,1.52,q.y)*(1.0-smoothstep(1.60,1.72,q.y));
        let torso=smoothstep(0.53,0.92,q.y)*(1.0-smoothstep(1.08,1.36,q.y));
        let ex=m*0.052*chest;
        q.x*=1.0+ex;
        q.z*=1.0+ex*1.15;
        q.y+=m*0.0045*chest + m*0.0032*upper;
        // Excursion is greatest beneath the lung bases. Apply a continuous
        // field to the adjacent tissues so the lower lobes follow the dome.
        let dome = smoothstep(1.075,1.19,src.y)*(1.0-smoothstep(1.235,1.325,src.y));
        let central = 1.0-smoothstep(0.07,0.137,abs(src.x));
        q.y-=m*0.014*dome*central;
        q.x+=sway*torso*(0.00235*sin(0.69*t+0.17)+0.00154*cos(0.34*t+2.2));
        q.z+=sway*0.00215*torso*sin(0.53*t+4.1);
        let dy=q.y-1.36;
        let dz=q.z+0.02;
        let a=chest*(sway*(0.009*sin(0.92*t-0.92)+0.004*cos(0.37*t+1.2))+0.018*m);
        q.y=1.36+dy*cos(a)-dz*sin(a);
        q.z=-0.02+dy*sin(a)+dz*cos(a);
        if (camera.cardiac.w>0.0) {
            // The same continuous displacement field carries the coronary branches and
            // their bed. Taper at the roots; the atria empty just before ventricular systole.
            // Phase 0 is the closure of the inlet valves. Both curves follow oculum-physiology.
            let phase=fract(t*camera.cardiac.w);
            let squeeze=smoothstep(0.03,0.34,phase)*(1.0-0.75*smoothstep(0.51,0.73,phase)-0.25*smoothstep(0.87,1.0,phase));
            let atrial=smoothstep(0.87,0.97,phase)+1.0-smoothstep(0.0,0.10,phase);
            let axis=normalize(vec3f(0.52,-0.74,0.43));
            let d=src-vec3f(0.019,1.302,0.020);
            let long=dot(d,axis);
            let vent=smoothstep(-0.02,0.023,long);
            let anchored=1.0-smoothstep(1.315,1.365,src.y);
            let radial=d-axis*long;
            let beat=mix(0.055*atrial,0.097*squeeze,vent)*anchored;
            q+=beat*(-radial-0.60*long*axis+0.38*cross(axis,radial));
            // Atrioventricular leaflets move most at their free margins.
            if ((parts[id]&0xffffffu)==0xe9d3c4u && src.y<1.304) {
                let free=1.0-smoothstep(1.258,1.298,src.y);
                q-=axis*(0.0038*squeeze*free);
            }
        } else {
            let d=q-vec3f(0.036,1.359,-0.012);
            let env=(1.0-smoothstep(0.03,0.18,length(d)))*chest;
            q+=d*pow(max(0.0,sin(t*6.2831853*1.25)),6.0)*env*0.035;
        }
    }
    return q;
}
@vertex fn model(@location(0) point: vec3f, @location(1) normal: vec4f, @location(2) id: u32,
                 @location(3) surface: vec4f) -> Vertex {
    let segment=(parts[id]>>24u)&0x3fu;
    let ghost=(parts[id]&GHOST)!=0u;
    let shaped=atlas_shape(point,id);
    var posed=pose(shaped,segment);
    var n=normal.xyz;
    if(camera.motion.x>0.5){n=normalize(pose(atlas_shape(point+0.00015*n,id),segment)-posed);}
    // Phone-wire antialiasing: grow opaque surfaces by a fixed fraction of a delivered pixel
    // so vessels and nerves narrower than a pixel stay continuous instead of breaking into
    // dashes. Organs grow by well under a millimetre; context and sections stay exact.
    var thin=0.0;
    if (!ghost && camera.options.x==0.0 && camera.frame.z>0.0 && (parts[id]&0xffffffu)!=LASH) {
        let pixel=delivered_pixel();
        let wide=width_of(id)/pixel;
        // A tube of known width grows only to what it needs, and fades by as much (`resolved`).
        // Muscles and sheets of tendon do not grow: at a sharp crease both sides would move apart, and
        // what lies behind shows. Strings of tendon have a width (`measure` in gpu.rs).
        let grow=select(select(camera.frame.w,0.0,fibrous(parts[id]&0xffffffu) && SAMPLES>1),0.5*max(0.0,LEAST_WIDTH-wide),wide>0.0 && SAMPLES>1);
        posed+=normalize(n+vec3f(0.0,0.0,1e-6))*grow*pixel;
        // Too thin to have a bright and a dark side: a pixel would show one of them by chance.
        if (SAMPLES>1 && wide>0.0) { thin=1.0-smoothstep(1.2,3.5,wide); }
    }
    let v = rotate(posed-camera.centre.xyz);
    var xy = v.xy / (camera.centre.w * vec2f(camera.angles.z, 1.0)) + camera.pan.xy;
    if (parts[id] == 0u) { xy = vec2f(3.0); }
    // Interpolate rest coordinates, not the posed world position: the texture
    // stretches with the muscle and doesn't slide across the surface in motion.
    var fibre=vec4f(0.0);
    let paint=parts[id]&0xffffffu;
    if (paint==INTACT_CORNEA && id<arrayLength(&frames)) {
        let frame=frames[id].origin;
        fibre=vec4f((point.xy-frame.xy)*frame.zw+0.5,0.0,0.0);
    }
    if (!ghost && fibrous(paint) && camera.options.w==0.0 && id<arrayLength(&frames)) {
        let frame=frames[id];
        let axis=select(vec3f(0,1,0),frame.axis.xyz,frame.axis.w>0.0);
        let across=normalize(cross(axis,select(vec3f(0,0,1),vec3f(0,1,0),abs(axis.z)>0.88)));
        let local=point-frame.origin.xyz;
        let spacing=select(1.0,max(frame.axis.w,0.4),frame.axis.w>0.0);
        fibre=vec4f(dot(local,across),dot(local,cross(axis,across)),dot(local,axis),
                    0.118*frame.origin.w)*(1000.0/spacing);
    }
    let depth=DEPTH_CENTRE-v.z*DEPTH_SCALE+select(0.0,0.5,ghost);
    let turned=mix(rotate(n),vec3f(0.0,0.0,length(n)),0.9*thin);
    return Vertex(vec4f(xy,depth,1.0),turned,point,id,normal.w,fibre,surface);
}
// Bundles, finer strands and sparse pale connective septa; suppress detail
// progressively as it falls below two pixels, including on grazing surfaces.
fn strands(p:vec3f,footprint:vec2f)->f32{
    let bend=1.15*sin(p.z*0.019+p.x*0.038)+0.32*sin(p.z*0.054+p.y*0.085);
    let uv=p.xy+vec2f(bend,0.6*bend+0.68*sin(p.x*0.09-p.z*0.026));
    let bundle=sin(uv*vec2f(0.67,0.81)+0.85*sin(uv.yx*0.34));
    let coarse=bundle*(1.0-smoothstep(vec2f(1.5),vec2f(3.9),footprint));
    var signal=0.48+dot(coarse,vec2f(0.104,0.082));
    if(min(footprint.x,footprint.y)<1.25){
        let phase=uv*vec2f(2.62,3.04)+1.15*bundle+0.62*bundle.yx;
        let strand=sin(phase);
        let ridge=0.5+0.5*cos(phase*0.5+bundle.yx);
        let r4=ridge*ridge*ridge*ridge;
        let medium=(0.105*strand+0.18*(r4*r4-0.20))
            *(1.0-smoothstep(vec2f(0.35),vec2f(1.25),footprint));
        let fine=sin(phase*2.8+strand.yx)
            *(1.0-smoothstep(vec2f(0.12),vec2f(0.42),footprint));
        signal+=dot(medium+0.084*fine,vec2f(1.0,0.8));
    }
    return saturate(signal);
}
struct GBuffer {
    @location(0) normal: vec4f,
    @location(1) id: u32,
    @location(2) surface: vec4f,
}
const OPEN_SURFACE = vec4f(1.0,0.0,0.0,0.0);
// What covers a sample: 0 the backdrop, a structure, or something behind the anatomy (the body's skin,
// other context, or a structure that is compared). 16 bits: 32-bit textures cannot have samples.
const BEHIND = 0x8000u;
const BEHIND_SKIN = 0x8001u;
const BEHIND_OTHER = 0x8002u;
fn part_of(key: u32) -> u32 {
    if (key < BEHIND) { return key; }
    return select(0u, key-BEHIND, key > BEHIND_OTHER);
}
fn cut_axis() -> vec3f {
    if (camera.cardiac.z>0.0) {return normalize(camera.cardiac.xyz);}
    var axis=vec3f(0.0);
    axis[i32(abs(camera.options.x))-1]=sign(camera.options.x);
    return axis;
}
fn plane_offset() -> f32 {
    let axis=i32(abs(camera.options.x))-1;
    return (camera.angles.w-camera.centre[axis])*cut_axis()[axis];
}
fn cut_distance(p: vec3f) -> f32 {
    return dot(p-camera.centre.xyz,cut_axis())-plane_offset();
}
fn section_normal() -> vec3f {
    return rotate(cut_axis());
}
// Outside the diamond of valid octahedral normals. Keep the ID attachment
// untouched: picking and depth tests still use the nearest retained triangle.
fn section_pixel(tissue:vec4f) -> bool {
    return all(tissue.xy==vec2f(1.0));
}
@fragment fn geometry(v: Vertex, @builtin(front_facing) front: bool) -> GBuffer {
    // Project after interpolation so a broad muscle fans continuously across
    // triangles. Soften convergence near the virtual attachment.
    let radius2=dot(v.fibre.xyz,v.fibre.xyz);
    let span=select(1.0,v.fibre.w*inverseSqrt(radius2+900.0),v.fibre.w>0.0);
    let p=vec3f(v.fibre.xy*span,v.fibre.z);
    let dx=dpdx(p.xy);
    let dy=dpdy(p.xy);
    let footprint=sqrt(dx*dx+dy*dy);
    let plane = i32(camera.options.x);
    if (plane != 0 && cut_distance(v.world)>0.0) { discard; }
    var n = normalize(v.normal);
    if (n.z < 0.0) { n = -n; }
    let paint=parts[v.id]&0xffffffu;
    let ghost=(parts[v.id]&GHOST)!=0u;
    if (ghost != (v.pos.z>=0.5)) { discard; }
    if (ghost) {
        // Comparison can pick a ghost directly; other context is passive.
        // material channels for shaded straight-alpha colour.
        let tint=vec3f(f32(paint>>16u),f32((paint>>8u)&255u),f32(paint&255u))/255.0;
        let skin=paint==0x5b7c95u;
        if (camera.mood.w>0.0) {
            // Around an open organ: the body is a warm outline seen from inside and the
            // neighbours are faint shapes. Only the shell behind the organ is drawn: the
            // skin has an inner surface too, and its front wall would veil everything.
            if (skin && v.pos.z < DEPTH_CENTRE + 0.5) { discard; }
            let key=max(0.0,dot(n,vec3f(-0.48,0.68,0.56)));
            let edge=1.0-n.z;
            let warm=mix(tint,vec3f(0.78,0.5,0.4),select(0.45,1.0,skin));
            let alpha=select(0.1+0.28*edge*edge+0.04*key, 0.05+0.3*edge*edge*edge, skin)*camera.mood.w;
            return GBuffer(vec4f(warm*(0.5+0.55*key),alpha),select(BEHIND_OTHER,BEHIND_SKIN,skin),OPEN_SURFACE);
        }
        let key=max(0.0,dot(n,vec3f(-0.48,0.68,0.56)));
        let light=0.46+0.42*key+0.12*n.z;
        let edge=1.0-n.z;
        let alpha=select(
            (0.16+0.17*edge*edge)*select(1.0,camera.pan.w,paint==0xf4deb5u),
            0.105+0.40*edge*edge+0.038*key,
            skin);
        return GBuffer(vec4f(mix(tint,vec3f(0.79,0.82,0.85),select(0.50,0.16,skin))*light,alpha),
            select(select(BEHIND_OTHER,BEHIND_SKIN,skin),BEHIND|v.id,camera.motion.w>0.5),OPEN_SURFACE);
    }
    let opacity=bitcast<f32>(parts[arrayLength(&parts)/3u+v.id]);
    if (opacity < 1.0) {
        var screen = fract(52.982 * fract(dot(floor(v.pos.xy), vec2f(0.06711,0.005838))));
        if (paint==0xd98b86u && opacity==0.75 && camera.frame.y>camera.frame.z*1.05) {
            // A balanced 2x2 mask gives the same coverage at every resolved
            // pixel, allowing the vessels under the lobes to stay continuous.
            let cell = vec2u(v.pos.xy) % vec2u(2u);
            screen = (f32(cell.x+2u*cell.y)+0.5)*0.25;
        }
        if (screen >= opacity) {discard;}
    }
    // On a closed surface the first hit after cutting is an exit iff the
    // ray entered the retained half-space inside that mesh.
    if (!front && (parts[v.id]&SECTION)!=0u && section_normal().z>0.001) {
        return GBuffer(vec4f(1.0,1.0,0.0,0.0),v.id,OPEN_SURFACE);
    }
    var fibre=0.5;
    if (camera.options.w==0.0 && fibrous(paint)) {
        fibre=strands(p,footprint);
        // The transverse gradients span the projected bundle width. Catch
        // light across the strands, fading the sheen on end-on views.
        let across=-0.562*dx-0.827*dy;
        let sheen=dot(across,across)/max(dot(footprint,footprint),0.0001);
        fibre=saturate(fibre+0.11*(sheen-0.5));
    } else if (camera.options.w==0.0 && camera.motion.x>0.5) {
        fibre=marble(v.world*84.0);
    }
    // Signed octahedral encoding of front-facing normals leaves two channels
    // for the original tendon mask and the filtered fascicle signal.
    let enc=n.xy/max(0.00001,dot(abs(n),vec3f(1.0)));
    if (paint==INTACT_CORNEA) {
        // Preserve subpixel stromal coordinates through the two UNORM8 targets.
        let local=clamp(v.fibre.xy,vec2f(0.),vec2f(1.))*255.;
        return GBuffer(vec4f(enc*0.5+0.5,floor(local)/255.),v.id,vec4f(1.,0.,fract(local)));
    }
    return GBuffer(vec4f(enc*0.5+0.5, v.tendon,fibre),v.id,v.surface);
}
// Four samples for each pixel. Light reads the first (see `atlas_shader.rs`).
const SAMPLES = 4;
@group(0) @binding(2) var normals: texture_multisampled_2d<f32>;
@group(0) @binding(3) var ids: texture_multisampled_2d<u32>;
@group(0) @binding(4) var depths: texture_depth_multisampled_2d;
fn part_at(px: vec2i) -> u32 { return part_of(textureLoad(ids,px,0).x); }
@group(0) @binding(6) var shadows: texture_2d<f32>;
@group(0) @binding(10) var surfaces: texture_multisampled_2d<f32>;
const KEY = vec3f(-0.385,0.567,0.728);
@vertex fn screen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i&1u)*4.0-1.0, f32(i>>1u)*4.0-1.0, 0.0, 1.0);
}
fn grain(p: vec3f) -> f32 {
    var v = fract(p*vec3f(0.1031,0.1030,0.0973));
    v += dot(v,v.yzx+33.33);
    return fract((v.x+v.y)*v.z);
}
fn marble(p: vec3f) -> f32 {
    let b = floor(p);
    let f = smoothstep(vec3f(0.0),vec3f(1.0),fract(p));
    let i = vec3f(1,0,0);
    let j = vec3f(0,1,0);
    let k = vec3f(0,0,1);
    return mix(mix(mix(grain(b),grain(b+i),f.x),mix(grain(b+j),grain(b+i+j),f.x),f.y),
               mix(mix(grain(b+k),grain(b+i+k),f.x),mix(grain(b+j+k),grain(b+i+j+k),f.x),f.y),f.z);
}
fn decode_normal(encoded:vec2f)->vec3f {
    let enc=encoded*2.0-1.0;
    return normalize(vec3f(enc,max(0.0,1.0-abs(enc.x)-abs(enc.y))));
}
@fragment fn contacts(@builtin(position) pos: vec4f) -> @location(0) vec2f {
    let px = vec2i(pos.xy);
    let depth = textureLoad(depths,px,0);
    if (depth>=0.5) {return vec2f(1.0);}
    let size = vec2f(textureDimensions(depths));
    let tissue=textureLoad(normals,px,0);
    // The exit surface depth is not the depth of the planar cut.
    if (section_pixel(tissue)) {return vec2f(1.0);}
    let n=decode_normal(tissue.xy);
    let scale = 2.0*camera.centre.w/size.y;
    // Contact shadows: sample the visible hemisphere in an expanding spiral.
    var occlusion = 0.0;
    var key_block = 0.0;
    // Interleaved angles cover the hemisphere across each 3x3 filter footprint.
    let jitter = fract(52.982*fract(dot(vec2f(px),vec2f(0.06711,0.005838))));
    let count = select(12, 24, camera.pan.z > 0.5);
    // Shaded pixels per delivered pixel: keep the reach constant on screen.
    let supersample = max(1.0,camera.frame.y/max(camera.frame.z,1.0));
    let radius = min(48.0*supersample,0.052/scale);
    var ray = vec2f(cos(jitter*6.283),sin(jitter*6.283));
    // Rotate by the golden angle without evaluating trig per depth sample.
    let spiral = mat2x2f(vec2f(-0.73737,0.67549),vec2f(-0.67549,-0.73737));
    for (var i = 0; i < count; i++) {
        let t = (f32(i)+jitter)/f32(count);
        let delta = vec2i(round(ray*(1.0+t*t*radius)));
        ray = spiral*ray;
        let tap = px+delta;
        if (any(tap<vec2i(0)) || any(tap>=vec2i(size))) {continue;}
        let sample_depth = textureLoad(depths,tap,0);
        if (sample_depth >= 0.5) { continue; }
        let dz = (depth-sample_depth)/DEPTH_SCALE;
        let dv = vec3f(vec2f(tap-px)*vec2f(scale,-scale),dz);
        let dist = max(length(dv),0.000001);
        let dir = dv/dist;
        let block = max(0.0,dot(n,dir)-0.075)*(1.0-smoothstep(0.004,0.078,dist));
        occlusion += block;
        key_block += block*max(0.0,dot(dir,KEY));
    }
    return exp(-vec2f(2.6*occlusion,3.8*key_block)/f32(count));
}
// Reject taps off the local tangent plane, preserving thin vessels and folds.
fn filter_contacts(px:vec2i,depth:f32,n:vec3f,scale:f32)->vec2f {
    var sum=vec2f(0.0);
    var weights=0.0;
    let last=vec2i(textureDimensions(depths))-1;
    for(var y=-1;y<=1;y++){
        for(var x=-1;x<=1;x++){
            let tap=clamp(px+vec2i(x,y),vec2i(0),last);
            let dz=(depth-textureLoad(depths,tap,0))/(DEPTH_SCALE*scale);
            let offset=vec3f(vec2f(tap-px)*vec2f(1,-1),dz);
            let h=dot(n,offset);
            let w=1.0/(1.0+0.32*f32(x*x+y*y)+4.0*h*h+0.06*dz*dz);
            sum+=textureLoad(shadows,tap,0).rg*w;
            weights+=w;
        }
    }
    return max(vec2f(0.26,0.18),sum/weights);
}
fn section_edge(px:vec2i,id:u32,radius:f32,n:vec3f)->f32 {
    let size=vec2i(textureDimensions(ids));
    var hits=0.0;
    var ray=vec2f(1,0);
    for(var i=0;i<8;i++){
        // Project a circle on the plane to an ellipse on screen.
        let slope=n.xy*vec2f(1,-1);
        let delta=ray-slope*(dot(slope,ray)/(1.0+n.z));
        let tap=px+vec2i(round(delta*radius));
        if(all(tap>=vec2i(0)) && all(tap<size)){
            if(part_at(tap)!=id || !section_pixel(textureLoad(normals,tap,0))){
                hits+=1.0;
            }
        }
        ray=vec2f(ray.x-ray.y,ray.x+ray.y)*0.70710678;
    }
    return saturate(hits*0.36);
}
fn section_color(px:vec2i,id:u32,uv:vec2f,scale:f32,base:vec3f)->vec3f {
    let n=section_normal();
    let xy=(uv*vec2f(1,-1)-camera.pan.xy)*camera.centre.w*vec2f(camera.angles.z,1);
    let distance=plane_offset();
    let z=(distance-dot(xy,n.xy))/n.z;
    let basis=mat3x3f(rotate(vec3f(1,0,0)),rotate(vec3f(0,1,0)),rotate(vec3f(0,0,1)));
    let world=camera.centre.xyz+vec3f(xy,z)*basis;
    let outline=section_edge(px,id,1.35*max(1.0,camera.frame.y/max(camera.frame.z,1.0)),n);
    var color=base;
    if(camera.options.w==0.0){
        // Illustrative material sampled on the plane, not measured interiors.
        let variation=marble(world*145.0)-0.5;
        if((parts[id]&0xffffffu)==0xf4deb5u){
            var cortex=outline;
            if(scale<0.001){
                cortex=mix(outline,section_edge(px,id,0.0016/scale,n),
                           1.0-smoothstep(0.0007,0.001,scale));
            }
            let detail=1.0-smoothstep(0.00022,0.0011,scale/n.z);
            var lattice=0.0;
            if(detail>0.0){
                let fine=marble(world*1860.0)-0.5;
                let field=marble(world*940.0)+0.38*fine;
                lattice=detail*(0.59-smoothstep(0.01,0.16,abs(field-0.5))+0.55*fine);
            }
            let core=vec3f(0.88,0.75,0.57)+vec3f(0.12,0.16,0.18)*variation
                     +vec3f(0.22,0.28,0.27)*lattice;
            color=mix(core,vec3f(0.99,0.93,0.79),cortex);
        }else if(camera.mood.w>0.0 && (parts[id]&0xffffffu)==0xc26559u){
            // Cut heart muscle in a close-up: deep red, streaked along the fibres, darker
            // and moister toward the cut's rim.
            let streak=marble(world*vec3f(1100.0,380.0,1100.0))*0.6+marble(world*vec3f(2600.0,900.0,2600.0))*0.4;
            let speck=smoothstep(0.7,0.95,marble(world*3200.0));
            color=vec3f(0.6,0.17,0.15)*(0.74+0.5*streak)*(1.0+0.12*variation)*(1.0-0.5*speck);
        }else if(camera.mood.w>0.0){
            color=pow(base,vec3f(1.4))*(0.93+0.19*variation);
        }else{
            color=base*(0.93+0.19*variation);
        }
        color*=0.84+0.19*max(0.0,dot(n,KEY));
    }else if(camera.options.w==2.0){
        color=vec3f(0.84,0.88,0.93);
    }
    let rim=select(0.79,0.24,camera.cardiac.w>0.0);
    return color*(1.0-rim*outline);
}
fn highlight(id:u32,color:vec3f,edge:f32)->vec4f {
    var result=color;
    if (camera.mood.w>=0.99 && (material_word(id)&0x80000000u)!=0u) {
        let grey=dot(result,vec3f(0.333333));
        result=mix(result,vec3f(grey),0.45)*0.4;
    }
    // Restrained neutral/cool highlights: golden-yellow overlays made skeletal
    // views look uniformly yellow from above.
    if (id == u32(camera.options.z)) { result = mix(result,vec3f(0.62,0.82,0.95),0.34+0.22*edge); }
    if (id == u32(camera.options.y)) { result += vec3f(0.075,0.090,0.110)+0.055*edge; }
    return vec4f(result,1.0);
}
// ----------------------------------------------------------------------------------------
// Organ close-ups: wet tissue, physically based, under a warm studio rig. Each tissue has a
// linear albedo and a roughness; one procedural height field per tissue drives both its colour
// and its relief; GGX highlights are compressed with a soft knee so they stay white without
// blowing out; a filmic curve maps the result to the display. Lights are in view space.
struct Tissue { albedo: vec3f, rough: f32, bump: f32, freq: f32, kind: u32 }
const WALL = 1u;
const ARTERY = 2u;
const VEIN = 3u;
const LEAFLET = 4u;
const VESSEL = 5u;
const LUNG = 6u;
const GUT = 7u;
const DIAPHRAGM = 8u;
const SKIN = 9u;
const LYMPH = 10u;
const RIG_KEY = vec3f(-0.5657,0.7071,0.4243);
const RIG_RIM = vec3f(0.6364,0.1872,-0.7487);
const RIG_UNDER = vec3f(0.6667,-0.6667,0.3333);
const RIG_LAMP = vec3f(-0.2493,-0.2792,0.9273);
const RIG_FILL = vec3f(0.3896,0.8990,0.1998);
const PI = 3.14159265;
fn hex_linear(hex: u32) -> vec3f {
    return pow(vec3f(f32(hex>>16u),f32((hex>>8u)&255u),f32(hex&255u))/255.0,vec3f(2.2));
}
/// Tissue by catalogue colour (to become a material id per part).
struct Material { base:vec4f, surface:vec4f }
@group(0) @binding(11) var<storage, read> materials: array<Material>;
// The word also has the width of thin tubes, in steps of 0.02 mm: bits 12 to 27, 0 if not known.
const WIDTH_UNIT = 0.00002;
fn width_of(id: u32) -> f32 {
    return f32((material_word(id)>>12u)&0xffffu)*WIDTH_UNIT;
}
fn delivered_pixel() -> f32 { return 2.0*camera.centre.w/max(camera.frame.z,1.0); }
// Tubes are drawn at least so many pixels wide: then a line has a shaded pixel in every row.
const LEAST_WIDTH = 1.5;
// How much of its colour a tube keeps that is drawn wider than it is.
fn fade_of(id: u32) -> f32 {
    // On a section nothing is widened.
    if (camera.options.x!=0.0) { return 1.0; }
    let wide = width_of(id)/delivered_pixel();
    return select(1.0,clamp(wide/LEAST_WIDTH,0.0,1.0),wide>0.0);
}
fn material_word(id:u32)->u32 {
    return parts[(arrayLength(&parts)/3u)*2u+id];
}
fn tissue_of(id: u32, packed: u32) -> Tissue {
    let slot=material_word(id)&0xfffu;
    if (slot==0u || slot>=arrayLength(&materials)) {
        return Tissue(hex_linear(packed)*0.8,0.4,0.5,200.0,0u);
    }
    let m=materials[slot];
    return Tissue(m.base.rgb,m.base.w,m.surface.x,m.surface.y,u32(m.surface.z));
}
/// Tissue surface height in [0, 1]: broad, medium, fine and grain octaves. Octaves finer than
/// about two shaded pixels fade to their mean, so the surface never shimmers.
fn tissue_height(p: vec3f, f: f32, footprint: f32) -> f32 {
    let fine = 1.0-smoothstep(0.25,0.5,footprint*f*6.7);
    let speck = 1.0-smoothstep(0.25,0.5,footprint*f*17.0);
    return 0.28*marble(p*f*0.37)+0.5*marble(p*f+1.7)
        +0.17*mix(0.5,marble(p*f*6.7+4.1),fine)
        +0.05*mix(0.5,marble(p*f*17.0+8.3),speck);
}
/// Heart muscle bundles wind obliquely around the ventricles: a sheared, gently warped frame
/// in which noise stretched along one axis reads as fibres.
fn fibre_frame(p: vec3f) -> vec3f {
    let q = vec3f(0.79*p.x+0.61*p.y,-0.61*p.x+0.79*p.y,p.z);
    return q+0.0025*vec3f(marble(p*70.0),marble(p*70.0+9.1),0.0);
}
/// GGX with height-correlated Smith visibility and Schlick Fresnel (F0 0.04), times N·L.
/// The camera is orthographic: the view vector is +z.
fn ggx(n: vec3f, l: vec3f, rough: f32) -> f32 {
    let h = normalize(l+vec3f(0.0,0.0,1.0));
    let nl = saturate(dot(n,l));
    let nv = max(n.z,0.0001);
    let nh = saturate(dot(n,h));
    let a = rough*rough;
    let a2 = a*a;
    let q = nh*nh*(a2-1.0)+1.0;
    let d = a2/(PI*q*q);
    let vis = 0.5/(nl*sqrt(nv*nv*(1.0-a2)+a2)+nv*sqrt(nl*nl*(1.0-a2)+a2)+0.00001);
    let f = 0.04+0.96*pow(1.0-saturate(h.z),5.0);
    return d*vis*f*nl;
}
/// Filmic tone curve (the widely used ACES fit by Stephen Hill), with its 1/0.6 pre-gain.
fn aces(c: vec3f) -> vec3f {
    let into = mat3x3f(vec3f(0.59719,0.07600,0.02840),vec3f(0.35458,0.90834,0.13383),vec3f(0.04823,0.01566,0.83777));
    let out = mat3x3f(vec3f(1.60475,-0.10208,-0.00327),vec3f(-0.53108,1.10813,-0.07276),vec3f(-0.07367,-0.00605,1.07602));
    let x = into*(c/0.6);
    let y = (x*(x+0.0245786)-0.000090537)/(x*(0.983729*x+0.4329510)+0.238081);
    return saturate(out*y);
}
/// A shaded close-up pixel, display-encoded. `behind`: metres behind an open section plane.
/// `baked`: the sidecar's AO, fat and contact for this pixel (1, 0, 0 without one).
fn wet_tissue(t: Tissue, n0: vec3f, world: vec3f, basis: mat3x3f, settled: bool, footprint: f32,
              ao: f32, visibility: f32, behind: f32, baked: vec4f) -> vec3f {
    var n = n0;
    var albedo = t.albedo;
    var rough = t.rough;
    if (t.kind==LYMPH) {
        let phase=world.y*224.0-camera.idle.x*3.1415927;
        albedo*=1.+0.48*smoothstep(0.65,1.,cos(phase));
    }
    if (t.kind==SKIN) {
        let warmth=marble(world*120.)-0.5;
        let freckle=smoothstep(0.78,0.94,marble(world*730.));
        let pores=smoothstep(0.61,0.90,marble(world*2880.));
        albedo*=vec3f(1.03,0.98,0.92)*(1.+0.17*warmth-0.13*freckle-0.12*pores);
        rough+=0.075*pores;
    }
    let vessel = t.kind == ARTERY || t.kind == VEIN || t.kind == VESSEL;
    if (t.kind == WALL && baked.y > 0.0) {
        // Epicardial fat in the grooves: lobulated, paler and a little glossier.
        let lobule = marble(world*810.0);
        let fat = vec3f(0.575,0.319,0.201)*(0.72+0.56*lobule);
        albedo = mix(albedo,fat,baked.y*(0.24+0.28*lobule)*1.6);
        rough = mix(rough,0.3,0.5*baked.y);
    }
    // Where a vessel lies on the wall, both sides darken (contact); vessels darken more.
    albedo *= 1.0-select(0.3,0.43,vessel)*baked.z;
    if (settled) {
        var h = tissue_height(world,t.freq,footprint);
        albedo *= 0.5+0.85*h;
        if (t.kind == WALL) {
            // Muscle bundles show through the epicardium as soft streaks.
            albedo *= 0.84+0.32*marble(fibre_frame(world)*vec3f(260.0,820.0,260.0));
        } else if (t.kind == LUNG) {
            // Slate mottling along the lobule borders.
            let lobule = smoothstep(0.35,0.5,abs(marble(world*120.0)-0.5)*2.0);
            albedo = mix(albedo,albedo*vec3f(0.55,0.6,0.75),0.45*lobule);
        } else if (t.kind == GUT) {
            // Redder where vessels run under the serosa.
            let veins = smoothstep(0.55,0.85,marble(world*vec3f(70.0,120.0,70.0))*0.6+marble(world*vec3f(170.0,260.0,170.0))*0.4);
            albedo = mix(albedo,albedo*vec3f(0.8,0.55,0.55),0.5*veins);
        } else if (t.kind == LEAFLET) {
            // Pale fibrous crests.
            albedo += vec3f(0.14,0.10,0.08)*smoothstep(0.55,0.8,h);
        }
        rough = clamp(rough+0.12*(0.5-h),0.22,0.6);
        // Relief: the same height field, differenced along the surface (0.45 mm amplitude).
        let nw = n0*basis;
        let t1 = normalize(cross(nw,select(vec3f(0.0,1.0,0.0),vec3f(1.0,0.0,0.0),abs(nw.y)>0.9)));
        let t2 = cross(nw,t1);
        let eps = max(footprint,0.00004);
        var h1 = tissue_height(world+t1*eps,t.freq,footprint);
        var h2 = tissue_height(world+t2*eps,t.freq,footprint);
        if (t.kind == WALL) {
            // The relief follows the bundles: ridges more than bumps.
            let s = vec3f(300.0,950.0,300.0);
            h = 0.55*h+0.45*marble(fibre_frame(world)*s+3.3);
            h1 = 0.55*h1+0.45*marble(fibre_frame(world+t1*eps)*s+3.3);
            h2 = 0.55*h2+0.45*marble(fibre_frame(world+t2*eps)*s+3.3);
        }
        let gradient = basis*((h1-h)*t1+(h2-h)*t2)/eps;
        n = normalize(n0-t.bump*0.00045*gradient);
    }
    if (t.kind == WALL) {
        // Deeper absorption between fibre bundles, preserving the bright surface glints.
        albedo *= vec3f(0.79,0.74,0.73);
        // Satin at grazing angles: the relief flattens and the highlight widens.
        let profile = 1.0-smoothstep(0.18,0.64,abs(n0.z));
        n = normalize(mix(n,n0,0.89*profile));
        rough = mix(rough,0.6,profile);
    }
    // Inside an opened organ the light from behind is blocked by the wall in front.
    let open = smoothstep(0.0005,0.006,behind);
    let key = hex_linear(0xfff0dbu)*2.35*visibility;
    let rim = hex_linear(0xffaf8cu)*2.0*(1.0-open);
    let under = hex_linear(0xbedce7u)*0.35;
    let lamp = hex_linear(0xffe1c4u)*0.32;
    let fill = hex_linear(0xffd2b7u)*0.22;
    let sky = mix(hex_linear(0xa56c7au),hex_linear(0xffe9dfu),0.5*n.y+0.5)*select(0.62,0.44,camera.cardiac.w>0.0);
    let irradiance = key*saturate(dot(n,RIG_KEY))+rim*saturate(dot(n,RIG_RIM))
        +under*saturate(dot(n,RIG_UNDER))+lamp*saturate(dot(n,RIG_LAMP))
        +fill*saturate(dot(n,RIG_FILL))+sky*ao;
    var spec = key*ggx(n,RIG_KEY,rough)+rim*ggx(n,RIG_RIM,rough)+lamp*ggx(n,RIG_LAMP,rough)
        +fill*ggx(n,RIG_FILL,rough);
    spec *= mix(1.0,ao,0.7)*mix(1.0,baked.x,0.5);
    if (vessel) {
        // A vessel loses its highlight on the side pressed into the wall.
        spec *= 1.0-(0.32+0.55*smoothstep(0.085,0.86,baked.z))*smoothstep(0.0,0.085,baked.z);
    }
    // Soft knee: bright highlights keep their shape but never clip.
    let peak = max(spec.r,max(spec.g,spec.b));
    spec *= 1.0-smoothstep(0.08,0.56,peak)*peak/(0.79+peak);
    // Baked AO darkens diffuse light in folds and under vessels (tinted like the reference).
    var color = albedo/PI*irradiance*(0.22+0.78*baked.x)+spec;
    // Warm crease shadows.
    color *= 1.0-(1.0-ao)*vec3f(0.91,1.0,1.05)*0.7;
    if (behind > 0.0) {
        // Chambers behind the cut sink into a dark red haze.
        color *= 1.0-0.4*smoothstep(0.002,0.031,behind);
        color = mix(color,vec3f(0.12,0.009,0.014),0.24*smoothstep(0.0014,0.031,behind));
    }
    if (camera.cardiac.w>0.0) {
        color*=mix(vec3f(0.77,0.74,0.76),vec3f(1.0),smoothstep(0.015,0.18,max(color.r,max(color.g,color.b))));
    }
    return pow(aces(color*1.025),vec3f(1.0/2.2));
}
// An intact eye shows a refracted iris under a smooth tear film. The pupil
// and radial stroma are illustrative, parameterised in the cornea's local frame.
fn globe(uv:vec2f,n:vec3f,scale:f32,ao:f32) -> vec3f {
    let p=2.0*uv-1.0;
    let r=length(p);
    let theta=atan2(p.y,p.x+0.00001);
    let unit=p/max(0.001,r);
    let detail=1.0-smoothstep(0.00004,0.00028,scale);
    let pupil=0.318+select(camera.idle.w,0.0,camera.idle.w>1.5)*(0.014*sin(1.17*camera.idle.x)+0.009*sin(2.83*camera.idle.x));
    let span=(r-pupil)/(0.87-pupil);
    let warp=marble(vec3f(unit*13.,span*3.));
    let streak=unit+0.018*(warp-0.5)*vec2f(-unit.y,unit.x);
    let radial=0.51*marble(vec3f(streak*61.,span*2.7))+0.32*marble(vec3f(streak*147.,span*4.))
        +0.17*marble(vec3f(streak*271.,span*7.));
    let ring=1.-smoothstep(0.032,0.106,abs(span-0.38-0.22*(warp-0.5)));
    let arcs=0.068*sin(144.*r+6.*warp)*smoothstep(0.56,0.8,span);
    let pigment=saturate(0.45+detail*(1.43*(radial-0.5)+0.23*(warp-0.5)+0.12*ring+arcs));
    let amber=mix(vec3f(0.104,0.046,0.025),vec3f(0.73,0.405,0.159),pigment);
    let iris=amber*(0.49+0.51*smoothstep(0.0,0.13,span))*(1.0-0.79*smoothstep(0.69,0.865,r));
    let eye=mix(vec3f(0.014,0.009,0.012),iris,smoothstep(pupil-0.01,pupil+0.012,r));
    let scatter=mix(eye,vec3f(0.755,0.681,0.625),smoothstep(0.851,0.975,r));
    let shine=pow(saturate(dot(n,normalize(vec3f(-0.27,0.29,1.0)))),375.0);
    let glint=pow(saturate(dot(n,normalize(vec3f(0.33,0.23,1.0)))),1070.0);
    let film=vec3f(0.064,0.083,0.117)*smoothstep(-0.27,0.52,p.y);
    return (scatter*(0.87-0.29*p.y)+film)*ao+vec3f(0.95,0.96,1.0)*(shine+0.62*glint);
}
@fragment fn studio(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let px = vec2i(pos.xy);
    let size = vec2f(textureDimensions(ids));
    let uv = (pos.xy/size-0.5)*2.0;
    let id = part_at(px);
    let tissue = textureLoad(normals,px,0);
    let organ = camera.mood.w;
    var bg = vec3f(0.043,0.050,0.058)+vec3f(0.092,0.098,0.101)*exp(-1.32*dot(uv,uv));
    if (organ>0.0) {
        // A dark, warm surround with a soft glow of the organ's own colour, as if the
        // tissue around it were out of focus.
        // The organ lies in its bed: out-of-focus folds of tissue, lit from the same side,
        // with warm crests; darker toward the frame.
        let r=uv*vec2f(camera.angles.z,1.0);
        let warp=vec3f(r*1.4,0.3)+vec3f(marble(vec3f(r*1.1,4.0)),marble(vec3f(r*1.1,7.0)),select(camera.idle.x,0.0,camera.idle.w>1.5)*0.01)*1.1;
        let folds=marble(warp*1.5)*0.58+marble(warp*3.4+2.0)*0.30+marble(warp*8.6+1.6)*0.12;
        let crest=smoothstep(0.5,0.9,folds);
        let fall=exp(-0.24*dot(r,r));
        let mid=pow(camera.mood.rgb,vec3f(1.0/2.2))*0.72;
        var warm=mix(mid*0.22,mid,folds*fall)+mid*0.9*crest*fall*(0.6+0.4*smoothstep(0.0,1.0,-r.x+0.5));
        if(camera.cardiac.w>0.0) {
            let radius=length(r*vec2f(1.23,1.0));
            let crease=marble(warp*2.7+vec3f(0.0,0.0,4.0));
            let bed=exp(-7.0*(radius-0.92)*(radius-0.92));
            warm=warm*(0.28+0.83*fall)*(0.49+0.52*crease)
                +mid*bed*smoothstep(0.35,0.83,crease)*0.42;
        }
        bg=mix(bg,warm,organ);
    }
    if (id == 0u || (parts[id]&GHOST)!=0u) {
        let floor_y = camera.centre.y / camera.centre.w - camera.pan.y;
        let shadow_uv = vec2f((uv.x-camera.pan.x)*camera.angles.z*camera.centre.w/0.32,
            (uv.y-floor_y)*camera.centre.w/0.048);
        let contact = exp(-dot(shadow_uv, shadow_uv))*max(0.0,cos(camera.angles.y))*(1.0-organ);
        return vec4f(mix(bg*(1.0-0.60*contact),tissue.rgb,tissue.a),1.0);
    }
    let scale = 2.0*camera.centre.w/size.y;
    let packed = parts[id]&0xffffffu;
    var base = vec3f(f32(packed>>16u),f32((packed>>8u)&255u),f32(packed&255u))/255.0;
    if(section_pixel(tissue)){
        return highlight(id,section_color(px,id,uv,scale,base),0.0);
    }
    var n=decode_normal(tissue.xy);
    let depth = textureLoad(depths,px,0);
    let shadow=filter_contacts(px,depth,n,scale);
    let ao=shadow.x;
    let visibility=shadow.y;
    let edge = (1.0-n.z)*(1.0-n.z);
    if (packed==INTACT_CORNEA) {
        let iris_uv=tissue.zw+textureLoad(surfaces,px,0).zw/255.;
        return highlight(id,globe(iris_uv,n,scale,ao),edge);
    }
    if (organ>=0.99 && camera.options.w==0.0 && !fibrous(packed)) {
        let projected=vec3f((uv*vec2f(1,-1)-camera.pan.xy)*camera.centre.w*vec2f(camera.angles.z,1.0),(DEPTH_CENTRE-depth)/DEPTH_SCALE);
        let basis=mat3x3f(rotate(vec3f(1,0,0)),rotate(vec3f(0,1,0)),rotate(vec3f(0,0,1)));
        let world=camera.centre.xyz+projected*basis;
        var behind=0.0;
        if (camera.options.x!=0.0) {
            behind=max(0.0,-cut_distance(world));
        }
        let baked=textureLoad(surfaces,px,0);
        let lit=wet_tissue(tissue_of(id,packed),n,world,basis,camera.motion.x<0.5,scale/max(n.z,0.2),ao,visibility,behind,baked);
        return highlight(id,lit,edge);
    }
    var color = base*(0.74+0.26*n.z)*ao*(0.22+0.78*textureLoad(surfaces,px,0).x);
    if (camera.options.w == 0.0) {
        // Moist organ capsule by default. Keep the catalogue's colour cues.
        var gloss=0.155;
        var exponent=48.0;
        var wrap=0.23;
        // Strength of the fine surface relief added to settled frames (0 = none).
        var relief=0.0;
        var world=vec3f(0.0);
        var basis=mat3x3f(vec3f(1,0,0),vec3f(0,1,0),vec3f(0,0,1));
        if (fibrous(packed)) {
            let fibres=tissue.a-0.48;
            // Pale septa continue into the insertion along the same fascicles.
            let insertion=select(smoothstep(0.09,0.89,tissue.b+0.27*fibres),1.0,packed==0xe7d8c5u);
            let belly=vec3f(0.79,0.296,0.243);
            let septa=smoothstep(0.19,0.50,fibres);
            base=mix(belly+vec3f(0.26,0.20,0.17)*fibres,
                     vec3f(0.948,0.906,0.836)+0.13*fibres,
                     mix(0.18*septa,1.0,insertion));
            gloss=0.092+0.045*insertion+0.12*fibres;
            exponent=17.0+19.0*insertion;
            wrap=0.26;
            // The broad diaphragm is darker than an isolated muscle belly.
            let muscle=tissue_of(id,packed);
            if (muscle.kind==DIAPHRAGM) {
                let muscle_color=pow(muscle.albedo,vec3f(1.0/2.2));
                base=mix(muscle_color*(0.78+0.29*fibres),vec3f(0.74,0.54,0.42),insertion*0.68);
                gloss=0.052;
            }
        } else {
            let bone=packed==0xf4deb5u;
            let lung=packed==0xd98b86u;
            var mottling=tissue.a-0.5;
            var pores=0.0;
            // In motion the geometry pass supplies rest-space variation.
            // Otherwise evaluate it only once per visible pixel.
            if(camera.motion.x<0.5){
                let projected=vec3f((uv*vec2f(1,-1)-camera.pan.xy)*camera.centre.w*vec2f(camera.angles.z,1.0),(DEPTH_CENTRE-depth)/DEPTH_SCALE);
                basis=mat3x3f(rotate(vec3f(1,0,0)),rotate(vec3f(0,1,0)),rotate(vec3f(0,0,1)));
                world=camera.centre.xyz+projected*basis;
                mottling=marble(world*84.0)-0.5;
                let detail=1.0-smoothstep(0.00025,0.0012,scale/max(n.z,0.15));
                if((bone || lung) && detail>0.0){
                    pores=smoothstep(0.63,0.90,marble(world*760.0))*detail;
                }
            }
            if(bone){
                // Neutral warm-ivory bone, not saturated yellow when lit from above.
                base=vec3f(0.914,0.897,0.846)+vec3f(0.052,0.076,0.105)*mottling
                     -vec3f(0.052,0.060,0.070)*pores;
                gloss=0.042*(1.0-pores);
                exponent=14.0;
                wrap=0.12;
                relief=0.34;
            } else if(packed==0xb9cbd5u){
                base=vec3f(0.80,0.855,0.873)+0.035*mottling;
                gloss=0.19;
                exponent=58.0;
            } else if(packed==0xe54940u || packed==0x659ee0u){
                base=select(vec3f(0.18,0.337,0.742),vec3f(0.817,0.139,0.138),packed==0xe54940u);
                if(organ>0.0){
                    // On an organ: arteries a glossy scarlet, veins a deep plum.
                    base=mix(base,select(vec3f(0.24,0.1,0.25),vec3f(0.78,0.16,0.11),packed==0xe54940u),organ);
                }
                base*=1.0+0.046*mottling;
                gloss=0.235;
                exponent=54.0;
                wrap=0.34;
                relief=0.25;
            } else if(packed==0x983f38u || packed==0x954659u || packed==0xbc6853u){
                // Smooth, reflective capsules over darker parenchyma.
                base+=vec3f(0.112,0.051,0.042)*mottling;
                gloss=0.39+0.065*mottling;
                exponent=86.0;
                wrap=0.18;
                relief=0.5;
            } else if(packed==0xc26559u){
                // Myocardium under a wet epicardium: deep red with darker veining and
                // streaks running with the muscle.
                var streak=0.0;
                if(camera.motion.x<0.5){
                    streak=marble(world*vec3f(260.0,820.0,260.0))-0.5;
                }
                base=vec3f(0.46,0.105,0.088)+vec3f(0.17,0.07,0.055)*mottling+vec3f(0.08,0.03,0.025)*streak;
                gloss=0.36;
                exponent=74.0;
                wrap=0.3;
                relief=0.85;
            } else if(packed==0xe8996eu || packed==0xc3856au){
                base=select(vec3f(0.939,0.694,0.59),vec3f(0.865,0.604,0.503),packed==0xc3856au);
                base+=vec3f(0.048,0.11,0.097)*mottling;
                gloss=0.24;
                exponent=60.0;
                wrap=0.36;
                relief=0.6;
            } else if(packed==0xf2c85bu || packed==0xf5cd67u){
                base=vec3f(0.977,0.818,0.457)+0.085*mottling;
                gloss=0.096;
                exponent=28.0;
                wrap=0.32;
            } else if(lung){
                base=vec3f(0.745,0.505,0.486)+vec3f(0.17,0.225,0.22)*mottling-0.14*pores;
                gloss=0.12;
                exponent=30.0;
                relief=0.6;
            } else {
                base*=1.0+0.115*mottling;
                gloss+=0.07*mottling;
                relief=0.45;
                if(packed==0xc6a893u || packed==0xe6d6c3u){gloss=0.062; relief=0.2;}
            }
            if(organ>0.0 && !bone && packed!=0xc26559u && packed!=0xe54940u && packed!=0x659ee0u){
                // Close-up organs: the colour of fresh tissue, varied at three scales (broad
                // blotches, lobules or vessels, fine grain) under a broad wet sheen.
                var blotch=0.0;
                var fine=0.0;
                if(camera.motion.x<0.5){
                    blotch=marble(world*31.0)+0.5*marble(world*67.0+2.3)-0.75;
                    fine=marble(world*410.0)-0.5;
                }
                var deep=pow(base,vec3f(1.45))*1.1;
                var sheen=gloss*1.15+0.04;
                if(packed==0x983f38u){
                    // Liver: dark red-brown with a faint lobular stipple under the capsule.
                    deep=vec3f(0.33,0.095,0.068)*(1.0+0.5*blotch)+vec3f(0.05,0.012,0.01)*fine;
                    sheen=0.3;
                } else if(packed==0x954659u){
                    deep=vec3f(0.3,0.085,0.13)*(1.0+0.45*blotch);
                    sheen=0.28;
                } else if(packed==0xbc6853u){
                    // Kidney, ureter and bladder: a smooth red-brown capsule.
                    deep=vec3f(0.42,0.13,0.095)*(1.0+0.42*blotch)+vec3f(0.04,0.01,0.01)*fine;
                    sheen=0.3;
                } else if(packed==0xe8996eu || packed==0xc3856au){
                    // Gut: pink serosa, redder where vessels run under it.
                    let veins=marble(world*vec3f(70.0,120.0,70.0))*0.6+marble(world*vec3f(170.0,260.0,170.0))*0.4;
                    let vessels=smoothstep(0.55,0.85,veins);
                    deep=mix(vec3f(0.72,0.4,0.36),vec3f(0.6,0.24,0.22),0.35*vessels+0.2*max(blotch,0.0))*(1.0+0.12*fine);
                    if(packed==0xc3856au){deep*=vec3f(0.92,0.86,0.8);}
                    sheen=0.26;
                } else if(lung){
                    // Lung: pale rose with slate mottling at the lobule borders.
                    let lobule=smoothstep(0.35,0.5,abs(marble(world*120.0)-0.5)*2.0);
                    deep=mix(vec3f(0.8,0.56,0.55),vec3f(0.5,0.36,0.4),0.35*lobule+0.25*max(blotch,0.0))*(1.0+0.15*fine);
                    sheen=0.16;
                } else if(packed==0xe5cdb2u){
                    deep=vec3f(0.86,0.76,0.66)*(1.0+0.2*blotch);
                    sheen=0.2;
                } else if(packed==0xf2b671u){
                    deep=vec3f(0.84,0.6,0.42)*(1.0+0.3*blotch+0.12*fine);
                    sheen=0.2;
                } else if(packed==0xe9d3c4u){
                    // Valve leaflets and tendon cords: pale, glossy, faintly pink.
                    deep=vec3f(0.84,0.72,0.64)*(1.0+0.2*blotch)+vec3f(0.04,0.03,0.03)*fine;
                    sheen=0.42;
                } else if(packed==0xb4554cu){
                    // Great-vessel roots: thick pink-red walls.
                    deep=vec3f(0.56,0.2,0.17)*(1.0+0.35*blotch)+vec3f(0.05,0.02,0.02)*fine;
                    sheen=0.34;
                } else if(packed==0x6d3a52u){
                    deep=vec3f(0.27,0.11,0.19)*(1.0+0.35*blotch);
                    sheen=0.34;
                } else if(packed==0x93aa50u){
                    deep=vec3f(0.3,0.42,0.16)*(1.0+0.3*blotch);
                    sheen=0.34;
                }
                base=mix(base,deep,organ);
                gloss=mix(gloss,sheen,organ);
                exponent=mix(exponent,30.0,organ);
                relief=max(relief,0.55*organ);
            }
            // Fine relief: tilt the normal along a two-octave noise gradient, faded out
            // once a pixel covers more than about a millimetre.
            if(camera.motion.x<0.5 && relief>0.0){
                let fade=1.0-smoothstep(0.00035,0.0016,scale/max(n.z,0.2));
                if(fade>0.0){
                    let f=1500.0;
                    let q=world*f;
                    let d=0.3;
                    let h0=marble(q)+0.45*marble(q*2.7+5.1);
                    let hx=marble(q+vec3f(d,0,0))+0.45*marble((q+vec3f(d,0,0))*2.7+5.1);
                    let hy=marble(q+vec3f(0,d,0))+0.45*marble((q+vec3f(0,d,0))*2.7+5.1);
                    let hz=marble(q+vec3f(0,0,d))+0.45*marble((q+vec3f(0,0,d))*2.7+5.1);
                    let gv=basis*(vec3f(hx,hy,hz)-h0)/d;
                    n=normalize(n-relief*fade*0.16*(gv-n*dot(gv,n)));
                }
            }
        }
        let fill=normalize(vec3f(0.65,0.12,0.42));
        let rim=normalize(vec3f(0.65,0.55,-0.48));
        let diffuse=saturate((dot(n,KEY)+wrap)/(1.0+wrap));
        // The organ close-up is lit for contrast: less ambient, a warm fill and rim.
        let ambient=mix(vec3f(0.315,0.303,0.299)+vec3f(0.048,0.065,0.089)*n.y,
                        vec3f(0.17,0.15,0.145)+vec3f(0.03,0.03,0.04)*n.y,organ);
        let light=ambient+mix(vec3f(0.208,0.235,0.277),vec3f(0.2,0.16,0.15),organ)*max(0.0,dot(n,fill));
        // A broad softbox around a tighter reflection on wet tissue.
        let halfDot=saturate(dot(n,normalize(KEY+vec3f(0,0,1))));
        let broad=pow(halfDot,0.25*exponent);
        let spec=0.29*broad+0.71*broad*broad*broad*broad;
        let back=max(0.0,dot(n,rim))*(0.22+0.78*edge);
        let scatter=vec3f(0.26,0.098,0.062)*wrap*(1.0-diffuse);
        // Ambient and direct visibility are distinct: keep bounce in creases.
        let direct=base*mix(vec3f(0.689,0.661,0.628),vec3f(0.98,0.9,0.84),organ)*diffuse+gloss*spec*(1.0+0.6*organ);
        color=base*(light+scatter)*ao+direct*visibility*sqrt(ao)
            +mix(vec3f(0.23,0.265,0.32),vec3f(0.34,0.17,0.13),organ)*back*ao;
        if(organ>0.0 && camera.options.x!=0.0 && camera.motion.x<0.5){
            // Looking into an opened organ: surfaces deeper behind the cut fall into shadow,
            // so the chambers read as hollows framed by the cut wall.
            let axis=i32(abs(camera.options.x))-1;
            let behind=(camera.angles.w-world[axis])*sign(camera.options.x);
            color*=mix(1.0,0.28,smoothstep(0.002,0.034,behind));
        }
        let excess=max(color-0.88,vec3f(0.0));
        color=min(color,vec3f(0.88))+excess/(1.0+8.333*excess);
    }
    if (camera.options.w == 2.0) {
        // Porcelain study style: cool neutral studio clay, never a flat yellow flood.
        color = vec3f(0.86,0.89,0.93)*mix(0.22,1.0,smoothstep(0.0,0.82,n.z)*ao)
              * (0.82+0.18*max(0.0,dot(n,KEY)));
    }
    return highlight(id,color,edge);
}
// Delivery: the scene is shaded supersampled; each delivered pixel box-filters its footprint
// in linear light, so silhouettes, sub-pixel vessels and dithered translucency resolve to
// smooth coverage instead of stair steps that crawl while the body breathes.
struct Finish {
    frame: vec4f, // delivered width, height, dither amount, vignette strength
    mode: vec4f,  // x: cut-out, y: film grain, z: resolve the lobes' 2×2 coverage
    contrast: vec4f,
}
@group(0) @binding(7) var lit: texture_2d<f32>;
@group(0) @binding(9) var<uniform> finish: Finish;
struct Delivered {
    @location(0) color: vec4f,
    @location(1) id: u32,
}
fn lit_at(p: vec2i) -> vec3f { return pow(textureLoad(lit,p,0).rgb,vec3f(2.2)); }
// Each sample of a pixel takes the finished colour of what covers it: from this pixel, or from a
// neighbour whose first sample shows the same. Without one it takes the pixel's own.
// A tube that is drawn wider than it is lets through what is beside it.
fn faded(colour: vec3f, key: u32, p: vec2i, last: vec2i) -> vec3f {
    if (SAMPLES==1 || key==0u || key>=BEHIND) { return colour; }
    let keep = fade_of(key);
    if (keep>=1.0) { return colour; }
    var beside = vec3f(0.0);
    var found = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(p+vec2i(x,y),vec2i(0),last);
            let other = textureLoad(ids,q,0).x;
            // Not another thin one: it would shine through twice.
            if (other==key || (other!=0u && other<BEHIND && fade_of(other)<1.0)) { continue; }
            beside += lit_at(q);
            found += 1.0;
        }
    }
    if (found==0.0) { return colour; }
    return mix(beside/found,colour,keep);
}
fn resolved(p: vec2i, last: vec2i) -> vec3f {
    let own = textureLoad(ids,p,0).x;
    let colour = faded(lit_at(p),own,p,last);
    var sum = colour;
    for (var s = 1; s < SAMPLES; s++) {
        let key = textureLoad(ids,p,s).x;
        var one = colour;
        if (key != own) {
            // The four sides first, then the corners.
            for (var k = 0; k < 8; k++) {
                let turn = k&3;
                let side = select(vec2i(turn-1,0),vec2i(0,turn-2),(turn&1)==1);
                let corner = vec2i((turn&1)*2-1,(turn&2)-1);
                let q = p+select(corner,side,k<4);
                if (any(q<vec2i(0)) || any(q>last)) { continue; }
                if (textureLoad(ids,q,0).x == key) { one = faded(lit_at(q),key,q,last); break; }
            }
        }
        sum += one;
    }
    return sum/f32(SAMPLES);
}
// Bilinear tap blended after decoding, so fractional ratios stay gamma-correct. At integer
// ratios every tap lands on a texel centre and this is an exact load.
fn linear_tap(p: vec2f, last: vec2i) -> vec3f {
    let q = p-0.5;
    let base = vec2i(floor(q));
    let f = q-floor(q);
    let at = vec4i(base, base+1);
    let a = resolved(clamp(at.xy,vec2i(0),last),last);
    let b = resolved(clamp(at.zy,vec2i(0),last),last);
    let c = resolved(clamp(at.xw,vec2i(0),last),last);
    let d = resolved(clamp(at.zw,vec2i(0),last),last);
    return mix(mix(a,b,f.x),mix(c,d,f.x),f.y);
}
@fragment fn present(@builtin(position) pos: vec4f) -> Delivered {
    let size = vec2i(textureDimensions(lit));
    let last = size-1;
    let inner = vec2f(size);
    let ratio = inner/finish.frame.xy;
    let centre = pos.xy*ratio;
    let n = i32(clamp(ceil(max(ratio.x,ratio.y)-0.05),1.0,3.0));
    // Sample one complete 2×2 coverage cell even at fractional supersampling.
    // Two taps one texel apart give the same total weight to each parity.
    let footprint = select(ratio,vec2f(2.0),finish.mode.z>0.5 && n==2);
    var sum = vec3f(0.0);
    var covered = 0.0;
    var found: array<u32,9>;
    var taps = 0;
    // One shaded pixel for one of the picture: no filter, and its samples tell what is there.
    let exact = all(inner == finish.frame.xy);
    if (exact) {
        let p = vec2i(pos.xy);
        sum = resolved(p,last);
        covered = 1.0;
        for (var s = 0; s < SAMPLES; s++) {
            found[taps] = part_of(textureLoad(ids,p,s).x);
            taps++;
        }
    }
    for (var y = 0; y < select(n,0,exact); y++) {
        for (var x = 0; x < n; x++) {
            let p = centre+((vec2f(f32(x),f32(y))+0.5)/f32(n)-0.5)*footprint;
            let id = part_at(clamp(vec2i(floor(p)),vec2i(0),last));
            found[taps] = id;
            taps++;
            sum += linear_tap(p,last);
            covered += 1.0;
        }
    }
    // Pick the structure covering most of the pixel, so thin vessels stay pickable.
    var best = 0u;
    var most = 0;
    for (var i = 0; i < taps; i++) {
        if (found[i]==0u) { continue; }
        var count = 0;
        for (var j = 0; j < taps; j++) {
            if (found[j]==found[i]) { count++; }
        }
        if (count>most) { most = count; best = found[i]; }
    }
    var color = pow(sum/max(covered,1.0),vec3f(1.0/2.2));
    // A gentle lens falloff, as in a studio photograph.
    let xy = (pos.xy/finish.frame.xy-0.5)*2.0;
    color *= max(0.7,1.0-finish.frame.w*dot(xy,xy));
    if (finish.mode.y>0.0) {
        // Film grain, strongest in the mid-tones, as in a photograph of the specimen.
        let l = dot(color,vec3f(0.2126,0.7152,0.0722));
        color += (grain(vec3f(floor(pos.xy),3.0))-0.5)*finish.mode.y*(0.01+0.017*(1.0-abs(2.0*l-1.0)));
    }
    // Sub-LSB dither keeps the dark studio gradient free of 8-bit banding.
    let noise = fract(52.982*fract(dot(floor(pos.xy),vec2f(0.06711,0.005838))));
    color += (noise-0.5)*finish.frame.z/255.0;
    return Delivered(vec4f(saturate(atlas_contrast(color,pos.xy/finish.frame.xy,finish.contrast)),1.0),best);
}
