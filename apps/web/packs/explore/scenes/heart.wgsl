// Heart ladder scenes (appended to common.wgsl).
// 0 four-chamber section (also framed on the left ventricle) | 1 wall of the left ventricle
// 2 heart muscle tissue | 3 one heart muscle cell | 4 myofibril | 5 sarcomere | 6 actin | 7 myosin
// Material ids: 1 epicardium, 2 cut myocardium, 3 endocardium, 4 valve leaflet, 5 chord,
// 6 papillary muscle, 7 vessel wall, 8 fat, 10 cell membrane, 11 myofibril, 12 mitochondrion,
// 13 nucleus, 14 capillary wall, 15 red blood cell, 16 Z-disc, 17 thin filament, 18 thick filament,
// 19 sarcoplasmic reticulum, 20 actin, 21 tropomyosin, 22 troponin, 23 myosin head, 24 myosin tail

// Ventricular contraction 0..1, one beat every 0.95 s.
fn beat() -> f32 {
    let ph = fract(T() / 0.95);
    return smoothstep(0.06, 0.2, ph) * (1.0 - smoothstep(0.36, 0.56, ph));
}
fn atrial() -> f32 {
    let ph = fract(T() / 0.95);
    return smoothstep(0.80, 0.88, ph) * (1.0 - smoothstep(0.9, 0.99, ph));
}

// ---------------------------------------------------------------- 0: four-chamber section
fn heart_outer(p: vec3f) -> f32 {
    let c = beat();
    let q = p * vec3f(1.0 + 0.03 * c, 1.0 + 0.04 * c, 1.0 + 0.03 * c);
    var d = sd_cone_cap(q, vec3f(0.02, -0.05, 0.0), vec3f(0.3, -1.12, 0.02), 0.74, 0.1);
    d = smin(d, sd_ell(q - vec3f(0.05, -0.25, 0.0), vec3f(0.8, 0.82, 0.62)), 0.25);
    d = smin(d, sd_ell(q - vec3f(0.38, 0.62, -0.12), vec3f(0.44, 0.32, 0.4)), 0.16);
    d = smin(d, sd_ell(q - vec3f(-0.44, 0.52, -0.02), vec3f(0.46, 0.42, 0.42)), 0.16);
    d = smin(d, sd_cap(q, vec3f(0.06, 0.4, 0.08), vec3f(0.12, 1.25, 0.12), 0.18), 0.1);
    d = smin(d, sd_cap(q, vec3f(-0.12, 0.45, 0.3), vec3f(-0.02, 1.1, 0.38), 0.16), 0.1);
    d = smin(d, sd_cap(q, vec3f(-0.52, 0.7, -0.02), vec3f(-0.52, 1.32, 0.0), 0.15), 0.1);
    return d;
}
fn heart_cavity(p: vec3f) -> f32 {
    let c = beat();
    let a = atrial();
    let lv_r = vec3f(0.29, 0.6, 0.29) * (1.0 - 0.2 * c);
    let lv = sd_ell(p - vec3f(0.3, -0.32 + 0.06 * c, -0.02), lv_r);
    let septum = sd_ell(p - vec3f(0.3, -0.32, -0.02), lv_r + vec3f(0.17));
    var rv = sd_ell(p - vec3f(-0.3, -0.18, 0.0), vec3f(0.3, 0.55, 0.38) * (1.0 - 0.14 * c));
    rv = max(rv, -septum);
    let la = sd_ell(p - vec3f(0.38, 0.62, -0.12), vec3f(0.36, 0.25, 0.33) * (1.0 - 0.1 * a));
    let ra = sd_ell(p - vec3f(-0.44, 0.52, -0.02), vec3f(0.38, 0.34, 0.34) * (1.0 - 0.1 * a));
    var d = min(lv, rv);
    d = min(d, la);
    d = min(d, ra);
    // Valve openings and outflow tracts.
    d = smin(d, sd_cap(p, vec3f(0.34, 0.5, -0.08), vec3f(0.31, 0.16, -0.03), 0.15), 0.06);
    d = smin(d, sd_cap(p, vec3f(-0.4, 0.42, 0.0), vec3f(-0.33, 0.12, 0.0), 0.16), 0.06);
    d = smin(d, sd_cap(p, vec3f(0.12, 0.08, 0.05), vec3f(0.11, 1.3, 0.12), 0.11), 0.05);
    d = smin(d, sd_cap(p, vec3f(-0.52, 0.6, -0.02), vec3f(-0.52, 1.4, 0.0), 0.1), 0.05);
    // Trabeculae roughen the inner surface.
    d += 0.016 * (noise3(p * vec3f(6.0, 16.0, 6.0)) - 0.5);
    return d;
}
fn leaflet_ang(open: f32) -> f32 { return mix(0.32, 0.82, open); }
fn leaflet(p: vec3f, hinge: vec3f, side: f32, open: f32) -> f32 {
    var q = p - hinge;
    let ang = leaflet_ang(open) * side;
    let xy = rot(ang) * q.xy;
    q = vec3f(xy, q.z);
    return sd_ell(q - vec3f(0.0, -0.13, 0.0), vec3f(0.018, 0.16, 0.13));
}
// A point embedded at the free edge of the moving leaflet, in the same local
// frame as leaflet(). Chords terminate here so their tips follow coaptation
// and never float free of the valve during the cycle.
fn leaflet_point(hinge: vec3f, side: f32, open: f32, zoff: f32, inset: f32) -> vec3f {
    let ang = leaflet_ang(open) * side;
    let lz = clamp(zoff, -0.10, min(0.10, max(-0.10, 0.012 - hinge.z)));
    let span = sqrt(max(0.0, 1.0 - (lz / 0.13) * (lz / 0.13)));
    let y = -0.13 - 0.16 * span + inset;
    let xy = vec2f(sin(ang) * y, cos(ang) * y);
    return hinge + vec3f(xy, lz);
}
fn scene_section(p: vec3f) -> vec2f {
    let outer = heart_outer(p);
    let cav = heart_cavity(p);
    var solid = smax(outer, -cav, 0.02);
    var id = select(1.0, 3.0, -cav > outer);
    // Subepicardial fat and coronary vessels stay wedged against the wall: fat
    // is intersected with the outer shell and the vessels are drawn on the cut
    // face so they cannot float inside the cavity or be cut away entirely.
    let groove = sd_torus(p - vec3f(-0.02, 0.18, -0.05), 0.72, 0.07);
    let fat = max(groove, max(outer, -cav));
    var s = vec2f(solid, id);
    s = U2(s, vec2f(fat, 8.0));
    // The cut: everything in front of the four-chamber plane is removed.
    let cut = p.z - 0.02;
    if (cut > s.x) { s = vec2f(cut, 2.0); }
    // Inner structures are held just behind the cut plane and are revealed
    // through the opened chambers.
    var inner = vec2f(1e9, 0.0);
    // Coronary arteries coursing on the cut epicardial rim (visible material 7).
    var cor = sd_cap(p, vec3f(0.015, 0.40, 0.012), vec3f(0.045, 0.02, 0.012), 0.030);
    cor = smin(cor, sd_cap(p, vec3f(0.045, 0.02, 0.012), vec3f(0.025, -0.56, 0.010), 0.026), 0.02);
    cor = smin(cor, sd_cap(p, vec3f(-0.52, 0.23, 0.010), vec3f(0.02, 0.18, 0.012), 0.028), 0.02);
    cor = smin(cor, sd_cap(p, vec3f(0.02, 0.18, 0.012), vec3f(0.54, 0.26, 0.010), 0.026), 0.02);
    inner = U2(inner, vec2f(max(cor, cut), 7.0));
    // Valves, annular collars, chordae and papillary muscles.
    let open = 1.0 - beat();
    let mh0 = vec3f(0.22, 0.2, -0.04);
    let mh1 = vec3f(0.42, 0.2, -0.06);
    let th0 = vec3f(-0.44, 0.17, -0.02);
    let th1 = vec3f(-0.23, 0.17, -0.02);
    inner = U2(inner, vec2f(leaflet(p, mh0, -1.0, open), 4.0));
    inner = U2(inner, vec2f(leaflet(p, mh1, 1.0, open), 4.0));
    inner = U2(inner, vec2f(leaflet(p, th0, -1.0, open), 4.0));
    inner = U2(inner, vec2f(leaflet(p, th1, 1.0, open), 4.0));
    // Fibrous collars bridge each hinge to the chamber wall at both phases.
    var collar = sd_cap(p, mh0, vec3f(0.074, 0.20, -0.04), 0.022);
    collar = min(collar, sd_cap(p, mh1, vec3f(0.471, 0.20, -0.06), 0.022));
    collar = min(collar, sd_cap(p, th0, vec3f(-0.540, 0.17, -0.02), 0.022));
    collar = min(collar, sd_cap(p, th1, vec3f(-0.069, 0.17, -0.02), 0.022));
    inner = U2(inner, vec2f(collar, 4.0));
    let c = beat();
    // Papillary bases are embedded deep in the ventricular wall; only the
    // tips shorten with contraction.
    let pm1a = vec3f(0.437, -0.869, -0.088);
    let pm1b = vec3f(0.38, -0.30 + 0.06 * c, -0.06);
    let pm2a = vec3f(0.158, -0.829, -0.158);
    let pm2b = vec3f(0.23, -0.28 + 0.06 * c, -0.10);
    let pm3a = vec3f(-0.30, -0.74, -0.116);
    let pm3b = vec3f(-0.30, -0.25, -0.06);
    inner = U2(inner, vec2f(sd_cone_cap(p, pm1a, pm1b, 0.065, 0.028), 6.0));
    inner = U2(inner, vec2f(sd_cone_cap(p, pm2a, pm2b, 0.060, 0.026), 6.0));
    inner = U2(inner, vec2f(sd_cone_cap(p, pm3a, pm3b, 0.050, 0.024), 6.0));
    for (var k = cz(); k < 3; k++) {
        let f = f32(k) * 0.05;
        let m0t = leaflet_point(mh0, -1.0, open, -0.045 + f, 0.009);
        let m1t = leaflet_point(mh1, 1.0, open, -0.045 + f, 0.009);
        let t0t = leaflet_point(th0, -1.0, open, -0.045 + f, 0.009);
        let t1t = leaflet_point(th1, 1.0, open, -0.045 + f, 0.009);
        inner = U2(inner, vec2f(sd_cap(p, pm1b, m0t, 0.007), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm2b, m1t, 0.007), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm1b, m1t, 0.006), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm2b, m0t, 0.006), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm3b, t0t, 0.0065), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm3b, t1t, 0.0065), 5.0));
    }
    inner.x = max(inner.x, p.z - 0.02);
    return U2(s, inner);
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

// ------------------------------------------------ live blood flow through the valves
// Scenes 8..14. The four-chamber cutaway is paired with four valves whose hinges sit on
// the chamber walls, papillary muscles rooted deep in the ventricular wall, and chordae
// terminated at the moving free edge of each leaflet. Blue cells mark oxygen-poor blood
// returning to the right heart; red cells mark oxygen-rich blood leaving the left heart.

fn av_dir(side: f32, open: f32) -> vec2f {
    // Closed: both leaflets slope inward to coapt. Open: they swing down into the ventricle.
    let closed = normalize(vec2f(-side * 0.55, -0.835));
    let opened = normalize(vec2f(side * 0.22, -0.976));
    return normalize(mix(closed, opened, smoothstep(0.0, 1.0, open)));
}

fn out_dir(side: f32, open: f32) -> vec2f {
    // Closed: cusps meet across the lumen. Open: they align with forward outflow.
    let closed = normalize(vec2f(-side, 0.0));
    let opened = normalize(vec2f(-side * 0.12, 0.993));
    return normalize(mix(closed, opened, smoothstep(0.0, 1.0, open)));
}

fn flap_sdf(p: vec3f, hinge: vec3f, dir: vec2f, offset: f32, half_len: f32, thick: f32, depth: f32) -> f32 {
    let centre = vec3f(hinge.xy + dir * offset, hinge.z);
    let q = p - centre;
    let along = dot(q.xy, dir);
    let across = dot(q.xy, vec2f(-dir.y, dir.x));
    return sd_ell(vec3f(along, across, q.z), vec3f(half_len, thick, depth));
}

fn av_tip(hinge: vec3f, side: f32, open: f32, zoff: f32) -> vec3f {
    let d = av_dir(side, open);
    // Insert the tip inside the leaflet ellipsoid (centre 0.14 along dir,
    // half-length 0.155, half-depth 0.074) by 0.006 so it stays embedded
    // through coaptation and ejection.
    let span = sqrt(max(0.0, 1.0 - (zoff / 0.074) * (zoff / 0.074)));
    let along = 0.14 + 0.155 * span - 0.006;
    return vec3f(hinge.x + d.x * along, hinge.y + d.y * along, hinge.z + zoff);
}

fn flow_tubes_outer(p: vec3f) -> f32 {
    // Aortic root and arch branches.
    var d = sd_cap(p, vec3f(0.14, 0.28, 0.01), vec3f(0.16, 1.16, 0.01), 0.096);
    d = smin(d, sd_cap(p, vec3f(0.16, 1.13, 0.01), vec3f(0.34, 1.32, 0.01), 0.083), 0.05);
    d = smin(d, sd_cap(p, vec3f(0.20, 1.24, 0.01), vec3f(0.20, 1.50, 0.01), 0.048), 0.04);
    // Pulmonary trunk and its two branches.
    d = smin(d, sd_cap(p, vec3f(-0.05, 0.27, 0.01), vec3f(-0.10, 0.92, 0.01), 0.094), 0.06);
    d = smin(d, sd_cap(p, vec3f(-0.10, 0.90, 0.01), vec3f(-0.36, 1.16, 0.01), 0.072), 0.05);
    d = smin(d, sd_cap(p, vec3f(-0.10, 0.90, 0.01), vec3f(0.12, 1.12, 0.01), 0.070), 0.05);
    // Venae cavae entering the right atrium.
    d = smin(d, sd_cap(p, vec3f(-0.48, 0.60, 0.01), vec3f(-0.52, 1.26, 0.01), 0.086), 0.06);
    d = smin(d, sd_cap(p, vec3f(-0.46, 0.46, 0.01), vec3f(-0.58, 0.08, 0.01), 0.082), 0.06);
    // Pulmonary veins entering the left atrium.
    d = smin(d, sd_cap(p, vec3f(0.50, 0.66, 0.01), vec3f(0.80, 0.84, 0.01), 0.055), 0.04);
    d = smin(d, sd_cap(p, vec3f(0.50, 0.56, 0.01), vec3f(0.80, 0.34, 0.01), 0.055), 0.04);
    return d;
}

fn flow_tubes_inner(p: vec3f) -> f32 {
    var d = sd_cap(p, vec3f(0.14, 0.28, 0.01), vec3f(0.16, 1.16, 0.01), 0.064);
    d = smin(d, sd_cap(p, vec3f(0.16, 1.13, 0.01), vec3f(0.34, 1.32, 0.01), 0.054), 0.04);
    d = smin(d, sd_cap(p, vec3f(0.20, 1.24, 0.01), vec3f(0.20, 1.50, 0.01), 0.026), 0.03);
    d = smin(d, sd_cap(p, vec3f(-0.05, 0.27, 0.01), vec3f(-0.10, 0.92, 0.01), 0.062), 0.05);
    d = smin(d, sd_cap(p, vec3f(-0.10, 0.90, 0.01), vec3f(-0.36, 1.16, 0.01), 0.044), 0.04);
    d = smin(d, sd_cap(p, vec3f(-0.10, 0.90, 0.01), vec3f(0.12, 1.12, 0.01), 0.042), 0.04);
    d = smin(d, sd_cap(p, vec3f(-0.48, 0.60, 0.01), vec3f(-0.52, 1.26, 0.01), 0.057), 0.05);
    d = smin(d, sd_cap(p, vec3f(-0.46, 0.46, 0.01), vec3f(-0.58, 0.08, 0.01), 0.053), 0.05);
    d = smin(d, sd_cap(p, vec3f(0.50, 0.66, 0.01), vec3f(0.80, 0.84, 0.01), 0.033), 0.03);
    d = smin(d, sd_cap(p, vec3f(0.50, 0.56, 0.01), vec3f(0.80, 0.34, 0.01), 0.033), 0.03);
    return d;
}

fn flow_cell_point(k: i32, u: f32, f: f32) -> vec3f {
    let t = sat(u);
    var c = vec3f(0.0);
    if (k == 0) {
        // Right heart fill: cava -> right atrium -> tricuspid -> right ventricle.
        let a = vec3f(-0.50, 1.12, 0.0);
        let b = vec3f(-0.46, 0.62, 0.0);
        let cc = vec3f(-0.335, 0.19, 0.0);
        let d = vec3f(-0.31, -0.10, 0.0);
        let e = vec3f(-0.24, -0.43, 0.0);
        let q = t * 4.0;
        if (q < 1.0) { c = mix(a, b, smoothstep(0.0, 1.0, q)); }
        else if (q < 2.0) { c = mix(b, cc, smoothstep(0.0, 1.0, q - 1.0)); }
        else if (q < 3.0) { c = mix(cc, d, smoothstep(0.0, 1.0, q - 2.0)); }
        else { c = mix(d, e, smoothstep(0.0, 1.0, q - 3.0)); }
    } else if (k == 1) {
        // Right heart ejection: right ventricle -> pulmonary valve -> pulmonary trunk.
        let a = vec3f(-0.22, -0.40, 0.0);
        let b = vec3f(-0.10, -0.04, 0.0);
        let cc = vec3f(-0.05, 0.23, 0.0);
        let d = vec3f(-0.09, 0.64, 0.0);
        let e = vec3f(-0.18, 1.08, 0.0);
        let q = t * 4.0;
        if (q < 1.0) { c = mix(a, b, smoothstep(0.0, 1.0, q)); }
        else if (q < 2.0) { c = mix(b, cc, smoothstep(0.0, 1.0, q - 1.0)); }
        else if (q < 3.0) { c = mix(cc, d, smoothstep(0.0, 1.0, q - 2.0)); }
        else { c = mix(d, e, smoothstep(0.0, 1.0, q - 3.0)); }
    } else if (k == 2) {
        // Left heart fill: pulmonary veins -> left atrium -> mitral valve -> left ventricle.
        let a = vec3f(0.74, 0.76, 0.0);
        let b = vec3f(0.44, 0.62, 0.0);
        let cc = vec3f(0.32, 0.20, 0.0);
        let d = vec3f(0.32, -0.08, 0.0);
        let e = vec3f(0.27, -0.42, 0.0);
        let q = t * 4.0;
        if (q < 1.0) { c = mix(a, b, smoothstep(0.0, 1.0, q)); }
        else if (q < 2.0) { c = mix(b, cc, smoothstep(0.0, 1.0, q - 1.0)); }
        else if (q < 3.0) { c = mix(cc, d, smoothstep(0.0, 1.0, q - 2.0)); }
        else { c = mix(d, e, smoothstep(0.0, 1.0, q - 3.0)); }
    } else if (k == 3) {
        // Left heart ejection: left ventricle -> aortic valve -> aorta.
        let a = vec3f(0.27, -0.40, 0.0);
        let b = vec3f(0.18, -0.03, 0.0);
        let cc = vec3f(0.14, 0.24, 0.0);
        let d = vec3f(0.15, 0.68, 0.0);
        let e = vec3f(0.16, 1.14, 0.0);
        let q = t * 4.0;
        if (q < 1.0) { c = mix(a, b, smoothstep(0.0, 1.0, q)); }
        else if (q < 2.0) { c = mix(b, cc, smoothstep(0.0, 1.0, q - 1.0)); }
        else if (q < 3.0) { c = mix(cc, d, smoothstep(0.0, 1.0, q - 2.0)); }
        else { c = mix(d, e, smoothstep(0.0, 1.0, q - 3.0)); }
    } else {
        // Alveolar capillary bed: blue cells enter on the left, red cells leave on the right.
        let x = mix(-0.88, 0.88, t);
        c = vec3f(x, -0.22 + 0.025 * sin(x * 5.2 + f * 1.7), -0.02);
    }
    // A small lateral wobble keeps cells from reading as a rigid string.
    let perp = vec3f(-sin(t * 6.283 + f), cos(t * 6.283 + f), 0.0);
    let off = 0.015 * perp;
    return c + select(off, vec3f(0.0), k == 4);
}

fn flow_cells(p: vec3f, k: i32, count: i32, speed: f32, first_id: i32, second_id: i32, exchange: bool) -> vec2f {
    var best = vec2f(1e9, 0.0);
    // Most rays miss the central vessels entirely; skip the particle loop there.
    if (length(p - vec3f(0.0, 0.32, 0.0)) > 1.9) { return best; }
    let ph = fract(T() / 0.95);
    let systole = beat();
    let diastole = 1.0 - systole;
    for (var j = cz(); j < count; j++) {
        let f = f32(j);
        let u = fract(ph * speed + f / f32(count) + 0.17 * f32(k + 1));
        var c = flow_cell_point(k, u, f + 0.4 * f32(k));
        var radius = 0.040;
        if (exchange) {
            // Exchange happens across the central half of the capillary.
        } else if (k == 0 || k == 2) {
            // Inlet paths pass the atrioventricular valve only in diastole.
            let near = smoothstep(0.30, 0.42, u) * (1.0 - smoothstep(0.58, 0.70, u));
            radius *= mix(1.0, 0.10, near * (1.0 - diastole));
        } else {
            // Outlet paths pass the semilunar valve only in systole.
            let near = smoothstep(0.26, 0.40, u) * (1.0 - smoothstep(0.62, 0.76, u));
            radius *= mix(1.0, 0.10, near * (1.0 - systole));
        }
        let cell = sd_rbc(p - c, radius);
        var id = first_id;
        if (exchange) { id = select(first_id, second_id, u > 0.55); }
        best = U2(best, vec2f(cell, f32(id)));
    }
    return best;
}

fn blood_heart(p: vec3f, mode: i32) -> vec2f {
    let ph = fract(T() / 0.95);
    let open_av = 1.0 - beat();
    let open_out = beat();
    // Central outflow channels connect each ventricle to its semilunar root.
    var cav = min(heart_cavity(p), flow_tubes_inner(p));
    cav = smin(cav, sd_cap(p, vec3f(0.26, -0.10, -0.02), vec3f(0.14, 0.30, 0.01), 0.080), 0.05);
    cav = smin(cav, sd_cap(p, vec3f(-0.18, -0.10, -0.02), vec3f(-0.05, 0.29, 0.01), 0.074), 0.05);
    let outer = min(heart_outer(p), flow_tubes_outer(p));
    var wall = smax(heart_outer(p), -cav, 0.025);
    let tube = smax(flow_tubes_outer(p), -cav, 0.010);
    var s = U2(vec2f(wall, select(1.0, 3.0, -cav > heart_outer(p))), vec2f(tube, 7.0));
    // Cut away the front half to expose all four chambers and the opened great vessels.
    let cut = p.z - 0.02;
    if (cut > s.x) { s = vec2f(cut, 2.0); }

    var inner = vec2f(1e9, 0.0);
    // Mitral valve: two leaflets hinged at the left atrioventricular ring.
    let mh0 = vec3f(0.20, 0.20, -0.055);
    let mh1 = vec3f(0.44, 0.20, -0.055);
    let mdir0 = av_dir(-1.0, open_av);
    let mdir1 = av_dir(1.0, open_av);
    inner = U2(inner, vec2f(flap_sdf(p, mh0, mdir0, 0.14, 0.155, 0.024, 0.074), 32.0));
    inner = U2(inner, vec2f(flap_sdf(p, mh1, mdir1, 0.14, 0.155, 0.024, 0.074), 32.0));
    // Tricuspid valve.
    let th0 = vec3f(-0.45, 0.19, -0.055);
    let th1 = vec3f(-0.22, 0.19, -0.055);
    let tdir0 = av_dir(-1.0, open_av);
    let tdir1 = av_dir(1.0, open_av);
    inner = U2(inner, vec2f(flap_sdf(p, th0, tdir0, 0.14, 0.155, 0.024, 0.074), 31.0));
    inner = U2(inner, vec2f(flap_sdf(p, th1, tdir1, 0.14, 0.155, 0.024, 0.074), 31.0));
    // Annular collars span between the hinges and reach fixed anchors inside
    // the chamber walls, so neither valve can float across the cycle.
    var mcollar = sd_ell(p - vec3f(0.32, 0.205, -0.04), vec3f(0.145, 0.025, 0.032));
    mcollar = min(mcollar, sd_cap(p, mh0, vec3f(0.132, 0.20, -0.055), 0.025));
    mcollar = min(mcollar, sd_cap(p, mh1, vec3f(0.472, 0.20, -0.055), 0.024));
    inner = U2(inner, vec2f(mcollar, 32.0));
    var tcollar = sd_ell(p - vec3f(-0.335, 0.195, -0.04), vec3f(0.14, 0.025, 0.032));
    tcollar = min(tcollar, sd_cap(p, th0, vec3f(-0.543, 0.19, -0.055), 0.025));
    tcollar = min(tcollar, sd_cap(p, th1, vec3f(-0.082, 0.19, -0.055), 0.025));
    inner = U2(inner, vec2f(tcollar, 31.0));
    // Aortic semilunar cusps.
    let ah0 = vec3f(0.065, 0.24, 0.01);
    let ah1 = vec3f(0.215, 0.24, 0.01);
    let adir0 = out_dir(-1.0, open_out);
    let adir1 = out_dir(1.0, open_out);
    inner = U2(inner, vec2f(flap_sdf(p, ah0, adir0, 0.065, 0.078, 0.022, 0.062), 34.0));
    inner = U2(inner, vec2f(flap_sdf(p, ah1, adir1, 0.065, 0.078, 0.022, 0.062), 34.0));
    // Pulmonary semilunar cusps.
    let ph0 = vec3f(-0.125, 0.23, 0.01);
    let ph1 = vec3f(0.025, 0.23, 0.01);
    let pdir0 = out_dir(-1.0, open_out);
    let pdir1 = out_dir(1.0, open_out);
    inner = U2(inner, vec2f(flap_sdf(p, ph0, pdir0, 0.065, 0.078, 0.022, 0.060), 33.0));
    inner = U2(inner, vec2f(flap_sdf(p, ph1, pdir1, 0.065, 0.078, 0.022, 0.060), 33.0));
    // Root rings.
    inner = U2(inner, vec2f(sd_torus(p - vec3f(0.14, 0.24, 0.01), 0.073, 0.012), 34.0));
    inner = U2(inner, vec2f(sd_torus(p - vec3f(-0.05, 0.23, 0.01), 0.073, 0.012), 33.0));

    // Papillary muscles rooted deep in the ventricular wall (no floating bases).
    let squeeze = beat();
    let pm_l1_base = vec3f(0.30, -1.01, -0.06);
    let pm_l2_base = vec3f(0.16, -0.96, -0.10);
    let pm_r_base = vec3f(-0.30, -0.86, -0.08);
    let pm_l1_top = vec3f(0.34, -0.27 + 0.05 * squeeze, -0.06);
    let pm_l2_top = vec3f(0.21, -0.25 + 0.05 * squeeze, -0.06);
    let pm_r_top = vec3f(-0.30, -0.24 + 0.04 * squeeze, -0.07);
    inner = U2(inner, vec2f(sd_cone_cap(p, pm_l1_base, pm_l1_top, 0.075, 0.028), 6.0));
    inner = U2(inner, vec2f(sd_cone_cap(p, pm_l2_base, pm_l2_top, 0.068, 0.026), 6.0));
    inner = U2(inner, vec2f(sd_cone_cap(p, pm_r_base, pm_r_top, 0.068, 0.026), 6.0));
    // Chordae: each strand starts inside the muscle tip and ends exactly on a leaflet edge.
    for (var k = cz(); k < 2; k++) {
        let zoff = select(-0.045, 0.045, k == 1);
        let tip_l1 = av_tip(mh0, -1.0, open_av, zoff);
        let tip_l2 = av_tip(mh1, 1.0, open_av, zoff);
        let tip_r1 = av_tip(th0, -1.0, open_av, zoff);
        let tip_r2 = av_tip(th1, 1.0, open_av, zoff);
        inner = U2(inner, vec2f(sd_cap(p, pm_l1_top, tip_l1, 0.0065), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm_l2_top, tip_l2, 0.0065), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm_l1_top, tip_l2, 0.0055), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm_l2_top, tip_l1, 0.0055), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm_r_top, tip_r1, 0.0060), 5.0));
        inner = U2(inner, vec2f(sd_cap(p, pm_r_top, tip_r2, 0.0060), 5.0));
    }

    // Moving blood cells. Focused scenes show one route with more cells; the overview
    // shows all four streams together.
    if (mode == 0 || mode == 6) {
        inner = U2(inner, flow_cells(p, 0, 3, 0.75, 25, 25, false));
        inner = U2(inner, flow_cells(p, 1, 3, 0.75, 25, 25, false));
        inner = U2(inner, flow_cells(p, 2, 3, 0.75, 26, 26, false));
        inner = U2(inner, flow_cells(p, 3, 3, 0.75, 26, 26, false));
    } else if (mode == 1) {
        inner = U2(inner, flow_cells(p, 0, 6, 0.82, 25, 25, false));
    } else if (mode == 2) {
        inner = U2(inner, flow_cells(p, 1, 6, 0.82, 25, 25, false));
    } else if (mode == 4) {
        inner = U2(inner, flow_cells(p, 2, 6, 0.82, 26, 26, false));
    } else if (mode == 5) {
        inner = U2(inner, flow_cells(p, 3, 6, 0.82, 26, 26, false));
    }
    inner.x = max(inner.x, cut);
    return U2(s, inner);
}

fn scene_blood_lungs(p: vec3f) -> vec2f {
    let cut = p.z - 0.045;
    let centre = vec3f(0.0, 0.24, 0.0);
    // Opened alveolar sac with a thin capillary running across its floor.
    let sac = length(p - centre) - 0.62;
    var wall = max(abs(sac) - 0.045, cut);
    var s = vec2f(wall, 28.0);
    // Capillary: outer tube minus lumen.
    let a = vec3f(-1.02, -0.22, -0.02);
    let b = vec3f(1.02, -0.22, -0.02);
    let outer = sd_cap(p, a, b, 0.112);
    let lumen = sd_cap(p, a, b, 0.072);
    s = U2(s, vec2f(max(max(outer, -lumen), cut), 29.0));
    // Alveolar epithelial floor behind the capillary.
    s = U2(s, vec2f(max(sac + 0.10, -cut), 28.0));
    // Moving red cells exchange oxygen in the middle of the capillary.
    var inner = flow_cells(p, 4, 6, 0.55, 25, 26, true);
    // Oxygen dots cross the alveolar-capillary membrane.
    for (var j = cz(); j < 4; j++) {
        let f = f32(j);
        let cycle = fract(T() * 0.42 + f * 0.23);
        let x = -0.56 + f * 0.37 + 0.07 * sin(T() * 0.8 + f * 2.1);
        let y = mix(0.10, -0.13, smoothstep(0.0, 0.86, cycle));
        let dot = sd_sphere(p - vec3f(x, y, 0.012 + 0.03 * sin(f)), 0.026);
        inner = U2(inner, vec2f(dot, 30.0));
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
        case 31: { return matb(vec3f(0.78, 0.46, 0.42) * (0.9 + 0.16 * grain), 0.66, 0.86, 0.16, 22.0); }
        case 32: { return matb(vec3f(0.84, 0.58, 0.53) * (0.9 + 0.16 * grain), 0.66, 0.9, 0.16, 22.0); }
        case 33: { return matb(vec3f(0.76, 0.64, 0.64) * (0.9 + 0.14 * grain), 0.68, 0.72, 0.18, 26.0); }
        case 34: { return matb(vec3f(0.88, 0.72, 0.63) * (0.9 + 0.14 * grain), 0.68, 0.72, 0.18, 26.0); }
        default: { return mat(vec3f(0.6, 0.2, 0.2), 0.5, 0.5); }
    }
}
