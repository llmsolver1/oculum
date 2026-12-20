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
    let lateral = sd_ell(p - vec3f(-0.205, -0.10, -0.02), vec3f(0.209, 0.214, 0.309));
    var d = smin(medial, lateral, 0.07);
    // Only the lower articular condyles carry a hyaline cap.
    d = max(d, p.y + 0.015);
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
    let medial = sd_ell(p - vec3f(0.185, -0.350, -0.015), vec3f(0.165, 0.013, 0.215));
    let lateral = sd_ell(p - vec3f(-0.185, -0.350, -0.015), vec3f(0.16, 0.013, 0.205));
    return smin(medial, lateral, 0.035);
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
    return vec3f(0.0, -0.01, 0.35) + shift;
}
fn patella_bone(p: vec3f, c: vec3f) -> f32 {
    let q = p - c;
    // Slightly ridged anterior surface and a longer lateral facet.
    var d = sd_ell(q, vec3f(0.16, 0.21, 0.09));
    d = smin(d, sd_ell(q - vec3f(0.035, 0.01, 0.055), vec3f(0.13, 0.175, 0.045)), 0.025);
    return d;
}

// ---------------------------------------------------------------- soft tissues
fn skin_volume(p: vec3f) -> f32 {
    var d = sd_cone_cap(p, vec3f(0.0, 1.88, -0.01), vec3f(0.0, 0.19, 0.0), 0.255, 0.295);
    d = smin(d, sd_ell(p - vec3f(0.0, -0.02, 0.01), vec3f(0.405, 0.35, 0.335)), 0.11);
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
    if (stage == 3) {
        // Midline anterior skin incision.
        return sd_cap(p, vec3f(0.0, 0.49, 0.385), vec3f(0.0, -0.58, 0.37), 0.145);
    }
    if (stage >= 4 && stage <= 13) {
        // Retracted surgical window through skin and subcutaneous fat.
        return sd_cap(p, vec3f(0.0, 0.56, 0.36), vec3f(0.0, -0.70, 0.34), 0.245);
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
fn muscles(p: vec3f) -> vec2f {
    var d = sd_ell(p - vec3f(0.0, 0.75, 0.16), vec3f(0.145, 0.34, 0.115));
    d = smin(d, sd_ell(p - vec3f(0.225, 0.63, 0.08), vec3f(0.14, 0.30, 0.125)), 0.07);
    d = smin(d, sd_ell(p - vec3f(-0.225, 0.63, 0.08), vec3f(0.14, 0.30, 0.125)), 0.07);
    d = smin(d, sd_ell(p - vec3f(0.18, 0.52, -0.16), vec3f(0.145, 0.35, 0.115)), 0.07);
    d = smin(d, sd_ell(p - vec3f(-0.18, 0.52, -0.16), vec3f(0.145, 0.35, 0.115)), 0.07);
    d = smin(d, sd_ell(p - vec3f(0.14, -0.72, -0.15), vec3f(0.135, 0.35, 0.12)), 0.07);
    d = smin(d, sd_ell(p - vec3f(-0.14, -0.72, -0.15), vec3f(0.135, 0.35, 0.12)), 0.07);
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
    s = U2(s, vec2f(band(p, vec3f(0.045, -0.20, -0.20), vec3f(0.300, 0.050, 0.235), 0.006), 12.0));
    s = U2(s, vec2f(band(p, vec3f(-0.02, -0.20, -0.20), vec3f(-0.290, 0.050, 0.225), 0.006), 12.0));
    s = U2(s, vec2f(band(p, vec3f(0.05, -0.29, -0.18), vec3f(0.270, -0.430, 0.220), 0.005), 12.0));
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
    // Collateral ligaments span femur to tibia/fibula; each anchor sits
    // inside bone cortex so no free ligament end can float in soft tissue.
    let mcl_proximal = band(p, vec3f(0.33, -0.035, 0.0), vec3f(0.344, -0.20, 0.004), 0.024);
    let mcl_distal = band(p, vec3f(0.349, -0.33, 0.008), vec3f(0.355, -0.445, 0.015), 0.023);
    if (stage >= 9) {
        // Selective medial release in the balancing step: two tethered stumps with a clear gap.
        s = U2(s, vec2f(mcl_proximal, 6.0));
        s = U2(s, vec2f(mcl_distal, 6.0));
    } else {
        s = U2(s, vec2f(band(p, vec3f(0.33, -0.035, 0.0), vec3f(0.355, -0.445, 0.015), 0.024), 6.0));
    }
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
    var d = sd_box(p - vec3f(0.0, -0.207, -0.015), vec3f(0.30, 0.008, 0.225), 0.035);
    d = smin(d, sd_box(p - vec3f(0.0, 0.08, 0.205), vec3f(0.285, 0.13, 0.014), 0.024), 0.018);
    // Posterior-stabilised intercondylar box seated in the prepared notch.
    d = smin(d, sd_box(p - vec3f(0.0, -0.10, -0.01), vec3f(0.067, 0.10, 0.07), 0.012), 0.014);
    // Rounded condylar runners.
    d = smin(d, sd_ell(p - vec3f(0.205, -0.216, -0.055), vec3f(0.158, 0.014, 0.205)), 0.018);
    d = smin(d, sd_ell(p - vec3f(-0.205, -0.216, -0.055), vec3f(0.15, 0.014, 0.195)), 0.018);
    // Trochlear groove relief.
    d = smax(d, -sd_ell(p - vec3f(0.0, 0.05, 0.23), vec3f(0.05, 0.13, 0.05)), 0.02);
    return d;
}
fn tibial_tray(p: vec3f) -> f32 {
    var d = sd_box(p - vec3f(0.0, -0.377, 0.0), vec3f(0.315, 0.008, 0.205), 0.04);
    d = smin(d, sd_cone_cap(p, vec3f(0.0, -0.384, 0.0), vec3f(0.0, -0.54, 0.0), 0.048, 0.035), 0.02);
    return d;
}
fn poly_insert(p: vec3f) -> f32 {
    var d = sd_box(p - vec3f(0.0, -0.298, 0.0), vec3f(0.268, 0.070, 0.178), 0.035);
    // Central post of the posterior-stabilised bearing.
    d = smin(d, sd_box(p - vec3f(0.0, -0.205, -0.015), vec3f(0.032, 0.052, 0.042), 0.012), 0.014);
    return d;
}
fn patella_button(p: vec3f, c: vec3f) -> f32 {
    let q = p - c;
    return sd_ell(q - vec3f(0.0, 0.0, -0.052), vec3f(0.115, 0.125, 0.028));
}
fn cutting_block(p: vec3f, centre: vec3f, half: vec3f) -> f32 {
    var d = sd_box(p - centre, half, 0.012);
    return d;
}
fn pin(p: vec3f, a: vec3f, b: vec3f) -> f32 { return band(p, a, b, 0.006); }

fn knee_scene(p: vec3f, stage: i32) -> vec2f {
    let surgery = stage >= 3 && stage <= 13;
    let cut_femur = stage >= 7;
    let cut_tibia = stage >= 9;
    let patella_c = patella_center(stage);
    let trial = stage == 11;
    let final_implant = stage >= 12 && stage <= 13;
    var s = vec2f(1e9, 0.0);

    // Bones with cartilage, resections and a thin kerf while a saw is cutting.
    var femur = femur_raw(p);
    femur = U2(femur, pair(femur_cartilage(p), 8));
    if (stage == 6) {
        let kerf = sd_box(p - vec3f(0.0, -0.20, 0.0), vec3f(0.33, 0.0045, 0.275), 0.002);
        femur = sub_pair(femur, kerf, 10.0);
    }
    if (cut_femur) {
        femur = cut_pair(femur, -0.20 - p.y, 10.0);
        let box = sd_box(p - vec3f(0.0, -0.085, -0.01), vec3f(0.067, 0.105, 0.105), 0.004);
        femur = sub_pair(femur, box, 10.0);
    }
    s = U2(s, femur);

    var tibia = tibia_raw(p);
    tibia = U2(tibia, pair(tibia_cartilage(p), 8));
    if (stage == 8) {
        let kerf = sd_box(p - vec3f(0.0, -0.385, 0.0), vec3f(0.36, 0.0045, 0.255), 0.002);
        tibia = sub_pair(tibia, kerf, 10.0);
    }
    if (cut_tibia) {
        tibia = cut_pair(tibia, p.y + 0.385, 10.0);
    }
    s = U2(s, tibia);

    // Fibula stays intact.
    s = U2(s, fibula_raw(p));

    // Patella and its resurfacing.
    let patella = patella_bone(p, patella_c);
    var pat = pair(patella, 9);
    let pcart = sd_ell(p - patella_c - vec3f(0.0, 0.0, -0.035), vec3f(0.142, 0.188, 0.05));
    if (stage >= 10) {
        pat = U2(pat, pair(pcart, 8));
        pat = cut_pair(pat, -0.03 - (p.z - patella_c.z), 10.0);
        if (stage >= 10) {
            pat = U2(pat, pair(patella_button(p, patella_c), 18));
        }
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
        s = U2(s, muscles(p));
    }
    s = U2(s, extensor_and_ligaments(p, stage, patella_c));
    if (stage <= 13 || stage == 15) {
        s = U2(s, vessels_and_nerves(p));
    }

    // TKA instruments, cuts, trials and final implants.
    if (stage == 1) {
        // Planning overlay: mechanical axis and virtual resection levels.
        s = U2(s, pair(band(p, vec3f(0.0, 1.83, 0.405), vec3f(0.0, -1.83, 0.405), 0.006), 22));
        s = U2(s, pair(sd_box(p - vec3f(0.0, -0.20, 0.405), vec3f(0.25, 0.004, 0.006), 0.002), 22));
        s = U2(s, pair(sd_box(p - vec3f(0.0, -0.385, 0.405), vec3f(0.28, 0.004, 0.006), 0.002), 22));
    }
    if (stage == 2) {
        // Pneumatic thigh tourniquet cuff and inflation line.
        let cuff = sd_torus(vec3f(p.x, p.y - 0.93, p.z), 0.305, 0.043);
        s = U2(s, pair(cuff, 24));
        s = U2(s, pair(band(p, vec3f(0.29, 0.93, 0.09), vec3f(0.36, 0.92, 0.26), 0.012), 24));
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
    if (stage == 5) {
        // Bone-fixed navigation arrays on femur and tibia, plus a contact probe.
        let fa = vec3f(0.12, 0.31, 0.335);
        s = U2(s, pair(sd_box(p - fa, vec3f(0.055, 0.022, 0.018), 0.008), 23));
        s = U2(s, pair(sd_sphere(p - fa - vec3f(-0.03, 0.0, 0.03), 0.014), 23));
        s = U2(s, pair(sd_sphere(p - fa - vec3f(0.03, 0.0, 0.03), 0.014), 23));
        s = U2(s, pair(band(p, fa + vec3f(-0.03, 0.0, 0.0), vec3f(0.12, 0.28, 0.16), 0.006), 20));
        s = U2(s, pair(band(p, fa + vec3f(0.03, 0.0, 0.0), vec3f(0.12, 0.28, 0.16), 0.006), 20));
        let ta = vec3f(0.14, -0.53, 0.255);
        s = U2(s, pair(sd_box(p - ta, vec3f(0.05, 0.02, 0.018), 0.008), 23));
        s = U2(s, pair(band(p, ta + vec3f(-0.03, 0.0, 0.0), vec3f(0.12, -0.50, 0.13), 0.006), 20));
        s = U2(s, pair(band(p, ta + vec3f(0.03, 0.0, 0.0), vec3f(0.12, -0.50, 0.13), 0.006), 20));
        // Handheld probe touching the medial femoral condyle.
        s = U2(s, pair(band(p, vec3f(0.205, -0.075, 0.26), vec3f(0.33, 0.13, 0.43), 0.012), 20));
        s = U2(s, pair(sd_sphere(p - vec3f(0.205, -0.075, 0.26), 0.024), 20));
        s = U2(s, pair(band(p, vec3f(0.0, 1.83, 0.40), vec3f(0.0, -1.83, 0.40), 0.005), 22));
    }
    if (stage == 6) {
        // Distal femoral cutting block, pins and oscillating saw.
        let osc = 0.055 * sin(T() * 5.5);
        let block = cutting_block(p, vec3f(0.0, -0.035, 0.255), vec3f(0.225, 0.145, 0.034));
        let slot = sd_box(p - vec3f(0.0, -0.20, 0.255), vec3f(0.21, 0.037, 0.045), 0.004);
        s = U2(s, pair(max(block, -slot), 21));
        s = U2(s, pair(pin(p, vec3f(0.17, 0.0, 0.25), vec3f(0.17, 0.03, 0.09)), 20));
        s = U2(s, pair(pin(p, vec3f(-0.17, 0.0, 0.25), vec3f(-0.17, 0.03, 0.09)), 20));
        let blade = sd_box(p - vec3f(osc, -0.20, -0.01), vec3f(0.235, 0.0045, 0.33), 0.003);
        s = U2(s, pair(blade, 25));
        s = U2(s, pair(band(p, vec3f(osc, -0.20, 0.32), vec3f(osc, -0.20, 0.58), 0.03), 20));
    }
    if (stage == 7) {
        // Four-in-one sizing/chamfer block and a reading of rotation.
        let block = cutting_block(p, vec3f(0.0, -0.045, 0.235), vec3f(0.225, 16.0 * 0.01, 0.03));
        s = U2(s, pair(block, 21));
        s = U2(s, pair(pin(p, vec3f(0.17, 0.0, 0.235), vec3f(0.17, 0.02, 0.10)), 20));
        s = U2(s, pair(pin(p, vec3f(-0.17, 0.0, 0.235), vec3f(-0.17, 0.02, 0.10)), 20));
        // Removed anterior/posterior chamfer wafers hover just outside the cuts.
        let waf = sd_box(p - vec3f(0.0, -0.115, 0.31), vec3f(0.16, 0.035, 0.012), 0.008);
        s = U2(s, pair(waf, 10));
    }
    if (stage == 8) {
        // Proximal tibial cutting guide, extramedullary rod and oscillating saw.
        let osc = 0.045 * sin(T() * 5.5);
        let guide = cutting_block(p, vec3f(0.0, -0.345, 0.20), vec3f(0.20, 0.055, 0.028));
        let slot = sd_box(p - vec3f(0.0, -0.385, 0.20), vec3f(0.19, 0.037, 0.04), 0.004);
        s = U2(s, pair(max(guide, -slot), 21));
        s = U2(s, pair(pin(p, vec3f(0.15, -0.36, 0.19), vec3f(0.15, -0.36, -0.02)), 20));
        s = U2(s, pair(pin(p, vec3f(-0.15, -0.36, 0.19), vec3f(-0.15, -0.36, -0.02)), 20));
        s = U2(s, pair(band(p, vec3f(0.0, -0.34, 0.22), vec3f(0.0, -1.55, 0.27), 0.008), 20));
        let blade = sd_box(p - vec3f(osc, -0.385, -0.015), vec3f(0.26, 0.0045, 0.31), 0.003);
        s = U2(s, pair(blade, 25));
        s = U2(s, pair(band(p, vec3f(osc, -0.385, 0.31), vec3f(osc, -0.385, 0.57), 0.03), 20));
    }
    if (stage == 9) {
        // Instrumented spacer/tensioner inside the balanced extension gap.
        let block = sd_box(p - vec3f(0.0, -0.292, 0.015), vec3f(0.15, 0.085, 0.16), 0.022);
        s = U2(s, pair(block, 20));
        s = U2(s, pair(sd_box(p - vec3f(0.0, -0.26, 0.02), vec3f(0.10, 0.065, 0.13), 0.03), 21));
        s = U2(s, pair(band(p, vec3f(0.0, -0.305, 0.16), vec3f(0.0, -0.20, 0.48), 0.024), 20));
        // Knife at the medial release site, with a protected bone-hugging tip.
        s = U2(s, pair(band(p, vec3f(0.365, -0.18, 0.12), vec3f(0.37, -0.10, 0.35), 0.014), 20));
        s = U2(s, pair(sd_box(p - vec3f(0.358, -0.17, 0.10), vec3f(0.006, 0.035, 0.022), 0.004), 25));
    }
    if (stage == 10) {
        // Patellar clamp/guide on the everted patella.
        s = U2(s, pair(sd_box(p - patella_c - vec3f(0.0, 0.0, 0.115), vec3f(0.135, 0.03, 0.022), 0.012), 21));
        s = U2(s, pair(band(p, patella_c + vec3f(0.10, 0.0, 0.13), patella_c + vec3f(0.28, 0.12, 0.26), 0.016), 20));
    }
    if (trial) {
        // Trial components: same prepared surfaces, coloured as trials in paint().
        s = U2(s, pair(femoral_component(p), 15));
        s = U2(s, pair(tibial_tray(p), 16));
        s = U2(s, pair(poly_insert(p), 17));
    }
    if (final_implant) {
        // Cement mantle visible as a thin rim around the final components.
        let fcement = sd_box(p - vec3f(0.0, -0.201, -0.015), vec3f(0.31, 0.004, 0.235), 0.035);
        let tcement = sd_box(p - vec3f(0.0, -0.386, 0.0), vec3f(0.325, 0.004, 0.215), 0.04);
        s = U2(s, pair(fcement, 19));
        s = U2(s, pair(tcement, 19));
        s = U2(s, pair(femoral_component(p), 15));
        s = U2(s, pair(tibial_tray(p), 16));
        s = U2(s, pair(poly_insert(p), 17));
        s = U2(s, pair(band(p, vec3f(0.0, 1.82, 0.405), vec3f(0.0, -1.82, 0.405), 0.005), 22));
    }
    if (stage == 14 || stage == 15) {
        // Healed midline incision with staples; skin covers the final construct.
        s = U2(s, pair(band(p, vec3f(0.0, 0.50, 0.30), vec3f(0.0, -0.61, 0.28), 0.008), 26));
        for (var k = cz(); k < 7; k++) {
            let y = 0.42 - f32(k) * 0.16;
            let z = mix(0.31, 0.29, sat((0.5 - y) / 1.1)) + 0.008;
            s = U2(s, pair(band(p, vec3f(-0.035, y, z), vec3f(0.035, y, z), 0.0045), 20));
        }
        if (stage == 15) {
            s = U2(s, pair(band(p, vec3f(0.0, 1.82, 0.405), vec3f(0.0, -1.82, 0.405), 0.005), 22));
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
    if (scene >= 3 && scene <= 13) { return vec3f(0.045, 0.055, 0.07); }
    return vec3f(0.055, 0.045, 0.04);
}

fn paint(id: i32, p: vec3f, n: vec3f, scene: i32) -> Mat {
    let grain = fbm(p * 9.0);
    switch id {
        case 1: {
            return matb(vec3f(0.48, 0.28, 0.22) * (0.86 + 0.22 * grain), 0.5, 0.58, 0.22, 38.0);
        }
        case 2: {
            return matb(vec3f(0.62, 0.44, 0.19) * (0.82 + 0.3 * grain), 0.56, 0.66, 0.28, 34.0);
        }
        case 3: {
            let fib = 0.88 + 0.18 * sin(p.x * 95.0 + p.z * 34.0 + grain * 2.0);
            return matb(vec3f(0.36, 0.055, 0.065) * fib, 0.6, 0.58, 0.28, 42.0);
        }
        case 4: {
            return matb(vec3f(0.55, 0.49, 0.42) * (0.86 + 0.22 * grain), 0.5, 0.56, 0.24, 36.0);
        }
        case 5: {
            return matb(vec3f(0.66, 0.58, 0.45) * (0.88 + 0.18 * grain), 0.56, 0.58, 0.26, 48.0);
        }
        case 6: {
            return matb(vec3f(0.63, 0.55, 0.42) * (0.88 + 0.18 * grain), 0.54, 0.55, 0.24, 48.0);
        }
        case 7: {
            return matb(vec3f(0.6, 0.53, 0.36) * (0.86 + 0.22 * grain), 0.56, 0.52, 0.26, 50.0);
        }
        case 8: {
            return matb(vec3f(0.61, 0.68, 0.66) * (0.9 + 0.16 * grain), 0.78, 0.66, 0.14, 30.0);
        }
        case 9: {
            let pores = 0.86 + 0.2 * grain;
            return matb(vec3f(0.62, 0.52, 0.37) * pores, 0.44, 0.36, 0.34, 30.0);
        }
        case 10: {
            let trab = 0.8 + 0.24 * sin(p.x * 82.0 + grain * 5.0) * sin(p.z * 77.0 + p.y * 41.0);
            return matb(mix(vec3f(0.33, 0.12, 0.08), vec3f(0.7, 0.42, 0.28), sat(trab * 0.7 + 0.3)), 0.44, 0.46, 0.42, 56.0);
        }
        case 11: { return mat(vec3f(0.56, 0.055, 0.05), 0.8, 0.5); }
        case 12: { return mat(vec3f(0.75, 0.12, 0.09), 0.8, 0.4); }
        case 13: { return mat(vec3f(0.20, 0.32, 0.68), 0.8, 0.4); }
        case 14: { return matb(vec3f(0.67, 0.53, 0.24) * (0.86 + 0.22 * grain), 0.56, 0.55, 0.2, 44.0); }
        case 15: {
            if (scene == 11) {
                return mat(vec3f(0.22, 0.30, 0.40), 0.76, 0.26);
            }
            return mat(vec3f(0.38, 0.41, 0.45) * (0.92 + 0.14 * grain), 0.88, 0.18);
        }
        case 16: {
            if (scene == 11) {
                return mat(vec3f(0.20, 0.28, 0.37), 0.74, 0.28);
            }
            return matb(vec3f(0.35, 0.38, 0.42) * (0.92 + 0.14 * grain), 0.78, 0.24, 0.16, 48.0);
        }
        case 17: {
            if (scene == 11) {
                return mat(vec3f(0.30, 0.42, 0.48), 0.4, 0.42);
            }
            return matb(vec3f(0.63, 0.59, 0.48) * (0.93 + 0.12 * grain), 0.32, 0.48, 0.14, 40.0);
        }
        case 18: {
            if (scene == 11) { return mat(vec3f(0.29, 0.40, 0.46), 0.4, 0.42); }
            return mat(vec3f(0.62, 0.58, 0.47), 0.34, 0.48);
        }
        case 19: {
            return matb(vec3f(0.64, 0.61, 0.55) * (0.88 + 0.18 * grain), 0.3, 0.36, 0.26, 48.0);
        }
        case 20: {
            return mat(vec3f(0.31, 0.34, 0.38), 0.9, 0.14);
        }
        case 21: {
            return matb(vec3f(0.055, 0.18, 0.36) * (0.86 + 0.22 * grain), 0.62, 0.2, 0.2, 48.0);
        }
        case 22: {
            return Mat(vec3f(0.20, 0.78, 0.86), 0.3, 0.2, 0.58, 0.0, 2.0);
        }
        case 23: {
            return mat(vec3f(0.055, 0.065, 0.09), 0.5, 0.16);
        }
        case 24: {
            return matb(vec3f(0.06, 0.18, 0.4) * (0.86 + 0.2 * grain), 0.42, 0.28, 0.24, 30.0);
        }
        case 25: {
            let teef = 0.78 + 0.22 * sin(p.z * 260.0);
            return mat(vec3f(0.36, 0.39, 0.42) * teef, 0.84, 0.14);
        }
        case 26: {
            return matb(vec3f(0.48, 0.20, 0.17) * (0.88 + 0.18 * grain), 0.48, 0.5, 0.2, 50.0);
        }
        default: { return mat(vec3f(0.6, 0.2, 0.2), 0.5, 0.5); }
    }
}
