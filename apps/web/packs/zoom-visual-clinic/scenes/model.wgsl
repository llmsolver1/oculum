// Clinical teaching models. Distances are illustrative; no diagnostic scale.
// Front of the eye, in mm: written from crates/oculum-optics (example front_wgsl), do not edit.
// @numbers-begin
const OC_CORNEA = vec4f(12.830, 7.720, 0.740, 6.500);
const OC_CORNEA_BACK_Z = 12.280;
const OC_LENS_FULLNESS = 0.300;
const OC_IRIS_ROOT = vec2f(5.620, 8.050);
const OC_IRIS_THICK = vec2f(0.200, 0.220);
const OC_IRIS_GAP = 0.010;
const OC_IRIS_FIBRE_GAP = 0.050;
const OC_IRIS_RISE = 0.060;
const OC_IRIS_BOW = 0.160;
const OC_SPUR = vec2f(5.800, 8.950);
const OC_SCHWALBE = vec2f(5.450, 9.320);
const OC_PLANA_FRONT = vec2f(7.770, 7.580);
const OC_PLANA_BACK = vec2f(10.080, 4.620);
const OC_RING_AT_REST = 5.535;
const OC_PROCESSES = 72.0;
const OC_PROCESS_REACH = 0.550;
const OC_FRONT_LENS_Z = 9.230;
const OC_RAY_AT_LENS = 0.8831;
const oc_f = OcFront(vec4f(4.4000, 7.5500, 1.6800, 2.3200), vec4f(-0.0649, -0.1954, 5.5350, 7.7200), vec4f(4.1936, 8.1544, 4.0518, 6.7954), vec4f(4.9984, 7.9288, 5.1016, 7.6266), vec4f(4.9275, 7.2493, 5.8032, 7.7032));
// @numbers-end
// @shape-begin
struct OcFront {
    lens: vec4f,    // equator radius, equator z, half thickness in front, behind
    curve: vec4f,   // outline terms in front, behind | crest of the ciliary ring (r, z)
    capsule: vec4f, // where the front fibres end (r, z) | the back fibres
    hang: vec4f,    // middle of the front fibre | of the equatorial fibre
    tail: vec4f,    // middle of the back fibre | origin of all three
}

fn oc_front_seg(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let e = b - a;
    return length(p - a - e * clamp(dot(p - a, e) / dot(e, e), 0.0, 1.0));
}

// Height of the lens outline at the square s of the relative radius, without its √(1 − s).
fn oc_lens_half(s: f32, front: bool) -> f32 {
    if (front) { return oc_f.lens.z * (1.0 + s * (oc_f.curve.x + OC_LENS_FULLNESS * s)); }
    return oc_f.lens.w * (1.0 + s * oc_f.curve.y);
}

fn oc_lens_front_z(r: f32) -> f32 {
    let s = min(r * r / (oc_f.lens.x * oc_f.lens.x), 1.0);
    return oc_f.lens.y + oc_lens_half(s, true) * sqrt(1.0 - s);
}

fn oc_lens_sd(m: vec2f) -> f32 {
    let q = m - vec2f(0.0, oc_f.lens.y);
    let s = min(q.x * q.x / (oc_f.lens.x * oc_f.lens.x), 1.0);
    let half = vec2f(oc_f.lens.x, oc_lens_half(s, q.y > 0.0));
    let k = length(q / half);
    return 0.92 * k * (k - 1.0) / max(length(q / (half * half)), 1e-4);
}

// Back surface of the iris at the margin of the pupil: on the lens, or over the front fibres.
fn oc_iris_margin(rp: f32) -> f32 {
    let z = max(oc_lens_front_z(rp) + OC_IRIS_GAP, OC_IRIS_ROOT.y + OC_IRIS_RISE);
    let t = (rp - oc_f.capsule.x) / (oc_f.hang.x - oc_f.capsule.x);
    if (t <= 0.0) { return z; }
    return max(z, mix(oc_f.capsule.y, oc_f.hang.y, min(t, 1.0)) + OC_IRIS_FIBRE_GAP);
}

// Back and front surface of the iris.
fn oc_iris_z(r: f32, rp: f32) -> vec2f {
    let u = clamp((r - rp) / (OC_IRIS_ROOT.x - rp), 0.0, 1.0);
    let back = mix(oc_iris_margin(rp), OC_IRIS_ROOT.y, u) + 4.0 * OC_IRIS_BOW * u * (1.0 - u);
    let v = (2.0 * u - 1.0) * (2.0 * u - 1.0);
    return vec2f(back, back + OC_IRIS_THICK.x + OC_IRIS_THICK.y * (1.0 - v * v));
}

fn oc_iris_sd(m: vec2f, rp: f32) -> f32 {
    let z = oc_iris_z(m.x, rp);
    let slope = 1.8 / (OC_IRIS_ROOT.x - rp);
    let face = (abs(m.y - 0.5 * (z.x + z.y)) - 0.5 * (z.y - z.x)) / sqrt(1.0 + slope * slope);
    return max(face, max(rp - m.x, m.x - OC_IRIS_ROOT.x));
}

// Where a ray from the front meets the iris, or the plane of the pupil.
fn oc_iris_hit(ro: vec3f, rd: vec3f, rp: f32) -> vec3f {
    let dz = min(rd.z, -1e-3);
    var p = ro + rd * ((oc_iris_margin(rp) + 0.2 - ro.z) / dz);
    for (var i = 0; i < 2; i++) { p = ro + rd * ((oc_iris_z(length(p.xy), rp).y - ro.z) / dz); }
    return p;
}

// Distances to the front and to the back surface of the cornea, negative behind them.
fn oc_cornea_sd(p: vec3f) -> vec2f {
    let g = vec3f(p.xy, OC_CORNEA.y - OC_CORNEA.z * (OC_CORNEA.x - p.z));
    let d = OC_CORNEA.x - p.z;
    let f = dot(p.xy, p.xy) + OC_CORNEA.z * d * d - 2.0 * OC_CORNEA.y * d;
    return vec2f(0.5 * f / max(length(g), 1e-3), length(p - vec3f(0.0, 0.0, OC_CORNEA_BACK_Z - OC_CORNEA.w)) - OC_CORNEA.w);
}

fn oc_cornea_normal(p: vec3f) -> vec3f {
    return normalize(vec3f(p.xy, OC_CORNEA.y - OC_CORNEA.z * (OC_CORNEA.x - p.z)));
}

// Distance along a ray to the front of the cornea, or -1.
fn oc_cornea_hit(ro: vec3f, rd: vec3f) -> f32 {
    let o = ro.z - OC_CORNEA.x;
    let a = dot(rd.xy, rd.xy) + OC_CORNEA.z * rd.z * rd.z;
    let b = dot(ro.xy, rd.xy) + OC_CORNEA.z * o * rd.z + OC_CORNEA.y * rd.z;
    let c = dot(ro.xy, ro.xy) + OC_CORNEA.z * o * o + 2.0 * OC_CORNEA.y * o;
    let h = b * b - a * c;
    return select(-1.0, (-b - sqrt(max(h, 0.0))) / a, h > 0.0);
}

// Clear tissue of the cornea, up to the limbus.
fn oc_in_cornea(p: vec3f) -> bool {
    let d = oc_cornea_sd(p);
    return d.x < 0.0 && d.y > 0.0 && p.z > OC_SCHWALBE.y && length(p.xy) < OC_SCHWALBE.x + 0.5 * (p.z - OC_SCHWALBE.y);
}

fn oc_front_poly(m: vec2f, count: i32, points: array<vec2f, 9>) -> f32 {
    var v = points;
    var d = 1e5;
    var sgn = 1.0;
    var j = count - 1;
    for (var i = 0; i < count; i++) {
        let e = v[j] - v[i];
        let w = m - v[i];
        let b = w - e * clamp(dot(w, e) / dot(e, e), 0.0, 1.0);
        d = min(d, dot(b, b));
        let c = vec3<bool>((m.y >= v[i].y), (m.y < v[j].y), (e.x * w.y > e.y * w.x));
        if (all(c) || !any(c)) { sgn = -sgn; }
        j = i;
    }
    return sgn * sqrt(d);
}

// Tissue between the cornea, the sclera and the chamber angle; it carries the drainage.
fn oc_angle_sd(m: vec2f) -> f32 {
    let o = vec2f(0.0);
    return oc_front_poly(m, 5, array(OC_SPUR, vec2f(6.75, 9.33), vec2f(6.22, 10.00), vec2f(5.88, 10.10), OC_SCHWALBE, o, o, o, o));
}

// Ciliary body without its processes: spur, root of the iris, crest, pars plana, ora serrata.
fn oc_ciliary_base(m: vec2f) -> f32 {
    let d = oc_front_poly(m, 9, array(
        OC_SPUR, OC_IRIS_ROOT + vec2f(0.0, 0.36), OC_IRIS_ROOT - vec2f(0.0, 0.03), oc_f.curve.zw,
        OC_PLANA_FRONT, vec2f(9.02, 6.28), OC_PLANA_BACK, vec2f(10.62, 5.00), vec2f(8.30, 9.95)));
    return max(d, length(m) - 11.36);
}

// The same with its processes. `turn` is the angle about the axis.
fn oc_ciliary_sd(m: vec2f, turn: f32) -> f32 {
    let base = oc_ciliary_base(m);
    if (base > 1.0) { return base - 0.6; }
    let step = 6.2831853 / OC_PROCESSES;
    let side = m.x * abs(sin(turn - step * round(turn / step)));
    let tip = oc_f.curve.zw - vec2f(OC_PROCESS_REACH - 0.17, 0.02);
    let ridge = vec2f(oc_front_seg(m, tip, mix(tip, OC_PLANA_FRONT, 0.62)) - 0.10, side - 0.045);
    return min(base, length(max(ridge, vec2f(0.0))) + min(max(ridge.x, ridge.y), 0.0) - 0.07);
}

// Distance to a fibre that hangs in a parabola through `middle`.
fn oc_fibre(m: vec2f, a: vec2f, middle: vec2f, b: vec2f) -> f32 {
    let size = length(b - a);
    let along = (b - a) / size;
    let across = vec2f(-along.y, along.x);
    let sag = dot(middle - a, across);
    let x = dot(m - a, along) / size;
    let t = clamp(x, 0.0, 1.0);
    let slope = 4.0 * sag * (1.0 - 2.0 * t) / size;
    return length(vec2f((dot(m - a, across) - 4.0 * sag * t * (1.0 - t)) / sqrt(1.0 + slope * slope), (x - t) * size));
}

// Bundles of fibres from the ciliary body to the lens: two for each process, thicker than in life.
fn oc_zonule_sd(m: vec2f, turn: f32) -> f32 {
    let origin = oc_f.tail.zw;
    let d = min(oc_fibre(m, oc_f.capsule.xy, oc_f.hang.xy, origin),
        min(oc_fibre(m, oc_f.lens.xy, oc_f.hang.zw, origin), oc_fibre(m, oc_f.capsule.zw, oc_f.tail.xy, origin)));
    let step = 3.14159265 / OC_PROCESSES;
    return length(vec2f(d, m.x * sin(turn - step * round(turn / step)))) - 0.032;
}
// @shape-end

const MM=0.07858;
fn optical_path(p: vec3f) -> vec2f {
    let r = length(p);
    let e=vec3f(p.y,p.z,-p.x)/MM;
    let m=vec2f(length(e.xy),e.z);
    var h = vec2f(max(max(r-0.932,0.816-r),max(p.z-0.015,(e.z-9.95)*MM)),select(4.,1.,r>0.878));
    let shell=oc_cornea_sd(e);
    let cornea=max(max(shell.x,-shell.y),max(9.6-e.z,m.x-6.18))*MM;
    h=U2(h,vec2f(max(min(cornea,oc_angle_sd(m)*MM),p.z-0.015),1.));
    h=U2(h,vec2f(max(oc_lens_sd(m)*MM,p.z-0.009),2.));
    h=U2(h,vec2f(max(oc_iris_sd(m,2.45)*MM,p.z-0.015),21.));
    let x=clamp(p.x,-1.16,0.816);
    let lens_x=-OC_FRONT_LENS_Z*MM;
    let aperture=2.35*MM*(1.-(1.-OC_RAY_AT_LENS)*sat((x+OC_CORNEA.x*MM)/((OC_CORNEA.x-OC_FRONT_LENS_Z)*MM)));
    let gap=aperture*clamp((0.816-x)/(0.816-lens_x),0.,1.)/3.;
    let line=clamp(round(p.y/max(gap,0.001)),-3.,3.);
    let beam=length(vec3f(p.x-x,p.y-line*gap,p.z-0.034))-0.0044;
    return U2(h,vec2f(beam,3.));
}

// Disc is nasal, on the left of the upright right-eye fundus.
fn posterior_pole(p:vec3f,axons:bool)->vec2f {
    let q=p.xy;
    let z=p.z-0.115*dot(q,q);
    let base=sd_cyl_y(vec3f(q.x,z,q.y),0.045,1.025)*0.84;
    if (base>0.02) {return vec2f(base,4.);}
    let d=q-vec2f(-0.43,0.04);
    var id=select(4.,8.,length(q-vec2f(0.25,0.))<0.205);
    if(length(d*vec2f(1.13,0.92))<0.135){id=7.;}
    let u=clamp(d.x,0.,1.5);
    // The upper and lower arcades run past the fovea without meeting.
    // Branches taper towards the periphery, leaving the foveal centre clear.
    let sign_y=select(-1.,1.,d.y>=0.);
    let arch=(0.56+0.036*sign_y)*(1.-exp(-5.3*u))-0.103*u*u;
    let y=abs(d.y+0.038*sin(6.4*d.x)+0.012*sin(17.*d.x+d.y));
    let f=y-arch;
    if(axons && d.x>0. && abs(f)<0.092 && d.x<1.32 && id!=7.){id=21.;}
    let branch=abs(f-0.046*sin(8.*u));
    let adjacent=abs(f+0.066+0.052*sin(6.1*u));
    let nasal=abs(y+0.94*d.x+0.022*sin(d.y*11.));
    let twig=abs(f-0.046*sin(8.*u)-0.84*abs(u-0.53)+0.024*sin(15.*u));
    let radius=1.-0.53*u;
    let split=abs(f+0.066+0.052*sin(6.1*u)-0.73*abs(u-0.917));
    let macular=abs(f-0.046*sin(8.*u)+0.76*abs(u-0.43)+0.017*sin(21.*u));
    let nasal_fork=abs(y+1.94*d.x+0.18+0.023*sin(14.*d.y));
    if((d.x>0. && (adjacent<0.023*radius || split<0.009*radius)) || (d.x<0. && abs(nasal-0.074)<0.012)){id=6.;}
    if((d.x>0. && (branch<0.017*radius || twig<0.009*radius || (macular<0.006 && abs(u-0.43)<0.267)))
        || (d.x<0. && nasal<0.012) || (d.x< -0.17 && nasal_fork<0.009)){id=5.;}
    return vec2f(base,id);
}

fn field_chart(p:vec3f,arc:bool,example:bool)->vec2f {
    let base=sd_box(p,vec3f(1.024,0.945,0.04),0.033);
    if (base>0.02) {return vec2f(base,9.);}
    var q=p.xy;
    if (example) {
        if (p.y < -0.29) {
            let depth=p.y+0.642+0.04*cos(p.x*3.1);
            return vec2f(base,select(4.,16.,abs(depth-0.05)<0.038 && abs(p.x+0.35)<0.236));
        }
        q=(q-vec2f(0.,0.32))*1.55;
    }
    let d=q-vec2f(0.31,0.27);
    var id=select(9.,11.,length(q)<0.028);
    if(!arc && length(d*vec2f(1.,1.38))<0.093){id=10.;}
    if(arc) {
        let a=atan2(q.y,q.x+0.00001);
        let ring=length(q)-0.44-0.21*sin(T()*0.49)-0.042*abs(fract(a*3.82)-0.5)*2.;
        if(abs(a)<1.9 && abs(ring)<0.054){id=20.;}
    }
    return vec2f(base,id);
}

fn retinal_supply(p:vec3f,injury:bool)->vec2f {
    let u=vec3f(p.x,p.y+0.08*p.x*p.x,p.z);
    var h=vec2f(sd_box(u-vec3f(0.,0.368,0.),vec3f(0.96,0.189,0.36),0.036),4.);
    let path=0.076*sin(7.*u.x+1.1*u.z);
    h=U2(h,vec2f(length(vec2f(length(u.yz-vec2f(0.615+path,0.12))-0.026,max(abs(u.x)-0.93,0.)))-0.013,12.));
    let v=vec3f(u.x-clamp(round(u.x/0.119),-7.,7.)*0.119,u.y,u.z-clamp(round(u.z/0.127),-2.,2.)*0.127);
    let loss=select(0.,0.34*smoothstep(0.07,0.54,abs(p.x)),injury);
    let end=-0.566+loss;
    h=U2(h,vec2f(sd_cap(v,vec3f(0.,end,0.),vec3f(0.,0.135,0.),0.038),14.));
    h=U2(h,vec2f(sd_ell(v+vec3f(0.,0.034,0.),vec3f(0.056,0.1,0.052)),14.));
    let outer=sd_box(u+vec3f(0.,0.668,0.),vec3f(0.964,0.055,0.366),0.028);
    h=U2(h,vec2f(outer,13.));
    let c=vec3f(u.x,u.y+0.78+0.022*sin(u.x*14.+v.z),v.z);
    h=U2(h,vec2f(sd_cyl_x(c,0.931,0.049),13.));
    return vec2f(h.x*0.71,h.y);
}

fn arteriole(p:vec3f)->vec2f {
    let x=p.x;
    let q=vec3f(x,p.y-0.145-0.089*sin(3.*x),p.z);
    let narrowing=smoothstep(-0.65,0.95,sin(0.93*T()));
    let lumen=0.165-0.088*narrowing*exp(-7.*x*x);
    let wall=max(abs(length(q.yz)-lumen-0.036)-0.036,abs(x)-1.04);
    var h=vec2f(max(wall,min(q.z-0.013,0.875-abs(x))),5.);
    let along=x-0.30*T();
    let local=along-0.23*round(along/0.23);
    let b=rot(0.33*sin(8.*along))*vec2f(local,q.y);
    h=U2(h,vec2f(max(sd_rbc(vec3f(b.y,b.x,q.z),0.068),abs(x)-1.015),15.));
    let c=vec3f(p.x,p.y+0.48-0.116*sin(5.*x),p.z+0.11);
    let grid=vec3f(p.x,p.y+0.58+0.13*sin(5.*x),p.z-0.072);
    h=U2(h,vec2f(min(sd_cyl_x(c,1.04,0.045),sd_cyl_x(grid,1.04,0.036)),12.));
    return vec2f(0.61*h.x,h.y);
}

fn macula_scan(p:vec3f)->vec2f {
    let x=abs(p.x)-0.54;
    let y=p.y+0.115*exp(-20.*x*x);
    let base=sd_box(vec3f(x,p.y,p.z),vec3f(0.518,0.662,0.072),0.024);
    let centre=abs(x)<0.236;
    var id=4.;
    if(centre && p.x<0. && abs(y-0.124)<0.082){id=16.;}
    if(centre && p.x>0. && abs(y+0.122)<0.084){id=17.;}
    return vec2f(base,id);
}

fn vitreous_pull(p:vec3f)->vec2f {
    let amp=0.17+0.056*sin(1.7*T());
    let offset=p.x-0.18;
    let y=p.y-amp*exp(-37.*offset*offset);
    let u=vec3f(p.x,y+0.345-0.18*p.x*p.x,p.z);
    var h=vec2f(sd_box(u,vec3f(1.,0.092,0.44),0.027),4.);
    let detached=0.67*(1.-exp(-7.*offset*offset));
    let film=sd_box(u-vec3f(0.,0.135+detached,0.),vec3f(0.987,0.021,0.423),0.016);
    h=U2(h,vec2f(film,18.));
    let tether=sd_box(u-vec3f(0.18,0.103,0.),vec3f(0.1,0.046,0.38),0.033);
    h=U2(h,vec2f(tether,19.));
    return vec2f(h.x*0.43,h.y);
}

fn antibody_panel(p:vec3f)->vec2f {
    let side=sign(p.x);
    let q=vec3f(abs(p.x)-0.535,p.y+0.039*sin(T()+side),p.z);
    let arm=vec3f(abs(q.x),q.y,q.z);
    let stalk=sd_cap(q,vec3f(0.,-0.235,0.),vec3f(0.,0.134,0.),0.083);
    let fork=sd_cap(arm,vec3f(0.,0.115,0.),vec3f(0.263,0.546,0.),0.076);
    let plate=sd_box(vec3f(q.x,p.y+0.596,p.z),vec3f(0.442,0.091,0.35),0.072);
    return U2(vec2f(smin(stalk,fork,0.06),select(22.,23.,side>0.)),vec2f(plate,17.));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    switch scene {
        case 0: {return optical_path(p);}
        case 1: {return posterior_pole(p,false);}
        case 2: {return field_chart(p,false,false);}
        case 3: {return retinal_supply(p,false);}
        case 4: {return arteriole(p);}
        case 5: {return macula_scan(p);}
        case 6: {return vitreous_pull(p);}
        case 7: {return field_chart(p,true,false);}
        case 8: {return posterior_pole(p,true);}
        case 9: {return retinal_supply(p,true);}
        case 10: {return antibody_panel(p);}
        default: {return field_chart(p,false,true);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let f=0.72+0.53*fbm(p*13.);
    if(scene==1 || scene==8) {
        let d=p.xy-vec2f(-0.43,0.04);
        let a=atan2(d.y,d.x+0.00001);
        let l=length(d);
        let striae=0.95+0.05*cos(106.*a+9.*l);
        let nerve=0.11*striae*exp(-2.2*l);
        let periphery=1.-0.38*smoothstep(0.42,1.05,length(p.xy));
        if(id==4){
            let speckle=0.73+0.53*fbm(p*51.);
            return matb((vec3f(0.679,0.181,0.061)*speckle*f+nerve)*periphery,0.3,0.43,0.12,35.);
        }
        if(id==7){
            let cup=1.-smoothstep(0.028,0.084,length(d*vec2f(1.2,0.85)));
            return matb(mix(vec3f(0.955,0.544,0.278),vec3f(1.,0.92,0.68),cup)*f,0.42,0.5,0.17,37.);
        }
        if(id==5 || id==6){
            let flow=0.17*smoothstep(0.83,1.,cos(l*19.+select(-1.,1.,id==6)*T()*3.));
            let blood=select(vec3f(0.216,0.032,0.031),vec3f(0.519,0.072,0.032),id==5);
            return Mat(blood*periphery,0.49,0.37,flow,0.14,38.);
        }
    }
    if(scene==2 || scene==7 || (scene==11 && p.y>=-0.29)){
        var q=p.xy;
        if(scene==11){q=(q-vec2f(0.,0.32))*1.55;}
        let gap=abs(fract(q*7.+0.5)-0.5);
        let grid=1.-smoothstep(0.016,0.048,min(gap.x,gap.y));
        if(id==10){return mat(vec3f(0.021,0.017,0.023),0.1,0.1);}
        if(id==11){return Mat(vec3f(1.,0.27,0.07),0.1,0.,0.45,0.,1.);}
        if(id==20){return Mat(vec3f(0.86,0.69,0.25),0.1,0.,0.18,0.,1.);}
        return Mat(mix(vec3f(0.37,0.39,0.39),vec3f(0.72,0.75,0.72),grid),0.01,0.2,0.24,0.,1.);
    }
    if(scene==5 || scene==11) {
        let x=abs(p.x)-0.54;
        let y=select(p.y+0.115*exp(-20.*x*x),p.y+0.642+0.04*cos(p.x*3.1),scene==11);
        let band=abs(y+0.29);
        var v=0.055;
        if(y<0.4 && y> -0.42){v=0.31+0.14*cos(29.*y)+0.065*cos(61.*y);}
        v+=0.41*exp(-2600.*(y+0.38)*(y+0.38));
        if(scene!=5 || p.x<0. || abs(x)>0.236){v+=0.48*exp(-4200.*band*band);}
        if(id==16 || id==17){v=0.84;}
        v*=0.71+0.56*noise3(p*145.);
        return Mat(vec3f(v*0.93,v,v*1.04),0.02,0.15,0.22,0.,1.);
    }
    if(id==1){return matb(vec3f(0.86,0.74,0.6)*f,0.51,0.6,0.21,17.);}
    if(id==2){return mat(vec3f(0.63,0.76,0.81),0.87,0.56);}
    if(id==3){return Mat(vec3f(1.,0.69,0.26),0.2,0.2,0.55+0.21*cos(14.*p.x-4.*T()),0.,1.);}
    if(id==5){return matb(vec3f(0.61,0.115,0.063)*f,0.6,0.44,0.24,26.);}
    if(id==6){return mat(vec3f(0.235,0.039,0.052),0.47,0.3);}
    if(id==7){return matb(vec3f(0.99,0.72,0.42)*f,0.37,0.5,0.14,36.);}
    if(id==8){return mat(mix(vec3f(0.25,0.044,0.025),vec3f(0.68,0.2,0.045),smoothstep(0.01,0.19,length(p.xy-vec2f(0.25,0.)))),0.31,0.46);}
    if(id==12){return matb(vec3f(0.74,0.183,0.107)*f,0.63,0.58,0.14,34.);}
    if(id==13){return matb(vec3f(0.398,0.093,0.06)*f,0.49,0.36,0.49,26.);}
    if(id==14){return matb(vec3f(0.29,0.58,0.485)*(0.87+0.13*cos(p.y*220.)),0.58,0.46,0.12,28.);}
    if(id==15){return mat(vec3f(0.8,0.038,0.023),0.8,0.44);}
    if(id==18){return mat(vec3f(0.485,0.705,0.729)*f,0.9,0.6);}
    if(id==19){return mat(vec3f(1.,0.563,0.22),0.6,0.47);}
    if(id==21){return mat(vec3f(0.97,0.69,0.31)*f,0.39,0.52);}
    if(id==22 || id==23){return matb(vec3f(0.297,0.683,0.683)*f,0.47,0.42,0.33,26.);}
    if(id==17){return mat(vec3f(0.46,0.265,0.56),0.25,0.3);}
    return matb(vec3f(0.72,0.225,0.076)*f,0.44,0.5,0.24,32.);
}
fn tint(scene:i32)->vec3f {return vec3f(0.035,0.018,0.026);}
