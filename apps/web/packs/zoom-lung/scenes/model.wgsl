// Lung ladder scenes (appended to common.wgsl).
// 0 branching airways | 1 inside a bronchus | 2 wall of a bronchus | 3 airway lining
// 4 ciliated cell | 5 one cilium (9+2 core)
// Material ids: 30 airway wall, 31 peripheral branches, 32 mucosa, 33 cartilage, 34 smooth muscle,
// 35 gland, 36 connective tissue, 37 epithelium, 38 cilia, 39 mucus, 40 goblet cell,
// 41 basement membrane, 42 nucleus, 43 mitochondrion, 44 cell membrane, 45 microtubule,
// 46 dynein arm, 47 radial spoke, 48 blood vessel

fn breath() -> f32 { return 0.5 - 0.5 * cos(T() * 6.2832 / 4.5); }
// Metachronal wave of the cilia: phase travels along x.
fn ciliary(x: f32) -> f32 { return sin(T() * 9.0 - x * 9.0); }

// ---------------------------------------------------------------- 0: airway tree
fn scene_tree(p0: vec3f) -> vec2f {
    let p=p0/vec3f(1.+0.035*breath(),1.+0.055*breath(),1.);
    let root=vec3f(0.,0.24,0.);
    let r=vec3f(-0.15,0.01,-0.045);
    let l=vec3f(0.36,-0.075,-0.08);
    let rb=vec3f(-0.33,-0.31,-0.09);
    let lb=vec3f(0.47,-0.36,-0.15);
    let rib=cos(p.y*123.);
    let d=sd_cap(p,root,vec3f(0.,1.02,0.),0.083+0.004*rib);
    var o=vec2f(d,select(30.,33.,p.y>0.32 && rib> -0.3 && p.z> -0.055));
    o=U2(o,vec2f(sd_cone_cap(p,root,r,0.079,0.061),49.));
    o=U2(o,vec2f(sd_cone_cap(p,root,l,0.067,0.051),50.));
    o=U2(o,vec2f(min(sd_cone_cap(p,r,rb,0.055,0.041),sd_cone_cap(p,l,lb,0.048,0.038)),30.));
    // Anterior view: patient's right is negative x. Middle lobe projects forward.
    var f=fan(p,r,vec3f(-0.39,0.28,-0.02),vec3f(0.105,0.09,0.04));
    f=min(f,fan(p,r,vec3f(-0.5,0.07,-0.23),vec3f(0.01,0.12,-0.05)));
    f=min(f,fan(p,mix(r,rb,0.67),vec3f(-0.51,-0.26,0.22),vec3f(0.05,0.14,0.01)));
    f=min(f,fan(p,rb,vec3f(-0.46,-0.66,-0.02),vec3f(0.15,-0.04,0.04)));
    f=min(f,fan(p,rb,vec3f(-0.58,-0.43,-0.32),vec3f(-0.06,0.14,0.02)));
    f=min(f,fan(p,l,vec3f(0.43,0.29,-0.07),vec3f(0.13,-0.02,0.07)));
    f=min(f,fan(p,l,vec3f(0.58,0.09,0.11),vec3f(-0.04,0.11,-0.08)));
    f=min(f,fan(p,l,vec3f(0.52,-0.32,0.22),vec3f(0.12,0.04,0.04)));
    f=min(f,fan(p,lb,vec3f(0.52,-0.64,-0.14),vec3f(0.14,0.02,0.1)));
    f=min(f,fan(p,lb,vec3f(0.63,-0.38,-0.37),vec3f(0.,0.135,-0.02)));
    return U2(o,vec2f(f,31.));
}
fn fan(p:vec3f,a:vec3f,b:vec3f,side:vec3f)->f32 {
    var d=sd_cone_cap(p,a,b,0.036,0.024);
    let bound=length(p-b)-0.44;
    if(bound>0.04){return min(d,bound);}
    let v=normalize(b-a);
    let w=normalize(cross(v,side));
    for(var i=cz();i<3;i++){
        let k=f32(i)-1.0;
        let u=v*(0.16-0.045*k*k)+side*k+w*(0.08-0.13*k*k);
        let c=b+u;
        d=min(d,sd_cone_cap(p,b,c,0.023,0.015));
        let tip=c+u*0.52;
        d=min(d,sd_cone_cap(p,c,tip+w*0.058,0.015,0.008));
        d=min(d,sd_cone_cap(p,c,tip-w*0.072,0.014,0.007));
    }
    return d;
}

// ---------------------------------------------------------------- 1: inside a bronchus
fn lumen(q:vec3f,right:bool)->vec2f {
    let p=vec3f(q.xy/(1.+0.032*breath()),q.z);
    let start=vec3f(0.,0.,0.35);
    let fold=0.018*cos(18.*p.z+0.6*sin(p.x*7.))*smoothstep(0.3,1.,p.z);
    let trunk=sd_cap(p,start,vec3f(0.,0.,3.2),0.73+fold);
    let a=sd_cone_cap(p,start,select(vec3f(-1.16,-0.12,-2.6),vec3f(-2.2,1.35,-1.2),right),select(0.55,0.41,right),0.36);
    let b=sd_cone_cap(p,start,select(vec3f(2.1,0.04,-2.2),vec3f(0.36,-0.32,-2.8),right),select(0.46,0.6,right),0.39);
    let c=smin(trunk,smin(a,b,0.105),0.34)+0.009*sin(p.x*13.+p.z)*cos(p.y*15.);
    var id=select(49.,50.,b<a);
    if(right){id=select(52.,53.,b<a);}
    if(abs(a-b)<0.14){id=51.;}
    if(trunk<min(a,b)){id=32.;}
    return vec2f(max(abs(c-0.065)-0.065,-p.z-1.82)*0.82,id);
}

// Open anterior windows on successive conducting airways.
fn airway(q:vec3f,s:i32)->vec2f {
    let p=q/(1.+0.022*breath());
    var joint=vec3f(0.,0.12,0.);
    var a=sd_cap(p,joint,vec3f(0.,1.45,0.),0.32);
    var b=sd_cone_cap(p,joint,vec3f(-0.74,-1.23,-0.05),0.255,0.22);
    var c=sd_cone_cap(p,joint,vec3f(1.38,-0.96,-0.1),0.21,0.18);
    var id=select(49.,50.,c<b);
    if(s==8){
        a=sd_cone_cap(p,vec3f(0.55,1.32,-0.1),joint,0.33,0.295);
        b=sd_cone_cap(p,joint,vec3f(-1.32,0.57,0.23),0.21,0.16);
        c=sd_cone_cap(p,joint,vec3f(-0.44,-1.39,-0.14),0.26,0.21);
        id=select(52.,53.,c<b);
    }
    if(s==9){
        a=sd_cone_cap(p,vec3f(1.43,-0.76,0.),joint,0.32,0.25);
        b=sd_cone_cap(p,joint,vec3f(-0.17,1.43,-0.04),0.18,0.14);
        c=sd_cone_cap(p,joint,vec3f(-1.37,0.24,-0.83),0.18,0.15);
        let front=sd_cone_cap(p,joint,vec3f(-0.93,-0.86,1.12),0.19,0.15);
        id=select(54.,55.,c<b);
        if(front<min(b,c)){id=56.;}
        c=smin(c,front,0.09);
    }
    if(a<min(b,c)){id=30.;}
    let d=smin(a,smin(b,c,0.052),0.14);
    let edge=max(abs(p.y)-1.,abs(p.x)-1.04);
    let cut=select(p.z-0.085,p.z-0.17-0.58*abs(p.x),s!=6);
    let bands=cos(31.*p.y+5.*p.x+sin(11.*p.x));
    if(d>0.042 && bands> -0.18 && p.z> -0.24){id=33.;}
    if(s==6 && abs(b-c)<0.091 && a>b && d<0.042){id=51.;}
    return vec2f(max(max(edge,cut),max(-d,d-0.083-0.009*bands))*0.8,id);
}
fn segment(q:vec3f)->vec2f {
    let p=vec3f(q.xy/(1.+0.033*breath()),q.z);
    let r=length(p.xy);
    let theta=atan2(p.y,p.x+0.00001);
    let fold=0.036*cos(theta*12.+sin(4.*p.z))+0.016*sin(theta*7.);
    let end=p.z-0.34+0.32*p.x;
    let d=max(max(0.53+fold-r,r-0.83),max(end,-p.z-0.94));
    var id=select(32.,34.,r>0.585);
    if(r>0.643){id=36.;}
    if(abs(r-0.742)<0.055 && cos(7.*theta+sin(p.z*6.))> -0.66){id=33.;}
    let vessel=length(p.xy-vec2f(-0.86,0.46));
    return U2(vec2f(0.64*d,id),vec2f(max(abs(vessel-0.19)-0.038,abs(p.z)-0.62),48.));
}
// ---------------------------------------------------------------- 2: wall of a bronchus
fn gland(q: vec3f) -> f32 {
    var d = length(q)-0.104;
    for (var i = cz(); i < 7; i++) {
        let fi = f32(i);
        let c = vec3f(0.08 + 0.06 * sin(fi * 2.3), 0.12 * cos(fi * 1.7), 0.12 * sin(fi * 2.9));
        d = smin(d, sd_sphere(q - c, 0.075), 0.04);
    }
    return d;
}
fn scene_wall(p: vec3f) -> vec2f {
    let y=p.y-0.21*p.x*p.x-0.021*sin(14.*p.x+breath());
    let q=vec3f(p.x,y,p.z);
    var o=vec2f(sd_box(q,vec3f(1.07,0.635,0.51),0.045),36.);
    if(y>0.29){o.y=34.;}
    if(y>0.39){o.y=32.;}
    if(y>0.545){o.y=37.;}
    let x=p.x-0.68*round(p.x/0.68);
    let plate=sd_box(vec3f(x,y+0.35,p.z),vec3f(0.302,0.15,0.56),0.11);
    o=U2(o,vec2f(plate,33.));
    let g=gland(vec3f(0.09-y,x,p.z-0.48));
    let duct=sd_cap(q,vec3f(0.,0.1,0.47),vec3f(0.,0.627,0.47),0.05);
    o=U2(o,vec2f(min(duct,g),35.));
    o=U2(o,vec2f(max(abs(length(vec2f(x-0.23,y+0.09))-0.07)-0.017,abs(p.z)-0.57),48.));
    o.x=max(o.x,abs(p.x)-1.07)*0.77;
    return o;
}

fn gland_tree(p:vec3f)->vec2f {
    let stem=sd_cap(p,vec3f(0.,1.1,0.),vec3f(0.,0.07,0.),0.106);
    var o=vec2f(max(abs(stem)-0.031,p.y-1.),57.);
    for(var i=cz();i<6;i++){
        let k=f32(i);
        let a=vec3f(0.,0.57-0.096*k,0.);
        let b=vec3f(0.61*cos(2.42*k),0.27-0.2*k,0.54*sin(2.42*k));
        o=U2(o,vec2f(sd_cone_cap(p,a,b,0.084,0.05),57.));
        let q=p-b;
        if(length(q)<0.48){
            let unit=gland(q*0.56)/0.56;
            o=U2(o,vec2f(unit,select(35.,58.,i%2==0)));
        }else{o.x=min(o.x,length(q)-0.4);}
    }
    return o;
}
// Sector repetition keeps wedge-shaped cells in contact around a shared lumen.
fn secretory(p:vec3f,duct:bool)->vec2f {
    let r=length(p.xy);
    let a=atan2(p.y,p.x+0.00001);
    let stepA=select(0.6981317,0.3926991,duct);
    let k=round(a/stepA);
    let q=rot(-k*stepA)*p.xy;
    let seam=sin(stepA*0.5)*q.x-abs(q.y)*cos(stepA*0.5);
    let z=select(p.z,p.z-0.31*round(p.z/0.31),duct);
    var d=max(abs(r-0.56)-0.394,length(vec2f(r-0.6,p.z*0.75))-0.393);
    if(duct){d=max(abs(r-0.71)-0.203,max(abs(z)-0.154,abs(p.z)-0.76));}
    let face=select(0.042,0.45-0.43*p.y,duct);
    let body=max(max(d,-seam),p.z-face);
    var o=vec2f(body+0.006,select(58.,57.,duct));
    let nuc=sd_ell(vec3f(q.x-0.764,q.y,z),select(vec3f(0.123,0.165,0.17),vec3f(0.084,0.107,0.094),duct));
    o=U2(o,vec2f(max(nuc,p.z-face-0.006),42.));
    if(!duct){
        let beads=vec3f(q,z);
        let bead=length(beads-0.094*round(beads/0.094))-0.037;
        o=U2(o,vec2f(max(bead,max(body-0.008,max(r-0.52,0.237-r))),59.));
    }else{
        let f=fract(T()*0.22);
        let stream=sd_ell(p-vec3f(0.28,0.14,f*1.65-0.81),vec3f(0.09,0.11,0.21));
        o=U2(o,vec2f(max(stream,abs(p.z)-0.75),39.));
    }
    o.x*=0.78;
    return o;
}
// ---------------------------------------------------------------- 3: airway lining
fn hex_cell(p: vec2f) -> vec4f {
    // Nearest centre of a hexagonal grid (spacing 0.3): returns (local xz, cell id xz).
    let s = vec2f(1.0, 1.7320508);
    let a = p - s * round(p / s);
    let b = p - s * round((p - s * 0.5) / s) - s * 0.5;
    if (dot(a, a) < dot(b, b)) { return vec4f(a, round(p / s)); }
    return vec4f(b, round((p - s * 0.5) / s) + 0.5);
}
fn scene_lining(p: vec3f) -> vec2f {
    let sc = 0.3;
    let h = hex_cell(p.xz / sc);
    let q = h.xy * sc;
    let cid = h.zw;
    let kind = hash2(cid);
    // Columnar cells.
    let r = sc * 0.47;
    let cell = max(length(q) - r, abs(p.y + 0.05) - 0.55);
    var out = vec2f(cell, 37.0);
    if(length(vec3f(q.x,(p.y+0.34-kind*0.38)*0.45,q.y))<0.093){out.y=42.;}
    if (kind > 0.78) {
        // A goblet cell: swollen top full of mucus.
        let cup = sd_ell(vec3f(q.x, p.y - 0.42, q.y), vec3f(r * 1.05, 0.2, r * 1.05));
        out = U2(out, vec2f(cup, 40.0));
    } else {
        // Cilia: a carpet on the apex, bending in a travelling wave.
        let cs = 0.045;
        let len = 0.26;
        let y = p.y - 0.5;
        let f = clamp(y / len, 0.0, 1.0);
        let bend = 0.07 * ciliary(p.x + p.z * 0.3) * f * f;
        let base=q-vec2f(bend,0.);
        let cil = max(length(base-cs*round(base/cs))-0.009, max(-y, y - len));
        out = U2(out, vec2f(max(cil, length(q) - r)*0.74, 38.0));
    }
    // Mucus blanket riding on the cilia tips.
    let mucus = abs(p.y - 0.785 - 0.012 * sin(p.x * 6.0 - T() * 0.8)) - 0.035;
    out = U2(out, vec2f(max(p.z-0.43,mucus), 39.0));
    // Basement membrane.
    out = U2(out, vec2f(abs(p.y + 0.62) - 0.02, 41.0));
    out.x = max(out.x, sd_box(p - vec3f(0.0, 0.1, 0.0), vec3f(1.15, 0.9, 0.52), 0.02));
    return out;
}

// Oblique view over the apical mosaic. Remove the near half of the gel
// to show the recovery stroke and retain a flowing margin with trapped dust.
fn surface_patch(p:vec3f)->vec2f {
    let bounds=sd_box(p,vec3f(1.13,0.64,0.91),0.05);
    if(bounds>0.08){return vec2f(bounds,37.);}
    let h=hex_cell(p.xz/0.61);
    let r=length(h.xy);
    let y=p.y+0.29+0.18*r*r;
    var o=vec2f(max(y,0.53*(r-0.548)),37.);
    if(all(h.zw==vec2f(0.))){
        let pore=sd_ell(p-vec3f(0.,-0.27,0.),vec3f(0.271,0.103,0.258));
        o=U2(o,vec2f(pore,40.));
        let thread=sd_cone_cap(p,vec3f(0.,-0.23,0.),vec3f(0.14,0.26,-0.13),0.11,0.044);
        o=U2(o,vec2f(thread,39.));
    }else{
        let f=sat(y/0.54);
        let phase=T()*8.-p.x*4.-p.z;
        let x=p.x-0.118*f*f*sin(phase-1.6*f);
        let tip=0.548-0.057*f*(1.+cos(phase));
        let grid=vec2f(x,p.z);
        let shaft=length(grid-0.074*round(grid/0.074))-0.013;
        o=U2(o,vec2f(max(shaft,max(-y,y-tip))*0.59,38.));
    }
    let drift=p.x-0.156*T();
    let film=abs(p.y-0.279-0.021*sin(6.*drift+2.*p.z))-0.066;
    o=U2(o,vec2f(max(film,p.z+0.06+0.09*sin(4.*drift)),39.));
    let speck=vec3f(drift-0.74*round(drift/0.74),p.y-0.346,p.z+0.39+0.11*sin(p.x));
    o=U2(o,vec2f(sd_ell(speck,vec3f(0.066,0.047,0.051)),61.));
    o.x=max(bounds,o.x);
    return o;
}

// ---------------------------------------------------------------- 4: one ciliated cell
fn scene_ciliated(p: vec3f) -> vec2f {
    let body = sd_box(p-vec3f(0.,-0.24,0.),vec3f(0.352+0.061*p.y,0.76,0.36),0.103);
    let opening = max(max(-p.z, -0.19 - p.x),p.y-0.439);
    var out = vec2f(max(abs(body) - 0.014, -opening), 44.0);
    let inside = body + 0.02;
    var inner = vec2f(max(sd_ell(p - vec3f(0.0, -0.55, 0.0), vec3f(0.22, 0.3, 0.22)), inside), 42.0);
    let mq = vec3f(p.x - round(p.x / 0.16) * 0.16, p.y - 0.25, p.z - round(p.z / 0.16) * 0.16);
    inner = U2(inner, vec2f(max(sd_ell(mq, vec3f(0.05, 0.12, 0.05)), max(inside, abs(p.y - 0.25) - 0.25)), 43.0));
    out = U2(out, inner);
    // Cilia on the apex.
    let top = p.y - 0.52;
    let cs = 0.085;
    let len = 0.52;
    let f = clamp(top / len, 0.0, 1.0);
    let base=p.xz-vec2f(0.123*ciliary(p.x*0.45)*f*f,0.);
    let cil = max(length(base-cs*round(base/cs))-0.013, max(-top-0.09, top-len));
    out = U2(out, vec2f(max(cil, length(base) - 0.302)*0.68, 38.0));
    return out;
}

// ---------------------------------------------------------------- 5: one cilium
fn scene_cilium(p0: vec3f) -> vec2f {
    // The shaft bends as a wave travels from base to tip.
    var p = p0;
    p.y -= 0.22 * sin(p.x * 1.1 - T() * 4.0) * smoothstep(-2.2, 1.0, p.x);
    let ends = abs(p.x) - 0.73;
    // Membrane, cut away at the front.
    let mem = max(max(abs(length(p.yz) - 0.9) - 0.025, ends), p.z - 0.05);
    var out = vec2f(mem, 44.0);
    // Nine doublets: complete A tubule and partial B tubule, with dynein arms.
    let ang = atan2(p.z, p.y+0.00001);
    let sector = round(ang / 0.6981) * 0.6981;
    let lq = rot(-sector) * p.yz;
    let a = vec2f(lq.x - 0.62, lq.y);
    let tubA = max(abs(length(a) - 0.075) - 0.018, ends);
    let b = vec2f(lq.x - 0.6, lq.y - 0.14);
    let tubB = max(max(abs(length(b) - 0.08) - 0.018, 0.075-lq.y), ends);
    out = U2(out, vec2f(min(tubA, tubB), 45.0));
    let arm_x = p.x - round(p.x / 0.24) * 0.24;
    let arm = sd_ell(vec3f(arm_x, a.x + 0.03, a.y + 0.12), vec3f(0.06, 0.035, 0.06));
    out = U2(out, vec2f(max(arm, ends), 46.0));
    let spoke_x = p.x - round(p.x / 0.32) * 0.32;
    let spoke = sd_cap(vec3f(spoke_x, lq.x, lq.y), vec3f(0.0, 0.53, 0.0), vec3f(0.0, 0.2, 0.0), 0.016);
    out = U2(out, vec2f(max(spoke, ends), 47.0));
    // Central pair.
    let c1 = max(abs(length(p.yz - vec2f(0.0, 0.1)) - 0.07) - 0.017, ends);
    let c2 = max(abs(length(p.yz + vec2f(0.0, 0.1)) - 0.07) - 0.017, ends);
    out = U2(out, vec2f(min(c1, c2), 60.0));
    out.x *= 0.85;
    return out;
}

fn sdf(p: vec3f, scene: i32) -> vec2f {
    switch scene {
        case 0: { return scene_tree(p); }
        case 1,7: { return lumen(p,scene==7); }
        case 6,8,9: { return airway(p,scene); }
        case 10: { return segment(p); }
        case 11: { return gland_tree(p); }
        case 12,13: { return secretory(p,scene==13); }
        case 2: { return scene_wall(p); }
        case 3: { return scene_lining(p); }
        case 14: { return surface_patch(p); }
        case 4: { return scene_ciliated(p); }
        default: { return scene_cilium(p); }
    }
}

fn tint(scene: i32) -> vec3f {
    if (scene == 1 || scene==7) { return vec3f(0.038, 0.006, 0.009); }
    return vec3f(0.07, 0.06, 0.08);
}

fn paint(id: i32, p: vec3f, n: vec3f, scene: i32) -> Mat {
    let grain = fbm(p * 8.0);
    if(scene==1 || scene==7){
        let dark=0.16+0.84*smoothstep(-1.6,0.7,p.z);
        let hue=select(vec3f(0.76,0.235,0.185),vec3f(0.94,0.45,0.32),id==51);
        let vein=1.-smoothstep(0.,0.034,abs(fbm(p*vec3f(6.,6.,2.))-0.47));
        return Mat(hue*dark*(0.78+0.43*grain-0.21*vein),0.89,0.82,0.21,0.18,13.);
    }
    switch id {
        case 61: {return matb(vec3f(0.23,0.115,0.05),0.23,0.26,0.46,35.);}
        case 49,52,54,56: {return matb(vec3f(0.84,0.34,0.24)*(0.77+0.42*grain),0.75,0.8,0.22,17.);}
        case 50,53,55: {return matb(vec3f(0.76,0.42,0.32)*(0.8+0.4*grain),0.7,0.82,0.21,15.);}
        case 51: {return mat(vec3f(0.99,0.61,0.47),0.88,0.84);}
        case 57: {return mat(vec3f(0.93,0.61,0.41),0.62,0.62);}
        case 58: {return matb(vec3f(0.54,0.36,0.56)*(0.82+0.42*grain),0.58,0.64,0.31,23.);}
        case 59: {return mat(vec3f(0.98,0.64,0.25),0.84,0.65);}
        case 60: {return mat(vec3f(0.39,0.59,0.94),0.54,0.35);}
        case 30: { return matb(mix(vec3f(0.82, 0.62, 0.55), vec3f(0.95, 0.8, 0.7), grain), 0.5, 0.8, 0.3, 20.0); }
        case 31: { return matb(mix(vec3f(0.78, 0.38, 0.4), vec3f(0.92, 0.55, 0.55), grain), 0.4, 0.9, 0.5, 30.0); }
        case 32: {
            let vessels = smoothstep(0.62, 0.7, fbm(p * vec3f(3.0, 3.0, 9.0)));
            return matb(mix(vec3f(0.72, 0.3, 0.28), vec3f(0.5, 0.08, 0.1), vessels * 0.6) * (0.8 + 0.4 * grain), 0.95, 0.8, 0.5, 16.0);
        }
        case 33: { return matb(vec3f(0.7, 0.78, 0.85) * (0.85 + 0.2 * grain), 0.7, 0.9, 0.1, 10.0); }
        case 34: { return matb(vec3f(0.62, 0.16, 0.15) * (0.8 + 0.4 * grain), 0.4, 0.6, 0.4, 40.0); }
        case 35: { return matb(vec3f(0.9, 0.7, 0.55) * (0.8 + 0.3 * grain), 0.5, 0.8, 0.4, 30.0); }
        case 36: { return matb(vec3f(0.85, 0.62, 0.55) * (0.8 + 0.3 * grain), 0.3, 0.7, 0.4, 25.0); }
        case 37: { return matb(mix(vec3f(0.85, 0.5, 0.5), vec3f(0.95, 0.68, 0.62), grain), 0.5, 0.8, 0.3, 18.0); }
        case 38: { return mat(vec3f(0.95, 0.82, 0.72), 0.6, 0.6); }
        case 39: { return mat(vec3f(0.62, 0.78, 0.72), 0.95, 0.9); }
        case 40: { return mat(vec3f(0.78, 0.82, 0.92), 0.8, 0.9); }
        case 41: { return mat(vec3f(0.85, 0.78, 0.6), 0.3, 0.5); }
        case 42: { return matb(vec3f(0.4, 0.3, 0.62), 0.5, 0.8, 0.4, 20.0); }
        case 43: { return matb(vec3f(0.9, 0.52, 0.22), 0.5, 0.5, 0.3, 30.0); }
        case 44: { return matb(vec3f(0.88, 0.58, 0.55), 0.6, 0.8, 0.2, 12.0); }
        case 45: { return mat(vec3f(0.35, 0.72, 0.68), 0.5, 0.4); }
        case 46: { return mat(vec3f(0.95, 0.6, 0.25), 0.4, 0.4); }
        case 47: { return mat(vec3f(0.85, 0.82, 0.6), 0.4, 0.4); }
        case 48: { return mat(vec3f(0.6, 0.06, 0.08), 0.8, 0.6); }
        default: { return mat(vec3f(0.6, 0.3, 0.3), 0.5, 0.5); }
    }
}
