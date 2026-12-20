// Hair-bearing skin. Section faces point toward +z; y increases toward air.
fn surfaceHeight(xz:vec2f)->f32 {
    return 0.023*sin(8.*xz.x+2.*xz.y)+0.011*cos(14.*xz.y-4.*xz.x);
}

fn integument(p:vec3f)->vec2f {
    let y = p.y-surfaceHeight(p.xz);
    let edge = sd_box(vec3f(p.x,y+0.07,p.z),vec3f(0.935,0.666,0.485),0.048);
    let border = 0.46+0.03*cos(28.*p.x+4.*p.z);
    let id = select(select(2.,1.,y>border),3.,y>0.566);
    var h = vec2f(max(edge,-y-0.408-0.047*sin(12.*p.x)),id);
    // Lobulated subcutis between connective septa.
    let layer = clamp(round((-p.y-0.49)/0.241),0.,1.);
    let lattice = vec2f(p.x+layer*0.13,p.z);
    let cell = clamp(round(lattice/0.258),vec2f(-3,-1),vec2f(3,1));
    let v = vec3f(lattice-cell*0.258,p.y+0.49+layer*0.241);
    let fat = sd_ell(v,vec3f(0.141,0.169,0.157));
    h = U2(h,vec2f(fat,4));
    let stem = vec3f(p.x+0.115-0.245*p.y,p.y,p.z-0.426);
    let sheath = sd_cone_cap(stem,vec3f(0,-0.36,0),vec3f(0,0.53,0),0.11,0.084);
    h = U2(h,vec2f(max(sheath,p.z-0.516),5));
    let hair = sd_cone_cap(stem,vec3f(0,-0.335,0.09),vec3f(0.047,1.08,0.072),0.04,0.017);
    h = U2(h,vec2f(hair,6));
    let gland = sd_ell(stem-vec3f(0.136,0.28,0.039),vec3f(0.113,0.142,0.105));
    h = U2(h,vec2f(gland,7));
    let vessel = length(vec2f(p.y+0.372+0.045*sin(p.x*8.),p.z-0.485))-0.034;
    h = U2(h,vec2f(max(vessel,abs(p.x)-0.925),8));
    let x = p.x-0.41*clamp(round(p.x/0.41),-2.,2.);
    let branch = sd_cone_cap(vec3f(x+0.031*sin(p.y*10.),p.y,p.z),vec3f(0,-0.38,0.49),vec3f(0,0.38,0.483),0.022,0.009);
    return U2(h,vec2f(branch,8))*vec2f(0.74,1);
}

fn follicle(p:vec3f)->vec2f {
    let q = vec3f(p.x+0.15-0.235*p.y,p.y,p.z);
    let axis = vec3f(q.x,clamp(q.y,-0.675,0.667)-q.y,q.z);
    let bulb = length(q+vec3f(0,0.683,0))-0.312;
    let wall = smin(bulb,length(axis)-0.184,0.124);
    let papilla = sd_ell(q+vec3f(0,0.817,0),vec3f(0.123,0.187,0.129));
    let cut = min(q.z-0.006,q.x+0.074);
    var h = vec2f(max(wall,cut),select(5.,9.,q.y< -0.5 && wall< -0.048));
    h = U2(h,vec2f(max(papilla,q.z-0.036),10));
    let root = sd_cone_cap(q,vec3f(0,-0.503,0),vec3f(0,1.071,0),0.082,0.053);
    h = U2(h,vec2f(root,6));
    let muscle = sd_cone_cap(q,vec3f(-0.15,-0.134,0),vec3f(-0.712,0.66,-0.123),0.076,0.045);
    h = U2(h,vec2f(muscle,11));
    let duct = sd_cap(q,vec3f(0.105,0.446,0.102),vec3f(0.419,0.311,0.073),0.07);
    var acini = sd_ell(q-vec3f(0.403,0.22,0),vec3f(0.222,0.165,0.176));
    acini = smin(acini,sd_ell(q-vec3f(0.56,0.396,0.035),vec3f(0.181,0.136,0.159)),0.048);
    acini = smin(acini,sd_ell(q-vec3f(0.368,0.078,0.11),vec3f(0.136,0.139,0.116)),0.044);
    h = U2(h,vec2f(min(acini,duct),7));
    let collar = sd_box(p-vec3f(0,0.713,-0.137),vec3f(0.928,0.092,0.231),0.042);
    h = U2(h,vec2f(max(collar,0.168-length(q.xz)),1));
    let vessel = sd_cap(vec3f(abs(q.x),q.y,q.z),vec3f(0.059,-1.073,0),vec3f(0.027,-0.802,0.041),0.025);
    return U2(h,vec2f(vessel,8))*vec2f(0.84,1);
}

fn oilGland(p:vec3f)->vec2f {
    let q = vec3f(p.x+0.682-0.102*p.y,p.y,p.z);
    let canal = max(abs(length(q.xz)-0.202)-0.074,abs(q.y)-0.85);
    var h = vec2f(max(canal,min(q.z,q.x+0.063)),5);
    let rim = sd_box(p-vec3f(-0.334,0.773,-0.112),vec3f(0.687,0.081,0.331),0.041);
    h = U2(h,vec2f(max(rim,0.23-length(q.xz)),1));
    h = U2(h,vec2f(sd_cyl_y(q,1.,0.075),6));
    let a = vec3f(-0.53,0.41,0.047);
    let b = vec3f(0.2,0.008,0.047);
    let duct = sd_cap(p,a,b,0.125);
    h = U2(h,vec2f(max(duct,p.z-0.062),12));
    let lobes = vec3f(p.xy,p.z-0.024);
    var sac = sd_ell(lobes-vec3f(0.466,0.294,0),vec3f(0.448,0.306,0.364));
    sac = smin(sac,sd_ell(lobes-vec3f(0.548,-0.183,0),vec3f(0.421,0.342,0.3)),0.087);
    sac = smin(sac,sd_ell(lobes-vec3f(0.057,-0.397,0),vec3f(0.311,0.346,0.259)),0.116);
    sac = smin(sac,sd_ell(lobes-vec3f(0.042,-0.048,0),vec3f(0.314,0.254,0.267)),0.103);
    let plane = p.z-0.021-0.22*p.x;
    h = U2(h,vec2f(max(sac,plane),select(7.,13.,sac> -0.059)));
    let grid = p.xy-0.113*round(p.xy/0.113);
    let cells = max(length(vec3f(grid,plane))-0.057,sac+0.065);
    h = U2(h,vec2f(cells,7));
    let u = clamp(dot(p-a,b-a)/dot(b-a,b-a),0.,1.);
    let bead = clamp(round(4.*u+fract(T()*0.79)),1.,4.);
    let oil = length(p-mix(a,b,(bead-fract(T()*0.79))*0.25)-vec3f(0,0,0.061))-0.05;
    return U2(h,vec2f(oil,14))*vec2f(0.84,1);
}

// Repeated papillae with an ascending vessel, arch and descending vessel.
fn papillaryBed(p:vec3f)->vec2f {
    let x = p.x-0.39*clamp(round(p.x/0.39),-2.,2.);
    let roof = 0.091+0.155*cos(16.11*x)+0.028*sin(8.*p.z);
    let outline = sd_box(p,vec3f(0.982,0.742,0.408),0.043);
    let y = p.y-roof;
    var id = select(2.,1.,y>0.);
    id = select(id,15.,abs(y)<0.026);
    id = select(id,3.,p.y>0.625);
    var h = vec2f(outline,id);
    let q = vec3f(x,p.y,p.z-0.423);
    let arc = length(vec2f(length(vec2f(x,max(0.,q.y-0.025)))-0.074,q.z))-0.031;
    let limbs = max(arc,-q.y-0.58);
    h = U2(h,vec2f(limbs,select(8.,16.,x>0.)));
    let base = max(length(vec2f(q.y+0.575,q.z))-0.041,abs(p.x)-0.96);
    h = U2(h,vec2f(base,8));
    let travel = fract(T()*0.38+0.21*round(p.x/0.39))*1.442;
    let theta = clamp((travel-0.605)/0.074,0.,3.141593);
    let position = vec3f(-0.074*cos(theta),0.025+0.074*sin(theta)-max(max(0.605-travel,travel-0.837),0.),0.024);
    return U2(h,vec2f(length(q-position)-0.023,17));
}

fn epidermis(p:vec3f)->vec2f {
    let wave = 0.094*sin(6.7*p.x+1.6*p.z);
    let y = p.y-wave*(0.66-0.7*clamp(p.y,-0.71,0.75));
    let edge = max(abs(p.x)-0.97,abs(p.z)-0.411);
    var h = vec2f(max(edge,abs(y+0.776)-0.104),2);
    h = U2(h,vec2f(max(edge,abs(y+0.669)-0.016),15));
    // Different pitches for basal, spinous, granular and cornified strata.
    for(var i=cz();i<4;i++){
        var spacing = vec3f(0.171,0.262,0.208);
        var startY = -0.524;
        var last = 0.;
        if i==1 { spacing=vec3f(0.261,0.216,0.209); startY= -0.285; last=2.; }
        if i==2 { spacing=vec3f(0.316,0.116,0.208); startY=0.312; last=1.; }
        if i==3 { spacing=vec3f(0.435,0.071,0.209); startY=0.524; last=3.; }
        let row = clamp(round((y-startY)/spacing.y),0.,last);
        let v = vec3f(p.x+spacing.x*0.5*row,y-startY,p.z-0.318);
        let site = vec3f(round(v.x/spacing.x),row,round(v.z/spacing.z));
        let local = v-site*spacing;
        let d = sd_box(local,spacing*0.494,spacing.y*0.217);
        let cut = max(edge,d);
        var id = 18.+f32(i);
        if i<3 && length(local.xy/spacing.xy)<0.239 && p.z>0.4 { id=22.; }
        h = U2(h,vec2f(cut,id));
    }
    return h*vec2f(0.73,1);
}

fn keratinocyte(p:vec3f)->vec2f {
    let q = vec3f(p.x+0.06*sin(4.*p.y),p.y,p.z);
    let cell = smax(sd_ell(q,vec3f(0.974,0.852,0.72)),sd_box(q,vec3f(0.849,0.782,0.668),0.286),0.098);
    let plane = p.z-0.119+0.117*p.x;
    var h = vec2f(max(cell,plane),select(19.,23.,cell> -0.036));
    let nucleus = sd_ell(q-vec3f(-0.081,0.063,0.067),vec3f(0.327,0.303,0.255));
    h = U2(h,vec2f(nucleus,22));
    h = U2(h,vec2f(length(q-vec3f(-0.134,0.099,0.285))-0.067,24));
    // Filament bundles curve around the nucleus toward junctional plaques.
    let angle = atan2(p.y,select(p.x,0.00001,abs(p.x)<0.00001));
    let sector = round(angle/0.785398)*0.785398;
    let radial = rot(-sector)*p.xy;
    let plaque = length(vec2f(radial.y,p.z-0.109))-0.087;
    h = U2(h,vec2f(max(plaque,abs(cell)-0.056),25));
    let fibre = abs(radial.y)-0.085*sin(6.*(radial.x-0.293));
    let bundle = max(length(vec2f(fibre,plane-0.009))-0.017,max(cell+0.041,0.328-radial.x));
    return U2(h,vec2f(bundle,26))*vec2f(0.79,1);
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    let far = length(p)-1.44;
    if far>0.035 { return vec2f(far,1); }
    switch scene {
        case 0: { return integument(p); }
        case 1: { return follicle(p); }
        case 2: { return oilGland(p); }
        case 3: { return papillaryBed(p); }
        case 4: { return epidermis(p); }
        default: { return keratinocyte(p); }
    }
}

fn tint(scene:i32)->vec3f {
    return select(vec3f(0.063,0.024,0.022),vec3f(0.045,0.024,0.05),scene>3);
}
fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let grain = fbm(p*19.);
    let ochre = vec3f(0.839,0.423,0.128);
    let dermis = vec3f(0.727,0.285,0.192);
    let blush = vec3f(0.844,0.428,0.288);
    let speck = 0.73+0.51*grain;
    switch id {
        case 1: { return matb(vec3f(0.59,0.231,0.123)*speck,0.314,0.6,0.24,29.); }
        case 2: {
            let fibres = fbm(vec3f(p.x*6.,p.y*47.+4.*sin(7.*p.x+grain),p.z*16.));
            return matb(dermis*(0.62+0.78*fibres),0.39,0.62,0.27,22.);
        }
        case 3: {
            let furrow = smoothstep(0.39,0.52,abs(fract(8.*p.x+3.*p.z+0.51*grain)-0.5));
            return matb(vec3f(0.662,0.327,0.163)*(speck-0.21*furrow),0.28,0.47,0.31,36.);
        }
        case 4: { return matb(ochre*speck,0.61,0.6,0.135,17.); }
        case 5,12: { return mat(blush*speck,0.47,0.5); }
        case 6: { return matb(vec3f(0.068,0.026,0.012)*(0.86+0.27*cos(171.*(p.x-0.23*p.y))),0.69,0.06,0.047,15.); }
        case 7: { return matb(vec3f(0.919,0.62,0.235)*speck,0.65,0.51,0.22,24.); }
        case 8: { return mat(vec3f(0.589,0.041,0.027)*(0.94+0.085*sin(6.*T()-5.*p.x)),0.71,0.32); }
        case 9,18: { return mat(vec3f(0.395,0.116,0.125)*speck,0.46,0.48); }
        case 10,15,23: { return mat(vec3f(0.962,0.672,0.49),0.53,0.53); }
        case 11: { return matb(vec3f(0.547,0.079,0.053)*(0.94+0.09*sin(135.*p.x+68.*p.y)),0.39,0.49,0.15,20.); }
        case 13,25: { return mat(vec3f(0.59,0.264,0.068),0.53,0.42); }
        case 14,26: { return Mat(vec3f(1.,0.621,0.107),0.76,0.4,0.11,0.053,17.); }
        case 16: { return mat(vec3f(0.245,0.079,0.185),0.63,0.34); }
        case 17: { return Mat(vec3f(0.954,0.115,0.052),0.71,0.4,0.22,0.02,9.); }
        case 19: { return matb(blush*speck,0.46,0.46,0.14,22.); }
        case 20: { return matb(vec3f(0.559,0.261,0.236)*select(1.,0.36,noise3(p*93.)>0.679),0.47,0.49,0.22,34.); }
        case 21: { return matb(vec3f(0.931,0.632,0.392)*speck,0.22,0.35,0.18,26.); }
        case 24: { return mat(vec3f(0.708,0.169,0.246),0.54,0.41); }
        default: { return mat(vec3f(0.233,0.064,0.159)*speck,0.55,0.39); }
    }
}
