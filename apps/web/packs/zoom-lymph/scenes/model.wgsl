// Sectioned lymph node and B-cell follicle. The hilum faces +x.
fn node(p:vec3f)->vec2f {
    let bean = sd_ell(p+vec3f(0.047,0,0),vec3f(0.834,0.986,0.648));
    let notch = sd_ell(p-vec3f(0.874,0,0),vec3f(0.45,0.332,0.588));
    let shell = smax(bean,-notch,0.169);
    let plane = p.z-0.085;
    var id = select(3.,2.,shell> -0.119);
    id = select(id,1.,shell> -0.059);
    let core = sd_ell(p-vec3f(0.216,0,0),vec3f(0.583,0.493,0.394));
    let cord = abs(sin(22.*p.y+2.6*sin(6.*p.x)+p.z));
    if core<0. && shell< -0.12 { id=select(4.,5.,cord>0.63); }
    var h = vec2f(max(shell,plane),id);
    // Cortical follicles set beneath the marginal sinus.
    for(var i=cz();i<6;i++) {
        let a = 1.019+f32(i)*0.853;
        let c = vec3f(0.555*cos(a)-0.055,0.687*sin(a),0.042);
        let r = length(p-c);
        let d = max(r-0.157,p.z-0.109);
        h = U2(h,vec2f(d,select(6.,7.,r<0.124)));
    }
    let q = vec3f(p.x,abs(p.y),p.z);
    let aff = sd_cone_cap(q,vec3f(-0.664,0.577,-0.05),vec3f(-1.073,0.814,0.022),0.06,0.082);
    let eff = sd_cone_cap(p,vec3f(0.365,0,-0.02),vec3f(1.129,0.057,0.093),0.094,0.116);
    h = U2(h,vec2f(aff,8));
    h = U2(h,vec2f(eff,9));
    let hilar = sd_cap(q,vec3f(0.43,0.129,-0.034),vec3f(1.112,0.261,-0.072),0.053);
    return U2(h,vec2f(hilar,select(10.,11.,p.y<0.)));
}

fn sinus(p:vec3f)->vec2f {
    let roof = 0.411-0.154*p.x*p.x;
    let q = vec3f(p.x,p.y-roof,p.z);
    let cap = sd_box(q-vec3f(0,0.085,0),vec3f(0.965,0.089,0.389),0.033);
    let feed = vec3f(p.x+0.578-0.187*p.y,p.y,p.z);
    let r = length(feed.xz);
    var h = vec2f(max(cap,0.166-r),1);
    let inlet = max(max(abs(r-0.192)-0.031,abs(p.y-0.685)-0.309),p.z-0.06);
    h = U2(h,vec2f(inlet,8));
    let floorY = -0.239+0.087*cos(3.21*p.x);
    let tissue = sd_box(vec3f(p.x,p.y-floorY+0.296,p.z),vec3f(0.965,0.297,0.39),0.054);
    h = U2(h,vec2f(tissue,select(6.,12.,p.y>floorY-0.047)));
    let lymph = sd_box(vec3f(p.x,p.y-0.029,p.z+0.249),vec3f(0.945,0.434,0.123),0.047);
    h = U2(h,vec2f(max(lymph,max(q.y,floorY-p.y)),2));
    let x = p.x-0.389*clamp(round(p.x/0.389),-2.,2.);
    let strut = sd_cap(vec3f(x+0.048*sin(9.*p.y),p.y,p.z),vec3f(0,-0.356,0.018),vec3f(0,0.452,0.018),0.016);
    h = U2(h,vec2f(max(strut,max(q.y-0.017,floorY-p.y-0.018)),13));
    let macrophage = sd_ell(vec3f(x,p.y-floorY-0.047,p.z-0.179),vec3f(0.149,0.096,0.132));
    let arm = sd_cap(vec3f(abs(x),p.y-floorY,p.z),vec3f(0,0.092,0.19),vec3f(0.139,0.182,0.13),0.03);
    h = U2(h,vec2f(smin(macrophage,arm,0.046),14));
    // Afferent stream bends along the sinus toward the right edge.
    for(var i=cz();i<5;i++){
        let t = fract(T()*0.177+0.2*f32(i))*2.132;
        let y = 0.114+max(0.782-t,0.)+0.029*sin(6.*t);
        let centre = vec3f(-0.578+0.187*y+max(t-0.782,0.),y,0.079);
        h = U2(h,vec2f(length(p-centre)-0.04,15));
    }
    return h*vec2f(0.81,1);
}

// Spherical cell profiles are clipped through the centre of a secondary follicle.
fn follicle(p:vec3f)->vec2f {
    let q = vec3f(p.x+0.119*p.y,p.y,p.z);
    let outline = sd_ell(q,vec3f(0.866,0.979,0.689));
    let germ = sd_ell(q+vec3f(0.068,0.116,0),vec3f(0.674,0.701,0.557));
    let y = q.y+0.247*q.x+0.097;
    let id = select(6.,select(16.,17.,y>0.),germ<0.);
    var h = vec2f(max(outline,p.z-0.145),id);
    let row = round(p.y/0.094);
    let v = vec2f(p.x+0.053*row,p.y);
    let tile = round(v/vec2f(0.106,0.094));
    let c = v-tile*vec2f(0.106,0.094);
    let r = 0.04+0.013*hash2(tile);
    let cell = length(vec3f(c,p.z-0.141))-r;
    h = U2(h,vec2f(max(cell,outline+0.021),id));
    let stalk = sd_cap(p,vec3f(-0.042,0.036,0.198),vec3f(0.027,0.404,0.206),0.024);
    let twig = sd_cap(vec3f(abs(p.x),p.y,p.z),vec3f(0,0.192,0.197),vec3f(0.318,0.293,0.187),0.016);
    let fork = sd_cap(vec3f(abs(p.x),p.y,p.z),vec3f(0.176,0.247,0.19),vec3f(0.256,0.435,0.172),0.013);
    return U2(h,vec2f(smin(stalk,min(twig,fork),0.036),18))*vec2f(0.86,1);
}

fn germinal(p:vec3f)->vec2f {
    // An open slice across the dark/light zone boundary.
    let floorD = sd_box(p+vec3f(0,0,0.36),vec3f(0.935,0.779,0.143),0.139);
    let boundary = p.y+0.233*p.x;
    var h = vec2f(floorD,select(16.,17.,boundary>0.));
    let row = clamp(round((p.y+0.192)/0.261),-2.,0.);
    let v = p.x+0.071*row;
    let column = clamp(round(v/0.279),-3.,3.);
    let jitter = hash2(vec2f(column,row));
    let local = vec3f(v-column*0.279,p.y+0.192-row*0.261,p.z+0.119+0.048*jitter);
    let blast = length(local)-0.132-0.022*jitter;
    h = U2(h,vec2f(blast,16));
    // A dividing B cell with two emerging lobes.
    let division = 0.055*(0.5+0.5*sin(T()*1.47));
    let pair = vec3f(abs(p.x+0.145)-0.094-division,p.y+0.378,p.z-0.184);
    let waist = smin(length(pair)-0.148,length(vec3f(p.x+0.145,p.y+0.378,p.z-0.184))-0.11+division,0.031);
    h = U2(h,vec2f(waist,19));
    let x = p.x-0.566*clamp(round(p.x/0.566),-1.,1.);
    let q = vec3f(x,p.y,p.z);
    let soma = sd_ell(q-vec3f(0,0.34,-0.082),vec3f(0.135,0.101,0.146));
    let twig = sd_cap(vec3f(abs(x),p.y,p.z),vec3f(0,0.336,0),vec3f(0.27,0.539,0.132),0.023);
    let sprig = sd_cap(vec3f(abs(x),p.y,p.z),vec3f(0.126,0.437,0.069),vec3f(0.204,0.702,0.028),0.016);
    h = U2(h,vec2f(smin(soma,smin(twig,sprig,0.039),0.04),18));
    let b = length(q-vec3f(-0.122,0.577+0.023*sin(T()*1.61+p.x*4.),0.172))-0.128;
    let t = length(q-vec3f(0.135,0.237,0.113))-0.115;
    h = U2(h,vec2f(b,20));
    return U2(h,vec2f(t,21));
}

fn selection(p:vec3f)->vec2f {
    let drift = 0.032*sin(T()*1.83);
    let b = vec3f(-0.046,0.093+drift,0.148);
    let t = vec3f(0.678,0.292,0.024);
    let lymphocyte = smax(length(p-b)-0.452,p.x-0.374,0.071);
    let helper = smax(length(p-t)-0.347,0.402-p.x,0.053);
    var h = U2(vec2f(lymphocyte,20),vec2f(helper,21));
    let soma = sd_ell(p-vec3f(-0.492,-0.612,-0.12),vec3f(0.426,0.236,0.293));
    let limb = sd_cone_cap(p,vec3f(-0.632,-0.573,0),vec3f(-0.783,0.263,0.078),0.105,0.047);
    let twig = sd_cone_cap(p,vec3f(-0.515,-0.61,0),vec3f(0.579,-0.397,0.135),0.089,0.037);
    let fork = sd_cap(p,vec3f(-0.758,0.122,0.059),vec3f(-0.466,0.615,0.029),0.039);
    let arbor = smin(smin(soma,limb,0.078),smin(twig,fork,0.046),0.052);
    h = U2(h,vec2f(arbor,18));
    let bead = clamp(round(p.x/0.191),-2.,3.);
    let complexD = length(p-vec3f(0.191*bead,-0.449+0.033*bead,0.115+0.021*bead))-0.045;
    h = U2(h,vec2f(complexD,22));
    let contact = sd_ell(p-vec3f(0.388,0.194,0.103),vec3f(0.039,0.136,0.127));
    return U2(h,vec2f(contact,23));
}

fn bCell(p:vec3f)->vec2f {
    let r = length(p);
    let plane = min(p.z-0.105,p.x+0.393);
    let cytoplasm = max(r-0.882,plane);
    var h = vec2f(cytoplasm,select(24.,20.,r>0.839));
    let n = p+vec3f(0.062,-0.039,0.026);
    let indentation = length(n-vec3f(0.708,-0.113,0.21))-0.201;
    let nucleus = smax(sd_ell(n,vec3f(0.637,0.668,0.593)),-indentation,0.108);
    h = U2(h,vec2f(max(nucleus,plane-0.071),25));
    let nucleolus = length(n-vec3f(0.11,0.17,0.176))-0.117;
    h = U2(h,vec2f(nucleolus,26));
    let a = atan2(p.y,select(p.x,0.00001,abs(p.x)<0.00001));
    let sector = round(a/0.19634954);
    let local = rot(-sector*0.19634954)*p.xy;
    let z = p.z-0.171*clamp(round(p.z/0.171),-3.,0.);
    let tuft = sd_cone_cap(vec3f(r,local.y,z),vec3f(0.864,0,0),vec3f(0.969+0.084*hash1(sector),0.039,0),0.036,0.021);
    h = U2(h,vec2f(tuft,27));
    let mito = sd_ell(p-vec3f(0.608,-0.178,0.133),vec3f(0.094,0.162,0.074));
    let second = sd_ell(p-vec3f(-0.077,-0.72,0.11),vec3f(0.119,0.059,0.064));
    return U2(h,vec2f(min(mito,second),28))*vec2f(0.77,1);
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    let bound = length(p)-1.48;
    if bound>0.024 { return vec2f(bound,1); }
    switch scene {
        case 0: { return node(p); }
        case 1: { return sinus(p); }
        case 2: { return follicle(p); }
        case 3: { return germinal(p); }
        case 4: { return selection(p); }
        default: { return bCell(p); }
    }
}

fn tint(scene:i32)->vec3f {
    return select(vec3f(0.019,0.053,0.046),vec3f(0.032,0.029,0.066),scene>=2);
}
fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let jade = vec3f(0.097,0.522,0.373);
    let blue = vec3f(0.192,0.387,0.714);
    let amber = vec3f(0.958,0.496,0.112);
    let violet = vec3f(0.263,0.118,0.335);
    let grain = fbm(p*18.);
    let stipple = 0.596+0.643*grain+0.217*noise3(p*89.);
    switch id {
        case 1: { return matb(vec3f(0.774,0.535,0.366)*stipple,0.53,0.56,0.21,21.); }
        case 2,5: { return matb(jade*stipple,0.79,0.56,0.08,13.); }
        case 3: { return matb(vec3f(0.475,0.204,0.253)*stipple,0.49,0.55,0.27,28.); }
        case 4: { return matb(vec3f(0.712,0.299,0.226)*stipple,0.45,0.49,0.19,24.); }
        case 6: { return matb(violet*stipple,0.48,0.42,0.22,29.); }
        case 7,17: { return matb(vec3f(0.689,0.454,0.613)*stipple,0.47,0.49,0.19,24.); }
        case 8,9: {
            let wave = 0.5+0.5*cos(24.*p.x-4.*T());
            return Mat(jade*(0.83+0.37*wave),0.75,0.51,0.09*wave,0.087,13.);
        }
        case 10: { return mat(vec3f(0.682,0.066,0.047),0.67,0.37); }
        case 11: { return mat(vec3f(0.192,0.109,0.329),0.66,0.38); }
        case 12,13: { return mat(vec3f(0.681,0.736,0.518),0.51,0.39); }
        case 14,21: { return matb(vec3f(0.875,0.273,0.158)*stipple,0.59,0.53,0.18,26.); }
        case 15,22,23: { return Mat(vec3f(1.,0.756,0.236),0.77,0.36,0.31,0.08,11.); }
        case 16: { return matb(vec3f(0.357,0.181,0.513)*stipple,0.54,0.43,0.19,24.); }
        case 18: { return matb(jade*1.21*stipple,0.54,0.42,0.15,22.); }
        case 19: { return mat(vec3f(0.649,0.309,0.649),0.63,0.45); }
        case 20,27: { return matb(blue*stipple,0.63,0.49,0.23,31.); }
        case 24: { return matb(vec3f(0.432,0.659,0.84)*stipple,0.56,0.49,0.12,21.); }
        case 25: { return matb(violet*(0.471+1.164*grain),0.51,0.43,0.28,23.); }
        case 26: { return mat(vec3f(0.893,0.273,0.378),0.64,0.49); }
        default: { return mat(amber,0.59,0.41); }
    }
}
