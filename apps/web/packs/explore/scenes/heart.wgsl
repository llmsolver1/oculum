// Heart ladder scenes (appended to common.wgsl).
// 0 four-chamber section (also framed on the left ventricle) | 1 wall of the left ventricle
// 2 heart muscle tissue | 3 one heart muscle cell | 4 myofibril | 5 sarcomere | 6 actin | 7 myosin
// 8..14 blood flow (8 overview, 9 right fills, 10 right ejects, 11 lungs, 12 left fills,
// 13 left ejects, 14 whole beat)
// Material ids: 1 epicardium, 2 cut myocardium, 3 endocardium, 4 valve leaflet, 5 chord,
// 6 papillary muscle, 7 vessel wall, 8 fat, 10 cell membrane, 11 myofibril, 12 mitochondrion,
// 13 nucleus, 14 capillary wall, 15 red blood cell, 16 Z-disc, 17 thin filament, 18 thick filament,
// 19 sarcoplasmic reticulum, 20 actin, 21 tropomyosin, 22 troponin, 23 myosin head, 24 myosin tail,
// 25 oxygen-poor and 26 oxygen-rich blood, 28 alveolar wall, 29 capillary wall, 30 oxygen,
// 31 tricuspid, 32 mitral, 33 pulmonary and 34 aortic valve, 35 carbon dioxide
//
// Volumes, valve openings, wall shape and the place of the blood come from oculum-physiology
// through slots 39 to 54. This file only turns them into shapes.

// Shortening of heart muscle, 0 at rest to 1 at the end of ejection.
fn beat() -> f32 { return U(44u); }

// ---------------------------------------------------------------- the four chambers
// Seen from the front, so the patient's right is at -x. One unit is 84.6 mm: the reference shapes
// below then hold 130, 150, 72 and 65 ml. The apex and the roof of the atria stay in place, the
// valve plane moves between them.
const HEART_MM: f32 = 84.6;
const LV_AT = vec3f(0.30, -0.32, -0.02);
const LV_R = vec3f(0.29, 0.60, 0.29);
const RV_AT = vec3f(-0.30, -0.18, 0.0);
const RV_R = vec3f(0.30, 0.55, 0.38);
const LA_AT = vec3f(0.50, 0.62, -0.12);
const LA_R = vec3f(0.36, 0.25, 0.32);
const RA_AT = vec3f(-0.50, 0.52, -0.04);
const RA_R = vec3f(0.32, 0.28, 0.29);
// Valve centres at the start of a beat.
const MITRAL = vec3f(0.36, 0.24, -0.05);
const TRICUSPID = vec3f(-0.42, 0.22, -0.04);
const AORTIC = vec3f(0.07, 0.25, 0.0);
const PULMONARY = vec3f(0.17, 0.57, 0.26);
// The outflow of the right ventricle and the pulmonary trunk cross in front of the aortic root, from
// the patient's right to the left, and divide below the arch.
const OUTFLOW = vec3f(-0.16, 0.05, 0.02);
const OUTFLOW_BEND = vec3f(-0.03, 0.37, 0.17);
const TRUNK = vec3f(0.31, 0.86, 0.22);
const TRUNK_END = vec3f(0.46, 1.07, 0.02);

// The apex points to the patient's left. Below the valve plane the shapes are sheared sideways,
// which changes no volume. "upright" takes a point of the picture into the upright shapes.
const LEAN: f32 = 0.30;
fn upright(p: vec3f) -> vec3f { return vec3f(p.x + LEAN * min(p.y - 0.25, 0.0), p.yz); }
fn leaning(p: vec3f) -> vec3f { return vec3f(p.x - LEAN * min(p.y - 0.25, 0.0), p.yz); }

// Descent of the valve plane towards the apex, left (x) and right (y).
fn descent() -> vec2f { return vec2f(2.0 * LV_R.y * (1.0 - U(46u)), 2.0 * RV_R.y * (1.0 - U(49u))); }
fn mitral_at() -> vec3f { return MITRAL - vec3f(0.0, descent().x, 0.0); }
fn tricuspid_at() -> vec3f { return TRICUSPID - vec3f(0.0, descent().y, 0.0); }
fn aortic_at() -> vec3f { return AORTIC - vec3f(0.0, 0.6 * descent().x, 0.0); }
fn pulmonary_at() -> vec3f { return PULMONARY - vec3f(0.0, 0.3 * descent().y, 0.0); }

// Distance to the cavity of the left ventricle, of the right ventricle, of both atria, and to the
// outside of the muscle.
fn chambers(p: vec3f) -> vec4f {
    // Ventricles hang from a fixed apex, atria from a fixed roof.
    let lv_r = LV_R * vec3f(U(45u), U(46u), U(45u));
    let lv_p = p - vec3f(LV_AT.x, LV_AT.y - LV_R.y + lv_r.y, LV_AT.z);
    let rv_r = RV_R * vec3f(U(48u), U(49u), U(48u));
    let rv_p = p - vec3f(RV_AT.x + 0.5 * (RV_R.x - rv_r.x), RV_AT.y - RV_R.y + rv_r.y, RV_AT.z);
    let la_r = LA_R * vec3f(U(51u), U(52u), U(51u));
    let la_p = p - vec3f(LA_AT.x, LA_AT.y + LA_R.y - la_r.y, LA_AT.z);
    let ra_r = RA_R * vec3f(U(53u), U(54u), U(53u));
    let ra_p = p - vec3f(RA_AT.x, RA_AT.y + RA_R.y - ra_r.y, RA_AT.z);
    let lv_wall = U(47u) / HEART_MM;
    let rv_wall = U(50u) / HEART_MM;
    // The septum is wall of the left ventricle; the right one wraps around it as a crescent.
    let lv_outer = sd_ell(lv_p, lv_r + lv_wall);
    // Trabeculae roughen the inner surface.
    let rough = 0.014 * (noise3(p * vec3f(6.0, 16.0, 6.0)) - 0.5);
    let lv = sd_ell(lv_p, lv_r) + rough;
    let rv = max(sd_ell(rv_p, rv_r) + 1.4 * rough, -lv_outer);
    let atria = min(sd_ell(la_p, la_r), sd_ell(ra_p, ra_r));
    var outer = smin(lv_outer, sd_ell(rv_p, rv_r + rv_wall), 0.16);
    outer = smin(outer, sd_ell(la_p, la_r + 0.030), 0.06);
    outer = smin(outer, sd_ell(ra_p, ra_r + 0.030), 0.06);
    return vec4f(lv, rv, atria, outer);
}

// A vessel along a segment: distance to its axis minus `r`.
fn tube(p: vec3f, a: vec3f, b: vec3f, r: f32) -> f32 { return sd_cap(p, a, b, r); }

// How much longer the vessels run on a wide (x) or tall (y) screen, so that no end comes into view
// and no blood cell appears out of nothing.
fn reach() -> vec2f {
    let aspect = clamp(U(0u), 0.4, 3.0);
    return max(vec2f(1.0), vec2f(1.11 * aspect - 0.31, 1.05 / aspect - 0.24));
}
fn extend(a: vec3f, b: vec3f, k: f32) -> vec3f { return a + (b - a) * k; }

// Great vessels behind the cut, as their lumen. They run on past the edge of the picture.
fn vessels(p: vec3f) -> f32 {
    let far = reach();
    let av = aortic_at();
    // Ascending aorta, arch and descending aorta behind the heart.
    var d = tube(p, av, vec3f(-0.05, 0.80, -0.01), 0.110);
    d = smin(d, tube(p, vec3f(-0.05, 0.80, -0.01), vec3f(-0.01, 1.14, -0.03), 0.108), 0.05);
    d = smin(d, tube(p, vec3f(-0.01, 1.14, -0.03), vec3f(0.17, 1.36, -0.10), 0.104), 0.05);
    d = smin(d, tube(p, vec3f(0.17, 1.36, -0.10), vec3f(0.44, 1.32, -0.32), 0.100), 0.05);
    d = smin(d, tube(p, vec3f(0.44, 1.32, -0.32), vec3f(0.56, 1.00, -0.60), 0.096), 0.05);
    d = smin(d, tube(p, vec3f(0.56, 1.00, -0.60), vec3f(0.56, -0.20, -0.82), 0.092), 0.05);
    // Three branches of the arch.
    d = smin(d, tube(p, vec3f(0.04, 1.30, -0.05), extend(vec3f(0.04, 1.30, -0.05), vec3f(-0.17, 2.60, -0.12), far.y), 0.050), 0.04);
    d = smin(d, tube(p, vec3f(0.17, 1.40, -0.10), extend(vec3f(0.17, 1.40, -0.10), vec3f(0.15, 2.60, -0.18), far.y), 0.034), 0.04);
    d = smin(d, tube(p, vec3f(0.31, 1.38, -0.20), extend(vec3f(0.31, 1.38, -0.20), vec3f(0.48, 2.60, -0.30), far.y), 0.040), 0.04);
    // Pulmonary arteries: the left one arches away, the right one passes behind the aorta.
    d = min(d, smin(tube(p, TRUNK_END, vec3f(0.98, 1.14, -0.26), 0.082),
        tube(p, vec3f(0.98, 1.14, -0.26), extend(vec3f(0.98, 1.14, -0.26), vec3f(2.60, 1.24, -0.50), far.x), 0.074), 0.05));
    d = min(d, smin(tube(p, TRUNK_END, vec3f(-0.02, 1.03, -0.36), 0.080),
        tube(p, vec3f(-0.02, 1.03, -0.36), extend(vec3f(-0.02, 1.03, -0.36), vec3f(-2.60, 1.06, -0.52), far.x), 0.074), 0.05));
    // Venae cavae.
    d = min(d, tube(p, vec3f(-0.50, 0.70, -0.04), extend(vec3f(-0.50, 0.70, -0.04), vec3f(-0.50, 2.60, -0.06), far.y), 0.098));
    d = min(d, smin(tube(p, vec3f(-0.62, 0.42, -0.04), vec3f(-0.86, 0.04, -0.02), 0.100),
        tube(p, vec3f(-0.86, 0.04, -0.02), extend(vec3f(-0.86, 0.04, -0.02), vec3f(-0.90, -2.60, -0.02), far.y), 0.100), 0.05));
    // The two left pulmonary veins; the right pair enters behind and is not shown.
    d = min(d, tube(p, vec3f(0.62, 0.68, -0.03), extend(vec3f(0.62, 0.68, -0.03), vec3f(2.60, 0.98, -0.02), far.x), 0.066));
    return min(d, tube(p, vec3f(0.62, 0.54, -0.03), extend(vec3f(0.62, 0.54, -0.03), vec3f(2.60, 0.30, -0.02), far.x), 0.064));
}

// Outflow of the right ventricle and pulmonary trunk: lumen, and depth of the axis beside it.
fn trunk(p: vec3f) -> vec2f {
    var best = vec2f(1e9, 0.0);
    var a = OUTFLOW;
    for (var i = cz(); i < 4; i++) {
        var b = OUTFLOW_BEND;
        var r = vec2f(0.115, 0.108);
        if (i == 1) { b = pulmonary_at(); r = vec2f(0.108, 0.104); }
        if (i == 2) { b = TRUNK; r = vec2f(0.108, 0.104); }
        if (i == 3) { b = TRUNK_END; r = vec2f(0.104, 0.092); }
        let ba = b - a;
        let h = clamp(dot(p - a, ba) / dot(ba, ba), 0.0, 1.0);
        let axis = a + ba * h;
        let d = length(p - axis) - mix(r.x, r.y, h);
        if (d < best.x) { best = vec2f(d, axis.z); }
        a = b;
    }
    return best;
}

// ---------------------------------------------------------------- valves, cut lengthwise
// The mitral valve has two leaflets, the other three valves have three. A lengthwise cut meets two
// of them, and those two are drawn.
fn flap(p: vec3f, hinge: vec3f, dir: vec2f, length_: f32, thick: f32, depth: f32) -> f32 {
    let q = p - hinge - vec3f(dir * length_ * 0.47, 0.0);
    return sd_ell(vec3f(dot(q.xy, dir), dot(q.xy, vec2f(-dir.y, dir.x)), q.z), vec3f(0.53 * length_, thick, depth));
}
const AV_HALF: f32 = 0.15;
const AV_LEAFLET: f32 = 0.29;
// Direction of an inlet leaflet: closed it slopes to the middle, open it hangs into the ventricle.
fn av_dir(side: f32, open: f32) -> vec2f {
    return normalize(mix(vec2f(-side * 0.53, -0.85), vec2f(side * 0.16, -0.987), open));
}
fn av_tip(centre: vec3f, side: f32, open: f32) -> vec3f {
    return centre + vec3f(side * AV_HALF, 0.0, 0.0) + vec3f(av_dir(side, open) * (AV_LEAFLET - 0.012), 0.0);
}
fn inlet_valve(p: vec3f, centre: vec3f, open: f32) -> f32 {
    var d = 1e9;
    for (var i = cz(); i < 2; i++) {
        let side = f32(2 * i - 1);
        let hinge = centre + vec3f(side * AV_HALF, 0.0, 0.0);
        d = min(d, flap(p, hinge, av_dir(side, open), AV_LEAFLET, 0.015, 0.085));
        d = min(d, sd_sphere(p - hinge, 0.024));
    }
    return d;
}
// Outlet valve across a vessel that runs along `axis` in the plane of the picture.
fn outlet_valve(p: vec3f, centre: vec3f, axis: vec2f, r: f32, open: f32) -> f32 {
    let across = vec2f(axis.y, -axis.x);
    var d = 1e9;
    for (var i = cz(); i < 2; i++) {
        let side = f32(2 * i - 1);
        let hinge = centre + vec3f(across * side * r, 0.0);
        // Closed cusps sag back a little and meet in the middle; open ones lie along the wall.
        let dir = normalize(mix(-side * across - 0.12 * axis, axis - 0.10 * side * across, open));
        d = min(d, flap(p, hinge, dir, 1.03 * r, 0.013, 0.075));
        d = min(d, sd_sphere(p - hinge, 0.021));
    }
    return d;
}

// ---------------------------------------------------------------- the opened heart
// `front`: the trunk that crosses in front of the cut is drawn. `named`: valves carry their own
// material each; otherwise they share the leaflet material.
fn heart_model(world: vec3f, front: bool, named: bool) -> vec2f {
    let cut = world.z - 0.02;
    let p = upright(world);
    var ch = chambers(p);
    let mv = mitral_at();
    let tv = tricuspid_at();
    let av = aortic_at();
    // The inlets, with a ring of tissue around each.
    let inlets = min(sd_cap(p, mv + vec3f(0.05, 0.20, -0.03), mv - vec3f(0.0, 0.10, 0.0), 0.142),
        sd_cap(p, tv + vec3f(-0.02, 0.18, 0.0), tv - vec3f(0.0, 0.10, 0.0), 0.142));
    ch.w = smin(ch.w, inlets - 0.042, 0.05);
    let pv = pulmonary_at();
    // Every lumen, joined through the valve rings.
    var lumen = min(min(ch.x, ch.y), ch.z);
    lumen = smin(lumen, inlets, 0.05);
    lumen = smin(lumen, sd_cap(p, vec3f(0.17, -0.02 - 0.5 * descent().x, -0.02), av, 0.108), 0.05);
    let great = vessels(world);
    let outflow = trunk(p);
    lumen = min(min(lumen, great), outflow.x);
    // Muscle and vessel walls around it.
    // The shear stretches distances by up to a sixth.
    let muscle = 0.86 * smax(ch.w, -lumen, 0.015);
    let vessel = smax(great - 0.026, -lumen, 0.008);
    var s = vec2f(muscle, select(1.0, 3.0, -lumen > ch.w));
    s = U2(s, vec2f(vessel, 7.0));
    if (cut > s.x) { s = vec2f(cut, select(2.0, 7.0, vessel < muscle)); }

    var inner = vec2f(1e9, 0.0);
    let inlet = U(41u);
    let outlet = U(42u);
    inner = U2(inner, vec2f(inlet_valve(p, mv, inlet), select(4.0, 32.0, named)));
    inner = U2(inner, vec2f(inlet_valve(p, tv, inlet), select(4.0, 31.0, named)));
    inner = U2(inner, vec2f(outlet_valve(p, av, normalize(vec2f(-0.12, 0.99)), 0.108, outlet), select(4.0, 34.0, named)));

    // Papillary muscles grow from the wall and shorten with it, so the chords keep their length.
    let drop = descent();
    let left = vec3f(0.42, -0.34 - drop.x, -0.06);
    let mid = vec3f(0.27, -0.32 - drop.x, -0.08);
    let right = vec3f(-0.38, -0.30 - drop.y, -0.06);
    inner = U2(inner, vec2f(sd_cone_cap(p, vec3f(0.44, -0.92, -0.08), left, 0.070, 0.030), 6.0));
    inner = U2(inner, vec2f(sd_cone_cap(p, vec3f(0.16, -0.90, -0.10), mid, 0.064, 0.028), 6.0));
    inner = U2(inner, vec2f(sd_cone_cap(p, vec3f(-0.36, -0.76, -0.08), right, 0.056, 0.026), 6.0));
    // Each chord runs from a muscle tip into the free edge of a leaflet.
    if (min(length(p - mid), length(p - right)) < 0.62) {
        for (var i = cz(); i < 4; i++) {
            let side = f32(2 * (i & 1) - 1);
            let z = vec3f(0.0, 0.0, select(-0.030, 0.030, i > 1));
            let lt = av_tip(mv, side, inlet) + z;
            inner = U2(inner, vec2f(sd_cap(p, select(mid, left, side > 0.0), lt, 0.0060), 5.0));
            inner = U2(inner, vec2f(sd_cap(p, right, av_tip(tv, side, inlet) + z, 0.0060), 5.0));
        }
    }
    inner.x = max(0.86 * inner.x, cut);
    s = U2(s, inner);
    if (!front) { return s; }

    // The trunk lies in front of the cut, so it is opened by a cut of its own along its axis.
    let open = p.z - outflow.y;
    var f = vec2f(max(smax(outflow.x - 0.026, -outflow.x, 0.008), open), 7.0);
    // Its lower end belongs to the wall of the right ventricle.
    f.x = max(f.x, -ch.y);
    let along = normalize((TRUNK - OUTFLOW_BEND).xy);
    f = U2(f, vec2f(max(outlet_valve(p, pv, along, 0.102, outlet), open), select(4.0, 33.0, named)));
    return U2(s, vec2f(0.86 * f.x, f.y));
}

fn scene_section(world: vec3f) -> vec2f {
    var s = heart_model(world, true, false);
    let p = upright(world);
    let cut = p.z - 0.02;
    // Subepicardial fat in the groove between atria and ventricles, with the coronary arteries.
    let ch = chambers(p);
    let drop = descent();
    let groove = min(
        sd_ell(p - vec3f(0.60, 0.21 - 0.9 * drop.x, -0.05), vec3f(0.095, 0.13, 0.30)),
        sd_ell(p - vec3f(-0.60, 0.15 - 0.9 * drop.y, -0.04), vec3f(0.070, 0.10, 0.30)));
    s = U2(s, vec2f(max(smax(groove, -ch.w - 0.10, 0.03), cut), 8.0));
    let coronary = min(
        length(p - vec3f(0.625, 0.22 - 0.9 * drop.x, 0.02)) - 0.024,
        length(p - vec3f(-0.612, 0.15 - 0.9 * drop.y, 0.02)) - 0.024);
    return U2(s, vec2f(coronary, 7.0));
}

// ---------------------------------------------------------------- 1: ventricular wall block
fn fibre_angle(y: f32) -> f32 {
    // Endocardium (y = -0.45) to epicardium (y = +0.45): about +60° to -60°.
    return mix(1.05, -1.05, sat((y + 0.45) / 0.9));
}
fn scene_wall(p: vec3f) -> vec2f {
    let c = beat();
    let q = p * vec3f(1.0 + 0.04 * c, 1.0 - 0.08 * c, 1.0 + 0.04 * c);
    var d = sd_box(q, vec3f(1.15, 0.45, 0.8), 0.03);
    // Inner surface ridges (trabeculae) below, smooth epicardium above.
    let ridge = 0.04 * sat(-q.y / 0.45 - 0.75) * (noise3(q * vec3f(3.0, 2.0, 9.0)) - 0.4);
    d += ridge;
    var s = vec2f(d, 2.0);
    if (q.y > 0.42 && abs(q.x) < 1.1 && abs(q.z) < 0.75) { s.y = 1.0; }
    if (q.y < -0.4 && abs(q.x) < 1.1 && abs(q.z) < 0.75) { s.y = 3.0; }
    // Branch of a coronary artery and its companion vein on the surface.
    let wav = 0.08 * sin(q.x * 2.2);
    s = U2(s, vec2f(sd_cap(q, vec3f(-1.2, 0.47, -0.2 + wav), vec3f(1.2, 0.47, 0.1 + wav), 0.06), 7.0));
    s = U2(s, vec2f(sd_cap(q, vec3f(-1.2, 0.465, 0.18 + wav), vec3f(1.2, 0.465, 0.42 + wav), 0.05), 14.0));
    return s;
}

// ---------------------------------------------------------------- 2: heart muscle tissue
fn scene_tissue(p0: vec3f) -> vec2f {
    let c = beat();
    var p = p0;
    p.x *= 1.0 + 0.06 * c;
    let sp = 0.34;
    let cell = round(p.yz / sp);
    let q0 = vec3f(p.x, p.yz - cell * sp);
    let h = hash2(cell);
    var q = q0;
    q.y += 0.02 * sin(p.x * 1.7 + h * 6.0);
    // Segments joined end to end by intercalated discs.
    let seg = 1.25;
    let xs = p.x + h * seg;
    let k = round(xs / seg);
    let lx = xs - k * seg;
    let r = 0.11 + 0.02 * hash2(cell + k);
    var d = sd_cap(vec3f(lx, q.y, q.z), vec3f(-seg * 0.5 + 0.03, 0.0, 0.0), vec3f(seg * 0.5 - 0.03, 0.0, 0.0), r);
    // Branches meet the neighbour above and below at the shared row boundary.
    let up = (hash2(cell + vec2f(0.5, 0.0)) - 0.5) * 0.8;
    let dn = (hash2(cell - vec2f(0.5, 0.0)) - 0.5) * 0.8;
    let ux = p.x - up * seg;
    let uc = round(ux / (seg * 2.0)) * seg * 2.0 + up * seg;
    let ub = sd_cap(vec3f(p.x - uc, q0.y, q0.z), vec3f(-0.14, 0.0, 0.0), vec3f(0.0, sp * 0.5, 0.0), 0.07);
    let dx = p.x - dn * seg;
    let dc = round(dx / (seg * 2.0)) * seg * 2.0 + dn * seg;
    let db = sd_cap(vec3f(p.x - dc, q0.y, q0.z), vec3f(0.14, 0.0, 0.0), vec3f(0.0, -sp * 0.5, 0.0), 0.07);
    d = smin(d, min(ub, db), 0.07);
    var s = vec2f(d, 10.0);
    // Capillaries run between the cells, with red cells moving along them.
    let cg = round((p.yz - sp * 0.5) / sp);
    let cyz = p.yz - sp * 0.5 - cg * sp;
    let cap_wall = abs(length(cyz) - 0.05) - 0.008;
    s = U2(s, vec2f(cap_wall, 14.0));
    let ch = hash2(cg + 17.0);
    let flow = p.x - T() * 0.55 + ch * 3.0;
    let rk = round(flow / 0.24);
    let rq0 = vec3f(flow - rk * 0.24, cyz.x, cyz.y);
    let tw = rot(hash1(rk + ch * 31.0) * 1.2) * rq0.xy;
    let rq = vec3f(tw, rq0.z);
    s = U2(s, vec2f(sd_rbc(rq.yxz, 0.036), 15.0));
    // A finite chunk of tissue.
    let crop = sd_ell(p0, vec3f(1.64, 0.86, 0.82));
    s.x = max(s.x, crop);
    return s;
}

// ---------------------------------------------------------------- 3: one heart muscle cell
fn cell_body(p: vec3f) -> f32 {
    var d = sd_cap(p, vec3f(-0.95, 0.0, 0.0), vec3f(0.95, 0.0, 0.0), 0.33);
    d = smin(d, sd_cap(p, vec3f(0.8, 0.0, 0.0), vec3f(1.45, 0.3, 0.05), 0.2), 0.15);
    d = smin(d, sd_cap(p, vec3f(0.8, 0.0, 0.0), vec3f(1.45, -0.28, -0.05), 0.19), 0.15);
    d = smin(d, sd_cap(p, vec3f(-0.8, 0.0, 0.0), vec3f(-1.45, 0.05, 0.2), 0.22), 0.15);
    return d;
}
fn myofibrils(p: vec3f, r: f32, sp: f32) -> f32 {
    let g = round(p.yz / sp);
    let q = p.yz - g * sp;
    return length(q) - r;
}
fn scene_cell(p0: vec3f) -> vec2f {
    let c = beat();
    var p = p0;
    p.x *= 1.0 + 0.05 * c;
    let body = cell_body(p);
    // The front upper quarter is opened (negative inside the opening).
    let opening = max(0.02 - p.z, -0.02 - p.y);
    var s = vec2f(max(abs(body) - 0.012, -opening), 10.0);
    // Inside: myofibrils, mitochondria in rows between them, central nucleus.
    let inside = body + 0.02;
    let fib = max(myofibrils(p, 0.05, 0.13), inside);
    let mp = vec3f(p.x - round(p.x / 0.22) * 0.22, p.y - round((p.y - 0.065) / 0.13) * 0.13 - 0.065, p.z - round(p.z / 0.13) * 0.13);
    let mito = max(sd_ell(mp, vec3f(0.09, 0.035, 0.035)), inside);
    let nuc = sd_ell(p - vec3f(0.05, 0.0, 0.0), vec3f(0.28, 0.13, 0.14));
    var inner = vec2f(fib, 11.0);
    inner = U2(inner, vec2f(mito, 12.0));
    inner = U2(vec2f(max(inner.x, -nuc - 0.02), inner.y), vec2f(nuc, 13.0));
    // Contents are cut flush with the opening.
    inner.x = max(inner.x, -opening);
    return U2(s, inner);
}

// ---------------------------------------------------------------- 4: myofibrils
fn scene_myofibril(p: vec3f) -> vec2f {
    let c = beat();
    let L = 0.5 * (1.0 - 0.1 * c);
    // Three myofibrils with a slight pinch at every Z-line.
    var s = vec2f(1e9, 0.0);
    for (var i = cz(); i < 3; i++) {
        let a = f32(i) * 2.094 + 0.5;
        let o = vec3f(0.0, cos(a), sin(a)) * 0.42;
        let q = p - o;
        let zl = q.x - round(q.x / (2.0 * L)) * 2.0 * L;
        let pinch = 0.02 * exp(-zl * zl * 400.0);
        let fd = max(length(q.yz) - (0.26 - pinch), abs(q.x) - 1.6);
        s = U2(s, vec2f(fd, 11.0));
        // Sarcoplasmic reticulum: tubules along the fibril joined by rings at the Z-lines.
        let ang = atan2(q.z, q.y);
        let sec = round(ang / 0.785) * 0.785;
        let tq = vec2f(length(q.yz) * cos(ang - sec) - 0.3, length(q.yz) * sin(ang - sec));
        let tub = max(length(tq) - 0.018, abs(q.x) - 1.6);
        let ring = max(length(vec2f(length(q.yz) - 0.3, zl)) - 0.028, abs(q.x) - 1.6);
        s = U2(s, vec2f(smin(tub, ring, 0.03), 19.0));
    }
    let mq = vec3f(p.x - round(p.x / 0.9) * 0.9, p.y, p.z);
    s = U2(s, vec2f(sd_ell(mq - vec3f(0.0, 0.0, 0.0), vec3f(0.32, 0.12, 0.12)), 12.0));
    s.x = max(s.x, abs(p.x) - 1.6);
    return s;
}

// ---------------------------------------------------------------- 5: sarcomere
fn scene_sarcomere(p: vec3f) -> vec2f {
    let c = beat();
    let L = 0.95 - 0.16 * c;
    let R = 0.72;
    var s = vec2f(1e9, 0.0);
    // Z-discs.
    let zx = abs(p.x) - L;
    s = U2(s, vec2f(max(abs(zx) - 0.022, length(p.yz) - R), 16.0));
    // Lattice: thick filaments at the grid points, thin ones between them.
    let sp = 0.19;
    let g = round(p.yz / sp);
    let q = p.yz - g * sp;
    let thick = max(length(q) - 0.042, abs(p.x) - 0.6);
    // Myosin heads as a beaded surface along each thick filament.
    let hx = p.x - round(p.x / 0.06) * 0.06;
    let heads = max(length(vec3f(hx, q)) - 0.05, max(abs(p.x) - 0.58, 0.06 - abs(p.x)));
    s = U2(s, vec2f(max(min(thick, heads), length(p.yz) - R), 18.0));
    let g2 = round((p.yz - sp * 0.5) / sp);
    let q2 = p.yz - sp * 0.5 - g2 * sp;
    let thin = max(length(q2) - 0.018, abs(abs(p.x) - (L - 0.36)) - 0.36);
    s = U2(s, vec2f(max(thin, length(p.yz) - R), 17.0));
    return s;
}

// ---------------------------------------------------------------- 6/7: actin and myosin
fn actin(p: vec3f) -> vec2f {
    let rise = 0.17;
    let k0 = round(p.x / rise);
    var d = 1e9;
    for (var j = cz() - 2; j <= 2; j++) {
        let k = k0 + f32(j);
        let a = k * 2.89;
        let ctr = vec3f(k * rise, cos(a) * 0.12, sin(a) * 0.12);
        let q = p - ctr;
        let lobe = sd_sphere(q, 0.115);
        let lobe2 = sd_sphere(q - vec3f(0.0, cos(a), sin(a)) * 0.08, 0.075);
        d = min(d, smin(lobe, lobe2, 0.05));
    }
    d += 0.012 * (noise3(p * 22.0) - 0.5);
    var s = vec2f(d, 20.0);
    // Tropomyosin along each groove, troponin every seven subunits.
    for (var st = cz(); st < 2; st++) {
        // The two long-pitch strands turn about -1.48 rad per unit; the grooves lie between them.
        let a = -1.48 * p.x + f32(st) * 3.14159 + 1.5708;
        let tq = p.yz - vec2f(cos(a), sin(a)) * 0.2;
        s = U2(s, vec2f(length(tq) * 0.8 - 0.026, 21.0));
        let tk = round((p.x - f32(st) * 0.6) / 1.19) * 1.19 + f32(st) * 0.6;
        let at = -1.48 * tk + f32(st) * 3.14159 + 1.5708;
        let tp = vec3f(tk, cos(at) * 0.21, sin(at) * 0.21);
        s = U2(s, vec2f(sd_ell(p - tp, vec3f(0.09, 0.07, 0.07)), 22.0));
    }
    return s;
}
fn scene_actin(p: vec3f) -> vec2f {
    let q = vec3f(p.x - T() * 0.04, p.y, p.z);
    var s = actin(q);
    s.x = max(s.x, abs(p.x) - 2.0);
    return s;
}
fn scene_myosin(p: vec3f) -> vec2f {
    let slide = T() * 0.05;
    var s = actin(vec3f(p.x - slide, p.y - 0.42, p.z));
    s.x = max(s.x, abs(p.x) - 2.2);
    // Thick filament backbone of coiled tails.
    let b = p - vec3f(0.0, -0.5, 0.0);
    let tail = max(length(b.yz) - 0.13 - 0.012 * sin(atan2(b.z, b.y) * 6.0 + b.x * 18.0), abs(b.x) - 2.2);
    s = U2(s, vec2f(tail * 0.9, 24.0));
    // Pairs of heads, each swinging through its own working stroke.
    let sp = 0.43;
    let k = round(b.x / sp);
    for (var j = cz() - 1; j <= 1; j++) {
        let kk = k + f32(j);
        let ph = fract(T() * 0.7 + hash1(kk) );
        let stroke = smoothstep(0.0, 0.35, ph) * (1.0 - smoothstep(0.6, 1.0, ph));
        let tilt = mix(0.55, -0.45, stroke);
        let side = select(-1.0, 1.0, (i32(kk) & 1) == 0);
        let base = vec3f(kk * sp, 0.12, 0.05 * side);
        let tip = base + vec3f(sin(tilt) * 0.3, cos(tilt) * 0.3, 0.06 * side);
        let neck = sd_cap(b, base, tip, 0.035);
        let head1 = sd_ell(b - tip - vec3f(0.04, 0.06, 0.05), vec3f(0.12, 0.08, 0.07));
        let head2 = sd_ell(b - tip - vec3f(-0.03, 0.05, -0.07), vec3f(0.11, 0.075, 0.065));
        s = U2(s, vec2f(smin(neck, min(head1, head2), 0.04), 23.0));
    }
    return s;
}

// The wall's opened face exposes a magnified sample, including the same
// contracting myocyte seen at the next two scales. Common camera registration
// uses the corresponding centre and child_scale from the pack.
fn myocardial_views(p:vec3f, scene:i32) -> vec2f {
    let tissue_scale=0.19;
    let cell_scale=0.335;
    let q=select(p,(p-vec3f(0.2,0.,0.8))/tissue_scale,scene==1);
    var wall=vec2f(8.,2.);
    if(scene==1) {
        wall=scene_wall(p);
        let box=sd_box(q,vec3f(1.7,0.92,0.9),0.04)*tissue_scale;
        if(box>0.014){return vec2f(min(box,wall.x),wall.y);}
    }
    var block=vec2f(8.,10.);
    let c=select((q-vec3f(0.1,0.,0.68))/cell_scale,p,scene==3);
    if(scene!=3){
        block=scene_tissue(q);
        // Make room for the opened cell in the front row.
        let space=sd_box(c,vec3f(1.67,0.49,0.49),0.18)*cell_scale;
        block.x=max(block.x,-space);
    }
    let bound=sd_box(c,vec3f(1.76,0.61,0.56),0.06)*cell_scale;
    if(bound<0.022 || scene==3) {
        let cell=scene_cell(c);
        if(scene==3){return cell;}
        block=U2(block,vec2f(cell.x*cell_scale,cell.y));
    }else{block.x=min(block.x,bound);}
    if(scene==2){return block;}
    return U2(wall,vec2f(block.x*tissue_scale,block.y));
}

// ------------------------------------------------ blood
// Cells stand in line. Slot 43 says how far the line has moved through the inlet valves, and the
// present volumes say where a place in the line lies (oculum-physiology, BloodRoute). So a cell
// cannot cross a closed valve, and the line looks the same after every beat.
const LINE_ML: f32 = 70.0 / 4.0;
const VEIN_ML: f32 = 70.0;
const ARTERY_ML: f32 = 90.0;
const CELLS: i32 = 24;
const CELL_R: f32 = 0.036;
var<private> cell_at: array<vec4f, 48>;
var<private> cells_ready: bool = false;

// Share of the path a cell has covered, from the share of blood behind it: narrow, and so fast, at
// both valves, slow in the middle of a chamber.
fn chamber_travel(f: f32) -> f32 { return ((3.0 * f - 4.5) * f + 2.5) * f; }

fn poly(a: vec3f, b: vec3f, c: vec3f, d: vec3f, e: vec3f, s: f32) -> vec3f {
    let l = vec4f(distance(a, b), distance(b, c), distance(c, d), distance(d, e));
    var t = s * (l.x + l.y + l.z + l.w);
    if (t < l.x) { return mix(a, b, t / max(l.x, 1e-5)); }
    t -= l.x;
    if (t < l.y) { return mix(b, c, t / max(l.y, 1e-5)); }
    t -= l.y;
    if (t < l.z) { return mix(c, d, t / max(l.z, 1e-5)); }
    return mix(d, e, clamp((t - l.z) / max(l.w, 1e-5), 0.0, 1.0));
}

// Centre line of one stretch: `place` 0 vein, 1 atrium, 2 ventricle, 3 artery. `lane` picks one of
// the two veins, and one of the two pulmonary arteries.
fn blood_path(left: bool, place: i32, lane: bool, s: f32) -> vec3f {
    let drop = descent();
    let mv = mitral_at();
    let tv = tricuspid_at();
    let out = reach();
    if (left) {
        let entry = select(vec3f(0.70, 0.53, -0.03), vec3f(0.70, 0.69, -0.03), lane);
        if (place == 0) {
            let far = select(extend(vec3f(0.62, 0.54, -0.03), vec3f(2.60, 0.30, -0.02), out.x), extend(vec3f(0.62, 0.68, -0.03), vec3f(2.60, 0.98, -0.02), out.x), lane);
            return mix(far, entry, s);
        }
        if (place == 1) { return poly(entry, vec3f(0.54, 0.62, -0.09), vec3f(0.47, 0.54, -0.07), mv + vec3f(0.03, 0.16, 0.0), mv, s); }
        if (place == 2) {
            return poly(mv, vec3f(0.40, -0.12 - 0.6 * drop.x, -0.04), vec3f(0.33, -0.58, -0.04),
                vec3f(0.17, -0.06 - 0.5 * drop.x, -0.02), aortic_at(), s);
        }
        if (s < 0.48) { return poly(aortic_at(), vec3f(-0.05, 0.80, -0.01), vec3f(-0.01, 1.14, -0.03), vec3f(0.17, 1.36, -0.10), vec3f(0.44, 1.32, -0.32), s / 0.48); }
        return poly(vec3f(0.44, 1.32, -0.32), vec3f(0.56, 1.00, -0.60), vec3f(0.56, 0.60, -0.67), vec3f(0.56, 0.20, -0.75), vec3f(0.56, -0.20, -0.82), (s - 0.48) / 0.52);
    }
    let entry = select(vec3f(-0.64, 0.38, -0.04), vec3f(-0.50, 0.78, -0.04), lane);
    if (place == 0) {
        if (lane) { return mix(extend(vec3f(-0.50, 0.70, -0.04), vec3f(-0.50, 2.60, -0.06), out.y), entry, s); }
        let below = extend(vec3f(-0.86, 0.04, -0.02), vec3f(-0.90, -2.60, -0.02), out.y);
        return poly(below, mix(below, vec3f(-0.86, 0.04, -0.02), 0.5), vec3f(-0.86, 0.04, -0.02), mix(vec3f(-0.86, 0.04, -0.02), entry, 0.5), entry, s);
    }
    if (place == 1) { return poly(entry, vec3f(-0.52, 0.58, -0.05), vec3f(-0.48, 0.50, -0.04), tv + vec3f(-0.02, 0.15, 0.0), tv, s); }
    if (place == 2) {
        return poly(tv, vec3f(-0.35, -0.42, -0.02), OUTFLOW, OUTFLOW_BEND, pulmonary_at(), s);
    }
    if (lane) { return poly(pulmonary_at(), TRUNK, TRUNK_END, vec3f(0.98, 1.14, -0.26), extend(vec3f(0.98, 1.14, -0.26), vec3f(2.60, 1.24, -0.50), out.x), s); }
    return poly(pulmonary_at(), TRUNK, TRUNK_END, vec3f(-0.02, 1.03, -0.36), extend(vec3f(-0.02, 1.03, -0.36), vec3f(-2.60, 1.06, -0.52), out.x), s);
}

// Works out every cell once per pixel, not once per step of the ray.
fn place_cells() {
    cells_ready = true;
    let moved = U(43u);
    let first = floor(moved);
    for (var k = cz(); k < 2 * CELLS; k++) {
        let left = k >= CELLS;
        let j = f32(k % CELLS) - 9.0;
        let ventricle = select(150.0 * U(48u) * U(48u) * U(49u), 130.0 * U(45u) * U(45u) * U(46u), left);
        let atrium = select(65.0 * U(53u) * U(53u) * U(54u), 72.0 * U(51u) * U(51u) * U(52u), left);
        // Blood between the cell and the inlet valve: positive once it has passed.
        let queue = (moved - first + j) * LINE_ML;
        let id = i32(first - j + 64.0) % 4;
        let lane = select(id == 0, id % 2 == 0, left || queue > 0.0);
        var c = vec3f(9.0);
        var size = 1.0;
        var f = 0.0;
        if (queue >= ventricle) {
            f = (queue - ventricle) / ARTERY_ML;
            size = 1.0 - smoothstep(0.93, 1.0, f);
            c = blood_path(left, 3, lane, sat(f));
            c = mix(leaning(c), c, smoothstep(0.0, 0.05, f));
        } else if (queue >= 0.0) {
            f = queue / ventricle;
            c = leaning(blood_path(left, 2, lane, chamber_travel(f)));
        } else if (-queue <= atrium) {
            f = 1.0 + queue / atrium;
            c = leaning(blood_path(left, 1, lane, chamber_travel(f)));
        } else {
            f = 1.0 + (queue + atrium) / VEIN_ML;
            size = smoothstep(0.0, 0.07, f);
            c = blood_path(left, 0, lane, sat(f));
        }
        // A little to the side of the centre line, but through the middle of every valve.
        let h = vec2f(hash1(f32(id) + 3.0 * f32(left)), hash1(f32(id) + 7.7)) - 0.5;
        c += vec3f(h, 0.0) * 0.085 * sin(3.14159 * sat(f));
        cell_at[k] = vec4f(c, select(0.0, CELL_R * size, f >= 0.0 && f <= 1.0));
    }
}

fn blood(p: vec3f, right: bool, left: bool) -> vec2f {
    if (!cells_ready) { place_cells(); }
    var near = 1e9;
    var hit = 0;
    for (var k = cz() + select(CELLS, 0, right); k < select(CELLS, 2 * CELLS, left); k++) {
        let c = cell_at[k];
        let d = length(p - c.xyz) - c.w + select(0.0, 1e6, c.w < 0.004);
        if (d < near) { near = d; hit = k; }
    }
    // Biconcave discs, tilted so that their dimple faces the reader.
    if (near < 0.02) {
        let c = cell_at[hit];
        let q = p - c.xyz;
        let turn = rot(0.35 + 0.7 * hash1(f32(hit % CELLS) * 0.37)) * q.yz;
        near = max(near, sd_rbc(vec3f(q.x, turn.y, turn.x), c.w));
    }
    return vec2f(near, select(25.0, 26.0, hit >= CELLS));
}

// mode: 0 overview, 1 right fills, 2 right ejects, 4 left fills, 5 left ejects, 6 whole beat.
fn blood_heart(p: vec3f, mode: i32) -> vec2f {
    let right = mode < 4 || mode == 6;
    let left = mode > 3 || mode == 0;
    // On the left side the trunk that crosses in front of the aortic root is taken away.
    let s = heart_model(p, right, true);
    let cells = blood(p, right, left);
    return U2(s, cells);
}

fn scene_blood_lungs(p: vec3f) -> vec2f {
    let cut = p.z - 0.045;
    // Opened alveolus; it widens a little with each breath in.
    let sac = length(p - vec3f(0.0, 0.24, 0.0)) - 0.60 * (1.0 + 0.05 * U(40u));
    var s = vec2f(max(abs(sac) - 0.045, cut), 28.0);
    let a = vec3f(-1.02, -0.22, -0.02);
    let b = vec3f(1.02, -0.22, -0.02);
    let axis = sd_cap(p, a, b, 0.0);
    s = U2(s, vec2f(max(max(axis - 0.112, 0.072 - axis), cut), 29.0));
    // Floor of the alveolus behind the capillary.
    s = U2(s, vec2f(max(sac + 0.10, -cut), 28.0));
    var inner = vec2f(1e9, 0.0);
    // Red cells pass in single file. They grow in and shrink out where the capillary leaves the view.
    for (var j = cz(); j < 6; j++) {
        let u = fract(T() * 0.10 + f32(j) / 6.0);
        let x = mix(-1.0, 1.0, u);
        let size = 0.052 * smoothstep(0.0, 0.08, u) * (1.0 - smoothstep(0.92, 1.0, u));
        if (size < 0.004) { continue; }
        let q = p - vec3f(x, -0.22, -0.02);
        let turn = rot(0.5 + 0.3 * sin(f32(j) * 2.1)) * q.yz;
        inner = U2(inner, vec2f(sd_rbc(vec3f(q.x, turn.y, turn.x), size), select(25.0, 26.0, u > 0.45)));
    }
    // Oxygen crosses into the blood, carbon dioxide out of it.
    for (var j = cz(); j < 7; j++) {
        let oxygen = j < 4;
        let f = f32(j);
        let t = fract(T() * 0.30 + f * 0.37);
        let x = select(-0.55 + (f - 4.0) * 0.34, -0.42 + f * 0.31, oxygen);
        let y = select(mix(-0.16, 0.12, smoothstep(0.05, 0.95, t)), mix(0.12, -0.16, smoothstep(0.05, 0.95, t)), oxygen);
        let size = 0.024 * smoothstep(0.0, 0.12, t) * (1.0 - smoothstep(0.88, 1.0, t));
        inner = U2(inner, vec2f(sd_sphere(p - vec3f(x, y, 0.02), max(size, 0.001)), select(35.0, 30.0, oxygen)));
    }
    inner.x = max(inner.x, cut);
    return U2(s, inner);
}

fn sdf(p: vec3f, scene: i32) -> vec2f {
    switch scene {
        case 0: { return scene_section(p); }
        case 1,2,3: { return myocardial_views(p,scene); }
        case 4: { return scene_myofibril(p); }
        case 5: { return scene_sarcomere(p); }
        case 6: { return scene_actin(p); }
        case 7: { return scene_myosin(p); }
        case 8: { return blood_heart(p, 0); }
        case 9: { return blood_heart(p, 1); }
        case 10: { return blood_heart(p, 2); }
        case 11: { return scene_blood_lungs(p); }
        case 12: { return blood_heart(p, 4); }
        case 13: { return blood_heart(p, 5); }
        default: { return blood_heart(p, 6); }
    }
}

fn tint(scene: i32) -> vec3f {
    if (scene >= 6) { return vec3f(0.07, 0.04, 0.045); }
    return vec3f(0.17, 0.035, 0.03);
}

fn paint(id: i32, p: vec3f, n: vec3f, scene: i32) -> Mat {
    let grain = fbm(p * 7.0);
    switch id {
        case 1: {
            let streak = smoothstep(0.55, 0.8, fbm(p * vec3f(2.0, 6.0, 2.0)));
            return matb(mix(vec3f(0.3, 0.04, 0.04), vec3f(0.62, 0.42, 0.2), streak * 0.5) * (0.8 + 0.4 * grain), 0.8, 0.5, 0.3, 7.0);
        }
        case 2: {
            // Cut muscle: mottled, with fine fibres. In the wall block their direction turns
            // through the thickness of the wall.
            var a = 0.6;
            if (scene == 1) { a = fibre_angle(p.y); }
            let along = vec3f(cos(a), 0.0, sin(a));
            let across = vec3f(-sin(a), 0.0, cos(a));
            let fib = 1.0 - abs(2.0 * noise3(vec3f(dot(p, along) * 6.0, p.y * 60.0, dot(p, across) * 60.0)) - 1.0);
            let mott = fbm(p * 5.0);
            let col = mix(vec3f(0.36, 0.05, 0.045), vec3f(0.66, 0.16, 0.13), sat(mott * 0.9 + fib * 0.35));
            return matb(col, 0.4, 0.75, 0.35, 26.0);
        }
        case 3: { return matb(vec3f(0.34, 0.045, 0.045) * (0.75 + 0.5 * grain), 0.9, 0.6, 0.6, 14.0); }
        case 4: { return matb(vec3f(0.8, 0.55, 0.48) * (0.85 + 0.3 * grain), 0.7, 0.95, 0.2, 18.0); }
        case 5: { return mat(vec3f(0.92, 0.84, 0.74), 0.5, 0.6); }
        case 6: { return matb(vec3f(0.42, 0.06, 0.06) * (0.8 + 0.4 * grain), 0.85, 0.6, 0.4, 20.0); }
        case 7: { return mat(vec3f(0.7, 0.25, 0.2) * (0.85 + 0.3 * grain), 0.8, 0.5); }
        case 8: { return mat(vec3f(0.85, 0.66, 0.32) * (0.8 + 0.3 * grain), 0.7, 0.7); }
        case 10: {
            let x=p.x*(1.0+0.06*beat());
            let fiber=fbm(p*vec3f(3.,87.,87.));
            let warp=0.024*(noise3(p*vec3f(1.2,7.,7.))-0.5);
            let stria=0.5+0.5*sin((x+warp)*111.0);
            let junction=abs(fract((x+warp)/1.25+hash2(round(p.yz/0.34)))-0.5);
            let disc=1.0-smoothstep(0.004,0.012,junction);
            let pigment=mix(vec3f(0.31,0.067,0.049),vec3f(0.77,0.268,0.196),0.41*fiber+0.3*grain+0.27*stria);
            return matb(pigment*(1.-0.51*disc),0.62,0.52,0.31,36.);
        }
        case 11: {
            // Sarcomere banding: dark A band, pale I band, thin Z-line.
            let per = select(0.11, 1.0 - 0.1 * beat(), scene == 4);
            let x = fract(p.x / per) - 0.5;
            let aband = smoothstep(0.2, 0.17, abs(x));
            let zline = smoothstep(0.03, 0.0, abs(abs(x) - 0.5));
            var col = mix(vec3f(0.85, 0.5, 0.42), vec3f(0.5, 0.12, 0.12), aband);
            col = mix(col, vec3f(0.25, 0.04, 0.05), zline);
            return mat(col * (0.85 + 0.3 * grain), 0.45, 0.6);
        }
        case 12: {
            let cr = 0.5 + 0.5 * sin(p.x * 120.0 + grain * 3.0);
            return mat(mix(vec3f(0.85, 0.48, 0.22), vec3f(0.62, 0.3, 0.14), cr), 0.6, 0.5);
        }
        case 13: { return mat(vec3f(0.42, 0.3, 0.6) * (0.8 + 0.4 * grain), 0.6, 0.8); }
        case 14: { return mat(vec3f(0.85, 0.45, 0.42), 0.7, 0.9); }
        case 15: { return mat(vec3f(0.75, 0.04, 0.05), 0.85, 0.7); }
        case 16: { return mat(vec3f(0.35, 0.33, 0.45), 0.5, 0.3); }
        case 17: { return mat(vec3f(0.95, 0.5, 0.3), 0.5, 0.4); }
        case 18: { return mat(vec3f(0.25, 0.6, 0.62), 0.5, 0.4); }
        case 19: { return mat(vec3f(0.55, 0.62, 0.78), 0.8, 0.6); }
        case 20: { return mat(mix(vec3f(0.95, 0.42, 0.18), vec3f(0.85, 0.3, 0.14), grain), 0.35, 0.5); }
        case 21: { return mat(vec3f(0.95, 0.85, 0.6), 0.4, 0.4); }
        case 22: { return mat(vec3f(0.9, 0.75, 0.3), 0.4, 0.4); }
        case 23: { return mat(mix(vec3f(0.2, 0.62, 0.62), vec3f(0.12, 0.45, 0.5), grain), 0.35, 0.5); }
        case 24: { return mat(vec3f(0.18, 0.42, 0.46), 0.4, 0.4); }
        case 25: {
            // Oxygen-poor red cell: deep venous blue with a soft wet highlight.
            return Mat(vec3f(0.16, 0.34, 0.78) * (0.86 + 0.22 * grain), 0.86, 0.34, 0.045, 0.14, 34.0);
        }
        case 26: {
            // Oxygen-rich red cell: arterial crimson.
            return Mat(vec3f(0.80, 0.075, 0.045) * (0.86 + 0.22 * grain), 0.88, 0.36, 0.045, 0.14, 34.0);
        }
        case 27: { return Mat(vec3f(0.45, 0.72, 0.92), 0.5, 0.4, 0.08, 0.0, 4.0); }
        case 28: {
            let lob = 0.84 + 0.26 * fbm(p * 11.0);
            return matb(vec3f(0.83, 0.43, 0.42) * lob, 0.58, 0.82, 0.26, 22.0);
        }
        case 29: {
            return matb(vec3f(0.82, 0.62, 0.60) * (0.9 + 0.14 * grain), 0.66, 0.72, 0.16, 30.0);
        }
        case 30: {
            return Mat(vec3f(0.66, 0.92, 0.98), 0.24, 0.24, 0.72, 0.0, 2.0);
        }
        case 35: { return Mat(vec3f(0.62, 0.64, 0.68), 0.24, 0.24, 0.45, 0.0, 2.0); }
        case 31: { return matb(vec3f(0.78, 0.46, 0.42) * (0.9 + 0.16 * grain), 0.66, 0.86, 0.16, 22.0); }
        case 32: { return matb(vec3f(0.84, 0.58, 0.53) * (0.9 + 0.16 * grain), 0.66, 0.9, 0.16, 22.0); }
        case 33: { return matb(vec3f(0.76, 0.64, 0.64) * (0.9 + 0.14 * grain), 0.68, 0.72, 0.18, 26.0); }
        case 34: { return matb(vec3f(0.88, 0.72, 0.63) * (0.9 + 0.14 * grain), 0.68, 0.72, 0.18, 26.0); }
        default: { return mat(vec3f(0.6, 0.2, 0.2), 0.5, 0.5); }
    }
}
