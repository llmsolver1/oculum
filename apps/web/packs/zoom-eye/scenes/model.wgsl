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

// Optical axis along x; anterior at left. The vitreous cavity is left open.
const MM=0.07504;
fn globe(p:vec3f)->vec2f {
    let q=p-vec3f(0.06,0.,0.);
    let r=length(q);
    let e=vec3f(p.y,p.z,0.06-p.x)/MM;
    let m=vec2f(length(e.xy),e.z);
    let front=(9.95-e.z)*MM;
    let section=p.z-0.09;
    let coat=max(max(r-0.89,0.786-r),-front);
    var h=vec2f(max(coat,section),select(select(3.,2.,r>0.81),1.,r>0.842));
    let shell=oc_cornea_sd(e);
    let cornea=max(max(shell.x,-shell.y),max(9.6-e.z,m.x-6.18))*MM;
    h=U2(h,vec2f(max(cornea,section),4.));
    h=U2(h,vec2f(max(oc_angle_sd(m)*MM,section),1.));
    h=U2(h,vec2f(max(oc_iris_sd(m,2.3+0.75*cos(1.7*T()))*MM,section),5.));
    h=U2(h,vec2f(max(oc_lens_sd(m)*MM,section),6.));
    h=U2(h,vec2f(max(oc_ciliary_sd(m,atan2(e.y,e.x+0.000001))*MM,section),27.));
    let disc=sd_ell(p-vec3f(0.82,-0.133,-0.061),vec3f(0.054,0.085,0.075));
    h=U2(h,vec2f(disc,28.));
    let x=clamp(p.x,-1.15,0.838);
    // Piecewise linear bundle: refraction at the front of the cornea and lens.
    let lens_x=0.06-OC_FRONT_LENS_Z*MM;
    let bent=1.-(1.-OC_RAY_AT_LENS)*sat((x-0.06+OC_CORNEA.x*MM)/((OC_CORNEA.x-OC_FRONT_LENS_Z)*MM));
    let spacing=1.6*MM*bent*sat((0.838-x)/(0.838-lens_x))/3.;
    let ray=clamp(round(p.y/max(0.001,spacing)),-3.,3.);
    let path=length(vec3f(p.x-x,p.y-ray*spacing,p.z-0.102))-0.0031;
    h=U2(h,vec2f(path,29.));
    return U2(h,vec2f(sd_cone_cap(p,vec3f(0.854,-0.133,-0.061),vec3f(1.23,-0.27,-0.11),0.102,0.128),7.));
}

// Both hemispheres in a superior view. Medial is towards x=0, anterior
// towards +y. Expose a short stretch of both banks of the calcarine sulcus.
fn visual_pathway(p:vec3f)->vec2f {
    let q=vec3f(abs(p.x),p.yz);
    let globe_c=vec3f(0.39,0.817,0.);
    let pole=q-globe_c;
    var h=vec2f(length(pole)-0.165,1.);
    h=U2(h,vec2f(sd_ell(pole-vec3f(0.,0.141,0.),vec3f(0.089,0.047,0.089)),4.));
    let nerve_origin=vec3f(0.364,0.676,-0.009);
    let canal=vec3f(0.186,0.468,0.047);
    let junction=vec3f(0.05,0.312,0.067);
    let nerve_d=smin(sd_cone_cap(q,nerve_origin,canal,0.04,0.034),
        sd_cone_cap(q,canal,junction,0.034,0.049),0.032);
    h=U2(h,vec2f(nerve_d,34.));
    let crossing=sd_ell(q-vec3f(0.,0.303,0.063),vec3f(0.112,0.074,0.049));
    h=U2(h,vec2f(crossing,40.));
    let bend=vec3f(0.238,0.152,0.03);
    let relay=vec3f(0.331,-0.038,-0.005);
    let tract=smin(sd_cone_cap(q,junction,bend,0.039,0.033),
        sd_cap(q,bend,relay,0.033),0.062);
    h=U2(h,vec2f(tract,35.));
    h=U2(h,vec2f(sd_ell(q-relay,vec3f(0.087,0.072,0.076)),36.));
    // Inferior radiation arches anteriorly then sweeps around the temporal
    // horn. The dorsal fan rises above it en route to the superior bank.
    let a=vec3f(0.519,0.123,-0.088);
    let b=vec3f(0.664,-0.16,-0.112);
    let c=vec3f(0.534,-0.536,-0.085);
    let bank=vec3f(0.131,-0.842,-0.054);
    let t=vec3f(q.xy,q.z*1.52);
    let temporal=smin(smin(sd_cap(t,relay,a,0.046),sd_cone_cap(t,a,b,0.048,0.075),0.113),
        smin(sd_cone_cap(t,b,c,0.075,0.088),sd_cone_cap(t,c,bank,0.088,0.064),0.085),0.065);
    let d=vec3f(0.473,-0.25,0.165);
    let e=vec3f(0.376,-0.57,0.178);
    let dorsal=smin(smin(sd_cone_cap(t,relay,d,0.034,0.082),sd_cone_cap(t,d,e,0.082,0.096),0.095),
        sd_cone_cap(t,e,vec3f(0.115,-0.812,0.074),0.096,0.069),0.1);
    h=U2(h,vec2f(min(temporal,dorsal)*0.63,select(37.,38.,dorsal<temporal)));
    let v=q-vec3f(0.164,-0.843,0.);
    let fold=0.009*sin(56.*v.y+12.*v.x)+0.014*sin(27.*v.x+4.*v.z);
    let tissue=sd_ell(vec3f(v.xy,abs(v.z-fold)-0.074),vec3f(0.14,0.218,0.065));
    h=U2(h,vec2f(tissue,39.));
    h.x*=0.81;
    return h;
}

// Superior diagram. Nasal bundles cross at different depths for clarity.
fn chiasm(p:vec3f)->vec2f {
    var h=vec2f(3.,1.);
    for(var i=cz();i<2;i++){
        let s=2.*f32(i)-1.;
        let q=vec3f(p.x*s,p.yz);
        let top=vec3f(0.677,0.746,0.);
        h=U2(h,vec2f(sd_sphere(q-top,0.279),1.));
        h=U2(h,vec2f(sd_ell(q-top-vec3f(0.,0.238,0.),vec3f(0.129,0.08,0.129)),4.));
        let warp=vec3f(q.x+0.026*sin(6.*q.y),q.y,q.z);
        let nasal=sd_cap(warp,vec3f(0.527,0.64,0.079*s),vec3f(-0.67,-0.805,0.079*s),0.075);
        let k=vec3f(0.216,0.,0.);
        let lateral=smin(sd_cap(q,top,k,0.079),sd_cap(q,k,vec3f(0.842,-0.775,0.),0.079),0.145);
        h=U2(h,vec2f(nasal,8.));
        h=U2(h,vec2f(lateral,7.));
    }
    return h;
}

fn nerve_local(p:vec3f)->vec2f {
    let a=rot(0.118*p.z);
    return a*(p.xy-vec2f(0.079*sin(2.7*p.z),0.063*p.z));
}
fn nerve(p:vec3f)->vec2f {
    let v=nerve_local(p);
    let q=vec3f(v,p.z);
    let r=length(v);
    let cut=p.z+0.36*v.y;
    let dura=max(sd_cyl_y(q.xzy,0.83,0.673),0.615-r);
    var h=vec2f(max(dura,cut-0.176),1.);
    let arachnoid=max(sd_cyl_y(q.xzy,0.83,0.609),0.591-r);
    let pia=max(sd_cyl_y(q.xzy,0.83,0.549),0.525-r);
    h=U2(h,vec2f(min(max(arachnoid,cut-0.278),max(pia,cut-0.457)),4.));
    // Both staggered grids participate in nearest-bundle selection. Their
    // common cut face exposes fine pial septa between the axon fascicles.
    let warp=v+0.009*vec2f(sin(21.*v.y+3.*p.z),sin(27.*v.x-1.6*p.z));
    let grid=vec2f(0.104,0.18013);
    let p0=warp-grid*round(warp/grid);
    let p1=warp-grid*(round(warp/grid-0.5)+0.5);
    let fiber=min(length(p0),length(p1));
    let core=max(max(r-0.526,abs(p.z)-0.83),cut-0.666);
    let septa=max(max(r-0.526,abs(p.z)-0.83),cut-0.655);
    let artery=length(v-vec2f(0.058,0.008));
    let vein=length((v+vec2f(0.056,0.012))*vec2f(1.04,0.92));
    let bed=max(min(core+max(0.,fiber-0.043)*0.45,septa),max(0.046-artery,0.056-vein));
    h=U2(h,vec2f(bed,select(7.,30.,fiber>0.048 || r<0.14)));
    let a=max(abs(artery-0.038)-0.009,abs(p.z)-0.748);
    let b=max(abs(vein-0.05)-0.007,abs(p.z)-0.735);
    h=U2(h,vec2f(a,9.));
    h=U2(h,vec2f(b,10.));
    h.x*=0.68;
    return h;
}

fn retinal_block(p:vec3f)->vec2f {
    // RPE at the top. The staggered rows share one curvature, so the thin
    // processes remain attached as the camera moves across the section.
    let q=vec3f(p.x,p.y+0.084*p.x*p.x+0.014*sin(7.*p.x+3.*p.z),p.z);
    let bounds=sd_box(q,vec3f(0.97,0.94,0.405),0.035);
    if(bounds>0.065){return vec2f(bounds*0.78,2.);}
    let cell=clamp(round(q.xz/0.084),vec2f(-11.,-4.),vec2f(11.,4.));
    let seed=hash2(cell);
    let xz=q.xz-cell*0.084-0.006*vec2f(sin(8.*q.y+seed*3.),sin(7.*q.y+seed*24.));
    let u=vec3f(xz.x,q.y,xz.y);
    let pigment=sd_box(u-vec3f(0.,0.824+seed*0.01,0.),vec3f(0.042,0.063,0.042),0.009);
    var h=vec2f(pigment,2.);
    let cone=seed>0.793;
    let outer=sd_cone_cap(u,vec3f(0.,0.53,0.),vec3f(0.,0.754,0.),0.023,select(0.021,0.007,cone));
    let neck=sd_cap(u,vec3f(0.,0.47,0.),vec3f(0.,0.55,0.),0.016);
    let inner=sd_ell(u-vec3f(0.,0.47,0.),vec3f(0.031,0.067,0.031));
    h=U2(h,vec2f(min(min(outer,inner),neck),select(11.,31.,cone)));
    let nucleus=sd_ell(u-vec3f(0.,0.297+0.107*seed,0.),vec3f(0.033,0.065,0.034));
    let stem=sd_cap(u,vec3f(0.,0.159,0.),vec3f(0.,0.432,0.),0.009);
    let pedicle=sd_ell(u-vec3f(0.,0.184,0.),vec3f(0.031,0.024,0.034));
    h=U2(h,vec2f(min(nucleus,min(stem,pedicle)),32.));
    let col=clamp(round(q.xz/0.156),vec2f(-5.,-2.),vec2f(5.,2.));
    let jitter=hash2(col+5.23);
    let v=vec3f(q.x-col.x*0.156,q.y,q.z-col.y*0.156);
    let soma=sd_ell(v+vec3f(0.,0.047+0.15*jitter,0.),vec3f(0.052,0.086,0.055));
    let b=sd_cap(v,vec3f(0.,0.07,0.),vec3f(0.,-0.331,0.),0.012);
    let branch=vec3f(abs(v.x),v.y,v.z);
    let tips=sd_cap(branch,vec3f(0.,0.07,0.),vec3f(0.057,0.157,0.),0.009);
    let bouton=sd_cap(branch,vec3f(0.,-0.323,0.),vec3f(0.051,-0.419,0.),0.013);
    h=U2(h,vec2f(min(min(soma,b),min(bouton,tips)),12.));
    let amacrine=sd_ell(v-vec3f(0.053,-0.269+0.056*jitter,0.037),vec3f(0.037,0.047,0.039));
    h=U2(h,vec2f(amacrine,17.));
    let row=clamp(round(q.xz/0.242),vec2f(-3.,-1.),vec2f(3.,1.));
    let a=vec3f(q.x-row.x*0.242,q.y,q.z-row.y*0.242);
    let centre=vec3f(0.,-0.614+0.031*hash2(row),0.);
    let g=sd_ell(a-centre,vec3f(0.092,0.09,0.085));
    let split=vec3f(abs(a.x),a.y,a.z);
    let arbor=sd_cap(split,centre,vec3f(0.011,-0.507,0.),0.021);
    let tree=sd_cap(split,vec3f(0.011,-0.51,0.),vec3f(0.114,-0.415,0.),0.012);
    let fork=sd_cap(split,vec3f(0.054,-0.47,0.),vec3f(0.038,-0.372,0.032),0.008);
    let featured=row.x==0. && row.y==1.;
    if(!featured) { h=U2(h,vec2f(min(g,min(arbor,min(tree,fork))),13.)); }
    // Interleaving neurites at two depths; gaps reveal the connections.
    let syn=sd_cyl_x(vec3f(q.x,abs(q.y+0.131)-0.281+0.015*sin(23.*q.x+seed),xz.y),0.936,0.019);
    h=U2(h,vec2f(syn,14.));
    let ax=sd_cyl_x(vec3f(q.x,q.y+0.787+0.014*sin(8.*q.x+1.6*cell.y),xz.y),0.958,0.036);
    let bend=sd_cap(a,centre,vec3f(0.056,-0.781,0.),0.019);
    h=U2(h,vec2f(select(min(ax,bend),ax,featured),7.));
    h.x*=0.69;
    return h;
}

// Ganglion dendrites spread tangentially. The axon turns into the fibre layer.
fn ganglion(p:vec3f)->vec2f {
    let soma=vec3f(0.,-0.34,0.);
    var h=vec2f(sd_ell(p-soma,vec3f(0.255,0.268,0.222)),13.);
    let a=vec3f(0.12,-0.783,0.);
    let ax=smin(sd_cone_cap(p,soma,a,0.091,0.04),sd_cap(p,a,vec3f(1.07,-0.81,0.14),0.04),0.127);
    h=U2(h,vec2f(ax,7.));
    var tree=sd_cone_cap(p,soma,vec3f(0.,0.147,0.),0.129,0.07);
    for(var i=cz();i<7;i++){
        let t=0.8976*f32(i);
        let v=vec3f(cos(t),0.,sin(t));
        let b=vec3f(0.,0.119,0.);
        let k=b+v*0.511+vec3f(0.,0.212+0.094*sin(t*3.),0.);
        tree=min(tree,sd_cone_cap(p,b,k,0.059,0.03));
        for(var j=cz();j<2;j++){
            let tip=k+0.39*v+vec3f(-v.z,0.,v.x)*(0.227-0.454*f32(j))+vec3f(0.,0.12+0.11*cos(5.*t),0.);
            tree=min(tree,sd_cone_cap(p,k,tip,0.034,0.013));
            tree=min(tree,sd_cap(p,mix(k,tip,0.54),tip-0.16*v+vec3f(0.,0.133,0.),0.012));
        }
    }
    h=U2(h,vec2f(tree,15.));
    // A presynaptic bouton against the near dendrite gives the next view a
    // visible point of contact. The rest of the bipolar cell is out of frame.
    let bouton=vec3f(0.315,0.447,0.401);
    let contact=sd_ell(p-bouton,vec3f(0.077,0.081,0.073));
    let neck=sd_cone_cap(p,bouton,vec3f(0.271,0.74,0.38),0.025,0.031);
    return U2(h,vec2f(min(contact,neck),16.));
}

// A cone bipolar has a compact dendritic field and a broad terminal arbor.
// The rod bipolar gathers many inputs and ends in a smaller group of boutons.
fn bipolar(p:vec3f,rod:bool)->vec2f {
    let soma=vec3f(0.,0.12,0.);
    var h=vec2f(sd_ell(p-soma,vec3f(0.169,0.218,0.151)),12.);
    let end=vec3f(0.055,-0.598,0.);
    let shaft=sd_cone_cap(p,soma,end,0.056,0.032);
    h=U2(h,vec2f(shaft,7.));
    let neck=vec3f(0.,0.507,0.);
    var tree=sd_cone_cap(p,soma,neck,0.081,0.043);
    for(var i=cz();i<7;i++){
        let t=f32(i)*0.8976;
        let u=vec3f(cos(t),0.,sin(t));
        let tip=neck+select(0.272,0.647,rod)*u+vec3f(0.,0.306+0.086*sin(t*4.),0.);
        let k=mix(neck,tip,0.73)-vec3f(0.,0.108,0.);
        tree=min(tree,sd_cone_cap(p,neck,k,0.036,0.025));
        tree=min(tree,sd_cap(p,k,tip,0.026));
        tree=min(tree,length(p-tip)-0.048);
        let button=end+select(0.49,0.211,rod)*u-vec3f(0.,0.2+0.065*cos(3.*t),0.);
        let terminal=min(sd_cap(p,end,button,0.03),sd_ell(p-button,vec3f(0.084,0.116,0.083)));
        h=U2(h,vec2f(terminal,16.));
        if(rod){
            h=U2(h,vec2f(length(p-tip-vec3f(0.,0.116,0.))-0.099,11.));
        }
    }
    if(!rod){
            let side=sd_cap(p,vec3f(0.545,-0.832,0.126),vec3f(0.913,-0.526,0.21),0.048);
        h=U2(h,vec2f(side,17.));
    }
    return U2(h,vec2f(tree,15.));
}

fn amacrine(p:vec3f)->vec2f {
    let c=vec3f(0.,0.635,0.);
    var h=vec2f(sd_ell(p-c,vec3f(0.191,0.236,0.18)),17.);
    let root=vec3f(0.,-0.324,0.);
    h=U2(h,vec2f(sd_cone_cap(p,c,root,0.087,0.045),17.));
    for(var i=cz();i<7;i++){
        let t=f32(i)*0.8976;
        let v=vec3f(cos(t),0.,sin(t));
        let k=vec3f(0.,0.238,0.);
        let lobe=k+v*0.384+vec3f(0.,0.127*sin(4.*t),0.);
        let upper=min(sd_cap(p,k,lobe,0.033),sd_ell(p-lobe,vec3f(0.118,0.079,0.099)));
        h=U2(h,vec2f(upper,18.));
        let fork=root+0.49*v-vec3f(0.,0.247,0.);
        let tip=fork+0.316*v-vec3f(0.,0.158+0.082*sin(3.*t),0.);
        let lower=min(sd_cone_cap(p,root,fork,0.043,0.031),sd_cap(p,fork,tip,0.021));
        let branch=sd_cap(p,fork,tip+vec3f(-0.22*v.z,0.163,0.22*v.x),0.016);
        h=U2(h,vec2f(min(lower,branch),15.));
    }
    let terminal=vec3f(0.309,-0.502,0.382);
    let bouton=sd_ell(p-terminal,vec3f(0.079,0.076,0.067));
    let shaft=sd_cone_cap(p,terminal,vec3f(0.276,-0.181,0.421),0.026,0.033);
    return U2(h,vec2f(min(bouton,shaft),16.));
}

fn photoreceptor(p:vec3f)->vec2f {
    let q=vec3f(p.x-0.048*sin(3.4*p.y),p.yz);
    // A longitudinal window in the membrane exposes the stack of discs.
    let r=length(q.xz);
    let cylinder=sd_cyl_y(q-vec3f(0.,0.663,0.),0.381,0.096);
    let shell=max(max(cylinder,0.087-r),q.z+0.32*q.x-0.058);
    let axial=q.y-0.313;
    let level=clamp(round(axial/0.0195),0.,36.);
    let disc=length(vec2f(max(r-0.077,0.),axial-level*0.0195))-0.0069;
    var h=vec2f(min(shell,disc),11.);
    let inner=sd_ell(q-vec3f(0.,0.053,0.),vec3f(0.132,0.211,0.132));
    let bridge=sd_cap(q,vec3f(0.058,0.164,0.),vec3f(0.058,0.308,0.),0.018);
    let window=max(0.041-q.z,abs(q.y-0.116)-0.114);
    h=U2(h,vec2f(min(max(inner, -window),bridge),19.));
    let column=clamp(round(q.x/0.035),-2.,2.);
    let mitochondria=sd_cap(q,vec3f(column*0.035,0.024,0.045),
        vec3f(column*0.025,0.181-0.025*abs(column),0.051),0.013);
    h=U2(h,vec2f(mitochondria,33.));
    let nucleus=sd_ell(q+vec3f(0.,0.314,0.),vec3f(0.153,0.202,0.144));
    h=U2(h,vec2f(nucleus,20.));
    let fiber=sd_cap(q,vec3f(0.,-0.068,0.),vec3f(0.,-0.856,0.),0.035);
    let terminal=sd_ell(q+vec3f(0.,0.877,0.),vec3f(0.169,0.151,0.162));
    let pocket=sd_ell(q+vec3f(0.,1.012,0.),vec3f(0.092,0.094,0.081));
    h=U2(h,vec2f(min(fiber,max(terminal,-pocket)),16.));
    let dendrite=sd_cone_cap(q,vec3f(0.,-1.11,0.),vec3f(0.,-0.962,0.),0.017,0.03);
    h=U2(h,vec2f(dendrite,12.));
    h.x*=0.84;
    return h;
}

fn ribbon(p:vec3f)->vec2f {
    let terminal=sd_ell(p-vec3f(0.,0.37,0.),vec3f(0.846,0.627,0.65));
    let hollow=sd_ell(p+vec3f(0.,0.366,0.),vec3f(0.576,0.509,0.49));
    var h=vec2f(max(smax(terminal,-hollow,0.069),p.z+0.056),16.);
    let plate=sd_box(p-vec3f(0.,0.412,0.022),vec3f(0.061,0.25,0.145),0.04);
    h=U2(h,vec2f(plate,21.));
    let q=vec3f(abs(p.x)-0.136,p.y,p.z);
    let j=clamp(round((q.y-0.24)/0.123),0.,3.);
    let bead=length(q-vec3f(0.,0.24+0.123*j+0.015*sin(2.*T()+j),0.123))-0.053;
    h=U2(h,vec2f(bead,22.));
    let central=sd_cone_cap(p,vec3f(0.,-0.933,0.084),vec3f(0.,-0.063,0.059),0.076,0.136);
    h=U2(h,vec2f(central,12.));
    let side=sd_cone_cap(vec3f(abs(p.x),p.yz),vec3f(0.92,-0.531,0.),vec3f(0.307,-0.136,0.),0.077,0.136);
    return U2(h,vec2f(side,15.));
}

fn outer_stack(p:vec3f)->vec2f {
    let r=length(p.xz);
    let sheath=max(sd_cyl_y(p,0.907,0.565),0.535-r);
    var h=vec2f(max(sheath,p.z+0.48*p.x-0.061),19.);
    let q=p-vec3f(0.,0.048*clamp(round(p.y/0.048),-18.,18.),0.);
    let notch=0.16*smoothstep(0.21,0.45,p.x)*exp(-160.*p.z*p.z);
    let disc=length(vec2f(max(r-0.476+notch,0.),q.y))-0.017;
    h=U2(h,vec2f(disc,11.));
    return h;
}

fn single_disc(p:vec3f)->vec2f {
    let r=length(p.xz);
    let gap=sd_box(p-vec3f(0.,0.,0.784),vec3f(0.058,0.37,0.442),0.052);
    let d=length(vec2f(max(r-0.847,0.),p.y))-0.087;
    let rim=sd_torus(p,0.858,0.112);
    let section=p.z-0.45*p.x-0.56;
    let shell=max(max(min(d,rim),-gap),section);
    var h=vec2f(shell,select(select(11.,19.,rim<d),4.,d< -0.051 && gap>0.035));
    let tile=round(p.xz/0.123);
    let jitter=vec2f(hash2(tile),hash2(tile+12.47))-0.5;
    let q=p.xz-0.123*tile-0.029*jitter;
    let bead=sd_ell(vec3f(q,p.y-0.089),vec3f(0.039,0.032,0.051));
    h=U2(h,vec2f(max(max(bead,r-0.767),max(section,0.048-gap)),23.));
    return h;
}

// Seven tilted transmembrane helices, schematic loops and chromophore pocket.
fn opsin(p:vec3f)->vec2f {
    var h=vec2f(4.,23.);
    for(var i=cz();i<7;i++){
        let t=f32(i)*0.897598;
        let axis=vec2f(cos(t),sin(t));
        let v=vec2f(-axis.y,axis.x);
        let c=axis*vec2f(0.529,0.401);
        let w=p.y*32.+t;
        let q=p.xz-c-v*p.y*0.173-0.047*vec2f(cos(w),sin(w));
        let helix=length(vec3f(q,max(abs(p.y)-0.632,0.)))-0.131;
        h=U2(h,vec2f(0.5*helix,23.));
        if(i<6){
            let y=select(-0.636,0.636,i%2==0);
            let a=c+v*y*0.173;
            let b=rot(0.897598)*axis*vec2f(0.529,0.401)+rot(0.897598)*v*y*0.173;
            let k=vec3f((a.x+b.x)*0.5,y*1.29,(a.y+b.y)*0.5);
            let loopD=min(sd_cap(p,vec3f(a.x,y,a.y),k,0.065),sd_cap(p,k,vec3f(b.x,y,b.y),0.065));
            h=U2(h,vec2f(loopD,19.));
        }
    }
    h.x=max(h.x,p.z-0.164);
    let ring=length(p-vec3f(-0.219,0.103,0.087))-0.136;
    let chrom=sd_cap(p,vec3f(-0.186,0.101,0.086),vec3f(0.34,-0.04,0.115),0.069);
    return U2(h,vec2f(min(ring,chrom),24.));
}

// Simplified carbon skeleton of bound 11-cis-retinal; methyl groups as branches.
fn chromophore(p:vec3f)->vec2f {
    var h=vec2f(4.,24.);
    let center=vec3f(-0.802,0.131,0.);
    var a=center+vec3f(0.22,0.,0.);
    for(var i=cz();i<6;i++){
        let t=f32(i+1)*1.047198;
        let b=center+vec3f(0.22*cos(t),0.22*sin(t),0.059*sin(2.*t));
        var bond=sd_cap(p,a,b,0.042);
        if(i==5){
            let off=vec3f(0.,0.,0.046);
            bond=min(sd_cap(p+off,a,b,0.025),sd_cap(p-off,a,b,0.025));
        }
        h=U2(h,vec2f(min(length(p-a)-0.099,bond),24.));
        if(i==1 || i==5){
            let m=a+vec3f(0.,select(-0.19,0.19,i==1),0.107);
            h=U2(h,vec2f(min(length(p-m)-0.081,sd_cap(p,a,m,0.039)),24.));
            if(i==1){
                let n=a+vec3f(0.,0.102,-0.19);
                h=U2(h,vec2f(min(length(p-n)-0.081,sd_cap(p,a,n,0.039)),24.));
            }
        }
        a=b;
    }
    let path=array<vec3f,10>(
        vec3f(-0.405,0.018,0.),vec3f(-0.226,0.13,0.),vec3f(-0.047,0.018,0.),
        vec3f(0.132,0.13,0.),vec3f(0.311,0.018,0.),vec3f(0.49,0.13,0.),
        vec3f(0.49,0.34,0.),vec3f(0.67,0.45,0.),vec3f(0.67,0.66,0.),vec3f(0.85,0.77,0.));
    for(var i=cz();i<10;i++){
        let b=path[i];
        let id=select(24.,25.,i==4 || i==5);
        h=U2(h,vec2f(length(p-b)-0.091,select(id,26.,i==9)));
        let off=vec3f(0.,0.,0.046);
        var link=sd_cap(p,a,b,0.039);
        if(i%2==1){
            link=min(sd_cap(p+off,a,b,0.025),sd_cap(p-off,a,b,0.025));
        }
        h=U2(h,vec2f(link,select(24.,25.,i==5)));
        if(i==2 || i==6){
            let m=b+select(vec3f(-0.179,0.112,0.),vec3f(0.,-0.202,0.04),i==2);
            h=U2(h,vec2f(min(length(p-m)-0.083,sd_cap(p,b,m,0.036)),24.));
        }
        a=b;
    }
    return h;
}

// The front neuron is the actual next specimen. Keep the larger arbour
// outside the bounds of the section and skip distant rays cheaply.
fn retina_and_neuron(p:vec3f, whole:bool)->vec2f {
    let scale=0.30;
    let local=(p-vec3f(0.,-0.52,0.41))/scale+vec3f(0.,-0.03,0.);
    var section=vec2f(4.,2.);
    if(whole) {
        section=retinal_block(p);
        let bound=sd_box(local,vec3f(1.16,0.92,1.08),0.05)*scale;
        if(bound>0.022) { return vec2f(min(bound,section.x),section.y); }
    }
    let cell=ganglion(select(p,local,whole));
    if(!whole){return cell;}
    return U2(section,vec2f(cell.x*scale,cell.y));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    switch scene {
        case 0:{return globe(p);}
        case 1:{return chiasm(p);}
        case 2:{return nerve(p);}
        case 3,4:{return retina_and_neuron(p,scene==3);}
        case 5:{return bipolar(p,false);}
        case 6:{return amacrine(p);}
        case 7:{return bipolar(p,true);}
        case 8:{return photoreceptor(p);}
        case 9:{return ribbon(p);}
        case 10:{return outer_stack(p);}
        case 11:{return single_disc(p);}
        case 12:{return opsin(p);}
        case 13:{return chromophore(p);}
        default:{return visual_pathway(p);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let f=0.73+0.48*fbm(13.*p);
    let wave=smoothstep(0.7,1.,cos(5.*p.y+2.35*T()));
    let green=vec3f(0.114,0.621,0.537);
    let gold=vec3f(0.981,0.531,0.103);
    let rose=vec3f(0.854,0.219,0.228);
    if(scene==14 || scene==1) {
        let q=vec3f(abs(p.x),p.yz);
        let wavefront=smoothstep(0.84,1.,cos(8.*p.y+T()*3.8));
        if(id==1){
            let size=select(0.165,0.279,scene==1);
            let centre=select(vec3f(0.39,0.817,0.),vec3f(0.677,0.746,0.),scene==1);
            let unit=(q-centre)/size;
            let angle=atan2(unit.z,unit.x+0.00001);
            let vessels=smoothstep(0.993,0.999,cos(19.*angle+5.*unit.y+0.74*sin(13.*unit.y+angle)));
            return matb(mix(vec3f(0.891,0.782,0.687),rose,0.45*vessels)*f,0.66,0.41,0.13,27.);
        }
        if(id==4){return mat(vec3f(0.103,0.214,0.231),0.93,0.44);}
        if(id==39){
            let sulci=0.66+0.34*smoothstep(0.,0.52,abs(sin(53.*q.y+8.*q.x+0.54*sin(q.x*51.))));
            return matb(vec3f(0.655,0.329,0.247)*sulci*f,0.47,0.51,0.31,43.);
        }
        if(id==36){return matb(vec3f(0.775,0.346,0.209)*f,0.56,0.48,0.29,53.);}
        var fibre=vec3f(0.938,0.735,0.475);
        if(id==37 || id==8){fibre=vec3f(0.148,0.604,0.544);}
        if(id==40){fibre=vec3f(0.928,0.571,0.293);}
        let across=select(q.x-0.8*q.y,q.x+0.71*q.y,q.y<0.29);
        let texture=0.71+0.48*noise3(vec3f(across*168.,q.y*7.,q.z*93.));
        return Mat(fibre*texture,0.48,0.37,wavefront*0.22,0.17,43.);
    }
    if(scene==11 && (id==11 || id==19)) {
        let lipid=p.xz*53.;
        let stagger=vec2f(lipid.x+0.5*(floor(lipid.y)%2.),lipid.y);
        let dome=1.-smoothstep(0.08,0.55,length(fract(stagger)-0.5));
        return matb(vec3f(0.761,0.407,0.166)*(0.55+0.53*dome)*f,0.58,0.42,0.22,66.);
    }
    if(id==23){return matb(vec3f(0.104,0.552,0.492)*f,0.51,0.41,0.28,37.);}
    if(id==33){
        let folds=0.84+0.16*sin(p.y*306.+7.*sin(p.x*134.));
        return matb(vec3f(0.917,0.444,0.128)*folds*f,0.53,0.41,0.24,49.);
    }
    if(scene==8 && id==20){
        let chromatin=smoothstep(0.22,0.68,fbm(p*37.));
        return matb(mix(vec3f(0.194,0.082,0.18),vec3f(0.607,0.318,0.377),chromatin)*f,0.53,0.39,0.18,49.);
    }
    if(scene==8 && id==19){
        return matb(vec3f(0.33,0.637,0.57)*f,0.54,0.4,0.16,31.);
    }
    if((scene==4 || scene==6) && id==16){
        return Mat(rose*f,0.52,0.46,0.08+0.08*sin(4.5*T()),0.13,28.);
    }
    if(scene==3) {
        if(id==15){return matb(vec3f(0.32,0.712,0.807)*f,0.43,0.46,0.15,44.);}
        if(id==16){return mat(rose*f,0.52,0.46);}
        if(id==13 && p.z>0.317){return mat(rose*f,0.47,0.53);}
        let depth=0.63+0.37*smoothstep(-0.2,0.3,p.z);
        let pulse=0.14*smoothstep(0.92,1.,cos(4.*p.y+T()*2.9));
        let layer=vec3f(p.x,p.y+0.084*p.x*p.x+0.014*sin(7.*p.x+3.*p.z),p.z);
        let tissue=depth*(0.6+0.72*fbm(p*38.))*f;
        if(id==2){return matb(vec3f(0.274,0.094,0.041)*tissue,0.46,0.32,0.28,37.);}
        if(id==11 || id==31) {
            let bands=0.91+0.09*cos(304.*layer.y);
            return matb(select(vec3f(0.19,0.52,0.45),vec3f(0.78,0.39,0.14),id==31)*bands*tissue,0.53,0.38,0.15,32.);
        }
        if(id==32){return matb(vec3f(0.46,0.194,0.154)*tissue,0.38,0.4,0.17,38.);}
        if(id==12){return Mat(vec3f(0.757,0.484,0.25)*tissue,0.54,0.4,pulse,0.16,42.);}
        if(id==13){return Mat(vec3f(0.68,0.264,0.193)*tissue,0.47,0.43,pulse,0.22,28.);}
        if(id==17){return matb(vec3f(0.453,0.298,0.514)*tissue,0.42,0.38,0.25,44.);}
        if(id==14){return matb(vec3f(0.535,0.288,0.25)*tissue,0.45,0.3,0.26,48.);}
        return matb(vec3f(0.717,0.545,0.36)*tissue,0.4,0.43,0.21,41.);
    }
    if(id==1){
        let collagen=noise3(vec3f(83.*p.xy,p.z*3.1));
        return matb(vec3f(0.805,0.697,0.602)*f*(0.84+0.28*collagen),0.44,0.49,0.29,31.);
    }
    if(id==2){return mat(vec3f(0.215,0.058,0.043)*f,0.38,0.33);}
    if(id==3){
        let v=p.yz+vec2f(0.133,0.061);
        let a=atan2(v.y,v.x+0.000001);
        let t=length(v);
        let vessels=smoothstep(0.991,0.999,cos(9.*a+2.7*sin(4.*t+a)+0.21*sin(t*24.)));
        let net=smoothstep(0.977,0.998,cos(29.*a-3.1*sin(5.*t+a)));
        let warm=vec3f(0.685,0.233,0.079)*(0.65+0.66*fbm(6.*p))*f;
        return matb(mix(warm,vec3f(0.208,0.022,0.015),max(vessels,0.58*net)*smoothstep(0.16,0.68,p.x)),0.34,0.48,0.13,29.);
    }
    if(id==4 || id==6){return matb(select(vec3f(0.37,0.651,0.77),vec3f(0.872,0.89,0.731),id==6),0.78,0.55,0.034,14.);}
    if(id==5){return mat(vec3f(0.35,0.164,0.058)*(0.65+0.71*noise3(vec3f(82.*normalize(p.yz),length(p.yz)*5.))),0.56,0.32);}
    if(id==27){return matb(vec3f(0.42,0.155,0.062)*f,0.58,0.49,0.23,31.);}
    if(id==28){return matb(vec3f(0.938,0.59,0.32)*f,0.54,0.47,0.11,18.);}
    if(id==29){return Mat(vec3f(1.,0.725,0.271),0.15,0.12,0.36+0.18*cos(p.x*13.-4.*T()),0.,1.);}
    if(id==30){return matb(vec3f(0.412,0.232,0.168)*f,0.53,0.41,0.25,44.);}
    if(scene==2 && id==7){
        let fine=fbm(vec3f(nerve_local(p)*175.,p.z*6.));
        let pulse=0.035*smoothstep(0.82,1.,cos(p.z*7.+T()*3.));
        return Mat(vec3f(0.91,0.704,0.477)*(0.55+0.73*fine)*f,0.49,0.31,pulse,0.28,69.);
    }
    if(id==7 || id==8){
        let grain=fbm(vec3f(65.*p.xy,p.z*4.));
        return Mat(select(vec3f(0.94,0.717,0.392),green,id==8)*(0.62+0.64*grain),0.38,0.38,0.19*wave,0.14,21.);
    }
    if(id==9){return mat(vec3f(0.63,0.042,0.031),0.58,0.26);}
    if(id==10){return mat(vec3f(0.179,0.118,0.306),0.54,0.26);}
    if(id==11){
        let stripes=select(1.,0.84+0.16*cos(179.*p.y),scene==8 || scene==3);
        return Mat(green*stripes*f,0.48,0.47,0.13*wave,0.12,16.);
    }
    if(id==12 || id==22){return mat(gold*f,0.53,0.46);}
    if(id==13 || id==16){return mat(rose*f,0.47,0.53);}
    if(id==14 || id==20 || id==21){return matb(vec3f(0.315,0.202,0.474)*f,0.43,0.36,0.32,31.);}
    if(id==15 || id==19){return matb(vec3f(0.32,0.712,0.807)*f,0.43,0.46,0.15,21.);}
    if(id==17 || id==18){return mat(select(vec3f(0.557,0.303,0.784),gold,id==18)*f,0.47,0.49);}
    if(id==25){return Mat(rose,0.57,0.29,0.35+0.29*cos(2.6*T()),0.,1.);}
    return matb(select(gold,vec3f(0.153,0.347,0.94),id==26),0.52,0.36,0.06,14.);
}
fn tint(scene:i32)->vec3f {
    if(scene<3 || scene==14){return vec3f(0.062,0.029,0.035);}
    // Soft tissue beyond the focal plane, parameterised on the view sphere
    // so it moves with the specimen during an orbit. It carries no labels.
    let ray=background_ray;
    let coord=vec2f(atan2(ray.x,-ray.z+0.00001),asin(clamp(ray.y,-1.,1.)));
    let q=coord*vec2f(9.2,6.4);
    let stain=noise3(ray*30.);
    let colour=vec3f(0.063,0.023,0.027);
    if(scene<=9) {
        let row=floor(q.x*4.);
        let seed=hash1(row);
        let height=q.y+0.28*seed+0.08*sin(q.x*4.);
        let x=fract(q.x*4.+0.08*sin(4.*height+seed*3.))-0.5;
        let y=fract(height*1.67)-0.5;
        let nucleus=1.-smoothstep(0.13,0.61,length(vec2f(x,y*1.28)));
        let process=exp(-19.*x*x);
        let rods=smoothstep(0.34,1.05,height);
        let bodies=colour*vec3f(1.,0.87,1.29)*(0.33+0.77*nucleus+0.23*process);
        let segments=vec3f(0.023,0.058,0.054)*(0.37+0.59*process);
        return mix(bodies,segments,0.68*rods)*(0.58+0.75*stain);
    }
    let globules=noise3(ray*16.+7.2);
    return colour*(0.21+1.6*globules*globules)*(0.48+stain);
}
