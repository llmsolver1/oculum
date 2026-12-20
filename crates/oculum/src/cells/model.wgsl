// OCULUM cellular retina (micrometres). Separate pipeline from eye/model.wgsl so it only compiles when
// the Cells scale is opened. Uniform slots (see cells.rs):
// 0 aspect | 1 time | 2 yaw | 3 pitch | 4 dist (3D) / half-height µm (2D) | 5..7 target
// 8 fov scale | 9 mode (0 3D diorama, 1 2D H&E histology) | 10 stressor | 11 severity 0..1
// 12 O2/ROS overlay | 13 quality (<0 draft) | 14 selected label kind | 15 hovered | 16 2D x offset (q)
// 19..21 integrated travel (choroid, inner retinal, deep retinal) in illustrative µm.
//
// Local frame: q.x = a (lateral, world +Y), q.y = d (depth from Bruch's membrane toward the
// vitreous, world x = 85 - d, so light enters from screen-left like a textbook figure), q.z = z.
// Typical parafoveal dimensions: RPE ~14 µm, outer segments ~25-30 µm, inner segments ~20 µm,
// ONL ~45 µm, INL ~40 µm, GCL+NFL ~30 µm.

struct CHit { d: f32, id: i32 }
// Rune STAGE, already display-referred. Never tone-map a miss.
const CELL_STAGE = vec3f(13., 16., 18.) / 255.;

// ids: 1 choroid stroma, 2 choroidal vessel wall, 3 red blood cell, 4 Bruch's membrane, 5 RPE,
// 6 rod outer segment, 7 cone outer segment, 8 rod inner segment, 9 cone inner segment,
// 10 photoreceptor nucleus, 11 photoreceptor fibre / synapse, 12 horizontal cell, 13 bipolar cell,
// 14 amacrine cell, 15 ganglion cell, 16 nerve fibre (RGC axons), 17 retinal capillary wall,
// 18 Müller glia, 19 drusen, 20 pigment clump (migrated RPE), 21 dead / apoptotic cell debris,
// 22 subretinal fluid boundary (unused), 23 neovessel

fn u(i: u32) -> f32 { return rune_param(i); }
var<private> tissue: i32 = -1;
fn cz() -> i32 { return i32(min(u(0u), 0.0)); }

fn c_h21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn c_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(mix(c_h21(i), c_h21(i + vec2<f32>(1.0, 0.0)), w.x), mix(c_h21(i + vec2<f32>(0.0, 1.0)), c_h21(i + vec2<f32>(1.0, 1.0)), w.x), w.y);
}

fn c_cap(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
    return length(pa - ba * h) - r;
}

fn c_ell(p: vec3<f32>, r: vec3<f32>) -> f32 {
    let k0 = length(p / r);
    if (k0 < 1e-4) { return -min(r.x,min(r.y,r.z)); }
    let k1 = length(p / (r * r));
    return k0 * (k0 - 1.0) / max(k1, 1e-4);
}

fn c_stress() -> i32 { return i32(u(10u) + 0.5); }
fn c_sev() -> f32 { return clamp(u(11u), 0.0, 1.0); }

// Retinal detachment: neural retina lifted off the RPE by subretinal fluid.
fn c_gap() -> f32 { return select(0.0, 28.0 * c_sev(), c_stress() == 5); }

// pow(x, 2) is undefined on negative WGSL inputs.
fn c_gauss(x:f32) -> f32 { return exp(-x*x); }

// Drusen (dry AMD): deposits between RPE basal lamina and Bruch's membrane lift the RPE.
fn c_drusen_lift(a: f32) -> f32 {
    if (c_stress() != 7) { return 0.0; }
    let s = c_sev();
    return 11.0 * s * (c_gauss((a + 28.0) / 13.0) + 0.8 * c_gauss((a - 22.0) / 11.0));
}

// Evaluate the systemic progression curves once before marching. Only AMD
// and AZOOR require a spatial modifier at each sample.
struct Loss { rod:f32, cone:f32, bipolar:f32, ganglion:f32, rpe:f32, interneuron:f32 }
fn c_loss() -> Loss {
    let s = c_sev();
    var p: Loss;
    switch c_stress() {
        case 1: { p.rod = smoothstep(0.30,1.,s)*0.95; p.rpe = smoothstep(0.58,1.,s)*0.95; }
        case 2: {
            let f = smoothstep(0.45,1.,s);
            p.bipolar = f*0.7; p.interneuron = p.bipolar; p.ganglion = f*0.95;
        }
        case 3: { p.rod = smoothstep(0.65,1.,s)*0.55; p.rpe = smoothstep(0.58,1.,s)*0.65; }
        case 4: { p.ganglion = smoothstep(0.20,1.,s)*0.95; }
        case 5: { p.rod = smoothstep(0.55,1.,s)*0.65; }
        case 6: {
            p.rod = smoothstep(0.,0.65,s);
            p.cone = smoothstep(0.75,1.,s)*0.75;
            return p;
        }
        case 7: { p.rod = smoothstep(0.55,1.,s); p.rpe = smoothstep(0.42,0.82,s); }
        case 8: { p.bipolar = smoothstep(0.6,1.,s)*0.35; p.ganglion = p.bipolar; }
        case 9: { p.ganglion = smoothstep(0.15,1.,s)*0.95; }
        case 10: { p.bipolar = smoothstep(0.30,1.,s)*0.9; p.interneuron = p.bipolar; }
        case 11: { p.rod = smoothstep(0.55,1.,s)*0.95; }
        case 12: { p.rod = smoothstep(0.30,1.,s)*0.8; }
        default: {}
    }
    p.cone = p.rod;
    return p;
}

fn c_alive(p: f32, h: f32) -> f32 {
    // Dying cells shrink (apoptotic condensation) before they disappear.
    return 1.0 - smoothstep(0., 0.18, p - 0.82*h);
}

// Outer-segment length factor (shortening precedes photoreceptor death).
fn c_os_len(cone: bool, a: f32) -> f32 {
    let st = c_stress();
    let s = c_sev();
    if (st == 11) {
        // Ellipsoid-zone / outer-segment loss in the affected zone first (OCT: EZ disruption).
        return 1.0 - 0.85 * smoothstep(0.1, 0.6, s) * smoothstep(-12.0 - 40.0 * s, -4.0 - 40.0 * s, a);
    }
    if (st == 12) { return 1.0 - 0.6 * smoothstep(0.2, 0.9, s); }
    if (st == 5) { return 1.0 - 0.75 * s; }
    if (st == 3) { return 1.0 - 0.45 * smoothstep(0.3, 1.0, s); }
    if (st == 1) { return 1.0 - 0.6 * smoothstep(0.15, 0.8, s); }
    if (st == 6) { return select(1.0 - s, 1.0 - 0.9 * smoothstep(0.45, 0.9, s), cone); }
    return 1.0;
}

// Oxygen tension (mmHg, illustrative, dark-adapted; after intraretinal microelectrode profiles):
// the choroid delivers ~60-70 mmHg to the outer retina, photoreceptor inner-segment mitochondria
// consume almost all of it (minimum near 0-5 mmHg at the inner segments in the dark), while the
// inner retina lives on its own capillary plexuses at ~15-25 mmHg.
fn c_po2(q: vec3<f32>) -> f32 {
    let st = c_stress();
    let s = c_sev();
    let d = q.y - c_gap() * step(14.0, q.y);
    var cho = 68.0;
    if (st == 1) { cho *= 1.0 - 0.98 * smoothstep(0.0,0.34,s); }
    var outer = cho * exp(-max(q.y + 4.0, 0.0) / 17.0);
    // In detachment the fluid layer adds diffusion distance; in RP fewer rods consume -> O2 rises.
    if (st == 6) { outer = cho * exp(-max(q.y + 4.0, 0.0) / mix(17.0, 60.0, s)); }
    var caps = 1.0;
    if (st == 2) { caps -= 0.95 * smoothstep(0.,0.3,s); }
    if (st == 8) { caps -= 0.6 * smoothstep(0.3,0.82,s); }
    var deep = caps;
    if (st == 10) { deep -= 0.95 * smoothstep(0.,0.32,s); }
    if (st == 8) { deep = 1.-smoothstep(0.35,0.8,s); }
    let inner = 24.0 * (deep*c_gauss((d-118.)/20.) + caps*(c_gauss((d-165.)/20.) + c_gauss((d-214.)/18.)));
    return clamp(max(outer, inner) + 2.0 * caps, 0.0, 80.0);
}

fn c_po2_color(v: f32) -> vec3<f32> {
    let t = clamp(v / 70.0, 0.0, 1.0);
    let c0 = vec3<f32>(0.20, 0.10, 0.45);
    let c1 = vec3<f32>(0.10, 0.45, 0.85);
    let c2 = vec3<f32>(0.20, 0.78, 0.45);
    let c3 = vec3<f32>(0.98, 0.78, 0.20);
    let c4 = vec3<f32>(0.90, 0.22, 0.15);
    if (t < 0.12) { return mix(c0, c1, t / 0.12); }
    if (t < 0.35) { return mix(c1, c2, (t - 0.12) / 0.23); }
    if (t < 0.65) { return mix(c2, c3, (t - 0.35) / 0.30); }
    return mix(c3, c4, (t - 0.65) / 0.35);
}

// --- tissue blocks ----------------------------------------------------------------------------

fn c_vessel_z(q: vec3<f32>, a0: f32, d0: f32, r: f32, wall: f32, travel: f32, res: CHit, wall_id: i32) -> CHit {
    var o = res;
    let c = vec2<f32>(q.x - a0, q.y - d0);
    let rr = length(c);
    let dw = abs(rr - r) - wall;
    if (dw < o.d) { o = CHit(dw, wall_id); }
    // Independent phases for neighbouring lumens. The cells elongate in
    // narrow capillaries, but retain their size when the flow stops.
    let narrow=r<3.0;
    let radius=min(3.5,r-wall-0.18);
    let spacing=select(8.7,10.2,narrow);
    let phase=c_h21(vec2f(a0,d0));
    let z=(fract((q.z-travel)/spacing+phase)-0.5)*spacing;
    let rim=clamp(rr*rr/(radius*radius),0.,1.);
    let bow=select(0.,0.56*rim,narrow);
    let thickness=select(0.78+1.6*rim,3.55,narrow);
    let drb=c_ell(vec3f(c,z+bow),vec3f(radius,radius,thickness))*0.82;
    if (drb < o.d) { o = CHit(drb, 3); }
    return o;
}

fn c_map(qin: vec3<f32>, loss: Loss) -> CHit {
    var res = CHit(1.0e5, -1);
    let q = qin;
    let st = c_stress();
    let s = c_sev();
    let gap = c_gap();
    let lift = c_drusen_lift(q.x);
    let amd = select(1., smoothstep(0.25, 0.55, lift / 11.), st == 7);
    // ---------------- choroid (d < -4) ----------------
    if (q.y < 0.0) {
        // Stroma slab with large vessels (Haller's, Sattler's) cut open at the front face.
        var stroma = max(abs(q.y + 37.0) - 23.0, abs(q.x) - 62.0);
        // Longitudinal cut through a larger vessel. The lumen, wall and cell
        // tracks share one centreline in illustration, histology and 3D.
        let axis=vec2f(q.y+47.0-1.25*sin(q.x*0.055),q.z+1.6);
        let lv1=length(axis)-10.3;
        let lane=clamp(round((q.x-8.)/26.),-2.,2.)*26.+8.;
        let lv2=length(vec2f(q.x-lane,q.y+25.))-6.5;
        stroma = max(stroma, -min(lv1, lv2));
        if (stroma < res.d) { res = CHit(stroma, 1); }
        let wall=abs(lv1)-0.65;
        if(wall<res.d){res=CHit(wall,2);}
        for(var j=0;j<3;j++){
            let k=f32(j)-1.;
            let period=13.0+1.6*k;
            let dx=(fract((q.x-u(19u)*(1.-0.16*abs(k)))/period+0.38*k)-0.5)*period;
            let across=axis.x-5.8*k-0.41*sin(q.x*0.11+k);
            let depth=axis.y-0.9+0.34*sin(q.x*0.19+2.7*k);
            let face=vec2f(dx,across)/vec2f(3.65,2.38);
            let rim=clamp(dot(face,face),0.,1.);
            let rb=c_ell(vec3f(dx,across,depth),vec3f(3.65,2.38,1.1+1.65*rim))*0.75;
            if(rb<res.d){res=CHit(rb,3);}
        }
        res=c_vessel_z(q,lane,-25.,6.5,0.54,0.72*u(19u),res,2);
        // Choriocapillaris: wide fenestrated capillaries just under Bruch's membrane.
        let ai = round(q.x / 12.0);
        let cc_a = ai * 12.0;
        if (abs(ai) <= 5.0) {
            res = c_vessel_z(q, cc_a, -9.6, 4.6, 0.45, u(19u),res,2);
        }
    }
    // ---------------- Bruch's membrane + drusen + RPE ----------------
    if (q.y > -8.0 && q.y < 32.0) {
        let bm = max(abs(q.y + 3.5) - 1.0, abs(q.x) - 62.0);
        if (bm < res.d) { res = CHit(bm, 4); }
        if (st == 7) {
            let dr = min(
                length(vec2<f32>((q.x + 28.0) / 13.0, (q.y + 2.5) / max(11.0 * s, 0.01))) - 1.0,
                length(vec2<f32>((q.x - 22.0) / 11.0, (q.y + 2.5) / max(8.8 * s, 0.01))) - 1.0
            ) * min(11.0 * s, 11.0) * 0.8;
            let drz = max(dr, -(q.y + 2.5));
            if (s > 0.02 && drz < res.d) { res = CHit(drz, 19); }
        }
        // RPE: hexagonal cells ~14 µm, apical surface touching the outer-segment tips.
        let ry = q.y - lift;
        let ai = clamp(round(q.x / 13.0), -4.0, 4.0);
        let la = q.x - ai * 13.0;
        let alive = c_alive(loss.rpe * amd, c_h21(vec2<f32>(ai, 3.0)));
        let hexr = 6.2 * (0.35 + 0.65 * alive);
        // Slightly rounded cell shoulders at the apical surface.
        let hex = abs(la) + 0.085*max(ry-7.,0.)*max(ry-7.,0.) - hexr;
        let rpe = max(hex, abs(ry - 4.3) - 6.8 * (0.4 + 0.6 * alive));
        if (alive > 0.05 && rpe < res.d) { res = CHit(rpe, 5); }
        // Migrated pigment (RP bone-spicule pigment) appears in the inner retina instead.
    }
    // ---------------- photoreceptors ----------------
    let pd = q.y - gap - lift;
    if (pd > 6.0 && pd < 120.0) {
        let ai = clamp(round(q.x / 5.0), -12.0, 12.0);
        let zi = clamp(round(q.z / 9.0), -1.0, 0.0);
        let lq = vec3<f32>(q.x - ai * 5.0, pd, q.z - zi * 9.0);
        let cone = ((i32(ai) % 3) + 3) % 3 == 0;
        let h = c_h21(vec2<f32>(ai, zi + 7.0));
        let zone = select(amd, smoothstep(-12. - 40.*s, -4. - 40.*s, q.x), st == 11);
        let alive = c_alive(select(loss.rod, loss.cone, cone) * zone, h);
        if (alive > 0.04) {
            let k = 0.35 + 0.65 * alive;
            let osl = c_os_len(cone, q.x);
            var dpr = 1.0e5;
            var idp = 6;
            if (!cone) {
                let os_top = 40.0;
                let os_bot = os_top - 28.0 * osl;
                let os = max(length(lq.xz) - 0.95 * k, abs(lq.y - 0.5 * (os_top + os_bot)) - 0.5 * (os_top - os_bot));
                if (osl > 0.05) { dpr = os; idp = 6; }
                let is_ = c_ell(lq - vec3<f32>(0.0, 48.5, 0.0), vec3<f32>(1.05, 7.0, 1.05) * k);
                if (is_ < dpr) { dpr = is_; idp = 8; }
                let my = c_cap(lq, vec3<f32>(0.0, 40.0, 0.0), vec3<f32>(0.0, 62.0, 0.0), 0.5 * k);
                if (my < dpr) { dpr = my; idp = 8; }
                let nd = 67.0 + h * 36.0;
                let nuc = c_ell(lq - vec3<f32>(0.0, nd, 0.0), vec3<f32>(1.9, 2.7, 1.9) * k);
                if (nuc < dpr) { dpr = nuc; idp = 10; }
                let fib = c_cap(lq, vec3<f32>(0.0, 62.0, 0.0), vec3<f32>(0.0, 112.0, 0.0), 0.3 * k);
                let sph = length(lq - vec3<f32>(0.0, 112.6, 0.0)) - 1.3 * k;
                if (min(fib, sph) < dpr) { dpr = min(fib, sph); idp = 11; }
            } else {
                let os_top = 40.0;
                let len = 18.0 * osl;
                let t = clamp((os_top - lq.y) / max(len, 0.1), 0.0, 1.0);
                let rr = mix(2.0, 0.85, t) * k;
                let os = max(length(lq.xz) - rr, abs(lq.y - (os_top - 0.5 * len)) - 0.5 * len);
                if (osl > 0.05) { dpr = os; idp = 7; }
                let is_ = c_ell(lq - vec3<f32>(0.0, 48.0, 0.0), vec3<f32>(2.25, 7.6, 2.25) * k);
                if (is_ < dpr) { dpr = is_; idp = 9; }
                let my = c_cap(lq, vec3<f32>(0.0, 54.0, 0.0), vec3<f32>(0.0, 62.0, 0.0), 1.2 * k);
                if (my < dpr) { dpr = my; idp = 9; }
                let nuc = c_ell(lq - vec3<f32>(0.0, 66.0, 0.0), vec3<f32>(2.3, 3.1, 2.3) * k);
                if (nuc < dpr) { dpr = nuc; idp = 10; }
                let fib = c_cap(lq, vec3<f32>(0.0, 68.0, 0.0), vec3<f32>(0.0, 113.0, 0.0), 0.5 * k);
                let ped = c_ell(lq - vec3<f32>(0.0, 114.6, 0.0), vec3<f32>(2.3, 1.4, 2.3) * k);
                if (min(fib, ped) < dpr) { dpr = min(fib, ped); idp = 11; }
            }
            if (alive < 0.6) { idp = select(idp, 21, alive < 0.35); }
            if (dpr < res.d) { res = CHit(dpr, idp); }
        }
    }
    // ---------------- inner retina ----------------
    let id_ = q.y - gap;
    if (id_ > 108.0 && id_ < 240.0) {
        // Pad culled layers by at least the maximum distance to a Müller
        // column: length(vec3(18, 8, 8.5)) - 0.7 < 21 within the cut block.
        // Horizontal cells (OPL), lateral processes along the strip.
        if (id_ < 151.) {
            let ai = clamp(round((q.x - 3.0) / 30.0), -2.0, 2.0);
            let lq = vec3<f32>(q.x - 3.0 - ai * 30.0, id_, q.z + 4.5);
            let al = c_alive(loss.interneuron, c_h21(vec2<f32>(ai, 11.0)));
            if (al > 0.05) {
                let k = 0.4 + 0.6 * al;
                var dh = c_ell(lq - vec3<f32>(0.0, 126.0, 0.0), vec3<f32>(4.3, 2.4, 3.2) * k);
                dh = min(dh, c_cap(lq, vec3<f32>(-12.0, 121.5, 0.0), vec3<f32>(12.0, 121.5, 0.0), 0.45 * k));
                if (dh < res.d) { res = CHit(dh, select(21, 12, al > 0.35)); }
            }
        }
        // Bipolar cells: dendrites to the photoreceptor terminals, axon to the IPL.
        if (id_ < 219.) {
            let ai = clamp(round((q.x - 7.5) / 15.0), -4.0, 3.0);
            let zi = clamp(round(q.z / 9.0), -1.0, 0.0);
            let lq = vec3<f32>(q.x - 7.5 - ai * 15.0, id_, q.z - zi * 9.0);
            let h = c_h21(vec2<f32>(ai, zi + 21.0));
            let al = c_alive(loss.bipolar, h);
            if (al > 0.05) {
                var k = 0.4 + 0.6 * al;
                if (st == 2 || st == 10) { k *= 1.0 + 0.3 * smoothstep(0.1,0.4,s); }
                let by = 140.0 + h * 8.0;
                var db = c_ell(lq - vec3<f32>(0.0, by, 0.0), vec3<f32>(2.5, 4.8, 2.5) * k);
                db = min(db, c_cap(lq, vec3<f32>(0.0, by - 4.0, 0.0), vec3<f32>(-2.8, 116.5, 0.0), 0.42 * k));
                db = min(db, c_cap(lq, vec3<f32>(0.0, by - 4.0, 0.0), vec3<f32>(2.6, 116.5, 0.0), 0.42 * k));
                db = min(db, c_cap(lq, vec3<f32>(0.0, by + 4.0, 0.0), vec3<f32>(0.4, 184.0 + h * 10.0, 0.0), 0.5 * k));
                db = min(db, length(lq - vec3<f32>(0.4, 185.0 + h * 10.0, 0.0)) - 1.5 * k);
                if (db < res.d) { res = CHit(db, select(21, 13, al > 0.35)); }
            }
        }
        // Amacrine cells at the inner border of the INL.
        if (id_ > 136. && id_ < 200.) {
            let ai = clamp(round((q.x - 10.0) / 20.0), -3.0, 2.0);
            let lq = vec3<f32>(q.x - 10.0 - ai * 20.0, id_, q.z + 4.0);
            let al = c_alive(loss.interneuron, c_h21(vec2<f32>(ai, 31.0)));
            if (al > 0.05) {
                let k = 0.4 + 0.6 * al;
                var da = length(lq - vec3<f32>(0.0, 161.0, 0.0)) - 3.1 * k;
                da = min(da, c_cap(lq, vec3<f32>(0.0, 163.0, 0.0), vec3<f32>(7.0, 178.0, 0.0), 0.4 * k));
                da = min(da, c_cap(lq, vec3<f32>(0.0, 163.0, 0.0), vec3<f32>(-6.0, 176.0, 0.0), 0.4 * k));
                if (da < res.d) { res = CHit(da, select(21, 14, al > 0.35)); }
            }
        }
        // Ganglion cells: dendrites in the IPL, axon turning into the nerve fibre layer.
        if (id_ > 162.) {
            let ai = clamp(round(q.x / 20.0), -3.0, 3.0);
            let zi = clamp(round(q.z / 9.0), -1.0, 0.0);
            let lq = vec3<f32>(q.x - ai * 20.0, id_, q.z - zi * 9.0);
            let h = c_h21(vec2<f32>(ai, zi + 41.0));
            let al = c_alive(loss.ganglion, h);
            if (al > 0.05) {
                var k = 0.4 + 0.6 * al;
                if (c_stress() == 2) { k *= 1.0 + 0.3 * c_sev(); }
                var dg = c_ell(lq - vec3<f32>(0.0, 205.0, 0.0), vec3<f32>(5.6, 4.6, 5.0) * k);
                dg = min(dg, c_cap(lq, vec3<f32>(0.0, 201.0, 0.0), vec3<f32>(-6.5, 186.0, 0.0), 0.55 * k));
                dg = min(dg, c_cap(lq, vec3<f32>(0.0, 201.0, 0.0), vec3<f32>(5.5, 184.0, 0.0), 0.55 * k));
                dg = min(dg, c_cap(lq, vec3<f32>(0.0, 209.0, 0.0), vec3<f32>(3.0, 222.0, 0.0), 0.8 * k));
                dg = min(dg, c_cap(lq, vec3<f32>(3.0, 222.0, 0.0), vec3<f32>(9.5, 225.5, 0.0), 0.8 * k));
                if (dg < res.d) { res = CHit(dg, select(21, 15, al > 0.35)); }
            }
        }
        // Nerve fibre layer: bundles of unmyelinated RGC axons running toward the optic disc.
        if (id_ > 202.) {
            var nfl_k = 1.0;
            if (st == 9 || st == 4 || st == 2) { nfl_k = 1.0 - 0.75 * smoothstep(0.2, 1.0, s); }
            let zi = clamp(round(q.z / 4.5), -3.0, 0.0);
            let lz = q.z - zi * 4.5;
            let dn = max(length(vec2<f32>(id_ - 226.0 - 1.2 * sin(q.x * 0.08 + zi), lz)) - 1.4 * nfl_k, abs(q.x) - 62.0);
            if (nfl_k > 0.1 && dn < res.d) { res = CHit(dn, 16); }
        }
        // Müller glia: radial columns spanning the retina (ELM to ILM end-feet).
        {
            let ai = clamp(round((q.x - 15.0) / 30.0), -2.0, 1.0);
            let lq = vec3<f32>(q.x - 15.0 - ai * 30.0, id_, q.z + 6.5);
            var dm = c_cap(lq, vec3<f32>(0.0, 110.0, 0.0), vec3<f32>(0.0, 232.0, 0.0), 0.7);
            dm = min(dm, c_ell(lq - vec3<f32>(0.0, 234.0, 0.0), vec3<f32>(3.2, 1.6, 2.4)));
            dm = min(dm, c_ell(lq - vec3<f32>(0.0, 150.0, 0.0), vec3<f32>(1.6, 3.8, 1.6)));
            if (dm < res.d) { res = CHit(dm, 18); }
        }
        // Retinal capillary plexuses: deep (OPL/INL), intermediate (INL/IPL), superficial (GCL).
        let shifted = vec3<f32>(q.x, id_, q.z);
        if (id_ < 150.) {
            // A longitudinal section through the deep plexus makes independent
            // retinal flow visible even when looking straight down the other lumens.
            let axis = vec2f(id_-118.-0.65*sin((q.x+5.)*0.15707963),q.z+0.65);
            let wall = abs(length(axis)-2.6)-0.45;
            if (wall<res.d) {res=CHit(wall,17);}
            let along = (fract((q.x+u(21u))/12.8)-0.5)*12.8;
            let rb = c_ell(vec3f(along+0.19*dot(axis,axis),axis),vec3f(3.65,1.92,1.92))*0.75;
            if (rb<res.d) {res=CHit(rb,3);}
            // Diabetic retinopathy: a microaneurysm on the deep plexus.
            if (st == 8 && s > 0.05) {
                let ma = length(vec3<f32>(q.x - 35.0, id_ - 118.0, q.z + 1.5)) - (2.6 + 5.0 * s);
                if (ma < res.d) { res = CHit(ma, 17); }
            }
        }
        if (abs(id_ - 165.) < 29.) {
            let middle=clamp(round((q.x-15.)/40.),-1.,1.)*40.+15.;
            res = c_vessel_z(shifted,middle,165.,2.6,0.45,u(20u),res,17);
        }
        if (abs(id_ - 213.) < 29.) {
            var sup_a = select(-35.0, 5.0, q.x > -15.0);
            sup_a = select(sup_a, 45.0, q.x > 25.0);
            res = c_vessel_z(shifted,sup_a,213.,2.8,0.45,u(20u),res,17);
        }
        // Retinitis pigmentosa: RPE melanin migrates into the inner retina around vessels.
        if (st == 6 && s > 0.55) {
            let pc = c_ell(vec3<f32>(q.x - 14.0, id_ - 150.0, q.z + 3.0), vec3<f32>(3.0, 9.0, 2.0) * smoothstep(0.55, 1.0, s));
            if (pc < res.d) { res = CHit(pc, 20); }
        }
    }
    // Choroidal neovascularisation (wet AMD) breaching Bruch's membrane at severe stages.
    if (st == 7 && s > 0.72 && q.y > -12.0 && q.y < 30.0) {
        let nv = c_cap(q, vec3<f32>(-28.0, -9.0, 0.0), vec3<f32>(-24.0, 14.0, 0.0), 1.6 * smoothstep(0.72, 0.9, s));
        if (nv < res.d) { res = CHit(nv, 23); }
    }
    // Block bounds + front cut (the front row is sectioned lengthwise to show the inside).
    if (u(9u)>0.5) {return res;}
    let bound = max(max(abs(q.x) - 63.0, q.z - 0.6), -q.z - 15.0);
    if (bound > res.d) { res = CHit(bound, res.id + 64); }
    return res;
}

fn c_local(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(p.y, 85.0 - p.x, p.z);
}

// Illustration palette (like textbook cell diagrams): each cell class has its own hue.
fn c_color(id: i32) -> vec3<f32> {
    switch (id) {
        case 1: { return vec3<f32>(0.62, 0.30, 0.26); }
        case 2: { return vec3<f32>(0.86, 0.46, 0.44); }
        case 3: { return vec3<f32>(0.80, 0.08, 0.07); }
        case 4: { return vec3<f32>(0.92, 0.82, 0.62); }
        case 5: { return vec3<f32>(0.34, 0.20, 0.12); }
        case 6: { return vec3<f32>(0.45, 0.42, 0.80); }
        case 7: { return vec3<f32>(0.95, 0.72, 0.22); }
        case 8: { return vec3<f32>(0.58, 0.55, 0.88); }
        case 9: { return vec3<f32>(0.98, 0.82, 0.40); }
        case 10: { return vec3<f32>(0.32, 0.26, 0.62); }
        case 11: { return vec3<f32>(0.66, 0.62, 0.86); }
        case 12: { return vec3<f32>(0.35, 0.70, 0.42); }
        case 13: { return vec3<f32>(0.20, 0.68, 0.70); }
        case 14: { return vec3<f32>(0.85, 0.55, 0.75); }
        case 15: { return vec3<f32>(0.80, 0.38, 0.62); }
        case 16: { return vec3<f32>(0.92, 0.84, 0.62); }
        case 17: { return vec3<f32>(0.88, 0.42, 0.40); }
        case 18: { return vec3<f32>(0.80, 0.86, 0.90); }
        case 19: { return vec3<f32>(0.95, 0.88, 0.45); }
        case 20: { return vec3<f32>(0.18, 0.11, 0.07); }
        case 21: { return vec3<f32>(0.55, 0.52, 0.50); }
        case 23: { return vec3<f32>(0.85, 0.15, 0.12); }
        default: { return vec3<f32>(0.7); }
    }
}

// Mitochondria packed in the inner-segment ellipsoid (seen on the cut face): elongated
// organelles with cristae. Returns (inside, cristae stripe).
fn c_mito(lx: f32, ly: f32) -> vec2<f32> {
    let cell = vec2<f32>(0.75, 2.1);
    let id = floor(vec2<f32>(lx, ly + 0.5 * floor(lx / cell.x)) / cell);
    let f = vec2<f32>(lx, ly + 0.5 * floor(lx / cell.x)) - (id + 0.5) * cell;
    let e = length(f / vec2<f32>(0.30, 0.90));
    let inside = 1.0 - smoothstep(0.85, 1.0, e);
    let cr = 0.5 + 0.5 * sin(f.y * 22.0);
    return vec2<f32>(inside, cr);
}

// Detail painted on the sectioned (cap) face: organelles inside the cut cells.
fn c_cap_detail(id: i32, q: vec3<f32>, base: vec3<f32>) -> vec3<f32> {
    var col = base;
    let st = c_stress();
    let s = c_sev();
    let gap = c_gap();
    let pd = q.y - gap - c_drusen_lift(q.x);
    let ai = round(q.x / 5.0);
    let lx = q.x - ai * 5.0;
    if (id == 6 || id == 7) {
        // Outer segments: stacks of ~1000 membrane discs carrying rhodopsin / opsins (drawn coarsely).
        let disc = 0.5 + 0.5 * sin(pd * 9.0);
        col *= 0.78 + 0.30 * disc;
        if (st == 3 || st == 6) {
            // Lipid peroxidation of DHA-rich disc membranes -> disorganised, vesiculated discs.
            col = mix(col, vec3<f32>(0.62, 0.58, 0.40), smoothstep(0.3, 1.0, s) * step(0.6, c_h21(floor(vec2<f32>(q.x * 3.0, pd * 2.0)))) * 0.6);
        }
    }
    if (id == 8 || id == 9) {
        // Ellipsoid zone: packed mitochondria (the retina's oxidative engine).
        if (pd > 41.5 && pd < 55.5) {
            let m = c_mito(lx * select(1.0, 0.75, id == 9), pd);
            var mc = vec3<f32>(0.92, 0.45, 0.32) * (0.80 + 0.25 * m.y);
            if (st == 1 || st == 5) {
                // Energy failure: swollen, pale mitochondria with disrupted cristae.
                mc = mix(mc, vec3<f32>(0.88, 0.84, 0.78), smoothstep(0.2, 0.9, s));
            }
            col = mix(col, mc, m.x * 0.9);
        }
    }
    if (id == 10) {
        // Nuclei: heterochromatin clumps (rod nuclei have an inverted chromatin pattern).
        col *= 0.75 + 0.35 * c_noise(q.xy * 3.0);
    }
    if (id == 5) {
        let ry = q.y - c_drusen_lift(q.x);
        // RPE: basal nucleus, apical melanin granules, lipofuscin (A2E) with age / light damage.
        let la = q.x - round(q.x / 13.0) * 13.0;
        let nuc = length(vec2<f32>(la, ry - 1.5) / vec2<f32>(3.0, 2.2));
        col = mix(col, vec3<f32>(0.36, 0.30, 0.55), (1.0 - smoothstep(0.9, 1.0, nuc)) * 0.9);
        let mel = step(0.55, c_h21(floor(vec2<f32>(q.x * 1.6, ry * 1.6)))) * smoothstep(5.0, 8.0, ry);
        col = mix(col, vec3<f32>(0.06, 0.04, 0.03), mel * 0.9);
        let lip_amt = select(0.08, 0.08 + 0.7 * s, st == 3 || st == 7);
        let lip = step(1.0 - lip_amt * 0.5, c_h21(floor(vec2<f32>(q.x * 1.3 + 7.0, ry * 1.3)))) * (1.0 - smoothstep(4.0, 7.0, ry));
        col = mix(col, vec3<f32>(0.95, 0.78, 0.20), lip * 0.85);
    }
    if (id == 15 || id == 13 || id == 12 || id == 14) {
        // Neuronal soma with nucleus + Nissl substance.
        col *= 0.85 + 0.25 * c_noise(q.xy * 2.0);
        if (id==15 || id==13) {
            var centre=vec2f(20.*round(q.x/20.),205.);
            var radii=vec2f(3.4,2.95);
            if (id==13) {
                let i=round((q.x-7.5)/15.);
                centre=vec2f(7.5+15.*i,140.+8.*c_h21(vec2f(i,21.)));
                radii=vec2f(1.48,2.62);
            }
            let local=(q.xy-centre-vec2f(0.,gap))/radii;
            let chromatin=vec3f(0.39,0.26,0.57)*(0.76+0.38*c_noise(3.1*q.xy));
            col=mix(col,chromatin,1.-smoothstep(0.88,1.,length(local)));
            col*=0.56+0.44*smoothstep(0.17,0.3,length(local-vec2f(0.22,-0.15)));
        }
    }
    return col;
}

fn c_aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Layer bands behind the cells (illustration): soft pastel tints like a textbook plate.
fn c_band(d: f32, gap: f32) -> vec3<f32> {
    let di = d - gap;
    var c = vec3<f32>(0.985, 0.978, 0.965);
    if (d < -4.0 && d > -62.0) { c = vec3<f32>(0.96, 0.86, 0.84); }
    if (d >= -4.0 && d < 12.0) { c = vec3<f32>(0.93, 0.88, 0.82); }
    if (gap > 0.5 && d >= 12.0 && d < 12.0 + gap) { c = vec3<f32>(0.90, 0.95, 0.98); }
    if (di >= 12.0 && di < 62.0) { c = vec3<f32>(0.95, 0.94, 0.99); }
    if (di >= 62.0 && di < 108.0) { c = vec3<f32>(0.94, 0.93, 0.98); }
    if (di >= 108.0 && di < 126.0) { c = vec3<f32>(0.98, 0.95, 0.90); }
    if (di >= 126.0 && di < 166.0) { c = vec3<f32>(0.93, 0.97, 0.96); }
    if (di >= 166.0 && di < 202.0) { c = vec3<f32>(0.99, 0.96, 0.89); }
    if (di >= 202.0 && di < 218.0) { c = vec3<f32>(0.98, 0.93, 0.96); }
    if (di >= 218.0 && di < 236.0) { c = vec3<f32>(0.99, 0.97, 0.88); }
    return c;
}

// 2D cell illustration (default 2D style of the cellular view): every cell drawn as in a
// textbook plate — soft volumetric shading inside each outline, ink contours, and organelles
// (nuclei + nucleoli, outer-segment discs, inner-segment mitochondria with cristae, RPE melanin and
// microvilli, red cells with pale centres, synaptic ribbons, Nissl substance).
fn c_illus(q: vec3f, h: CHit, front_d: f32, pxum: f32) -> vec3<f32> {
    let gap = c_gap();
    var col = c_band(q.y, gap);
    // Fine fibrous texture in the plexiform layers and the nerve fibre layer.
    let di = q.y - gap;
    if ((di > 108.0 && di < 126.0) || (di > 166.0 && di < 202.0)) {
        col *= 0.97 + 0.03 * sin(q.x * 3.1 + sin(q.y * 0.7) * 2.0);
    }
    if (h.d < 0.0 && h.id >= 0) {
        let id = h.id % 64;
        tissue = id;
        let base = c_color(id);
        let inside = clamp(-h.d / 2.2, 0.0, 1.0);
        // Volumetric shading: brighter core, darker rim, light from the upper left.
        var c = mix(base * 0.72, base * 1.12, smoothstep(0.0, 1.0, inside));
        let pd = q.y - gap - c_drusen_lift(q.x);
        let ai = round(q.x / 5.0);
        let lx = q.x - ai * 5.0;
        if (id == 6 || id == 7) {
            // Stacked membrane discs.
            let disc = smoothstep(0.55, 0.95, abs(sin(pd * 6.2)));
            c = mix(c, c * 0.62, disc * 0.55);
        }
        if (id == 8 || id == 9) {
            if (pd > 41.0 && pd < 55.5) {
                let m = c_mito(lx * select(1.0, 0.75, id == 9), pd);
                let mc = mix(vec3<f32>(0.96, 0.52, 0.36), vec3<f32>(0.78, 0.30, 0.22), m.y * 0.6);
                var mcol = mc;
                if (c_stress() == 1 || c_stress() == 5) { mcol = mix(mc, vec3<f32>(0.90, 0.88, 0.84), smoothstep(0.2, 0.9, c_sev())); }
                c = mix(c, mcol, m.x * 0.92);
            }
        }
        if (id == 10) {
            c = mix(c, c * 0.55, step(0.62, c_noise(q.xy * 2.4)) * 0.6);
        }
        if (id == 12 || id == 13 || id == 14 || id == 15) {
            // Nucleus (purple) with a nucleolus; Nissl speckles in ganglion cells.
            let nuc = smoothstep(1.2, 2.0, -h.d);
            c = mix(c, vec3<f32>(0.36, 0.26, 0.62) * (0.85 + 0.25 * c_noise(q.xy * 2.6)), nuc * 0.9);
            let nl = smoothstep(3.2, 3.8, -h.d);
            c = mix(c, vec3<f32>(0.20, 0.12, 0.38), nl * 0.8);
            if (id == 15) { c = mix(c, c * 0.7, step(0.8, c_h21(floor(q.xy * 1.8))) * (1.0 - nuc) * 0.6); }
        }
        if (id == 5) {
            let ry = q.y - c_drusen_lift(q.x);
            let la = q.x - round(q.x / 13.0) * 13.0;
            let nucr = length(vec2<f32>(la, ry - 1.5) / vec2<f32>(3.0, 2.2));
            c = mix(c, vec3<f32>(0.46, 0.38, 0.66), (1.0 - smoothstep(0.85, 1.0, nucr)) * 0.9);
            let mel = step(0.52, c_h21(floor(vec2<f32>(q.x * 1.7, ry * 1.7)))) * smoothstep(5.0, 8.5, ry);
            c = mix(c, vec3<f32>(0.08, 0.05, 0.03), mel * 0.9);
            let st = c_stress();
            let lip_amt = select(0.08, 0.08 + 0.7 * c_sev(), st == 3 || st == 7);
            let lip = step(1.0 - lip_amt * 0.5, c_h21(floor(vec2<f32>(q.x * 1.3 + 7.0, ry * 1.3)))) * (1.0 - smoothstep(4.0, 7.0, ry));
            c = mix(c, vec3<f32>(0.96, 0.80, 0.24), lip * 0.85);
        }
        if (id == 3) {
            // Red cell: pale biconcave centre.
            c = mix(vec3<f32>(0.77, 0.07, 0.09), vec3<f32>(1., 0.53, 0.39), smoothstep(0.18, 1.05, -h.d));
        }
        if (id == 2 || id == 17) {
            c = mix(c, vec3<f32>(0.58, 0.40, 0.70), step(0.82, c_h21(floor(q.xy * 0.4))) * 0.6);
        }
        if (id == 11) {
            // Synaptic ribbon (dark bar) inside the terminal.
            let rb = abs(lx) < 0.25 && abs(pd - 113.5) < 0.9;
            c = select(c, vec3<f32>(0.20, 0.16, 0.30), rb);
        }
        if (c_stress() == 2 && (id == 13 || id == 15 || id == 16 || id == 14 || id == 12)) {
            c = mix(c, vec3<f32>(0.94, 0.94, 0.92), 0.7 * c_sev());
        }
        let sel = i32(u(14u));
        if (sel == id) { c = mix(c, vec3<f32>(0.18, 0.72, 0.68), 0.35); }
        let hov = i32(u(15u));
        if (hov == id && hov != sel) { c = mix(c, vec3<f32>(0.95, 0.62, 0.25), 0.28); }
        col = c;
    }
    // Ink contour (thin, anti-aliased); front plane only (behind-plane cells get a lighter one).
    let e = 1.0 - smoothstep(0.35, 1.0, abs(h.d) / max(pxum, 1e-4));
    let ink = mix(0.82,0.28,smoothstep(0.25,1.3,pxum));
    col = mix(col, vec3<f32>(0.16, 0.13, 0.20), e * ink);
    let e2 = 1.0 - smoothstep(0.35, 1.0, abs(front_d) / max(pxum, 1e-4));
    if (q.z<0.) {col = mix(col, vec3<f32>(0.16, 0.13, 0.20), e2 * ink);}
    return col;
}

// H&E histology (2D): haematoxylin (blue-purple) nuclei, eosin (pink) cytoplasm / neuropil,
// melanin brown-black, red cells bright orange-red; layers fill like a real section.
fn c_histo(q: vec3<f32>, h: CHit, pxum: f32) -> vec3<f32> {
    let gap = c_gap();
    let d = q.y;
    let di = d - gap;
    var col = vec3<f32>(0.97, 0.95, 0.96);
    let pink = vec3<f32>(0.93, 0.70, 0.80);
    let pale = vec3<f32>(0.96, 0.84, 0.89);
    // Layer neuropil / matrix bands.
    if (d < -4.0 && d > -62.0) { col = mix(pink, vec3<f32>(0.90, 0.62, 0.72), 0.5); }
    if (di > 108.0 && di < 126.0) { col = pale; }
    if (di > 166.0 && di < 202.0) { col = mix(pale, pink, 0.4 + 0.2 * c_noise(q.xy * 1.5)); }
    if (di > 218.0 && di < 234.0) { col = mix(pale, pink, 0.35); }
    if (di > 62.0 && di < 108.0) { col = mix(pale, pink, 0.25); }
    if (di > 126.0 && di < 166.0) { col = mix(pale, pink, 0.25); }
    if (gap > 0.5 && d > 12.0 && d < 12.0 + gap) { col = vec3<f32>(0.97, 0.93, 0.95); }
    var id = h.id % 64;
    if (h.d < 0.0 && h.id >= 0) {
        switch (id) {
            case 1, 4, 18: { col = pink * vec3<f32>(0.98, 0.92, 0.96); }
            case 2, 17, 23: { col = vec3<f32>(0.86, 0.50, 0.62); }
            case 3: { col = vec3<f32>(0.90, 0.24, 0.22); }
            case 5: { col = vec3<f32>(0.42, 0.22, 0.16); }
            case 6, 7: { col = vec3<f32>(0.82, 0.56, 0.74) * (0.85 + 0.15 * sin(q.y * 9.0)); }
            case 8, 9: { col = vec3<f32>(0.86, 0.46, 0.66); }
            case 10, 12, 13, 14, 15: { col = vec3<f32>(0.34, 0.24, 0.58) * (0.8 + 0.35 * c_noise(q.xy * 2.5)); }
            case 11, 16: { col = vec3<f32>(0.88, 0.62, 0.76); }
            case 19: { col = vec3<f32>(0.95, 0.72, 0.82); }
            case 20: { col = vec3<f32>(0.20, 0.12, 0.08); }
            case 21: { col = vec3<f32>(0.50, 0.36, 0.55); }
            default: {}
        }
        if (id == 15 || id == 13 || id == 12 || id == 14) {
            // Cytoplasm pink with a purple nucleus in the centre of the soma.
            col = mix(vec3<f32>(0.88, 0.60, 0.74), col, step(h.d, -1.4));
        }
        if (id == 5) {
            let mel = step(0.5, c_h21(floor(q.xy * 1.6))) * smoothstep(5.0, 8.0, q.y - c_drusen_lift(q.x));
            col = mix(col, vec3<f32>(0.10, 0.06, 0.04), mel);
        }
    }
    let ink = 1.0 - smoothstep(0.3, 1.2, abs(h.d) / max(pxum, 1e-4));
    col = mix(col, col * 0.78, ink * 0.6);
    return col;
}

// Fixed sites pulse independently so oxidant activity does not look like screen noise.
fn c_ros(q:vec3f,id:i32) -> vec3f {
    let st=c_stress();
    var rate=0.;
    if (st==4 && (id==15 || id==16)) {rate=0.25+0.65*c_sev();}
    if (st==8 && id==17) {rate=0.45*c_sev();}
    if (id>=5 && id<=9) {
        if (st==3) {rate=0.3+0.7*c_sev();}
        if (st==1) {rate=0.55*c_sev();}
        if (st==6) {rate=0.7*smoothstep(0.4,1.,c_sev());}
    }
    if (rate == 0.) { return vec3f(0.); }
    let site=c_h21(floor(q.xy*0.86));
    let pulse=0.65+0.35*sin(4.*u(1u)+site*90.);
    return vec3f(0.23,1.,0.12)*pulse*step(1.-0.2*rate,site);
}

fn c_render(uv: vec2<f32>, pxs: f32) -> vec3<f32> {
    tissue = -1;
    let aspect = max(u(0u), 0.2);
    let q2 = vec2<f32>((uv.x * 2.0 - 1.0) * aspect, 1.0 - uv.y * 2.0);
    let mode = i32(u(9u) + 0.5);
    let draft = u(13u) < -0.5;
    let o2 = u(12u) > 0.5;
    let flat = mode == 1;
    let histo = u(18u) > 0.5;
    let half = max(u(4u), 10.0);
    var ro: vec3f;
    var rd: vec3f;
    var t = 0.;
    var tmax = 0.;
    var max_steps = select(150, 70, draft);
    if (flat) {
        ro = vec3f((q2 - vec2f(u(16u), u(17u))) * half, 0.);
        let q = c_local(ro);
        if (abs(q.x) > 63. || q.y < -62. || q.y > 240. + c_gap()) { return CELL_STAGE; }
        // The extra planes catch offset interneurons, glia and blood. Neither
        // plane reaches the back photoreceptor row (z=-9, radius <=2.3).
        let deeper = select(q.y < 0. || q.y > 108. + c_gap(), q.y > 110. && q.y < 240. + c_gap(), histo);
        max_steps = select(1, 3, deeper);
    } else {
        let yaw = u(2u);
        let pitch = u(3u);
        let tgt = vec3f(u(5u), u(6u), u(7u));
        let dist = u(4u);
        let fovs = max(u(8u), 0.2);
        ro = tgt + dist * vec3f(sin(yaw) * cos(pitch), sin(pitch), cos(yaw) * cos(pitch));
        let fwd = normalize(tgt - ro);
        let right = normalize(cross(fwd, vec3f(0.0, 1.0, 0.0)));
        let up = cross(right, fwd);
        rd = normalize(fwd * fovs + right * q2.x + up * q2.y);
        // Keep the padded ray start: changing the first step shifts thin
        // fibre silhouettes. Detachment lifts the retina toward world -X.
        let bmin = vec3f(-158.0 - c_gap(), -64.0, -16.0);
        let bmax = vec3f(162.0, 64.0, 1.5);
        // Guard against division by zero for axis-aligned rays.
        let inv = select(vec3f(1.), vec3f(-1.), rd < vec3f(0.)) / max(abs(rd), vec3f(1e-6));
        let t0 = (bmin - ro) * inv;
        let t1 = (bmax - ro) * inv;
        let tmin = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
        tmax = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
        t = max(tmin, 0.0);
        if (tmax < t) { return CELL_STAGE; }
    }
    // Keep exactly one tissue lookup site. GPU compilers commonly inline the
    // entire map per call, even for mutually exclusive uniform branches.
    var front_d = 1.0e5;
    var hit = CHit(1.0e5, -1);
    var nacc = vec3<f32>(0.0);
    var phase = 0;
    var k = 0;
    var hp = vec3<f32>(0.0);
    let loss = c_loss();
    for (var i = cz(); i < 200; i = i + 1) {
        if (phase == 0 && i >= max_steps) { break; }
        var pos = ro + rd * t;
        if (flat) { pos.z = select(select(-6.5, -4.3, i == 1), 0., i == 0); }
        if (phase == 1) { pos = hp + 0.5773 * (2.0 * vec3<f32>(f32(((k + 3) >> 1u) & 1), f32((k >> 1u) & 1), f32(k & 1)) - 1.0) * 0.03; }
        let h = c_map(c_local(pos), loss);
        if (flat) {
            if (i == 0) { front_d = h.d; }
            if (i == 0 || histo || h.d < 0.) { hit = h; hp = pos; }
            if (h.d < 0.) { break; }
            continue;
        }
        if (phase == 0) {
            if (h.d < 0.004 * t * 0.01 + 0.006) {
                hit = h;
                hp = pos;
                // The cut planes have exact normals. No four extra map
                // evaluations (or finite-difference noise) on their faces.
                if (h.id >= 64) {
                    nacc = select(vec3f(0., sign(pos.y), 0.), vec3f(0., 0., sign(pos.z)),
                        max(pos.z - 0.6, -pos.z - 15.) >= abs(pos.y) - 63.);
                    break;
                }
                phase = 1;
                k = 0;
                continue;
            }
            t += max(h.d * 0.9, 0.01);
            if (t > tmax) { break; }
        } else {
            let e = 0.5773 * (2.0 * vec3<f32>(f32(((k + 3) >> 1u) & 1), f32((k >> 1u) & 1), f32(k & 1)) - 1.0);
            nacc += e * h.d;
            k = k + 1;
            if (k == 4) { break; }
        }
    }
    if (flat) {
        let q = c_local(hp);
        var col: vec3f;
        if (histo) {
            col = c_histo(q, hit, pxs * half);
            if (hit.d < 0. && hit.id >= 0) {
                tissue = hit.id % 64;
                if (tissue == i32(u(15u))) { col = mix(col, vec3<f32>(1.0, 0.77, 0.32), 0.45); }
                if (tissue == i32(u(14u))) { col = mix(col, vec3<f32>(0.18, 0.72, 0.68), 0.4); }
            }
        } else {
            col = c_illus(q, hit, front_d, pxs * half);
        }
        if (o2 && q.y > -62. && q.y < 236. + c_gap()) { col = mix(col, c_po2_color(c_po2(q)), 0.45); }
        return col+c_ros(q,tissue);
    }
    if (hit.id < 0) { return CELL_STAGE; }
    // Normal in world space (the local frame is a rotation of world space).
    let n = normalize(nacc);
    let cap = hit.id >= 64;
    let id = hit.id % 64;
    tissue = id;
    let q = c_local(hp);
    var alb = c_color(id);
    if (cap || (id>=5 && id<=10)) { alb = c_cap_detail(id, q, alb * 0.95); }
    // The illustration palette is sRGB. Light the tissue in linear space.
    alb = pow(max(alb,vec3f(0.)),vec3f(2.2));
    if (id==1 || id==4 || id==16) {
        let fibres=c_noise(vec2f(q.x*0.32,q.y*2.+sin(q.x*0.4)));
        alb *= 0.72+0.45*fibres;
    }
    // Retinal artery occlusion: ischaemic inner retina turns opaque white (intracellular oedema).
    if (c_stress() == 2 && (id == 13 || id == 15 || id == 16 || id == 14 || id == 12)) {
        alb = mix(alb, vec3<f32>(0.92, 0.92, 0.90), 0.75 * c_sev());
    }
    let v = -rd;
    let l1 = normalize(vec3<f32>(-0.6, 0.5, 0.65));
    let l2 = normalize(vec3<f32>(0.7, 0.2, 0.4));
    let ndl = dot(n, l1);
    let wrap = clamp((ndl + 0.5) / 1.5, 0.0, 1.0);
    var col = alb * (vec3<f32>(0.16, 0.18, 0.22) + vec3<f32>(1.15, 1.08, 1.0) * mix(max(ndl, 0.0), wrap * wrap, 0.5) + vec3<f32>(0.30, 0.36, 0.46) * max(dot(n, l2), 0.0));
    let hh = normalize(l1 + v);
    let wet=id==2 || id==3 || id==17 || id==23;
    let shine=select(0.075,0.28,wet)*select(1.,0.25,cap);
    col += vec3f(1.,0.95,0.9)*pow(max(dot(n,hh),0.),select(24.,68.,wet))*shine;
    let rim=pow(1.-clamp(dot(n,v),0.,1.),3.);
    col += select(vec3f(0.09,0.12,0.17),vec3f(0.36,0.065,0.025),wet)*rim;
    // Apply the same sRGB legend after tone mapping as in the section view.
    col *= mix(0.72, 1.0, smoothstep(-14.0, 0.5, hp.z));
    col = pow(c_aces(col * 1.05), vec3f(1./2.2));
    if (o2) { col=mix(col,c_po2_color(c_po2(q)),0.45); }
    let sel = i32(u(14u));
    if (sel == id) { col = mix(col, vec3<f32>(0.18, 0.72, 0.68), 0.30); }
    let hov = i32(u(15u));
    if (hov == id && hov != sel) { col = mix(col, vec3<f32>(0.95, 0.62, 0.25), 0.25); }
    return col+c_ros(q,id);
}

fn cell_pixel(uv:vec2f,px:vec2f)->vec3f {
    var acc = vec3<f32>(0.0);
    // One sample in motion / Performance, two in Balanced, four for Cinematic sections.
    var ns = select(2, 1, u(13u) < 0.5);
    if (u(9u) > 0.5 && u(13u) >= 1.5) { ns = 4; }
    for (var i = cz(); i < ns; i = i + 1) {
        var off = select(vec2<f32>(0.0), select(vec2<f32>(-0.25, 0.25), vec2<f32>(0.25, -0.25), i == 0), ns > 1);
        if (ns == 4) {
            off = select(select(select(vec2<f32>(-0.125, -0.375), vec2<f32>(0.375, -0.125), i == 2), vec2<f32>(-0.375, 0.125), i == 1), vec2<f32>(0.125, 0.375), i == 0);
        }
        acc += c_render(uv + off * px, px.y * 2.0);
    }
    return acc / f32(ns);
}
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    return rune_from_srgb(vec4f(cell_pixel(in.uv,fwidth(in.uv)),1.));
}
