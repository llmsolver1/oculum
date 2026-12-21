// Total knee arthroplasty step-through. Right knee, anterior view: medial is +x,
// lateral (fibula) is -x, anterior is +z, superior is +y. The model is an
// educational composite of common modern practice, not a surgical plan.
// Material ids: 1 skin, 2 fat, 3 muscle, 4 capsule/retinaculum, 5 tendon,
// 6 ligament, 7 meniscus, 8 cartilage, 9 cortical bone, 10 cut cancellous bone,
// 11 marrow/blood, 12 artery, 13 vein, 14 nerve, 15 femoral component,
// 16 tibial tray, 17 polyethylene insert, 18 patellar button, 19 bone cement,
// 20 stainless instrument, 21 cutting guide, 22 navigation/robotic overlay,
// 23 tracker array, 24 tourniquet cuff/drape, 25 saw blade, 26 scar.

fn pair(d: f32, id: i32) -> vec2f { return vec2f(d, f32(id)); }

fn cut_pair(s: vec2f, plane: f32, id: f32) -> vec2f {
    if (plane > s.x) { return vec2f(plane, id); }
    return s;
}
fn sub_pair(s: vec2f, cut: f32, id: f32) -> vec2f {
    if (-cut > s.x) { return vec2f(-cut, id); }
    return s;
}
fn band(p: vec3f, a: vec3f, b: vec3f, r: f32) -> f32 {
    return sd_cap(p, a, b, r);
}
// Everted patella: rotated 180 deg about its vertical axis so the articular
// surface/cut faces the anterior camera during approach and preparation steps.
fn patella_angle(stage: i32) -> f32 { return select(0.0, 3.14159265, stage >= 3 && stage <= 10); }
// Surgical window opening: the skin, fat and muscle flaps are pulled apart
// progressively for exposure and released again at closure. This drives the
// visible soft-tissue displacement around the retractors.
fn retract_open(stage: i32) -> f32 {
    if (stage <= 2) { return 0.0; }
    if (stage == 3) { return 0.28; }
    if (stage >= 4 && stage <= 10) { return 1.0; }
    if (stage == 11) { return 0.92; }
    if (stage == 12) { return 0.84; }
    if (stage == 13) { return 0.48; }
    return 0.0;
}
fn pat_local(q: vec3f, ang: f32) -> vec3f {
    let xz = rot(-ang) * vec2f(q.x, q.z);
    return vec3f(xz.x, q.y, xz.y);
}
// Distal femoral anterior/chamfer envelope: z limit as a function of y.
fn fem_front_lim(y: f32) -> f32 {
    return 0.085 + clamp((y + 0.20) * 0.70, 0.0, 0.106);
}
// Finite slab aligned to a direction in the sagittal (y,z) plane. The
// slab normal is (-dir_z, dir_y); used for chamfer cement/component shells.
fn slab_yz(p: vec3f, c: vec3f, dy: f32, dz: f32, hx: f32, hl: f32, ht: f32, r: f32) -> f32 {
    let qy = p.y - c.y;
    let qz = p.z - c.z;
    let along = qy * dy + qz * dz;
    let perp = -qy * dz + qz * dy;
    return sd_box(vec3f(p.x - c.x, along, perp), vec3f(hx, hl, ht), r);
}
// Anterior skin surface (x=0) including the patellar prominence, matching
// skin_volume(); used to seat scar, staples and educational overlay on skin.
fn skin_front(y: f32) -> f32 {
    let dy = y + 0.02;
    var z = 0.0;
    if (abs(dy) < 0.35) {
        z = max(z, 0.01 + 0.335 * sqrt(max(1.0 - (dy / 0.35) * (dy / 0.35), 0.0)));
    }
    if (abs(dy) < 0.28) {
        z = max(z, 0.26 + 0.215 * sqrt(max(1.0 - (dy / 0.28) * (dy / 0.28), 0.0)));
    }
    let dj = y + 0.13;
    if (abs(dj) < 0.56) {
        z = max(z, 0.08 + 0.31 * sqrt(max(1.0 - (dj / 0.56) * (dj / 0.56), 0.0)));
    }
    let ht = clamp((1.88 - y) / 1.69, 0.0, 1.0);
    z = max(z, mix(-0.01, 0.0, ht) + mix(0.255, 0.295, ht));
    let hb = clamp((-0.32 - y) / 1.58, 0.0, 1.0);
    z = max(z, mix(-0.03, -0.02, hb) + mix(0.25, 0.185, hb));
    return z;
}
fn surface_axis(p: vec3f) -> f32 {
    let ys = array<f32, 9>(1.82, 0.60, 0.30, 0.15, 0.0, -0.15, -0.30, -0.60, -1.82);
    var d = 1e9;
    for (var k = cz(); k < 8; k++) {
        let ya = ys[k];
        let yb = ys[k + 1];
        let a = vec3f(0.0, ya, skin_front(ya) + 0.007);
        let b = vec3f(0.0, yb, skin_front(yb) + 0.007);
        d = min(d, band(p, a, b, 0.0055));
    }
    return d;
}

// ---------------------------------------------------------------- bones
fn femur_raw(p: vec3f) -> vec2f {
    // Shaft, distal metaphysis, medial (+x) and lateral (-x) condyles.
    var d = sd_cone_cap(p, vec3f(0.0, 1.88, -0.01), vec3f(0.0, 0.22, 0.0), 0.145, 0.20);
    d = smin(d, sd_ell(p - vec3f(0.0, 0.04, 0.0), vec3f(0.335, 0.27, 0.285)), 0.12);
    let medial = sd_ell(p - vec3f(0.205, -0.10, -0.02), vec3f(0.205, 0.20, 0.305));
    let lateral = sd_ell(p - vec3f(-0.205, -0.10, -0.02), vec3f(0.195, 0.20, 0.295));
    d = smin(d, smin(medial, lateral, 0.075), 0.10);
    // Intercondylar notch and anterior trochlear groove.
    d = smax(d, -sd_ell(p - vec3f(0.0, -0.225, -0.125), vec3f(0.083, 0.17, 0.21)), 0.035);
    d = smax(d, -sd_ell(p - vec3f(0.0, 0.02, 0.305), vec3f(0.062, 0.25, 0.10)), 0.035);
    return pair(d, 9);
}
fn femur_cartilage(p: vec3f) -> f32 {
    let medial = sd_ell(p - vec3f(0.205, -0.10, -0.02), vec3f(0.219, 0.214, 0.319));
    let lateral = sd_ell(p - vec3f(-0.205, -0.10, -0.02), vec3f(0.209, 0.226, 0.309));
    var d = smin(medial, lateral, 0.07);
    // Only the lower articular condyles carry a hyaline cap.
    d = max(d, p.y + 0.015);
    // Focal full-thickness medial weight-bearing defect exposes underlying bone.
    d = smax(d, -sd_ell(p - vec3f(0.215, -0.292, 0.055), vec3f(0.075, 0.042, 0.115)), 0.018);
    d = smax(d, -sd_ell(p - vec3f(0.0, -0.225, -0.125), vec3f(0.083, 0.17, 0.21)), 0.03);
    return d;
}
fn tibia_raw(p: vec3f) -> vec2f {
    var d = sd_ell(p - vec3f(0.0, -0.445, 0.0), vec3f(0.39, 0.09, 0.275));
    d = smin(d, sd_cone_cap(p, vec3f(0.0, -0.47, 0.0), vec3f(0.0, -1.92, -0.01), 0.155, 0.105), 0.055);
    d = smin(d, sd_ell(p - vec3f(0.0, -0.585, 0.215), vec3f(0.055, 0.09, 0.048)), 0.04);
    return pair(d, 9);
}
fn tibia_cartilage(p: vec3f) -> f32 {
    // Medial plateau cartilage is thinner and sits slightly closer to the femur,
    // reproducing medial joint-space narrowing; a focal defect exposes bone.
    let medial = sd_ell(p - vec3f(0.185, -0.344, -0.015), vec3f(0.165, 0.013, 0.215));
    let lateral = sd_ell(p - vec3f(-0.185, -0.350, -0.015), vec3f(0.16, 0.013, 0.205));
    var d = smin(medial, lateral, 0.035);
    d = smax(d, -sd_ell(p - vec3f(0.195, -0.335, 0.035), vec3f(0.085, 0.022, 0.125)), 0.015);
    return d;
}
fn fibula_raw(p: vec3f) -> vec2f {
    var d = sd_ell(p - vec3f(-0.365, -0.385, -0.055), vec3f(0.06, 0.095, 0.065));
    d = smin(d, sd_cone_cap(p, vec3f(-0.365, -0.42, -0.045), vec3f(-0.365, -1.86, -0.02), 0.048, 0.032), 0.04);
    return pair(d, 9);
}
fn patella_center(stage: i32) -> vec3f {
    var shift = vec3f(0.0, 0.0, 0.0);
    if (stage >= 3 && stage <= 10) {
        // Everted/subluxated laterally but still tethered by the extensor chain.
        let glide = 0.008 * sin(T() * 1.6);
        shift = vec3f(-0.235 + glide, -0.03, -0.025);
    }
    if (stage == 11) {
        // Trial tracking sweep.
        shift = vec3f(0.018 * sin(T() * 1.2), 0.0, 0.0);
    }
    return vec3f(0.0, -0.01, 0.325) + shift;
}
fn patella_bone(p: vec3f, c: vec3f, ang: f32) -> f32 {
    let q = pat_local(p - c, ang);
    // Native thickness about 22 mm with a ridged anterior surface.
    var d = sd_ell(q, vec3f(0.16, 0.21, 0.112));
    d = smin(d, sd_ell(q - vec3f(0.035, 0.01, 0.070), vec3f(0.13, 0.175, 0.054)), 0.025);
    return d;
}

// ---------------------------------------------------------------- soft tissues
fn skin_volume(p: vec3f) -> f32 {
    var d = sd_cone_cap(p, vec3f(0.0, 1.88, -0.01), vec3f(0.0, 0.19, 0.0), 0.255, 0.295);
    d = smin(d, sd_ell(p - vec3f(0.0, -0.02, 0.01), vec3f(0.405, 0.35, 0.335)), 0.11);
    // Bulky anterior/lateral knee envelope covers the patella, extensor
    // mechanism and final components when the skin is closed.
    d = smin(d, sd_ell(p - vec3f(0.0, -0.13, 0.08), vec3f(0.42, 0.56, 0.31)), 0.10);
    d = smin(d, sd_ell(p - vec3f(0.0, -0.02, 0.26), vec3f(0.215, 0.28, 0.215)), 0.09);
    d = smin(d, sd_cone_cap(p, vec3f(0.0, -0.32, -0.03), vec3f(0.0, -1.90, -0.02), 0.25, 0.185), 0.10);
    return d;
}
fn skin_carve(p: vec3f, stage: i32) -> f32 {
    if (stage == 0) {
        // Anterior cutaway window for the intact arthritic knee.
        return sd_ell(p - vec3f(0.0, 0.0, 0.47), vec3f(0.205, 0.27, 0.19));
    }
    if (stage == 1 || stage == 2) {
        return sd_ell(p - vec3f(0.0, 0.0, 0.47), vec3f(0.235, 0.31, 0.19));
    }
    let open = retract_open(stage);
    if (stage == 3) {
        // Midline anterior skin incision; the lips begin to part slightly.
        return sd_cap(p, vec3f(0.0, 0.49, 0.385), vec3f(0.0, -0.58, 0.37), 0.075 + 0.065 * open);
    }
    if (stage >= 4 && stage <= 13) {
        // Retracted surgical window through skin and subcutaneous fat: widen
        // the opening as the flaps are pulled apart by the retractors.
        let r = mix(0.155, 0.262, open);
        return sd_cap(p, vec3f(0.0, 0.56, 0.36), vec3f(0.0, -0.70, 0.34), r);
    }
    return 1000.0;
}
fn soft_layers(p: vec3f, stage: i32) -> vec2f {
    let env = skin_volume(p);
    let carve = skin_carve(p, stage);
    let skin = abs(env + 0.012) - 0.011;
    let skin_cut = max(skin, -carve);
    let fat = abs(env + 0.040) - 0.020;
    let fat_cut = max(fat, -(carve - 0.012));
    var s = vec2f(skin_cut, 1.0);
    s = U2(s, vec2f(fat_cut, 2.0));
    // The knee capsule surrounds the joint, opened according to the exposure step.
    let capsule = abs(sd_ell(p - vec3f(0.0, -0.06, 0.0), vec3f(0.385, 0.33, 0.30)) + 0.01) - 0.012;
    var cap_keep = sd_ell(p - vec3f(0.0, -0.04, 0.34), vec3f(0.25, 0.30, 0.21));
    if (stage >= 4) {
        cap_keep = sd_cap(p, vec3f(0.0, 0.35, 0.30), vec3f(0.0, -0.48, 0.29), 0.235);
    }
    if (stage <= 4 || stage == 13) {
        s = U2(s, vec2f(max(capsule, -cap_keep), 4.0));
    }
    return s;
}
fn muscles(p: vec3f, open: f32) -> vec2f {
    var d = sd_ell(p - vec3f(0.0, 0.75, 0.16), vec3f(0.145, 0.34, 0.115));
    d = smin(d, sd_ell(p - vec3f(0.225, 0.63, 0.08), vec3f(0.14, 0.30, 0.125)), 0.07);
    d = smin(d, sd_ell(p - vec3f(-0.225, 0.63, 0.08), vec3f(0.14, 0.30, 0.125)), 0.07);
    d = smin(d, sd_ell(p - vec3f(0.18, 0.52, -0.16), vec3f(0.145, 0.35, 0.115)), 0.07);
    d = smin(d, sd_ell(p - vec3f(-0.18, 0.52, -0.16), vec3f(0.145, 0.35, 0.115)), 0.07);
    d = smin(d, sd_ell(p - vec3f(0.14, -0.72, -0.15), vec3f(0.135, 0.35, 0.12)), 0.07);
    d = smin(d, sd_ell(p - vec3f(-0.14, -0.72, -0.15), vec3f(0.135, 0.35, 0.12)), 0.07);
    // Vastus medialis / lateralis bellies framing the anterior wound. They are
    // displaced outward as the retractors open the surgical window, so the
    // red striated muscle moves and bulges beside the flaps.
    let pull = 0.085 * open;
    let sway = 0.006 * open * sin(T() * 1.4 + p.y * 3.0);
    let vm = p - vec3f(0.315 + pull + sway, 0.36, 0.16 + 0.02 * open);
    let vl = p - vec3f(-0.315 - pull - sway, 0.36, 0.16 + 0.02 * open);
    d = smin(d, sd_ell(vm, vec3f(0.135, 0.42, 0.145)), 0.07);
    d = smin(d, sd_ell(vl, vec3f(0.135, 0.42, 0.145)), 0.07);
    // Distal muscle bellies near the tibial attachment shift slightly with the release.
    d = smin(d, sd_ell(p - vec3f(0.155 + 0.035 * open, -0.78, -0.05), vec3f(0.115, 0.34, 0.115)), 0.08);
    d = smin(d, sd_ell(p - vec3f(-0.155 - 0.035 * open, -0.78, -0.05), vec3f(0.115, 0.34, 0.115)), 0.08);
    return pair(d, 3);
}
fn vessels_and_nerves(p: vec3f) -> vec2f {
    var s = vec2f(1e9, 0.0);
    // Popliteal triad behind the knee capsule, attached above and below.
    s = U2(s, vec2f(sd_cone_cap(p, vec3f(0.07, 1.85, -0.215), vec3f(0.045, -1.85, -0.19), 0.024, 0.017), 12.0));
    s = U2(s, vec2f(sd_cone_cap(p, vec3f(0.105, 1.85, -0.235), vec3f(0.08, -1.85, -0.21), 0.030, 0.021), 13.0));
    s = U2(s, vec2f(sd_cone_cap(p, vec3f(-0.02, 1.85, -0.245), vec3f(-0.045, -1.85, -0.22), 0.020, 0.012), 14.0));
    // Common peroneal nerve winds around the fibular neck.
    s = U2(s, vec2f(band(p, vec3f(-0.045, -0.27, -0.225), vec3f(-0.31, -0.33, -0.115), 0.010), 14.0));
    s = U2(s, vec2f(band(p, vec3f(-0.31, -0.33, -0.115), vec3f(-0.405, -0.53, -0.055), 0.010), 14.0));
    // Genicular branches wrap the capsule margins.
    s = U2(s, vec2f(band(p, vec3f(0.045, -0.20, -0.20), vec3f(0.265, 0.030, 0.155), 0.006), 12.0));
    s = U2(s, vec2f(band(p, vec3f(-0.02, -0.20, -0.20), vec3f(-0.255, 0.030, 0.150), 0.006), 12.0));
    s = U2(s, vec2f(band(p, vec3f(0.05, -0.29, -0.18), vec3f(0.240, -0.420, 0.145), 0.005), 12.0));
    return s;
}
fn meniscus_side(p: vec3f, side: f32, trim: f32) -> f32 {
    // Seated into the tibial articular cartilage and inside the plateau rim.
    var q = p - vec3f(side * 0.185, -0.326, -0.025);
    q.y *= 2.0;
    var d = sd_torus(q, 0.128, 0.031) / 2.0;
    // Outer rim stays attached; central portion can be trimmed in the exposure step.
    d = max(d, -sd_ell(p - vec3f(side * 0.185, -0.326, -0.08), vec3f(0.095 * trim + 0.01, 0.07, 0.11)));
    return d;
}
fn extensor_and_ligaments(p: vec3f, stage: i32, patella: vec3f) -> vec2f {
    var s = vec2f(1e9, 0.0);
    // Extensor mechanism: patella is tethered to both quadriceps and tibial tuberosity.
    let lower = patella + vec3f(0.0, -0.195, 0.015);
    let upper = patella + vec3f(0.0, 0.195, 0.005);
    let tuberosity = vec3f(0.0, -0.585, 0.225);
    let quad_anchor = vec3f(0.0, 0.79, 0.105);
    s = U2(s, vec2f(sd_cone_cap(p, lower, tuberosity, 0.030, 0.026), 5.0));
    s = U2(s, vec2f(sd_cone_cap(p, upper, quad_anchor, 0.032, 0.036), 5.0));
    // Patellar retinacula attach to the condylar margins.
    s = U2(s, vec2f(band(p, patella + vec3f(0.145, -0.02, 0.0), vec3f(0.31, -0.35, 0.08), 0.013), 4.0));
    s = U2(s, vec2f(band(p, patella + vec3f(-0.145, -0.02, 0.0), vec3f(-0.30, -0.35, 0.075), 0.013), 4.0));
    // Collateral ligaments span femur to tibia/fibula; each anchor sits inside
    // bone cortex. The MCL stays continuous throughout: balancing uses a graded
    // sleeve/pie-crust lengthening rather than detaching the ligament.
    let mcl_r = select(0.024, 0.021, stage == 9 || stage == 10 || stage == 11);
    s = U2(s, vec2f(band(p, vec3f(0.33, -0.035, 0.0), vec3f(0.355, -0.445, 0.015), mcl_r), 6.0));
    s = U2(s, vec2f(band(p, vec3f(-0.355, -0.04, -0.02), vec3f(-0.375, -0.36, -0.055), 0.020), 6.0));
    s = U2(s, vec2f(band(p, vec3f(-0.30, -0.02, 0.145), vec3f(-0.15, -0.43, -0.13), 0.019), 5.0));
    s = U2(s, vec2f(band(p, vec3f(-0.33, 0.68, 0.08), vec3f(-0.245, -0.44, 0.175), 0.025), 5.0));
    // Cruciates: retained during exposure, resected for the default PS pathway.
    if (stage <= 3) {
        s = U2(s, vec2f(band(p, vec3f(0.06, -0.325, 0.10), vec3f(-0.065, -0.065, -0.04), 0.023), 6.0));
        s = U2(s, vec2f(band(p, vec3f(-0.05, -0.35, -0.145), vec3f(0.085, -0.08, -0.065), 0.025), 6.0));
    } else {
        // Short attached footprints (ACL resected; PCL resected in the PS teaching path).
        s = U2(s, vec2f(sd_cap(p, vec3f(0.06, -0.325, 0.10), vec3f(0.045, -0.298, 0.085), 0.021), 6.0));
        s = U2(s, vec2f(sd_cap(p, vec3f(-0.05, -0.35, -0.145), vec3f(-0.045, -0.325, -0.13), 0.022), 6.0));
    }
    // Fat pad behind the patellar tendon, only while the joint is not yet cleared.
    if (stage <= 3) {
        let lob = 0.79 + 0.2 * noise3(p * 25.0);
        let fatpad = sd_ell(p - vec3f(0.0, -0.37, 0.20), vec3f(0.12, 0.115, 0.075)) + 0.015 * (lob - 0.8);
        s = U2(s, vec2f(fatpad, 2.0));
    }
    return s;
}

// ---------------------------------------------------------------- implants & instruments
fn femoral_component(p: vec3f) -> f32 {
    // Distal articular plate: 8 mm metal on a 2 mm cement layer below the
    // y=-0.20 cut, external surface at y=-0.30 (native distal condyle level).
    var d = sd_box(p - vec3f(0.0, -0.260, -0.040), vec3f(0.300, 0.040, 0.210), 0.022);
    d = smin(d, sd_ell(p - vec3f(0.200, -0.288, -0.035), vec3f(0.155, 0.012, 0.195)), 0.018);
    d = smin(d, sd_ell(p - vec3f(-0.200, -0.288, -0.035), vec3f(0.150, 0.012, 0.185)), 0.018);
    // Anterior chamfer and flange shell wrapping the prepared anterior femur.
    let ach = slab_yz(p, vec3f(0.0, -0.1392, 0.1593), 0.8192, 0.5734, 0.292, 0.098, 0.011, 0.006);
    d = smin(d, ach, 0.014);
    d = smin(d, sd_box(p - vec3f(0.0, 0.0807, 0.217), vec3f(0.285, 0.130, 0.011), 0.010), 0.014);
    // Posterior chamfer and posterior condylar flange.
    let pch = slab_yz(p, vec3f(0.0, -0.1711, -0.1843), 0.5868, -0.8097, 0.292, 0.088, 0.011, 0.006);
    d = smin(d, pch, 0.014);
    d = smin(d, sd_box(p - vec3f(0.0, -0.040, -0.264), vec3f(0.290, 0.062, 0.011), 0.009), 0.014);
    // Posterior-stabilised housing: hollow box with a transverse cam bar.
    let housing = sd_box(p - vec3f(0.0, -0.100, -0.010), vec3f(0.072, 0.101, 0.074), 0.010);
    d = smin(d, housing, 0.015);
    d = smax(d, -sd_box(p - vec3f(0.0, -0.094, -0.006), vec3f(0.052, 0.104, 0.056), 0.007), 0.006);
    d = smin(d, band(p, vec3f(-0.058, -0.112, -0.056), vec3f(0.058, -0.112, -0.056), 0.011), 0.007);
    // Trochlear groove relief on the anterior flange.
    d = smax(d, -sd_ell(p - vec3f(0.0, 0.050, 0.228), vec3f(0.045, 0.115, 0.032)), 0.015);
    return d;
}
fn femoral_cement(p: vec3f) -> f32 {
    // Visible 1.5-2 mm cement layer between bone cuts and implant inner surfaces.
    var d = sd_box(p - vec3f(0.0, -0.210, -0.040), vec3f(0.308, 0.010, 0.218), 0.016);
    d = smin(d, slab_yz(p, vec3f(0.0, -0.1286, 0.1441), 0.8192, 0.5734, 0.294, 0.096, 0.008, 0.005), 0.010);
    d = smin(d, sd_box(p - vec3f(0.0, 0.0807, 0.1985), vec3f(0.294, 0.130, 0.0075), 0.007), 0.010);
    d = smin(d, slab_yz(p, vec3f(0.0, -0.1561, -0.1734), 0.5868, -0.8097, 0.294, 0.086, 0.008, 0.005), 0.010);
    d = smin(d, sd_box(p - vec3f(0.0, -0.040, -0.2455), vec3f(0.294, 0.062, 0.0075), 0.007), 0.010);
    return d;
}
fn tibial_tray(p: vec3f) -> f32 {
    // 2.5 mm tray seated on the 2 mm tibial cement layer.
    var d = sd_box(p - vec3f(0.0, -0.4125, 0.0), vec3f(0.315, 0.0125, 0.205), 0.008);
    d = smin(d, sd_cone_cap(p, vec3f(0.0, -0.425, 0.0), vec3f(0.0, -0.565, 0.0), 0.048, 0.032), 0.02);
    return d;
}
fn tibial_cement(p: vec3f) -> f32 {
    return sd_box(p - vec3f(0.0, -0.435, 0.0), vec3f(0.328, 0.010, 0.218), 0.020);
}
fn poly_insert(p: vec3f) -> f32 {
    // 10 mm bearing with shallow medial/lateral dishes; top at y=-0.300.
    var d = sd_box(p - vec3f(0.0, -0.350, 0.0), vec3f(0.268, 0.050, 0.178), 0.018);
    d = smax(d, -sd_ell(p - vec3f(0.185, -0.287, -0.005), vec3f(0.115, 0.026, 0.115)), 0.012);
    d = smax(d, -sd_ell(p - vec3f(-0.185, -0.287, -0.005), vec3f(0.110, 0.026, 0.110)), 0.012);
    // PS post rises 13.5 mm above the insert and clears the cam in extension.
    d = smin(d, sd_box(p - vec3f(0.0, -0.2425, -0.015), vec3f(0.028, 0.0775, 0.034), 0.008), 0.010);
    return d;
}
fn patella_button(p: vec3f, c: vec3f, ang: f32) -> f32 {
    let q = pat_local(p - c, ang);
    // Slightly medialised (~1.5 mm) dome with two pegs entering the cut bone.
    let m = select(0.015, -0.015, ang > 1.0);
    var d = sd_ell(q - vec3f(m, 0.0, -0.058), vec3f(0.112, 0.122, 0.032));
    d = min(d, band(q, vec3f(m - 0.048, 0.022, -0.038), vec3f(m - 0.048, 0.022, 0.020), 0.014));
    d = min(d, band(q, vec3f(m + 0.048, -0.016, -0.038), vec3f(m + 0.048, -0.016, 0.020), 0.014));
    return d;
}
fn cutting_block(p: vec3f, centre: vec3f, half: vec3f) -> f32 {
    var d = sd_box(p - centre, half, 0.012);
    return d;
}
fn pin(p: vec3f, a: vec3f, b: vec3f) -> f32 { return band(p, a, b, 0.006); }

fn knee_scene(p: vec3f, stage: i32) -> vec2f {
    let surgery = stage >= 3 && stage <= 13;
    let cut_femur = stage >= 6;
    let cut_tibia = stage >= 8;
    let patella_c = patella_center(stage);
    let pang = patella_angle(stage);
    let trial = stage == 11;
    let final_implant = stage >= 12 && stage <= 15;
    let open = retract_open(stage);
    var s = vec2f(1e9, 0.0);

    // Bones with cartilage, resections and a thin kerf while a saw is cutting.
    var femur = femur_raw(p);
    femur = U2(femur, pair(femur_cartilage(p), 8));
    if (cut_femur) {
        // Distal femoral resection is performed in its own step (stage 6).
        femur = cut_pair(femur, -0.20 - p.y, 10.0);
    }
    if (stage >= 7) {
        // Four-in-one preparation: anterior flange, anterior chamfer, posterior
        // chamfer, posterior condyle and the central PS box.
        femur = cut_pair(femur, p.z - fem_front_lim(p.y), 10.0);
        femur = cut_pair(femur, -0.238 - p.z, 10.0);
        let p_chamfer = p.z + 0.10 + 1.38 * (p.y + 0.20);
        femur = cut_pair(femur, -p_chamfer, 10.0);
        let box = sd_box(p - vec3f(0.0, -0.10, -0.01), vec3f(0.069, 0.101, 0.073), 0.004);
        femur = sub_pair(femur, box, 10.0);
    }
    s = U2(s, femur);

    var tibia = tibia_raw(p);
    tibia = U2(tibia, pair(tibia_cartilage(p), 8));
    if (cut_tibia) {
        // 9 mm bone resection (neutral 0 deg slope in this PS model; CR paths often add 3-7 deg).
        tibia = cut_pair(tibia, p.y + 0.445, 10.0);
    }
    s = U2(s, tibia);

    // Fibula stays intact.
    s = U2(s, fibula_raw(p));
    // Medial marginal osteophytes are visible preoperatively and removed at exposure.
    if (stage <= 3) {
        let spur_f = sd_ell(p - vec3f(0.392, -0.135, 0.035), vec3f(0.052, 0.070, 0.062));
        let spur_t = sd_ell(p - vec3f(0.365, -0.378, 0.042), vec3f(0.050, 0.042, 0.066));
        s = U2(s, pair(smin(spur_f, spur_t, 0.03), 9));
    }

    // Patella and its resurfacing. Eversion exposes the articular face; the
    // flat cut leaves adequate bone and the button seats with pegs, slightly medialised.
    let patella = patella_bone(p, patella_c, pang);
    var pat = pair(patella, 9);
    let pl = pat_local(p - patella_c, pang);
    let pcart = sd_ell(pl - vec3f(0.0, 0.0, -0.035), vec3f(0.142, 0.188, 0.05));
    if (stage >= 10) {
        pat = U2(pat, pair(pcart, 8));
        pat = cut_pair(pat, -0.025 - pl.z, 10.0);
        pat = U2(pat, pair(patella_button(p, patella_c, pang), 18));
    } else {
        pat = U2(pat, pair(pcart, 8));
    }
    s = U2(s, pat);

    // Menisci stay attached to the tibial rim; trimmed in step 4 and removed after.
    if (stage <= 4) {
        let trim = select(1.0, 0.55, stage == 4);
        s = U2(s, pair(meniscus_side(p, 1.0, trim), 7));
        s = U2(s, pair(meniscus_side(p, -1.0, trim), 7));
    }
    // Soft tissue envelope, muscles and capsule.
    s = U2(s, soft_layers(p, stage));
    if (stage <= 13) {
        s = U2(s, muscles(p, open));
    }
    s = U2(s, extensor_and_ligaments(p, stage, patella_c));
    if (stage <= 13) {
        s = U2(s, vessels_and_nerves(p));
    }

    // TKA instruments, cuts, trials and final implants.
    if (stage == 1) {
        // Planning overlay: mechanical axis and virtual resection levels on skin.
        s = U2(s, pair(surface_axis(p), 22));
        let zf = skin_front(-0.20) + 0.008;
        let zt = skin_front(-0.445) + 0.008;
        s = U2(s, pair(band(p, vec3f(-0.14, -0.20, zf), vec3f(0.14, -0.20, zf), 0.005), 22));
        s = U2(s, pair(band(p, vec3f(-0.16, -0.445, zt), vec3f(0.16, -0.445, zt), 0.005), 22));
    }
    if (stage == 2) {
        // Pneumatic thigh tourniquet cuff and inflation line.
        let cuff = sd_torus(vec3f(p.x, p.y - 0.93, p.z), 0.305, 0.043);
        s = U2(s, pair(cuff, 24));
        s = U2(s, pair(band(p, vec3f(0.29, 0.93, 0.09), vec3f(0.36, 0.92, 0.26), 0.012), 24));
    }
    if (stage >= 2 && stage <= 13) {
        // Sterile blue surgical drape over the thigh and shin, with an oval
        // opening around the prepared knee so the operative field stays visible.
        let shell = abs(skin_volume(p) - 0.012) - 0.006;
        let opening = sd_ell(p - vec3f(0.0, -0.06, 0.10), vec3f(0.38, 0.50, 0.40));
        let cloth = max(shell, -opening);
        let band_y = min(0.62 - p.y, p.y + 1.05);
        let drape = max(cloth, -band_y);
        s = U2(s, pair(drape, 27));
    }
    if (stage == 3) {
        // Scalpel held at the inferior end of the midline skin incision.
        let z0 = skin_front(0.20) + 0.015;
        let blade = sd_box(vec3f(p.x, p.y + 0.44, 0.0), vec3f(0.014, 0.085, 0.003), 0.002);
        let flat = max(blade, abs(p.z - z0) - 0.004);
        s = U2(s, pair(flat, 20));
        s = U2(s, pair(band(p, vec3f(0.075, -0.33, z0 + 0.01), vec3f(0.24, 0.05, z0 + 0.07), 0.020), 20));
        s = U2(s, pair(band(p, vec3f(0.24, 0.05, z0 + 0.07), vec3f(0.43, 0.38, z0 + 0.16), 0.028), 25));
    }
    if (stage >= 3 && stage <= 13) {
        // Retractor blades with handles extending out of the surgical window.
        let rgr = sd_box(p - vec3f(0.295, -0.10, 0.265), vec3f(0.018, 0.17, 0.07), 0.014);
        s = U2(s, pair(rgr, 20));
        s = U2(s, pair(band(p, vec3f(0.295, 0.07, 0.265), vec3f(0.34, 0.25, 0.37), 0.018), 20));
        let lgr = sd_box(p - vec3f(-0.295, -0.10, 0.265), vec3f(0.018, 0.17, 0.07), 0.014);
        s = U2(s, pair(lgr, 20));
        s = U2(s, pair(band(p, vec3f(-0.295, 0.07, 0.265), vec3f(-0.34, 0.25, 0.37), 0.018), 20));
    }
    if (stage >= 5 && stage <= 13) {
        // Bone-fixed navigation arrays: three non-collinear markers on each rigid
        // frame, held by two parallel bicortical pins. Arrays stay on until closure.
        let fa = vec3f(0.14, 0.36, 0.335);
        s = U2(s, pair(sd_box(p - fa, vec3f(0.062, 0.020, 0.016), 0.008), 23));
        s = U2(s, pair(sd_sphere(p - fa - vec3f(-0.042, 0.0, 0.022), 0.013), 23));
        s = U2(s, pair(sd_sphere(p - fa - vec3f(0.042, 0.0, 0.022), 0.013), 23));
        s = U2(s, pair(sd_sphere(p - fa - vec3f(0.0, 0.0, -0.026), 0.013), 23));
        s = U2(s, pair(band(p, fa + vec3f(-0.035, -0.01, -0.005), fa + vec3f(-0.035, -0.06, -0.21), 0.006), 20));
        s = U2(s, pair(band(p, fa + vec3f(0.035, -0.01, -0.005), fa + vec3f(0.035, -0.06, -0.21), 0.006), 20));
        let ta = vec3f(0.14, -0.56, 0.29);
        s = U2(s, pair(sd_box(p - ta, vec3f(0.058, 0.020, 0.016), 0.008), 23));
        s = U2(s, pair(sd_sphere(p - ta - vec3f(-0.040, 0.0, 0.022), 0.013), 23));
        s = U2(s, pair(sd_sphere(p - ta - vec3f(0.040, 0.0, 0.022), 0.013), 23));
        s = U2(s, pair(sd_sphere(p - ta - vec3f(0.0, 0.0, -0.026), 0.013), 23));
        s = U2(s, pair(band(p, ta + vec3f(-0.032, 0.01, -0.005), ta + vec3f(-0.032, 0.02, -0.20), 0.006), 20));
        s = U2(s, pair(band(p, ta + vec3f(0.032, 0.01, -0.005), ta + vec3f(0.032, 0.02, -0.20), 0.006), 20));
        if (stage == 5) {
            // Handheld probe touching the medial femoral condyle.
            s = U2(s, pair(band(p, vec3f(0.205, -0.075, 0.26), vec3f(0.33, 0.13, 0.43), 0.012), 20));
            s = U2(s, pair(sd_sphere(p - vec3f(0.205, -0.075, 0.26), 0.024), 20));
            s = U2(s, pair(surface_axis(p), 22));
        }
    }
    if (stage == 6) {
        // Distal femoral cutting block, pins and oscillating saw.
        let osc = 0.055 * sin(T() * 5.5);
        let block = cutting_block(p, vec3f(0.0, -0.055, 0.255), vec3f(0.225, 0.165, 0.034));
        let slot = sd_box(p - vec3f(0.0, -0.20, 0.255), vec3f(0.21, 0.010, 0.045), 0.004);
        let window = sd_box(p - vec3f(0.0, -0.055, 0.250), vec3f(0.125, 0.095, 0.060), 0.012);
        s = U2(s, pair(max(max(block, -slot), -window), 21));
        s = U2(s, pair(pin(p, vec3f(0.17, 0.02, 0.25), vec3f(0.17, 0.05, 0.09)), 20));
        s = U2(s, pair(pin(p, vec3f(-0.17, 0.02, 0.25), vec3f(-0.17, 0.05, 0.09)), 20));
        let bx = -0.09 + 0.055 * sin(T() * 5.5);
        let blade = sd_box(p - vec3f(bx, -0.20, -0.01), vec3f(0.098, 0.0045, 0.25), 0.003);
        s = U2(s, pair(blade, 25));
        s = U2(s, pair(band(p, vec3f(bx, -0.20, 0.24), vec3f(bx, -0.20, 0.52), 0.028), 20));
    }
    if (stage == 7) {
        // Four-in-one sizing/chamfer block with anterior/posterior slots and pins.
        let slot_a = sd_box(p - vec3f(0.0, 0.085, 0.235), vec3f(0.215, 0.009, 0.040), 0.004);
        let slot_p = sd_box(p - vec3f(0.0, -0.175, 0.215), vec3f(0.215, 0.009, 0.035), 0.004);
        let block = sd_box(p - vec3f(0.0, -0.045, 0.235), vec3f(0.225, 0.16, 0.030), 0.010);
        let window = sd_box(p - vec3f(0.0, -0.045, 0.240), vec3f(0.130, 0.070, 0.060), 0.012);
        s = U2(s, pair(max(max(block, -min(slot_a, slot_p)), -window), 21));
        s = U2(s, pair(pin(p, vec3f(0.17, 0.0, 0.235), vec3f(0.17, 0.02, 0.10)), 20));
        s = U2(s, pair(pin(p, vec3f(-0.17, 0.0, 0.235), vec3f(-0.17, 0.02, 0.10)), 20));
    }
    if (stage == 8) {
        // Proximal tibial cutting guide, extramedullary rod and oscillating saw.
        let osc = 0.045 * sin(T() * 5.5);
        let guide = cutting_block(p, vec3f(0.0, -0.392, 0.20), vec3f(0.20, 0.055, 0.028));
        let slot = sd_box(p - vec3f(0.0, -0.445, 0.20), vec3f(0.19, 0.010, 0.04), 0.004);
        s = U2(s, pair(max(guide, -slot), 21));
        s = U2(s, pair(pin(p, vec3f(0.15, -0.40, 0.19), vec3f(0.15, -0.40, -0.02)), 20));
        s = U2(s, pair(pin(p, vec3f(-0.15, -0.40, 0.19), vec3f(-0.15, -0.40, -0.02)), 20));
        s = U2(s, pair(band(p, vec3f(0.0, -0.392, 0.225), vec3f(0.0, -1.50, 0.205), 0.008), 20));
        s = U2(s, pair(sd_torus(p - vec3f(0.0, -1.50, -0.04), 0.195, 0.016), 20));
        let bx = -0.11 + 0.045 * sin(T() * 5.5);
        let blade = sd_box(p - vec3f(bx, -0.445, -0.015), vec3f(0.11, 0.0045, 0.23), 0.003);
        s = U2(s, pair(blade, 25));
        s = U2(s, pair(band(p, vec3f(bx, -0.445, 0.21), vec3f(bx, -0.445, 0.49), 0.028), 20));
    }
    if (stage == 9) {
        // Two-paddle calibrated tensioner spanning the extension gap, with a
        // central distractor beam and handle.
        let pad_m = sd_box(p - vec3f(0.132, -0.3225, 0.015), vec3f(0.020, 0.118, 0.16), 0.014);
        let pad_l = sd_box(p - vec3f(-0.132, -0.3225, 0.015), vec3f(0.020, 0.118, 0.16), 0.014);
        let beam = band(p, vec3f(-0.132, -0.3225, 0.015), vec3f(0.132, -0.3225, 0.015), 0.022);
        s = U2(s, pair(smin(smin(pad_m, pad_l, 0.016), beam, 0.012), 20));
        s = U2(s, pair(sd_box(p - vec3f(0.132, -0.3225, 0.182), vec3f(0.014, 0.085, 0.008), 0.004), 20));
        s = U2(s, pair(band(p, vec3f(0.0, -0.3225, 0.17), vec3f(0.0, -0.24, 0.46), 0.024), 20));
        // Knife tip contacting the superficial MCL for a controlled pie-crust release.
        s = U2(s, pair(band(p, vec3f(0.360, -0.170, 0.006), vec3f(0.390, -0.04, 0.31), 0.014), 20));
        s = U2(s, pair(sd_box(p - vec3f(0.359, -0.170, 0.006), vec3f(0.006, 0.045, 0.020), 0.004), 25));
    }
    if (stage == 10) {
        // Caliper jaws measure residual patellar bone and composite thickness
        // from the side, leaving the cut surface and pegged trial button visible.
        let cal = band(p, patella_c + vec3f(0.185, -0.16, 0.045), patella_c + vec3f(0.185, 0.16, 0.045), 0.012);
        let jaw_t = band(p, patella_c + vec3f(0.185, 0.16, 0.045), patella_c + vec3f(0.060, 0.16, 0.020), 0.010);
        let jaw_b = band(p, patella_c + vec3f(0.185, -0.16, 0.045), patella_c + vec3f(0.060, -0.16, 0.020), 0.010);
        let cal_handle = band(p, patella_c + vec3f(0.185, 0.10, 0.045), patella_c + vec3f(0.315, 0.23, 0.19), 0.014);
        s = U2(s, pair(min(min(cal, jaw_t), min(jaw_b, cal_handle)), 20));
        // Small slotted patellar cutting block seated on the superior pole.
        let pguide = sd_box(p - patella_c - vec3f(-0.02, 0.235, 0.040), vec3f(0.14, 0.030, 0.022), 0.008);
        let pslot = sd_box(p - patella_c - vec3f(-0.02, 0.235, 0.040), vec3f(0.11, 0.008, 0.030), 0.004);
        s = U2(s, pair(max(pguide, -pslot), 21));
    }
    if (trial) {
        // Trial components: same prepared surfaces, coloured as trials in paint().
        s = U2(s, pair(femoral_component(p), 15));
        s = U2(s, pair(tibial_tray(p), 16));
        s = U2(s, pair(poly_insert(p), 17));
    }
    if (final_implant) {
        // Cement layers sit between each bone cut and the implant inner surfaces
        // (2 mm at distal femur and tibia, plus a thin rim around the margins).
        s = U2(s, pair(femoral_cement(p), 19));
        s = U2(s, pair(tibial_cement(p), 19));
        s = U2(s, pair(femoral_component(p), 15));
        s = U2(s, pair(tibial_tray(p), 16));
        s = U2(s, pair(poly_insert(p), 17));
        if (stage == 12 || stage == 13) {
            s = U2(s, pair(surface_axis(p), 22));
        }
    }
    if (stage == 14 || stage == 15) {
        // The midline scar is painted directly onto the closed skin surface in
        // paint(); fresh closure also carries seven skin staples.
        if (stage == 14) {
            for (var k = cz(); k < 7; k++) {
                let y = 0.42 - f32(k) * 0.16;
                let z = skin_front(y) + 0.006;
                s = U2(s, pair(band(p, vec3f(-0.035, y, z), vec3f(0.035, y, z), 0.0045), 20));
            }
        } else {
            // Recovery: mature scar without staples; educational axis line on skin.
            s = U2(s, pair(surface_axis(p), 22));
        }
    }
    return s;
}

fn sdf(p: vec3f, scene: i32) -> vec2f {
    switch scene {
        case 0: { return knee_scene(p, 0); }
        case 1: { return knee_scene(p, 1); }
        case 2: { return knee_scene(p, 2); }
        case 3: { return knee_scene(p, 3); }
        case 4: { return knee_scene(p, 4); }
        case 5: { return knee_scene(p, 5); }
        case 6: { return knee_scene(p, 6); }
        case 7: { return knee_scene(p, 7); }
        case 8: { return knee_scene(p, 8); }
        case 9: { return knee_scene(p, 9); }
        case 10: { return knee_scene(p, 10); }
        case 11: { return knee_scene(p, 11); }
        case 12: { return knee_scene(p, 12); }
        case 13: { return knee_scene(p, 13); }
        case 14: { return knee_scene(p, 14); }
        default: { return knee_scene(p, 15); }
    }
}

fn tint(scene: i32) -> vec3f {
    if (scene >= 3 && scene <= 13) { return vec3f(0.032, 0.043, 0.062); }
    return vec3f(0.052, 0.038, 0.032);
}

fn paint(id: i32, p: vec3f, n: vec3f, scene: i32) -> Mat {
    let grain = fbm(p * 9.0);
    let fine = fbm(p * 36.0);
    let fibres = 0.5 + 0.5 * sin(p.y * 150.0 + 4.0 * noise3(p * 7.0));
    switch id {
        case 1: {
            // Warm living skin with mottling, pores and a subtle subsurface flush.
            let mott = fbm(p * 14.0 + vec3f(2.0, 1.0, 4.0));
            let flush = sat(1.0 - abs(p.y + 0.08) * 1.4) * 0.08;
            var alb = mix(vec3f(0.40, 0.225, 0.17), vec3f(0.56, 0.34, 0.26), mott) * (0.9 + 0.16 * grain);
            alb += vec3f(0.07, 0.012, 0.008) * flush;
            alb *= 0.96 + 0.08 * fine;
            if (scene >= 14 && p.z > 0.02 && p.y < 0.50 && p.y > -0.61) {
                let edges = sat((p.y + 0.61) / 0.05) * sat((0.50 - p.y) / 0.05);
                let width = select(0.0085, 0.0065, scene >= 15);
                let stripe = smoothstep(width, width * 0.35, abs(p.x));
                let scar_col = select(vec3f(0.40, 0.10, 0.08), vec3f(0.54, 0.31, 0.25), scene >= 15);
                alb = mix(alb, scar_col, stripe * edges * 0.92);
            }
            return matb(alb, 0.48, 0.62, 0.26, 42.0);
        }
        case 2: {
            let lob = 0.5 + 0.5 * sin(p.x * 70.0 + 2.0 * noise3(p * 12.0)) * sin(p.y * 66.0 + p.z * 40.0);
            var alb = mix(vec3f(0.52, 0.30, 0.08), vec3f(0.76, 0.58, 0.24), lob) * (0.88 + 0.2 * grain);
            return matb(alb, 0.56, 0.66, 0.30, 36.0);
        }
        case 3: {
            let strand = 0.5 + 0.5 * sin(p.x * 120.0 + p.z * 52.0 + 3.5 * noise3(p * 9.0));
            let strand2 = 0.5 + 0.5 * sin(p.y * 34.0 + p.x * 46.0 + 2.0 * noise3(p * 15.0));
            let fib = 0.72 + 0.34 * strand * (0.6 + 0.4 * strand2);
            var alb = mix(vec3f(0.26, 0.025, 0.032), vec3f(0.48, 0.07, 0.075), fib);
            alb = mix(alb, vec3f(0.62, 0.38, 0.32), pow(strand, 8.0) * 0.16);
            return matb(alb, 0.62, 0.56, 0.34, 48.0);
        }
        case 4: {
            let fib = 0.86 + 0.22 * sin(p.y * 110.0 + p.x * 22.0 + grain * 3.0);
            return matb(vec3f(0.55, 0.49, 0.42) * fib, 0.5, 0.56, 0.28, 40.0);
        }
        case 5: {
            let fib = 0.80 + 0.28 * fibres;
            var alb = mix(vec3f(0.56, 0.46, 0.33), vec3f(0.75, 0.66, 0.51), fib) * (0.9 + 0.12 * grain);
            return matb(alb, 0.58, 0.58, 0.30, 56.0);
        }
        case 6: {
            let fib = 0.82 + 0.24 * sin(p.y * 125.0 + 2.0 * grain);
            var alb = mix(vec3f(0.54, 0.46, 0.34), vec3f(0.74, 0.65, 0.50), fib) * (0.9 + 0.12 * fine);
            return matb(alb, 0.56, 0.55, 0.28, 54.0);
        }
        case 7: {
            let radial = 0.82 + 0.22 * sin(atan2(p.z, p.x) * 26.0 + p.x * 40.0);
            return matb(vec3f(0.6, 0.53, 0.36) * radial * (0.88 + 0.18 * grain), 0.58, 0.52, 0.28, 52.0);
        }
        case 8: {
            var alb = mix(vec3f(0.52, 0.61, 0.60), vec3f(0.72, 0.80, 0.78), 0.5 + 0.5 * grain);
            return matb(alb, 0.82, 0.64, 0.16, 32.0);
        }
        case 9: {
            let pores = 0.80 + 0.26 * grain + 0.10 * fine;
            let streak = 0.9 + 0.12 * sin(p.y * 42.0 + 5.0 * noise3(p * 6.0));
            var alb = mix(vec3f(0.50, 0.40, 0.27), vec3f(0.70, 0.60, 0.44), sat(0.4 + 0.6 * pores));
            alb *= streak;
            return matb(alb, 0.44, 0.34, 0.36, 34.0);
        }
        case 10: {
            let cell = abs(sin(p.x * 96.0 + grain * 4.0) * sin(p.z * 88.0 + p.y * 47.0));
            let pore = smoothstep(0.12, 0.45, cell);
            var alb = mix(vec3f(0.22, 0.065, 0.04), vec3f(0.78, 0.48, 0.30), pore);
            alb = mix(alb, vec3f(0.64, 0.16, 0.10), smoothstep(0.86, 1.0, cell) * 0.35);
            return matb(alb, 0.46, 0.46, 0.46, 60.0);
        }
        case 11: { return matb(vec3f(0.50, 0.035, 0.03), 0.85, 0.5, 0.16, 60.0); }
        case 12: { return matb(vec3f(0.72, 0.09, 0.07), 0.84, 0.42, 0.12, 48.0); }
        case 13: { return matb(vec3f(0.16, 0.28, 0.62), 0.82, 0.42, 0.10, 46.0); }
        case 14: { return matb(vec3f(0.68, 0.54, 0.24) * (0.86 + 0.22 * grain), 0.56, 0.55, 0.22, 44.0); }
        case 15: {
            if (scene == 11) {
                return mat(vec3f(0.22, 0.32, 0.44), 0.76, 0.26);
            }
            let brushed = 0.93 + 0.09 * sin(p.x * 150.0 + p.y * 70.0 + grain * 2.0);
            return mat(vec3f(0.40, 0.43, 0.47) * brushed, 0.90, 0.18);
        }
        case 16: {
            if (scene == 11) {
                return mat(vec3f(0.20, 0.28, 0.39), 0.74, 0.28);
            }
            return matb(vec3f(0.36, 0.39, 0.43) * (0.9 + 0.16 * grain), 0.80, 0.24, 0.18, 50.0);
        }
        case 17: {
            if (scene == 11) {
                return mat(vec3f(0.30, 0.44, 0.50), 0.42, 0.42);
            }
            let pearl = 0.92 + 0.08 * sin(p.y * 48.0 + grain * 2.0);
            return matb(vec3f(0.65, 0.61, 0.50) * pearl, 0.36, 0.52, 0.14, 40.0);
        }
        case 18: {
            if (scene == 11) { return mat(vec3f(0.29, 0.42, 0.48), 0.4, 0.42); }
            return matb(vec3f(0.64, 0.60, 0.49), 0.38, 0.50, 0.12, 40.0);
        }
        case 19: {
            let speck = 0.84 + 0.24 * fine;
            return matb(vec3f(0.66, 0.63, 0.56) * speck, 0.32, 0.36, 0.30, 52.0);
        }
        case 20: {
            let brushed = 0.88 + 0.16 * sin(p.y * 170.0 + p.z * 60.0 + grain * 2.0);
            return matb(vec3f(0.34, 0.37, 0.41) * brushed, 0.92, 0.14, 0.08, 80.0);
        }
        case 21: {
            let anod = 0.86 + 0.16 * fine;
            return matb(vec3f(0.045, 0.17, 0.36) * anod, 0.66, 0.20, 0.18, 48.0);
        }
        case 22: {
            return Mat(vec3f(0.18, 0.80, 0.92), 0.3, 0.2, 0.62, 0.0, 2.0);
        }
        case 23: {
            return mat(vec3f(0.045, 0.055, 0.08), 0.5, 0.16);
        }
        case 24: {
            let weave = 0.85 + 0.20 * sin(p.x * 180.0) * sin(p.y * 160.0 + p.z * 40.0);
            return matb(vec3f(0.05, 0.16, 0.38) * weave * (0.88 + 0.16 * grain), 0.42, 0.28, 0.26, 34.0);
        }
        case 25: {
            let teef = 0.76 + 0.24 * sin(p.z * 260.0);
            return mat(vec3f(0.38, 0.41, 0.45) * teef, 0.86, 0.14);
        }
        case 26: {
            return matb(vec3f(0.48, 0.20, 0.17) * (0.88 + 0.18 * grain), 0.48, 0.5, 0.2, 50.0);
        }
        case 27: {
            // Sterile woven surgical drape.
            let weave = 0.86 + 0.18 * sin(p.x * 210.0) * sin(p.z * 190.0 + p.y * 45.0);
            let fold = 0.88 + 0.16 * fbm(p * 5.0 + vec3f(1.0, 3.0, 2.0));
            return matb(vec3f(0.045, 0.13, 0.27) * weave * fold, 0.34, 0.24, 0.30, 38.0);
        }
        default: { return mat(vec3f(0.6, 0.2, 0.2), 0.5, 0.5); }
    }
}
