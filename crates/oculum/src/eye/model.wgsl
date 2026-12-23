// OCULUM procedural eye renderer, compiled after front.wgsl. Uniform slots (see ../eye.rs):
// 0 aspect | 1 time | 2 yaw | 3 pitch | 4 dist | 5..7 tgt | 8 fov_scale | 9 view_mode
// 10 cutaway | 11 explode | 12 pupil_r | 13 accommodation | 14 flow | 15 selected | 16 hovered
// 17 ray_mode | 18 quality | 19 systems_mask | 20 vis_lo | 21 vis_hi | 22 isolate
// 23 scenario_idx | 24 aura front on V1, mm from the fovea | 25 eye shown (0 right, 1 left)
// 26 visibility of the front, or depth of an ischaemic loss (0 = cortex unaffected)
// 27 cortical event (0 aura, 1 TIA) | 28 hemisphere (1 left, -1 right)
// 36..63 retinal overlay, see oc_overlay_word
// 29 extra visibility bits for structures 28+ (bit 0 = short ciliary nerves)
// 30 render style (0 photoreal PBR, 1 anatomical engraving)
// 34 vertical pan of the 2D section (q units) | 35 orbit context (bony orbit shown, 1 = Orbit preset)
// ids 29 orbital bones, 30 lacrimal gland, 31 levator palpebrae, 32 ophthalmic veins (bits 1..4 of slot 29)
// 31 3D slicer (0 off, +1 keep side below the plane, -1 flipped) | 32 plane (0 axial y, 1 sagittal x,
// 2 coronal z) | 33 plane offset in mm (world)
// ids 37 scleral spur, 38 meshwork, 39 Schlemm's canal (all in the wall at the chamber angle),
// 40 ciliary muscle, 41 processes, 43 pars plana (in the ciliary body), 42 ora serrata (in the
// retina): places on their parent part, found by oc_classify, at no cost for the ray.

struct OcHit { d: f32, id: i32 }
// Display-referred sRGB, matching the Rune stage and the preview exactly.
const OC_STAGE = vec3f(13.,16.,18.) / 255.;

// When true, oc_map ignores the 3D slicer (used once at a cap hit to find material outlines).
var<private> oc_noclip: bool = false;
var<private> tissue: i32 = -1;
// Pathway view: the shaded hit lies on the left (mirrored) side of the body midline.
var<private> oc_left: bool = false;

// Signed distance to the removed half-space of the 3D slicer (> 0 = removed side), or -1e5.
fn oc_slicer_sd(p: vec3<f32>) -> f32 {
    let mode = u(31u);
    if (abs(mode) < 0.5) { return -1.0e5; }
    let pl = i32(u(32u) + 0.5);
    var c = p.y;
    if (pl == 1) { c = p.x; } else if (pl == 2) { c = p.z; }
    return (c - u(33u)) * sign(mode);
}

fn u(i: u32) -> f32 { return rune_param(i); }

// Render style (slot 30): 0 realistic, 1 engraving, 2 textbook.
fn oc_style() -> i32 { return i32(u(30u) + 0.5); }

// Lite draft (slider / click refine pending): skip expensive procedural texture detail.
fn oc_lite() -> bool { return u(18u) < -1.5; }

// Runtime zero (aspect is always > 0). Used as a loop start so GPU compilers cannot fully unroll
// loops around the SDF / renderer — keeps pipeline compile time down.
fn oc_zero() -> i32 { return i32(min(u(0u), 0.0)); }

fn oc_cut_z() -> f32 {
    return mix(13.4, -5.5, clamp(u(10u), 0.0, 1.0));
}

fn oc_cut_sd(q: vec3<f32>) -> f32 {
    let cz = oc_cut_z();
    let c2 = vec3<f32>(7.2, 7.2, (cz + 15.0) * 0.5);
    let h = vec3<f32>(7.8, 7.8, (15.0 - cz) * 0.5);
    let dd = abs(q - c2) - h;
    return max(dd.x, max(dd.y, dd.z));
}

fn oc_cut(d: f32, q: vec3<f32>) -> f32 {
    if (u(10u) < 0.0005) { return d; }
    return max(d, -oc_cut_sd(q));
}

fn oc_capsule(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
    return length(pa - ba * h) - r;
}

fn oc_seg2(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
    return length(pa - ba * h);
}

fn oc_ellipsoid(p: vec3<f32>, r: vec3<f32>) -> f32 {
    let k0 = length(p / r);
    let k1 = length(p / (r * r));
    return k0 * (k0 - 1.0) / max(k1, 1e-4);
}

// ---------------------------------------------------------------------------
// Noise (hash without sine: stable on all GPUs) — gradient noise + fbm
// ---------------------------------------------------------------------------

fn oc_h2(p: vec2<f32>) -> vec2<f32> {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy) * 2.0 - 1.0;
}

fn oc_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = dot(oc_h2(i), f);
    let b = dot(oc_h2(i + vec2<f32>(1.0, 0.0)), f - vec2<f32>(1.0, 0.0));
    let c = dot(oc_h2(i + vec2<f32>(0.0, 1.0)), f - vec2<f32>(0.0, 1.0));
    let d = dot(oc_h2(i + vec2<f32>(1.0, 1.0)), f - vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, w.x), mix(c, d, w.x), w.y);
}

fn oc_fbm2(p: vec2<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i = i + 1) {
        s += a * oc_noise2(q);
        q = vec2<f32>(q.x * 1.6 - q.y * 1.2, q.x * 1.2 + q.y * 1.6) + vec2<f32>(3.1, 1.7);
        a *= 0.5;
    }
    return s;
}

fn oc_h3(p: vec3<f32>) -> vec3<f32> {
    var p3 = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yxx) * p3.zyx) * 2.0 - 1.0;
}

fn oc_noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let n000 = dot(oc_h3(i), f);
    let n100 = dot(oc_h3(i + vec3<f32>(1.0, 0.0, 0.0)), f - vec3<f32>(1.0, 0.0, 0.0));
    let n010 = dot(oc_h3(i + vec3<f32>(0.0, 1.0, 0.0)), f - vec3<f32>(0.0, 1.0, 0.0));
    let n110 = dot(oc_h3(i + vec3<f32>(1.0, 1.0, 0.0)), f - vec3<f32>(1.0, 1.0, 0.0));
    let n001 = dot(oc_h3(i + vec3<f32>(0.0, 0.0, 1.0)), f - vec3<f32>(0.0, 0.0, 1.0));
    let n101 = dot(oc_h3(i + vec3<f32>(1.0, 0.0, 1.0)), f - vec3<f32>(1.0, 0.0, 1.0));
    let n011 = dot(oc_h3(i + vec3<f32>(0.0, 1.0, 1.0)), f - vec3<f32>(0.0, 1.0, 1.0));
    let n111 = dot(oc_h3(i + vec3<f32>(1.0, 1.0, 1.0)), f - vec3<f32>(1.0, 1.0, 1.0));
    return mix(
        mix(mix(n000, n100, w.x), mix(n010, n110, w.x), w.y),
        mix(mix(n001, n101, w.x), mix(n011, n111, w.x), w.y),
        w.z
    );
}

fn oc_fbm3(p: vec3<f32>) -> f32 {
    return 0.5 * oc_noise3(p) + 0.25 * oc_noise3(p * 2.03 + vec3<f32>(1.7, 9.2, 3.1)) + 0.125 * oc_noise3(p * 4.01 + vec3<f32>(8.3, 2.8, 5.6));
}

fn oc_sys(id: i32) -> u32 {
    if (id == 0 || id == 1 || id == 3) { return 1u; }
    if (id == 16 || id == 19 || id == 20 || id == 21 || id == 22 || id == 23 || id == 24) { return 2u; }
    if (id == 5 || id == 8 || id == 9) { return 4u; }
    if (id == 2 || id == 4 || id == 6 || id == 7 || id == 10 || id == 11) { return 8u; }
    if (id == 25 || id == 31) { return 32u; }
    if (id == 29) { return 1u; }
    if (id == 30) { return 8u; }
    if (id == 32) { return 2u; }
    let parent = oc_parent(id);
    if (parent == 0) { return 1u; }
    if (parent == 8) { return 4u; }
    return 16u;
}

fn oc_vis(id: i32) -> bool {
    let sel = i32(u(15u));
    if (u(22u) > 0.5) {
        if (sel == 26 && id >= 33 && id <= 36) { return true; }
        if (id == oc_parent(sel)) { return true; }
        return id == sel || (id == 12 && (sel == 12 || sel == 13 || sel == 14 || sel == 17 || sel == 19 || sel == 20 || sel == 6 || sel == 4 || sel == 10 || sel == 11));
    }
    let sys = u32(clamp(u(19u), 0.0, 63.0));
    if ((sys & oc_sys(id)) == 0u) { return false; }
    if (id < 14) {
        let bits = u32(clamp(u(20u), 0.0, 16383.0));
        return (bits & (1u << u32(id))) != 0u;
    }
    if (id >= 28) {
        let bits3 = u32(clamp(u(29u), 0.0, 65535.0));
        return (bits3 & (1u << u32(id - 28))) != 0u;
    }
    let bits2 = u32(clamp(u(21u), 0.0, 16383.0));
    return (bits2 & (1u << u32(id - 14))) != 0u;
}

// Axis of the extraocular muscle cone: the globe's optical axis anteriorly, bending to the
// annulus of Zinn around the optic canal (nasal, behind the eye) toward the orbital apex.
// ---------------------------------------------------------------------------
// Orbit and visual-pathway frame. Right-eye model space (mm): globe centre at the origin, +X
// temporal (patient's right), +Y superior, +Z anterior. The body midline is at x = OC_MID (half of
// a ~62 mm interpupillary distance). In the Pathway view the scene is folded about the midline, so
// the left eye and the left hemisphere are exact mirror images.
// ---------------------------------------------------------------------------
const OC_MID: f32 = -31.0;
// Optic nerve centre line: leaves the globe 3-4 mm nasal to the posterior pole, runs an S-shaped
// orbital course (~25 mm, slack for eye movements) to the optic canal at the orbital apex, which
// lies ~14 mm medial to the globe centre (orbital axis ~23 deg from the visual axis), through the
// canal (~9 mm) and then rises medially (~13 mm) to the chiasm: ~47 mm in total.
const OC_N0: vec3<f32> = vec3<f32>(-4.07, 0.50, -10.6);
const OC_N1: vec3<f32> = vec3<f32>(-5.0, 0.95, -18.0);
const OC_N2: vec3<f32> = vec3<f32>(-9.2, 0.75, -25.0);
const OC_N3: vec3<f32> = vec3<f32>(-13.6, 1.2, -31.0);
const OC_N4: vec3<f32> = vec3<f32>(-18.0, 2.4, -39.0);
const OC_N5: vec3<f32> = vec3<f32>(-26.0, 5.8, -49.0);
// Optic tract: posterolateral chiasm corner -> around the cerebral peduncle -> LGN.
const OC_T0: vec3<f32> = vec3<f32>(-26.0, 7.2, -57.0);
const OC_T1: vec3<f32> = vec3<f32>(-20.5, 8.8, -65.5);
const OC_T2: vec3<f32> = vec3<f32>(-14.5, 10.6, -73.5);
const OC_LGN: vec3<f32> = vec3<f32>(-9.2, 12.4, -80.0);

fn oc_mirror(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(2.0 * OC_MID - p.x, p.y, p.z);
}

// Optic-nerve axis (x, y) at depth z (piecewise linear along OC_N0..OC_N5).
fn oc_nerve_axis(z: f32) -> vec2<f32> {
    var a = mix(OC_N0.xy, OC_N1.xy, clamp((OC_N0.z - z) / (OC_N0.z - OC_N1.z), 0.0, 1.0));
    a = mix(a, OC_N2.xy, clamp((OC_N1.z - z) / (OC_N1.z - OC_N2.z), 0.0, 1.0));
    a = mix(a, OC_N3.xy, clamp((OC_N2.z - z) / (OC_N2.z - OC_N3.z), 0.0, 1.0));
    a = mix(a, OC_N4.xy, clamp((OC_N3.z - z) / (OC_N3.z - OC_N4.z), 0.0, 1.0));
    a = mix(a, OC_N5.xy, clamp((OC_N4.z - z) / (OC_N4.z - OC_N5.z), 0.0, 1.0));
    return a;
}

// Axis of the muscle cone: the globe centre in front, the annulus of Zinn (around the optic canal)
// at the apex.
fn oc_muscle_axis(z: f32) -> vec2<f32> {
    return vec2<f32>(-13.0, 0.7) * smoothstep(-6.0, -31.0, z);
}

// The part that carries a part without a surface of its own, or -1.
fn oc_parent(id: i32) -> i32 {
    if (id >= 37 && id <= 39) { return 0; }
    if (id == 40 || id == 41 || id == 43) { return 8; }
    return select(-1, 12, id == 42);
}

// Front edge of the retina: 16 teeth, 0.9 mm long on the nasal side (means of Duane's Ophthalmology,
// vol. 3 ch. 26, and of a study of 70 eyes; the numbers vary widely).
fn oc_ora_z(p: vec3<f32>) -> f32 {
    let turn = atan2(p.y, p.x);
    let tooth = 0.5 + 0.5 * cos(16.0 * turn + 0.7 * sin(3.0 * turn));
    return OC_PLANA_BACK.y + tooth * tooth * tooth * mix(0.45, 0.95, smoothstep(0.5, -0.5, cos(turn)));
}

// Bony orbit (context for the Orbit preset): a four-sided pyramid (superellipse section) from the
// rim (~40 x 35 mm) to the apex at the optic canal ~40 mm back. The medial wall is nearly
// sagittal, the lateral wall diverges (orbital axis ~23 deg), and the lateral rim is recessed
// (~16 mm behind the corneal apex, the Hertel distance). Roof and upper walls removed
// (dissection view from above).
fn oc_orbit_sd(p: vec3<f32>) -> f32 {
    let t = clamp((7.0 - p.z) / 39.0, 0.0, 1.0);
    let c = mix(vec2<f32>(1.0, 0.5), vec2<f32>(-13.0, 0.7), t);
    let bulge = 2.4 * sin(t * OC_PI) * (1.0 - t);
    let a = mix(20.0, 5.2, t) + bulge;
    let b = mix(17.5, 5.0, t) + bulge;
    let rel = (p.xy - c) / vec2<f32>(a, b);
    let k = pow(pow(abs(rel.x), 4.0) + pow(abs(rel.y), 4.0), 0.25);
    var d = (abs((k - 1.0) * min(a, b)) - 1.1) * 0.7;
    d = max(d, p.z - (7.0 - 0.5 * max(p.x - 2.0, 0.0)));
    d = max(d, -33.0 - p.z);
    d = max(d, (p.y - c.y) - 0.30 * b);
    return d;
}

// Squashed capsule (white-matter bands are wider than thick); conservative distance.
fn oc_band(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32, flat_: f32) -> f32 {
    let k = vec3<f32>(1.0, flat_, 1.0);
    return oc_capsule(p * k, a * k, b * k, r) / flat_;
}

// Optic chiasm bundles (folded, right-side coordinates): x = this eye's nasal fibres crossing to
// the other tract, y = the other eye's nasal fibres arriving in this tract, z = this eye's
// temporal fibres staying on this side.
fn oc_chiasm_parts(p: vec3<f32>) -> vec3<f32> {
    let xa = oc_band(p, OC_N5, oc_mirror(OC_T0), 2.2, 1.7);
    let xb = oc_band(p, oc_mirror(OC_N5), OC_T0, 2.2, 1.7);
    let un = oc_band(p, OC_N5, OC_T0, 2.0, 1.7);
    return vec3<f32>(xa, xb, un);
}

// Optic radiation bundles from the LGN to the calcarine banks (smooth Catmull-Rom curves):
// x = Meyer's loop (inferior retina, superior field) sweeping forward around the temporal horn,
// y = central/macular fibres to the occipital pole, z = dorsal (parietal) fibres (superior
// retina, inferior field). Outside their bounding box only the box distance is returned.
fn oc_radiation_parts(p: vec3<f32>) -> vec3<f32> {
    let bq = abs(p - vec3<f32>(-7.77, 16.32, -108.50)) - vec3<f32>(14.23, 10.68, 40.00);
    let bd = length(max(bq, vec3<f32>(0.0))) + min(max(bq.x, max(bq.y, bq.z)), 0.0);
    if (bd > 2.0) { return vec3<f32>(bd); }
    var m = oc_capsule(p, vec3<f32>(-6.00, 11.00, -78.50), vec3<f32>(-4.05, 9.52, -73.94), 1.60);
    m = min(m, oc_capsule(p, vec3<f32>(-4.05, 9.52, -73.94), vec3<f32>(-2.00, 8.40, -71.00), 1.58));
    m = min(m, oc_capsule(p, vec3<f32>(-2.00, 8.40, -71.00), vec3<f32>(0.61, 8.14, -72.06), 1.56));
    m = min(m, oc_capsule(p, vec3<f32>(0.61, 8.14, -72.06), vec3<f32>(2.80, 8.60, -76.50), 1.53));
    m = min(m, oc_capsule(p, vec3<f32>(2.80, 8.60, -76.50), vec3<f32>(3.96, 9.96, -84.97), 1.51));
    m = min(m, oc_capsule(p, vec3<f32>(3.96, 9.96, -84.97), vec3<f32>(3.40, 11.80, -96.00), 1.49));
    m = min(m, oc_capsule(p, vec3<f32>(3.40, 11.80, -96.00), vec3<f32>(-0.14, 13.85, -109.22), 1.47));
    m = min(m, oc_capsule(p, vec3<f32>(-0.14, 13.85, -109.22), vec3<f32>(-5.50, 15.80, -122.00), 1.44));
    m = min(m, oc_capsule(p, vec3<f32>(-5.50, 15.80, -122.00), vec3<f32>(-12.18, 17.10, -130.62), 1.42));
    m = min(m, oc_capsule(p, vec3<f32>(-12.18, 17.10, -130.62), vec3<f32>(-19.50, 18.20, -138.00), 1.40));
    var c = oc_capsule(p, vec3<f32>(-6.20, 12.80, -82.00), vec3<f32>(-3.09, 13.47, -86.52), 1.60);
    c = min(c, oc_capsule(p, vec3<f32>(-3.09, 13.47, -86.52), vec3<f32>(0.03, 14.15, -91.04), 1.57));
    c = min(c, oc_capsule(p, vec3<f32>(0.03, 14.15, -91.04), vec3<f32>(1.60, 15.00, -97.00), 1.54));
    c = min(c, oc_capsule(p, vec3<f32>(1.60, 15.00, -97.00), vec3<f32>(0.91, 16.24, -105.63), 1.51));
    c = min(c, oc_capsule(p, vec3<f32>(0.91, 16.24, -105.63), vec3<f32>(-1.33, 17.67, -115.70), 1.48));
    c = min(c, oc_capsule(p, vec3<f32>(-1.33, 17.67, -115.70), vec3<f32>(-4.50, 18.80, -125.00), 1.44));
    c = min(c, oc_capsule(p, vec3<f32>(-4.50, 18.80, -125.00), vec3<f32>(-8.71, 19.39, -132.52), 1.41));
    c = min(c, oc_capsule(p, vec3<f32>(-8.71, 19.39, -132.52), vec3<f32>(-13.86, 19.70, -139.26), 1.38));
    c = min(c, oc_capsule(p, vec3<f32>(-13.86, 19.70, -139.26), vec3<f32>(-19.00, 20.00, -146.00), 1.35));
    var d = oc_capsule(p, vec3<f32>(-7.00, 14.60, -81.00), vec3<f32>(-4.49, 16.43, -85.22), 1.60);
    d = min(d, oc_capsule(p, vec3<f32>(-4.49, 16.43, -85.22), vec3<f32>(-1.97, 18.27, -89.44), 1.57));
    d = min(d, oc_capsule(p, vec3<f32>(-1.97, 18.27, -89.44), vec3<f32>(-0.60, 20.00, -95.00), 1.54));
    d = min(d, oc_capsule(p, vec3<f32>(-0.60, 20.00, -95.00), vec3<f32>(-0.73, 21.83, -103.19), 1.51));
    d = min(d, oc_capsule(p, vec3<f32>(-0.73, 21.83, -103.19), vec3<f32>(-2.00, 23.57, -112.70), 1.48));
    d = min(d, oc_capsule(p, vec3<f32>(-2.00, 23.57, -112.70), vec3<f32>(-4.50, 24.50, -121.00), 1.44));
    d = min(d, oc_capsule(p, vec3<f32>(-4.50, 24.50, -121.00), vec3<f32>(-8.68, 24.13, -126.81), 1.41));
    d = min(d, oc_capsule(p, vec3<f32>(-8.68, 24.13, -126.81), vec3<f32>(-14.09, 22.97, -131.41), 1.38));
    d = min(d, oc_capsule(p, vec3<f32>(-14.09, 22.97, -131.41), vec3<f32>(-19.50, 21.80, -136.00), 1.35));
    return vec3<f32>(m, c, d);
}

// Polynomial smooth minimum (blends neighbouring fibre bundles into one sheet).
fn oc_smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}
// Primary visual cortex: a ~2 mm cortical sheet lining the calcarine fissure on the medial
// occipital surface. The upper bank (cuneus, inferior field) and lower bank (lingual gyrus,
// superior field) meet at the fundus ~8-10 mm deep; the macula is represented at the occipital
// pole (posterior end), the periphery anteriorly. Folded (right-hemisphere) coordinates.
fn oc_v1_sd(p: vec3<f32>) -> f32 {
    let u_ = clamp((p.z + 149.0) / 34.0, 0.0, 1.0);
    // The fissure narrows and becomes shallow toward the occipital pole, so V1 ends in a rounded
    // pole instead of a flat face.
    let tp = smoothstep(0.0, 0.18, u_);
    let yc = 20.0 + 1.2 * sin(u_ * OC_PI);
    let depth = mix(7.5, 10.5, sin(u_ * OC_PI)) * mix(0.35, 1.0, tp);
    let hm = mix(2.2, mix(8.0, 3.0, u_), tp);
    let xm = OC_MID + 1.6;
    let xf = xm + depth;
    let m = vec2<f32>(p.x, p.y - yc);
    var d = oc_seg2(m, vec2<f32>(xm, hm), vec2<f32>(xm, 1.5));
    d = min(d, oc_seg2(m, vec2<f32>(xm, 1.5), vec2<f32>(xf, 1.1)));
    d = min(d, oc_seg2(m, vec2<f32>(xf, 1.1), vec2<f32>(xf + 0.6, 0.0)));
    d = min(d, oc_seg2(m, vec2<f32>(xf + 0.6, 0.0), vec2<f32>(xf, -1.1)));
    d = min(d, oc_seg2(m, vec2<f32>(xf, -1.1), vec2<f32>(xm, -1.5)));
    d = min(d, oc_seg2(m, vec2<f32>(xm, -1.5), vec2<f32>(xm, -hm)));
    d -= 1.0;
    let dz = max(-149.0 - p.z, p.z + 115.0);
    return (length(max(vec2<f32>(d, dz), vec2<f32>(0.0))) + min(max(d, dz), 0.0)) * 0.7;
}

// Visual hemifield carried at p (folded coordinates): +1 right field, -1 left field, 0 none.
// Right eye: nasal (medial) fibres see the temporal = right field and cross; every structure
// behind the chiasm on the right carries the LEFT field. Flipped on the mirrored (left) side.
fn oc_field_code(id: i32, p: vec3<f32>) -> f32 {
    var c = 0.0;
    if (id == 18) {
        c = select(-1.0, 1.0, p.x < oc_nerve_axis(p.z).x);
    } else if (id == 33) {
        let k = oc_chiasm_parts(p);
        c = select(-1.0, 1.0, k.x < min(k.y, k.z));
    } else if (id == 34 || id == 35 || id == 36 || id == 27) {
        c = -1.0;
    }
    return select(c, -c, oc_left);
}

fn oc_field_col(code: f32) -> vec3<f32> {
    if (code > 0.5) { return vec3<f32>(0.93, 0.60, 0.20); }
    if (code < -0.5) { return vec3<f32>(0.22, 0.58, 0.84); }
    return vec3<f32>(0.85, 0.80, 0.74);
}

// Translucent "glass brain" for the Pathway view: the two cerebral hemispheres as ellipsoids cut
// flat at their medial surfaces (~165 x 140 x 100 mm brain; frontal poles above the orbits,
// occipital poles ~16 cm behind the corneas). Returns (rim, fill) for the parts before `tmax`.
fn oc_ghost(ro: vec3<f32>, rd: vec3<f32>, tmax: f32) -> vec2<f32> {
    var rim = 0.0;
    var fill = 0.0;
    for (var k = oc_zero(); k < 2; k = k + 1) {
        let sgn = select(1.0, -1.0, k == 1);
        let c = vec3<f32>(OC_MID + sgn * 20.0, 35.0, -77.0);
        let rr = vec3<f32>(50.0, 50.0, 80.0);
        let o = (ro - c) / rr;
        let dd = rd / rr;
        let a = dot(dd, dd);
        let b = dot(o, dd);
        let h = b * b - a * (dot(o, o) - 1.0);
        if (h <= 0.0) { continue; }
        let sq = sqrt(h);
        var t0 = (-b - sq) / a;
        var t1 = (-b + sq) / a;
        let xm = OC_MID + sgn * 0.5;
        let rdx = select(rd.x, 1.0e-6, abs(rd.x) < 1.0e-6);
        let tp = (xm - ro.x) / rdx;
        var plane_entry = false;
        if (rd.x * sgn > 0.0) {
            if (tp > t0) { t0 = tp; plane_entry = true; }
        } else {
            t1 = min(t1, tp);
        }
        t0 = max(t0, 0.0);
        if (t1 <= t0 || t0 >= tmax) { continue; }
        if (!plane_entry) {
            let pe = ro + rd * t0;
            let nn = normalize((pe - c) / (rr * rr));
            rim += pow(1.0 - abs(dot(nn, rd)), 3.0);
        }
        fill += clamp((min(t1, tmax) - t0) / 70.0, 0.0, 1.0);
    }
    return vec2<f32>(clamp(rim, 0.0, 1.0), clamp(fill, 0.0, 1.0));
}

// A rectus muscle as a flat strap (not a tube): a thin, ~10 mm wide tendon fan inserting on the
// sclera behind the limbus, a belly that wraps the globe (arc of contact) and then runs straight
// back through the orbit to the annulus of Zinn. Cross-section is a lens-shaped ribbon with thin
// edges. Works in cylindrical coordinates around the cone axis, so the strap follows the globe.
fn oc_rectus(p: vec3<f32>, dir: vec2<f32>, th_i: f32) -> f32 {
    let pc = p.xy - oc_muscle_axis(p.z);
    let s = dot(pc, dir);
    let w = dot(pc, vec2<f32>(-dir.y, dir.x));
    let rho = length(pc);
    let lat = rho * atan2(w, s);
    // Insertion line is convex toward the limbus: rotate the meridian point slightly at the edges.
    let dl = 0.07 * clamp(lat * lat / 22.0, 0.0, 1.0);
    let m = vec2<f32>(rho * cos(dl) + p.z * sin(dl), -rho * sin(dl) + p.z * cos(dl));
    let p0 = vec2<f32>(12.04 * sin(th_i), 12.04 * cos(th_i));
    let p1 = vec2<f32>(12.30 * sin(th_i + 0.30), 12.30 * cos(th_i + 0.30));
    let p2 = vec2<f32>(12.44 * sin(th_i + 0.62), 12.44 * cos(th_i + 0.62));
    let p3 = vec2<f32>(12.52 * sin(th_i + 0.95), 12.52 * cos(th_i + 0.95));
    let p4 = vec2<f32>(12.55 * sin(th_i + 1.25), 12.55 * cos(th_i + 1.25));
    let p5 = vec2<f32>(3.1, -31.0);
    var d2 = oc_seg2(m, p0, p1);
    d2 = min(d2, oc_seg2(m, p1, p2));
    d2 = min(d2, oc_seg2(m, p2, p3));
    d2 = min(d2, oc_seg2(m, p3, p4));
    d2 = min(d2, oc_seg2(m, p4, p5));
    let tz = clamp((p0.y - p.z) / (p0.y + 31.0), 0.0, 1.0);
    // Thin tendon (~0.3 mm) -> belly ~1 mm on the globe -> ~2 mm in the mid orbit -> apex.
    let th = mix(0.16, 0.50, smoothstep(0.02, 0.12, tz)) + 0.45 * smoothstep(0.15, 0.45, tz) * (1.0 - smoothstep(0.70, 1.0, tz));
    // Fusiform outline: ~10 mm tendon fan, belly bulging a little, tapering to the annulus.
    let hw = (mix(4.6, 3.8, smoothstep(0.0, 0.10, tz)) + 0.45 * sin(clamp((tz - 0.06) / 0.62, 0.0, 1.0) * OC_PI))
        * mix(1.0, 0.30, smoothstep(0.52, 1.0, tz));
    // Elliptical ribbon cross-section (feathered thin edges), conservatively scaled distance.
    let e = vec2<f32>(lat / hw, d2 / th);
    // The cone axis bends ~13 mm medially toward the apex: scale for the sheared frame.
    return (length(e) - 1.0) * th * 0.8;
}

// ---------------------------------------------------------------------------
// Scene SDF
// ---------------------------------------------------------------------------

fn oc_map(p_w: vec3<f32>) -> OcHit {
    var res = OcHit(1.0e5, -1);
    let cut_on = u(10u) > 0.0005;
    let ex = clamp(u(11u), 0.0, 1.0);
    let rp = clamp(u(12u), 0.9, 4.4);
    let view_mode = i32(u(9u) + 0.5);
    // Pathway view: fold about the body midline -> the left eye / hemisphere is the mirror image.
    let p = select(p_w, oc_mirror(p_w), view_mode == 2 && p_w.x < OC_MID);
    let r = length(p);
    let sclera_vis = oc_vis(0);
    let inner = cut_on || ex > 0.01 || !sclera_vis || abs(u(31u)) > 0.5 || view_mode == 3;
    // The iris and the lens hide what hangs behind them while the globe is closed.
    let behind_iris = inner || !oc_vis(5) || !oc_vis(7);

    if (sclera_vis) {
        var d = abs(r - 11.62) - 0.24;
        if (p.z > 7.5) { d = min(max(d, p.z - 0.873 * r + 0.255), oc_angle_sd(vec2<f32>(length(p.xy), p.z))); }
        d = oc_cut(d, p);
        if (d < res.d) { res = OcHit(d, 0); }
    }
    if (inner) {
        let cone_ok = p.z < 9.5 || p.z <= 0.873 * r - 0.255;
        // Choroid continues forward as the ciliary-body stroma; retina and RPE end at the ora
        // serrata (~6-7 mm behind the limbus) where the pars plana begins.
        if (cone_ok && oc_vis(16)) {
            var d = abs(r - 11.26) - 0.115;
            d = max(d, p.z - OC_PLANA_BACK.y - 0.2);
            d = oc_cut(d, p);
            if (d < res.d) { res = OcHit(d, 16); }
        }
        if (cone_ok && oc_vis(15)) {
            var d = abs(r - 11.11) - 0.035;
            d = max(d, p.z - OC_PLANA_BACK.y);
            d = oc_cut(d, p);
            if (d < res.d) { res = OcHit(d, 15); }
        }
        if (cone_ok && oc_vis(12)) {
            var d = abs(r - 11.02) - 0.08;
            if (p.z > 3.6) { d = max(d, 0.8 * (p.z - oc_ora_z(p))); }
            d = oc_cut(d, p);
            if (d < res.d) { res = OcHit(d, 12); }
        }
    }
    if (abs(u(31u)) > 0.5 && oc_vis(1) && p.z > 9.0) {
        // Cornea as a solid only for 3D-slicer cut faces (the transparent dome itself is the
        // analytic refraction layer; marching steps through this shell, see oc_render).
        let dc = oc_cornea_sd(p);
        let edge = length(p.xy) - OC_SCHWALBE.x - 0.5 * (p.z - OC_SCHWALBE.y);
        let d = max(max(dc.x, -dc.y), max(OC_SCHWALBE.y - p.z, 0.89 * edge));
        if (d < res.d) { res = OcHit(d, 1); }
    }
    if (oc_vis(3)) {
        let rho = length(p.xy);
        let d = length(vec2<f32>(rho - 5.90, p.z - 10.08)) - 0.17;
        if (d < res.d) { res = OcHit(d, 3); }
    }
    let orbit_vessels = view_mode != 2;
    if (r <= 10.6 && oc_vis(23) && orbit_vessels) { res.d = min(res.d, 11.5 - r); }
    if (r > 10.6 && oc_vis(23) && orbit_vessels) {
        // Vortex veins: one per oblique quadrant, leaving the sclera through an oblique canal just
        // behind the equator and running back to the superior / inferior ophthalmic veins.
        var d = 1.0e5;
        for (var k = 0; k < 4; k = k + 1) {
            let th = 0.785398 + f32(k) * 1.570796;
            let cs = cos(th);
            let sn = sin(th);
            let z0 = select(-1.3, -2.4, sn > 0.0);
            let r0 = sqrt(11.90 * 11.90 - z0 * z0);
            let a = vec3<f32>(r0 * cs, r0 * sn, z0);
            let zm = z0 - 3.6;
            let rm = sqrt(12.36 * 12.36 - zm * zm);
            let mm = vec3<f32>(rm * cs, rm * sn, zm);
            let ze = z0 - 10.0;
            let e = vec3<f32>(cs * 7.4, sn * 8.4, ze);
            d = min(d, oc_capsule(p, a, mm, 0.24));
            d = min(d, oc_capsule(p, mm, e, 0.29));
        }
        if (d < res.d) { res = OcHit(d, 23); }
    }
    if (oc_vis(22) && orbit_vessels) {
        // Ophthalmic artery crossing over the optic nerve, medial and lateral posterior ciliary
        // trunks, a ring of tortuous short PCAs piercing the sclera around the nerve head, and the
        // two long PCAs entering on the horizontal meridian (nasal and temporal). All outside the
        // globe; bounded so the loop only runs near the posterior pole.
        let pc = p - vec3<f32>(-6.5, 0.6, -21.0);
        let bb = dot(pc, pc);
        var d = sqrt(bb) - 12.4;
        if (bb < 170.0) {
            // Enters through the optic canal inferolateral to the nerve, crosses over it in the
            // mid-orbit (lateral -> medial) and continues medially.
            let oa0 = vec3<f32>(-10.0, -0.8, -29.5);
            let oa1 = vec3<f32>(-6.6, 1.9, -24.0);
            let oa2 = vec3<f32>(-8.8, 3.3, -22.4);
            let oa3 = vec3<f32>(-11.0, 2.2, -20.4);
            d = oc_capsule(p, oa0, oa1, 0.30);
            d = min(d, oc_capsule(p, oa1, oa2, 0.28));
            d = min(d, oc_capsule(p, oa2, oa3, 0.22));
            let lat_t = vec3<f32>(-2.4, 0.5, -18.2);
            let med_t = vec3<f32>(-7.8, 0.6, -18.4);
            d = min(d, oc_capsule(p, oa1, lat_t, 0.16));
            d = min(d, oc_capsule(p, oa2, med_t, 0.16));
            for (var k = 0; k < 6; k = k + 1) {
                let an = 0.30 + f32(k) * 1.0472;
                let cs = cos(an);
                let sn = sin(an);
                let c1 = vec3<f32>(-4.46 + 2.45 * cs, 0.74 + 2.45 * sn, -17.0);
                let xy = vec2<f32>(-4.33 + 2.55 * cs, 0.27 + 2.55 * sn);
                let zs = -sqrt(max(11.92 * 11.92 - dot(xy, xy), 1.0));
                let mid = vec3<f32>(-4.27 + 2.30 * cos(an + 0.32), 0.51 + 2.30 * sin(an + 0.32), mix(zs, -17.0, 0.45));
                let st = select(med_t, lat_t, cs > 0.0);
                d = min(d, oc_capsule(p, st, c1, 0.115));
                d = min(d, oc_capsule(p, c1, mid, 0.105));
                d = min(d, oc_capsule(p, mid, vec3<f32>(xy, zs), 0.095));
            }
            d = min(d, oc_capsule(p, lat_t, vec3<f32>(-0.7, 0.35, -15.0), 0.13));
            d = min(d, oc_capsule(p, vec3<f32>(-0.7, 0.35, -15.0), vec3<f32>(-0.55, 0.30, -11.90), 0.12));
            d = min(d, oc_capsule(p, med_t, vec3<f32>(-8.2, 0.40, -13.5), 0.13));
            d = min(d, oc_capsule(p, vec3<f32>(-8.2, 0.40, -13.5), vec3<f32>(-7.95, 0.35, -8.95), 0.12));
        }
        if (d < res.d) { res = OcHit(d, 22); }
    }
    // Muscles hug the outside of the globe: inside r < 10.8 they are at least (10.8 - r) away.
    // Nothing in the muscle cone extends past the anterior insertion at z≈6.6.
    // Keep a conservative step to its bounding plane instead of testing all
    // four straps and the obliques during every corneal and iris ray step.
    let muscles_on = oc_vis(25) && view_mode != 2 && p.z < 7.6;
    if (p.z >= 7.6 && view_mode != 2 && oc_vis(25)) { res.d = min(res.d,p.z-7.15); }
    if (r < 10.8 && muscles_on) { res.d = min(res.d, 11.6 - r); }
    if (r >= 10.8 && muscles_on) {
        // Right eye: +X temporal (lateral rectus), -X nasal (medial rectus), +Y superior, -Y inferior.
        // Insertions sit progressively closer to the limbus medially (5.5 mm) than laterally (6.9 mm).
        // Spiral of Tillaux: insertions 5.5 (medial), 6.5 (inferior), 6.9 (lateral) and 7.7 mm
        // (superior) behind the limbus -> polar insertion angles below.
        var dm = oc_rectus(p, vec2<f32>(0.0, 1.0), 1.18);
        dm = min(dm, oc_rectus(p, vec2<f32>(0.0, -1.0), 1.08));
        dm = min(dm, oc_rectus(p, vec2<f32>(-1.0, 0.0), 0.99));
        dm = min(dm, oc_rectus(p, vec2<f32>(1.0, 0.0), 1.11));
        // Superior oblique: belly from the apex to the trochlea, then a tendon reflected
        // posterolaterally under the superior rectus to the superotemporal sclera.
        // Belly along the superomedial wall from the apex to the trochlea (~5 mm behind the
        // superomedial rim); the reflected tendon then runs posterolaterally under the SR.
        // Without the bony orbit (which anchors trochlea and origin) the obliques are shown
        // sectioned ~4 mm from the globe, like a dissection, instead of ending in mid-air.
        var dob = oc_capsule(p, vec3<f32>(-15.6, 4.0, -30.0), vec3<f32>(-14.6, 10.2, -6.0), 0.72);
        dob = min(dob, oc_capsule(p, vec3<f32>(-14.6, 10.2, -6.0), vec3<f32>(-13.4, 11.8, 3.0), 0.32));
        dob = min(dob, oc_capsule(p, vec3<f32>(-13.4, 11.8, 3.0), vec3<f32>(-7.5, 12.8, 0.6), 0.27));
        dob = min(dob, oc_capsule(p, vec3<f32>(-7.5, 12.8, 0.6), vec3<f32>(1.8, 12.1, -2.4), 0.24));
        dob = min(dob, oc_capsule(p, vec3<f32>(1.8, 12.1, -2.4), vec3<f32>(6.4, 9.6, -6.8), 0.30));
        // Inferior oblique: from the anteronasal orbital floor posterolaterally beneath the globe.
        dob = min(dob, oc_capsule(p, vec3<f32>(-13.0, -10.8, 4.5), vec3<f32>(-7.0, -12.5, 1.8), 0.58));
        dob = min(dob, oc_capsule(p, vec3<f32>(-7.0, -12.5, 1.8), vec3<f32>(-2.0, -11.8, -0.8), 0.62));
        dob = min(dob, oc_capsule(p, vec3<f32>(-2.0, -11.8, -0.8), vec3<f32>(3.8, -10.9, -4.8), 0.70));
        dob = min(dob, oc_capsule(p, vec3<f32>(3.8, -10.9, -4.8), vec3<f32>(8.8, -5.9, -8.6), 0.72));
        if (u(35u) < 0.5) { dob = max(dob, r - 15.6); }
        dm = min(dm, dob);
        dm = max(dm, 11.86 - r);
        if (dm < res.d) { res = OcHit(dm, 25); }
    }
    if (behind_iris && oc_vis(8)) {
        let q = p - vec3<f32>(0.0, 0.0, ex * 2.2);
        let m = vec2<f32>(length(q.xy), q.z);
        // Nothing of it lies outside this slab, so far rays skip the outline.
        let far = max(max(q.z - 9.4, 4.4 - q.z), 4.2 - m.x);
        if (far < res.d) {
            let d = oc_cut(oc_ciliary_sd(m, atan2(q.y, q.x)), p);
            if (d < res.d) { res = OcHit(d, 8); }
        }
    }
    if (behind_iris && oc_vis(9)) {
        let q = p - vec3<f32>(0.0, 0.0, ex * 3.2);
        let d = oc_cut(oc_zonule_sd(vec2<f32>(length(q.xy), q.z), atan2(q.y, q.x)), p);
        if (d < res.d) { res = OcHit(d, 9); }
    }
    if (oc_vis(7)) {
        let q = p - vec3<f32>(0.0, 0.0, ex * 4.6);
        let d = oc_cut(oc_lens_sd(vec2<f32>(length(q.xy), q.z)), p);
        if (d < res.d) { res = OcHit(d, 7); }
    }
    if (oc_vis(5)) {
        let q = p - vec3<f32>(0.0, 0.0, ex * 8.5);
        let d = oc_cut(oc_iris_sd(vec2<f32>(length(q.xy), q.z), rp), p);
        if (d < res.d) { res = OcHit(d, 5); }
    }
    if (oc_vis(18)) {
        // Orbital optic nerve in its dural sheath (~3.2 mm): leaves the globe 3-4 mm nasal to the
        // posterior pole with a gentle S-shaped slack toward the optic canal. Starts inside the
        // scleral wall (r > 11.55) so nothing protrudes into the vitreous.
        var d = oc_capsule(p, OC_N0, OC_N1, 1.62);
        d = min(d, oc_capsule(p, OC_N1, OC_N2, 1.60));
        d = min(d, oc_capsule(p, OC_N2, OC_N3, 1.56));
        // Intracanalicular segment (dura fused with the periosteum of the canal).
        d = min(d, oc_capsule(p, OC_N3, OC_N4, 1.45));
        d = max(d, 11.55 - r);
        if (d < res.d) { res = OcHit(d, 18); }
    }
    if (oc_vis(21) && orbit_vessels) {
        // Central retinal artery and vein entering the nerve inferomedially ~10 mm behind the globe.
        var d = oc_capsule(p, vec3<f32>(-8.0, -3.6, -23.4), vec3<f32>(-6.8, -0.75, -21.0), 0.13);
        d = min(d, oc_capsule(p, vec3<f32>(-7.2, -3.9, -22.4), vec3<f32>(-6.3, -0.70, -20.2), 0.16));
        if (d < res.d) { res = OcHit(d, 21); }
    }
    if (u(35u) > 0.5 && oc_vis(29)) {
        let d = oc_orbit_sd(p);
        if (d < res.d) { res = OcHit(d, 29); }
    }
    // Orbital adnexa (gland, levator, veins, lacrimal artery) are drawn with the bony orbit only
    // (Orbit preset) — on a bare globe they would float in front of it. All lie within ~34 mm.
    let adnexa_near = u(35u) > 0.5 && length(p - vec3<f32>(-3.0, 4.0, -12.0)) - 34.0 < res.d;
    if (adnexa_near && oc_vis(30)) {
        // Lacrimal gland in the lacrimal fossa (superotemporal, behind the orbital rim).
        let gq = p - vec3<f32>(13.0, 10.0, -0.5);
        var d = oc_ellipsoid(vec3<f32>(gq.x * 0.5 - gq.y * 0.85, gq.x * 0.85 + gq.y * 0.5, gq.z), vec3<f32>(9.0, 2.5, 5.5));
        // Lobules (~2 mm) on the surface.
        if (d < 1.0) { d = (d - 0.22 * oc_noise3(gq * 0.95)) * 0.8; }
        if (d < res.d) { res = OcHit(d, 30); }
    }
    if (adnexa_near && oc_vis(31)) {
        // Levator palpebrae superioris above the superior rectus, fanning into its aponeurosis.
        var d = oc_capsule(p, vec3<f32>(-13.0, 5.4, -31.0), vec3<f32>(-3.0, 13.0, -10.0), 1.15);
        d = min(d, oc_capsule(p, vec3<f32>(-3.0, 13.0, -10.0), vec3<f32>(0.8, 14.0, 3.0), 1.0));
        let fan = vec3<f32>(p.x - 0.8, p.y - 13.6, p.z - 8.0);
        d = min(d, max(max(abs(fan.x) - 7.5 - 0.35 * fan.z, abs(fan.y + 0.35 * fan.z) - 0.35), abs(fan.z) - 5.0));
        if (d < res.d) { res = OcHit(d, 31); }
    }
    if (adnexa_near && oc_vis(32)) {
        // Superior ophthalmic vein (medial canthus -> above SR -> superior orbital fissure) and
        // the smaller inferior ophthalmic vein along the floor; the vortex veins drain into them.
        var d = oc_capsule(p, vec3<f32>(-15.0, 9.0, 6.0), vec3<f32>(-8.5, 13.6, -2.0), 0.95);
        d = min(d, oc_capsule(p, vec3<f32>(-8.5, 13.6, -2.0), vec3<f32>(-0.5, 12.4, -13.0), 1.0));
        d = min(d, oc_capsule(p, vec3<f32>(-0.5, 12.4, -13.0), vec3<f32>(-6.0, 6.4, -25.5), 1.05));
        d = min(d, oc_capsule(p, vec3<f32>(-6.0, 6.4, -25.5), vec3<f32>(-10.2, 4.4, -31.5), 1.05));
        d = min(d, oc_capsule(p, vec3<f32>(-9.0, -11.2, 8.0), vec3<f32>(-2.0, -13.4, -4.0), 0.7));
        d = min(d, oc_capsule(p, vec3<f32>(-2.0, -13.4, -4.0), vec3<f32>(-2.5, -9.0, -19.0), 0.7));
        d = min(d, oc_capsule(p, vec3<f32>(-2.5, -9.0, -19.0), vec3<f32>(-9.5, -2.6, -30.5), 0.75));
        if (d < res.d) { res = OcHit(d, 32); }
    }
    if (adnexa_near && oc_vis(22)) {
        // Lacrimal artery: from the ophthalmic artery along the upper border of the lateral rectus
        // to the lacrimal gland.
        var d = oc_capsule(p, vec3<f32>(-10.0, -0.8, -29.5), vec3<f32>(-9.6, 2.4, -27.0), 0.27);
        d = min(d, oc_capsule(p, vec3<f32>(-9.6, 2.4, -27.0), vec3<f32>(3.8, 5.2, -15.0), 0.26));
        d = min(d, oc_capsule(p, vec3<f32>(3.8, 5.2, -15.0), vec3<f32>(11.2, 8.8, -4.0), 0.24));
        d = min(d, oc_capsule(p, vec3<f32>(11.2, 8.8, -4.0), vec3<f32>(12.2, 9.2, 0.5), 0.22));
        if (d < res.d) { res = OcHit(d, 22); }
    }
    if (oc_vis(28) && orbit_vessels) {
        // Short ciliary nerves: ciliary ganglion near the orbital apex + fine branches that
        // travel forward around the optic nerve and pierce the posterior sclera.
        // The ganglion lies lateral to the optic nerve, between it and the lateral rectus.
        var dn = length(p - vec3<f32>(-5.0, 0.4, -22.8)) - 0.62;
        dn = min(dn, oc_capsule(p, vec3<f32>(-5.0, 0.67, -22.3), vec3<f32>(-2.9, 2.1, -16.5), 0.17));
        dn = min(dn, oc_capsule(p, vec3<f32>(-2.9, 2.1, -16.5), vec3<f32>(-4.4, 1.5, -10.6), 0.15));
        dn = min(dn, oc_capsule(p, vec3<f32>(-5.0, 0.12, -22.3), vec3<f32>(-3.0, -1.2, -16.8), 0.16));
        dn = min(dn, oc_capsule(p, vec3<f32>(-3.0, -1.2, -16.8), vec3<f32>(-4.8, -1.2, -10.5), 0.14));
        dn = min(dn, oc_capsule(p, vec3<f32>(-5.1, -0.2, -22.3), vec3<f32>(-8.6, -1.6, -17.0), 0.14));
        dn = min(dn, oc_capsule(p, vec3<f32>(-8.6, -1.6, -17.0), vec3<f32>(-5.8, 0.2, -10.7), 0.13));
        if (dn < res.d) { res = OcHit(dn, 28); }
    }
    if (view_mode == 2) {
        // Visual pathway, both sides through the fold: intracranial optic nerves -> chiasm ->
        // optic tracts -> LGN -> optic radiations (incl. Meyer's loop) -> V1 (calcarine banks).
        if (oc_vis(18)) {
            let d = oc_band(p, OC_N4, OC_N5, 1.5, 1.35);
            if (d < res.d) { res = OcHit(d, 18); }
        }
        if (oc_vis(33)) {
            let k = oc_chiasm_parts(p);
            let d = min(min(k.x, k.y), k.z);
            if (d < res.d) { res = OcHit(d, 33); }
        }
        if (oc_vis(34)) {
            var d = oc_band(p, OC_T0, OC_T1, 1.9, 1.6);
            d = min(d, oc_band(p, OC_T1, OC_T2, 1.9, 1.6));
            d = min(d, oc_band(p, OC_T2, OC_LGN, 1.8, 1.5));
            if (d < res.d) { res = OcHit(d, 34); }
        }
        if (oc_vis(35)) {
            // Hat-shaped nucleus (~10 x 6 mm) with the hilum underneath.
            let q = p - OC_LGN;
            var d = oc_ellipsoid(q, vec3<f32>(4.6, 3.0, 5.2));
            d = max(d, -oc_ellipsoid(q + vec3<f32>(0.0, 3.2, 0.0), vec3<f32>(2.2, 1.6, 3.0)));
            if (d < res.d) { res = OcHit(d, 35); }
        }
        if (oc_vis(36)) {
            let k = oc_radiation_parts(p);
            let d = oc_smin(oc_smin(k.x, k.y, 2.5), k.z, 2.5);
            if (d < res.d) { res = OcHit(d, 36); }
        }
        if (oc_vis(27)) {
            let d = oc_v1_sd(p);
            if (d < res.d) { res = OcHit(d, 27); }
        }
    }
    // 3D slicer: intersect the whole scene with a half-space (max distributes over the union).
    // When the plane is the active constraint the hit is a cap: flag it with id + 64.
    if (!oc_noclip) {
        let ps = oc_slicer_sd(p_w);
        if (ps > res.d) { res = OcHit(ps, select(-1, res.id + 64, res.id >= 0)); }
    }
    return res;
}

// ---------------------------------------------------------------------------
// Studio environment, retinal vessels and retina colour
// ---------------------------------------------------------------------------

// Rectangular studio softbox reflection (angular box in the tangent plane of `ldir`). Gives the
// wet cornea and limbus a photo-like window reflection instead of only round blobs.
fn oc_box_light(d: vec3<f32>, ldir: vec3<f32>, hw: f32, hh: f32, soft: f32) -> f32 {
    let f = normalize(ldir);
    let upv = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(f.y) > 0.92);
    let r = normalize(cross(f, upv));
    let u = cross(r, f);
    let v = normalize(d);
    let facing = dot(v, f);
    let denom = max(abs(facing), 0.001);
    let x = abs(dot(v, r) / denom);
    let y = abs(dot(v, u) / denom);
    let mx = 1.0 - smoothstep(hw - soft, hw + soft, x);
    let my = 1.0 - smoothstep(hh - soft, hh + soft, y);
    return mx * my * smoothstep(0.0, 0.2, facing);
}

fn oc_studio_env(d: vec3<f32>) -> vec3<f32> {
    let yy = clamp(d.y * 0.5 + 0.5, 0.0, 1.0);
    var c = mix(vec3<f32>(0.010, 0.014, 0.022), vec3<f32>(0.040, 0.052, 0.072), smoothstep(0.0, 1.0, yy));
    let key_dir = normalize(vec3<f32>(0.46, 0.64, 0.62));
    let k = dot(d, key_dir);
    c += vec3<f32>(1.0, 0.93, 0.84) * smoothstep(0.86, 0.985, k) * 2.2;
    c += vec3<f32>(1.0, 0.86, 0.70) * pow(clamp(k, 0.0, 1.0), 42.0) * 1.0;
    // Large key softbox (upper-left window) + narrow cool rim strip (right window).
    c += vec3<f32>(1.0, 0.97, 0.92) * oc_box_light(d, key_dir, 0.32, 0.17, 0.055) * 4.6;
    let win2 = normalize(vec3<f32>(-0.70, 0.32, 0.60));
    c += vec3<f32>(0.74, 0.88, 1.0) * oc_box_light(d, win2, 0.085, 0.30, 0.04) * 2.6;
    let s = dot(d, win2);
    c += vec3<f32>(0.35, 0.58, 0.85) * smoothstep(0.90, 0.992, s) * 0.7;
    let r = dot(d, normalize(vec3<f32>(-0.20, 0.15, -0.96)));
    c += vec3<f32>(0.95, 0.45, 0.22) * pow(clamp(r, 0.0, 1.0), 22.0) * 0.45;
    return c;
}

// ---------------------------------------------------------------------------
// Physically based tissue shading
// ---------------------------------------------------------------------------
// Three-light studio (warm key softbox, cool fill, warm rim from behind) + hemisphere ambient +
// environment reflection. Specular is GGX / Smith-Schlick / Schlick-Fresnel. Living tissue gets:
//  * subsurface scatter approximated by per-channel wrap lighting (red light bleeds past the
//    terminator, as in skin, muscle and sclera);
//  * a wet clear coat (tear film, mucus, serosa) with sharp highlights and softbox reflections;
//  * an optional grazing "sheen" for fibrous tissue (tendon, dura, nerve fibre layer).

const OC_PI: f32 = 3.14159265;
const OC_LK: vec3<f32> = vec3<f32>(0.4587, 0.6382, 0.6183);
const OC_LF: vec3<f32> = vec3<f32>(-0.7230, 0.2566, 0.6414);
const OC_LR: vec3<f32> = vec3<f32>(-0.1509, 0.2516, -0.9560);
const OC_KEY: vec3<f32> = vec3<f32>(1.32, 1.18, 1.02);
const OC_FILL: vec3<f32> = vec3<f32>(0.24, 0.33, 0.48);
const OC_RIM: vec3<f32> = vec3<f32>(0.95, 0.58, 0.36);

struct OcMat {
    albedo: vec3<f32>,
    rough: f32,
    sss: vec3<f32>,
    wet: f32,
    f0: f32,
    sheen: f32,
}

fn oc_mat(albedo: vec3<f32>, rough: f32, sss: vec3<f32>, wet: f32) -> OcMat {
    return OcMat(albedo, rough, sss, wet, 0.028, 0.0);
}

// Surface returned by the per-tissue shader: final = oc_pbr(m) * pbr + extra. Lighting runs at
// exactly one call site (the PBR evaluation is large and GPU compilers inline every call).
struct OcSurf {
    m: OcMat,
    pbr: f32,
    extra: vec3<f32>,
}

fn oc_sp(m: OcMat) -> OcSurf { return OcSurf(m, 1.0, vec3<f32>(0.0)); }

fn oc_se(c: vec3<f32>) -> OcSurf { return OcSurf(oc_mat(vec3<f32>(0.0), 0.5, vec3<f32>(0.0), 0.0), 0.0, c); }

fn oc_ggx(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rough: f32, f0: f32) -> f32 {
    let nl = max(dot(n, l), 0.0);
    if (nl <= 0.0) { return 0.0; }
    let h = normalize(l + v);
    let nv = max(dot(n, v), 1e-3);
    let nh = max(dot(n, h), 0.0);
    let vh = max(dot(v, h), 0.0);
    let a = max(rough * rough, 0.0025);
    let a2 = a * a;
    let dd = nh * nh * (a2 - 1.0) + 1.0;
    let d = a2 / (OC_PI * dd * dd);
    let k = (rough + 1.0) * (rough + 1.0) * 0.125;
    let g = (nl / (nl * (1.0 - k) + k)) * (nv / (nv * (1.0 - k) + k));
    let f = f0 + (1.0 - f0) * pow(1.0 - vh, 5.0);
    // Multiplied by pi because diffuse below is not divided by pi (irradiance-scaled lights).
    return min(d * g * f / (4.0 * nv) * OC_PI, 60.0);
}

// Lambert with per-channel wrap: sss = 0 -> pure Lambert, 1 -> soft wrapped (scattering) falloff.
fn oc_diffuse(n: vec3<f32>, l: vec3<f32>, sss: vec3<f32>) -> vec3<f32> {
    let nl = dot(n, l);
    let lam = max(nl, 0.0);
    let w = clamp((nl + 0.6) / 1.6, 0.0, 1.0);
    return mix(vec3<f32>(lam), vec3<f32>(w * w), clamp(sss, vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn oc_pbr(m: OcMat, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let nv = clamp(dot(n, v), 0.0, 1.0);
    let fv = pow(1.0 - nv, 5.0);
    var diff = oc_diffuse(n, OC_LK, m.sss) * OC_KEY
        + oc_diffuse(n, OC_LF, m.sss) * OC_FILL
        + oc_diffuse(n, OC_LR, m.sss) * OC_RIM * 0.85;
    let hemi = mix(vec3<f32>(0.040, 0.036, 0.040), vec3<f32>(0.15, 0.175, 0.22), n.y * 0.5 + 0.5);
    diff += hemi + m.sss * vec3<f32>(0.060, 0.016, 0.010);
    let kd = 1.0 - (m.f0 + (1.0 - m.f0) * fv) * (1.0 - m.rough * 0.6);
    var col = m.albedo * diff * kd;
    col += vec3<f32>(oc_ggx(n, v, OC_LK, m.rough, m.f0)) * OC_KEY
        + vec3<f32>(oc_ggx(n, v, OC_LF, m.rough, m.f0)) * OC_FILL
        + vec3<f32>(oc_ggx(n, v, OC_LR, m.rough, m.f0)) * OC_RIM;
    let r = reflect(-v, n);
    let env = oc_studio_env(r);
    let env_rough = mix(env, vec3<f32>(0.085, 0.095, 0.115) + env * 0.10, smoothstep(0.12, 0.70, m.rough));
    let fe = m.f0 + (max(1.0 - m.rough, m.f0) - m.f0) * fv;
    col += env_rough * fe;
    if (m.sheen > 0.001) {
        let g = pow(1.0 - nv, 3.0);
        col += vec3<f32>(0.95, 0.92, 0.88) * m.sheen * g * (0.18 + 0.55 * max(dot(n, OC_LK), 0.0));
    }
    if (m.wet > 0.001) {
        let fc = 0.02 + 0.98 * fv;
        let coat = vec3<f32>(oc_ggx(n, v, OC_LK, 0.10, 0.02)) * OC_KEY
            + vec3<f32>(oc_ggx(n, v, OC_LR, 0.12, 0.02)) * OC_RIM
            + vec3<f32>(oc_ggx(n, v, OC_LF, 0.12, 0.02)) * OC_FILL;
        col = col * (1.0 - fc * m.wet * 0.55) + (coat + env * fc) * m.wet;
    }
    return col;
}

// Blood vessel wall: arteries scarlet with a translucent wall, veins dark venous purple.
fn oc_blood(artery: bool, shade: f32) -> OcMat {
    let alb = select(vec3<f32>(0.20, 0.028, 0.070), vec3<f32>(0.58, 0.040, 0.032), artery) * shade;
    let sss = select(vec3<f32>(0.75, 0.22, 0.38), vec3<f32>(1.0, 0.30, 0.20), artery);
    return OcMat(alb, select(0.30, 0.24, artery), sss, 0.95, 0.03, 0.0);
}

// Legacy entry point kept for simple materials: maps (spec, shininess) onto the PBR model.
fn oc_light(albedo: vec3<f32>, spec: f32, shin: f32) -> OcMat {
    let rough = clamp(2.2 / sqrt(max(shin, 1.0)), 0.22, 0.85);
    return OcMat(albedo, rough, vec3<f32>(0.55, 0.25, 0.20), clamp(spec * 0.9, 0.0, 1.0), 0.03, 0.0);
}

// Normalised distance (distance / local half-width) to a tapering vessel segment.
fn oc_vseg(q: vec2<f32>, a: vec2<f32>, b: vec2<f32>, wa: f32, wb: f32) -> f32 {
    let pa = q - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
    return length(pa - ba * h) / max(mix(wa, wb, h), 0.012);
}

fn oc_vc5(q: vec2<f32>, p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>, p3: vec2<f32>, p4: vec2<f32>, w0: f32, w4: f32) -> f32 {
    let dw = (w4 - w0) * 0.25;
    var d = oc_vseg(q, p0, p1, w0, w0 + dw);
    d = min(d, oc_vseg(q, p1, p2, w0 + dw, w0 + 2.0 * dw));
    d = min(d, oc_vseg(q, p2, p3, w0 + 2.0 * dw, w0 + 3.0 * dw));
    return min(d, oc_vseg(q, p3, p4, w0 + 3.0 * dw, w4));
}

fn oc_vc3(q: vec2<f32>, p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>, w0: f32, w2: f32) -> f32 {
    let wm = 0.5 * (w0 + w2);
    return min(oc_vseg(q, p0, p1, w0, wm), oc_vseg(q, p1, p2, wm, w2));
}

// Retinal vessel tree of a right eye in the tilted fundus frame (mm, fovea at the origin, disc at
// (-4.10, 0.20) = world (-4.07, 0.50), temporal = +X; see oc_fund_frame). Superior/inferior temporal arcades curve around the macula,
// nasal branches radiate from the disc, small macular twigs stop at the foveal avascular zone and
// temporal branches meet but do not cross the horizontal raphe. Arteries are narrower and
// straighter (A:V calibre ~2:3) with a central light reflex; veins wider, darker, more tortuous.
// Returns (artery coverage, vein coverage, artery reflex, vein reflex).
// `narrow` (0..1) thins the arteries: spasm, or an artery that no longer fills.
fn oc_vessels(q: vec2<f32>, narrow: f32) -> vec4<f32> {
    if (dot(q, q) > 132.0) { return vec4<f32>(0.0); }
    let qa = q + 0.038 * vec2<f32>(sin(q.y * 7.3 + 0.7) + 0.5 * sin(q.y * 17.0 + 1.3), sin(q.x * 6.1 + 1.9) + 0.5 * sin(q.x * 15.3 + 0.4));
    let qv = q + 0.055 * vec2<f32>(sin(q.y * 6.1 + 2.1) + 0.6 * sin(q.y * 14.0 + 0.2), sin(q.x * 5.3 + 0.3) + 0.6 * sin(q.x * 13.1 + 2.6));
    // ---- arteries
    var a = oc_vc5(qa, vec2<f32>(-3.98, 0.30), vec2<f32>(-3.55, 1.25), vec2<f32>(-2.55, 2.35), vec2<f32>(-1.00, 3.05), vec2<f32>(0.90, 3.30), 0.060, 0.047);
    a = min(a, oc_vc5(qa, vec2<f32>(0.90, 3.30), vec2<f32>(2.90, 3.10), vec2<f32>(4.90, 2.75), vec2<f32>(7.00, 2.55), vec2<f32>(9.20, 2.60), 0.047, 0.026));
    a = min(a, oc_vc5(qa, vec2<f32>(-3.98, 0.10), vec2<f32>(-3.50, -0.95), vec2<f32>(-2.45, -2.05), vec2<f32>(-0.90, -2.80), vec2<f32>(1.00, -3.10), 0.060, 0.047));
    a = min(a, oc_vc5(qa, vec2<f32>(1.00, -3.10), vec2<f32>(3.00, -2.95), vec2<f32>(5.00, -2.70), vec2<f32>(7.10, -2.65), vec2<f32>(9.20, -2.85), 0.047, 0.026));
    a = min(a, oc_vc5(qa, vec2<f32>(-4.15, 0.32), vec2<f32>(-4.70, 1.30), vec2<f32>(-5.80, 2.50), vec2<f32>(-7.20, 3.50), vec2<f32>(-9.00, 4.40), 0.050, 0.026));
    a = min(a, oc_vc5(qa, vec2<f32>(-4.15, 0.10), vec2<f32>(-4.75, -0.85), vec2<f32>(-5.90, -1.95), vec2<f32>(-7.30, -2.90), vec2<f32>(-9.10, -3.70), 0.050, 0.026));
    a = min(a, oc_vc3(qa, vec2<f32>(-4.30, 0.22), vec2<f32>(-6.40, 0.38), vec2<f32>(-9.20, 0.45), 0.036, 0.020));
    // macular twigs (stop at the foveal avascular zone) and papillomacular branch
    a = min(a, oc_vc3(qa, vec2<f32>(-1.00, 3.05), vec2<f32>(-0.60, 2.00), vec2<f32>(-0.35, 1.05), 0.026, 0.013));
    a = min(a, oc_vc3(qa, vec2<f32>(0.90, 3.30), vec2<f32>(0.95, 2.20), vec2<f32>(0.65, 1.00), 0.026, 0.013));
    a = min(a, oc_vc3(qa, vec2<f32>(-0.90, -2.80), vec2<f32>(-0.55, -1.80), vec2<f32>(-0.30, -0.95), 0.026, 0.013));
    a = min(a, oc_vc3(qa, vec2<f32>(3.00, -2.95), vec2<f32>(2.30, -2.00), vec2<f32>(1.30, -1.15), 0.026, 0.013));
    a = min(a, oc_vc3(qa, vec2<f32>(-3.35, 0.10), vec2<f32>(-2.30, -0.20), vec2<f32>(-1.10, -0.30), 0.020, 0.012));
    // temporal raphe branches and peripheral branches
    a = min(a, oc_vc3(qa, vec2<f32>(4.90, 2.75), vec2<f32>(5.60, 1.60), vec2<f32>(6.40, 0.55), 0.030, 0.014));
    a = min(a, oc_vc3(qa, vec2<f32>(5.00, -2.70), vec2<f32>(5.70, -1.50), vec2<f32>(6.50, -0.50), 0.030, 0.014));
    a = min(a, oc_vc5(qa, vec2<f32>(2.90, 3.10), vec2<f32>(3.50, 4.60), vec2<f32>(4.00, 6.40), vec2<f32>(4.30, 8.20), vec2<f32>(4.40, 9.80), 0.034, 0.018));
    a = min(a, oc_vc5(qa, vec2<f32>(3.00, -2.95), vec2<f32>(3.60, -4.60), vec2<f32>(4.10, -6.40), vec2<f32>(4.50, -8.20), vec2<f32>(4.60, -9.80), 0.034, 0.018));
    a = min(a, oc_vc3(qa, vec2<f32>(-5.80, 2.50), vec2<f32>(-5.60, 4.30), vec2<f32>(-5.30, 6.30), 0.030, 0.016));
    a /= 1.0 - 0.62 * narrow;
    // ---- veins
    var v = oc_vc5(qv, vec2<f32>(-4.05, 0.35), vec2<f32>(-3.75, 1.45), vec2<f32>(-2.75, 2.65), vec2<f32>(-1.10, 3.45), vec2<f32>(0.80, 3.75), 0.085, 0.068);
    v = min(v, oc_vc5(qv, vec2<f32>(0.80, 3.75), vec2<f32>(2.90, 3.60), vec2<f32>(5.00, 3.30), vec2<f32>(7.10, 3.25), vec2<f32>(9.30, 3.45), 0.068, 0.036));
    v = min(v, oc_vc5(qv, vec2<f32>(-4.05, 0.05), vec2<f32>(-3.70, -1.15), vec2<f32>(-2.70, -2.40), vec2<f32>(-1.00, -3.25), vec2<f32>(0.90, -3.60), 0.085, 0.068));
    v = min(v, oc_vc5(qv, vec2<f32>(0.90, -3.60), vec2<f32>(3.00, -3.50), vec2<f32>(5.10, -3.25), vec2<f32>(7.20, -3.30), vec2<f32>(9.30, -3.55), 0.068, 0.036));
    v = min(v, oc_vc5(qv, vec2<f32>(-4.20, 0.30), vec2<f32>(-4.95, 1.15), vec2<f32>(-6.10, 2.15), vec2<f32>(-7.60, 3.05), vec2<f32>(-9.40, 3.90), 0.070, 0.034));
    v = min(v, oc_vc5(qv, vec2<f32>(-4.22, 0.08), vec2<f32>(-5.00, -0.65), vec2<f32>(-6.20, -1.60), vec2<f32>(-7.70, -2.45), vec2<f32>(-9.50, -3.20), 0.070, 0.034));
    v = min(v, oc_vc3(qv, vec2<f32>(-4.32, 0.15), vec2<f32>(-6.60, -0.10), vec2<f32>(-9.40, -0.10), 0.048, 0.026));
    v = min(v, oc_vc3(qv, vec2<f32>(2.90, 3.60), vec2<f32>(2.20, 2.40), vec2<f32>(1.25, 1.25), 0.034, 0.017));
    v = min(v, oc_vc3(qv, vec2<f32>(-1.10, 3.45), vec2<f32>(-1.30, 2.20), vec2<f32>(-0.85, 1.10), 0.032, 0.016));
    v = min(v, oc_vc3(qv, vec2<f32>(0.90, -3.60), vec2<f32>(1.10, -2.30), vec2<f32>(0.70, -1.05), 0.034, 0.017));
    v = min(v, oc_vc3(qv, vec2<f32>(-1.00, -3.25), vec2<f32>(-1.35, -2.05), vec2<f32>(-0.95, -0.95), 0.032, 0.016));
    v = min(v, oc_vc3(qv, vec2<f32>(7.10, 3.25), vec2<f32>(7.60, 1.80), vec2<f32>(8.30, 0.60), 0.040, 0.020));
    v = min(v, oc_vc3(qv, vec2<f32>(7.20, -3.30), vec2<f32>(7.80, -1.90), vec2<f32>(8.50, -0.70), 0.040, 0.020));
    v = min(v, oc_vc5(qv, vec2<f32>(0.80, 3.75), vec2<f32>(1.00, 5.40), vec2<f32>(1.40, 7.20), vec2<f32>(1.60, 8.80), vec2<f32>(1.70, 10.2), 0.046, 0.024));
    v = min(v, oc_vc5(qv, vec2<f32>(0.90, -3.60), vec2<f32>(1.00, -5.30), vec2<f32>(1.30, -7.10), vec2<f32>(1.50, -8.80), vec2<f32>(1.60, -10.2), 0.046, 0.024));
    v = min(v, oc_vc3(qv, vec2<f32>(-6.20, -1.60), vec2<f32>(-6.00, -3.60), vec2<f32>(-5.70, -5.80), 0.040, 0.020));
    v = min(v, oc_vc3(qv, vec2<f32>(5.00, 3.30), vec2<f32>(5.90, 5.10), vec2<f32>(6.80, 7.00), 0.040, 0.020));
    // Coverage with a soft, slightly anti-aliased wall; reflex stripe along the axis.
    let fc = smoothstep(0.32, 0.62, length(q));
    let art = (1.0 - smoothstep(0.78, 1.06, a)) * fc;
    let vein = (1.0 - smoothstep(0.80, 1.08, v)) * fc;
    let ar = exp(-pow(a / 0.26, 2.0)) * fc;
    let vr = exp(-pow(v / 0.20, 2.0)) * fc;
    return vec4<f32>(art, vein, ar, vr);
}

// Fundus albedo (also used for the inner retina in the 3D cutaway). Layers from back to front:
// choroid + RPE (orange-red, granular, tessellated toward the periphery), macular pigment and
// foveal pit with reflexes, nerve-fibre-layer striations, optic disc (rim, pale cup with lamina
// cribrosa pores, scleral ring, temporal pigment crescent), then the vessel tree on top.
// The fundus is drawn in a frame tilted ~4 deg about the fovea so that the disc centre sits
// ~0.5 mm (~1.7 deg) above the fovea, as in a real fundus (hence the blind spot ~1.5 deg below the
// horizontal meridian); arcades and raphe follow the tilted fovea-disc axis.
fn oc_fund_frame(q: vec2<f32>) -> vec2<f32> {
    let c = 0.99732;
    let s = 0.07317;
    return vec2<f32>(q.x * c - q.y * s, q.x * s + q.y * c);
}

// ---- scenario overlay: the field engine's defects on the retina, packed by EyeOverlay::pack in
// oculum-vision/src/overlay.rs. This shader holds no lesion position of its own.
fn oc_overlay_word(i: u32) -> u32 {
    let b = bitcast<u32>(u(36u + i));
    return (b & 0x1fffffffu) | ((b >> 31u) << 29u);
}
fn oc_overlay_bits(at: u32, count: u32) -> f32 {
    let shift = at % 30u;
    var v = oc_overlay_word(at / 30u) >> shift;
    if (shift + count > 30u) { v |= oc_overlay_word(at / 30u + 1u) << (30u - shift); }
    return f32(v & ((1u << count) - 1u));
}
fn oc_overlay_size(at: u32) -> f32 {
    let s = oc_overlay_bits(at, 7u) / 127.0;
    return 20.0 * s * s;
}
// Coverage of mark `i` at `p`: mm along the retina from the fovea, x temporal, y superior.
fn oc_overlay_mark(i: u32, p: vec2<f32>) -> f32 {
    let at = 18u + 50u * i;
    let shape = oc_overlay_bits(at, 2u);
    let centre = (vec2<f32>(oc_overlay_bits(at + 4u, 10u), oc_overlay_bits(at + 14u, 10u)) - 512.0) * 0.025;
    let a = oc_overlay_size(at + 24u);
    let angle = oc_overlay_bits(at + 38u, 7u) / 128.0;
    let d = p - centre;
    let soft = 0.16;
    if (shape < 0.5) {
        let b = oc_overlay_size(at + 31u);
        let c = cos(OC_PI * angle);
        let s = sin(OC_PI * angle);
        let e = length(vec2<f32>(d.x * c + d.y * s, d.y * c - d.x * s) / max(vec2<f32>(a, b), vec2<f32>(1e-3)));
        return 1.0 - smoothstep(0.0, soft, (e - 1.0) * sqrt(a * b));
    }
    let r = length(d);
    if (shape < 1.5) {
        return smoothstep(a, a + 2.0 * soft, r) * (1.0 - smoothstep(0.0, 2.0 * soft, r - oc_overlay_size(at + 31u)));
    }
    let span = oc_overlay_bits(at + 31u, 7u) / 127.0 * 2.0 * OC_PI;
    let from_start = atan2(d.y, d.x) - 2.0 * OC_PI * angle;
    let turn = from_start - floor(from_start / (2.0 * OC_PI)) * 2.0 * OC_PI;
    let inside = select(-1.0, min(turn, span - turn) * r, turn <= span);
    return smoothstep(0.0, 4.0 * soft, min(inside, a - r));
}
// How far the artery of this quadrant is narrowed or empty (0..1).
fn oc_overlay_artery(dq: vec2<f32>) -> f32 {
    let code = i32(oc_overlay_bits(5u, 4u));
    if (code == 0) { return 0.0; }
    let artery = (code - 1) % 4; // 0 superotemporal, 1 inferotemporal, 2 superonasal, 3 inferonasal
    let up = select(-1.0, 1.0, artery % 2 == 0);
    let temporal = select(-1.0, 1.0, artery < 2);
    return oc_overlay_bits(9u, 5u) / 31.0 * smoothstep(-0.05, 0.15, dq.y * up) * smoothstep(-0.05, 0.05, dq.x * temporal);
}
fn oc_overlay(base_in: vec3<f32>, q: vec2<f32>, vessel: f32) -> vec3<f32> {
    var base = base_in;
    // From the axis to the arc of the 10.94 mm retina.
    let chord = clamp(length(q), 1e-4, 10.9);
    let p = q * (10.94 * asin(chord / 10.94) / chord);
    let count = u32(oc_overlay_bits(0u, 5u));
    for (var i = 0u; i < count; i++) {
        let at = 18u + 50u * i;
        let cover = oc_overlay_mark(i, p) * oc_overlay_bits(at + 45u, 5u) / 31.0;
        if (cover < 0.004) { continue; }
        let grain = 0.85 + 0.30 * oc_noise2(p * 7.0 + f32(i));
        switch i32(oc_overlay_bits(at + 2u, 2u)) {
            case 0: { // old scar, pigment heaped at its rim
                base = mix(base, vec3<f32>(0.075, 0.030, 0.022) * grain, cover * 0.88);
                base += vec3<f32>(0.45, 0.30, 0.16) * cover * (1.0 - cover) * 0.35;
            }
            // Swollen inner retina and exudate lie around the vessels, which stay visible.
            case 1: { base = mix(base, vec3<f32>(0.70, 0.62, 0.50) * grain, cover * 0.72 * (1.0 - 0.7 * vessel)); }
            case 2: { base = mix(base, vec3<f32>(0.82, 0.72, 0.44) * grain, cover * 0.78 * (1.0 - 0.5 * vessel)); }
            default: { base = mix(base, vec3<f32>(0.24, 0.19, 0.15) * grain, cover * 0.80 * (1.0 - 0.7 * vessel)); }
        }
    }
    // Haze in the vitreous veils the whole view.
    return mix(base, vec3<f32>(0.42, 0.36, 0.28), 0.62 * oc_overlay_bits(14u, 4u) / 15.0);
}

fn oc_retina_color(q_in: vec2<f32>) -> vec3<f32> {
    let q = oc_fund_frame(q_in);
    let retina_vis = oc_vis(12);
    let mac_vis = oc_vis(13);
    let fovea_vis = oc_vis(14);
    let disc_vis = oc_vis(17);
    let fovd = length(q);
    let dq = q - vec2<f32>(-4.10, 0.20);
    let disc = length(dq);
    var base = mix(vec3<f32>(0.50, 0.170, 0.068), vec3<f32>(0.33, 0.098, 0.042), smoothstep(1.6, 8.5, fovd));
    base *= 0.92 + 0.16 * oc_fbm2(q * 0.85 + vec2<f32>(3.0, 1.0));
    base *= 0.94 + 0.12 * oc_noise2(q * 6.5);
    // Choroidal tessellation: orange choroidal vessels between darker pigmented interstitium.
    let tw = q * 0.78 + vec2<f32>(oc_noise2(q * 0.45 + vec2<f32>(1.3, 4.1)), oc_noise2(q * 0.45 + vec2<f32>(7.7, 2.2))) * 1.5;
    let cv = 1.0 - smoothstep(0.04, 0.17, abs(oc_noise2(tw)));
    let tess = 0.25 + 0.75 * smoothstep(3.5, 9.0, fovd);
    base = mix(base, base * vec3<f32>(0.66, 0.58, 0.64), (1.0 - cv) * tess * 0.38);
    base += vec3<f32>(0.085, 0.022, 0.0) * cv * tess;
    let mac = (1.0 - smoothstep(1.8, 3.2, fovd)) * select(0.0, 1.0, mac_vis);
    base = mix(base, vec3<f32>(0.24, 0.070, 0.035), mac * 0.50);
    let fov = (1.0 - smoothstep(0.35, 0.85, fovd)) * select(0.0, 1.0, fovea_vis);
    base = mix(base, vec3<f32>(0.100, 0.027, 0.016), fov * 0.90);
    base += vec3<f32>(1.0, 0.72, 0.46) * exp(-pow(fovd / 0.09, 2.0)) * 0.50;
    base += vec3<f32>(0.55, 0.48, 0.42) * exp(-pow((fovd - 2.10) / 0.09, 2.0)) * 0.05 * (0.6 + 0.8 * oc_noise2(q * 3.0));
    // Nerve fibre layer: fine bright striations radiating from the disc, strongest along arcades.
    let ang_d = atan2(dq.y, dq.x);
    let nfl_w = exp(-pow(max(disc - 0.8, 0.0) / 2.6, 2.0)) * (0.30 + 0.70 * smoothstep(0.6, 2.4, abs(q.y - 0.2)));
    let stria = 0.5 + 0.5 * sin(ang_d * 160.0 + oc_noise2(q * 1.8) * 5.0);
    base += vec3<f32>(0.20, 0.17, 0.15) * stria * nfl_w * 0.09;
    if (!retina_vis) { base = vec3<f32>(0.008, 0.010, 0.014); }

    // Optic disc: rim, cup (slightly temporal), lamina pores, scleral ring, pigment crescent.
    let disc_mask = (1.0 - smoothstep(0.76, 0.90, disc)) * select(0.0, 1.0, disc_vis);
    let cq = (dq - vec2<f32>(0.10, 0.0)) / vec2<f32>(1.0, 1.15);
    let cl = length(cq);
    let cup = 1.0 - smoothstep(0.22, 0.40, cl);
    var disc_col = mix(vec3<f32>(0.88, 0.50, 0.29), vec3<f32>(0.70, 0.30, 0.15), smoothstep(0.35, 0.86, disc));
    disc_col *= 0.94 + 0.10 * oc_noise2(dq * 9.0);
    disc_col = mix(disc_col, vec3<f32>(0.96, 0.84, 0.62), cup * 0.78);
    let pores = smoothstep(0.10, 0.30, oc_noise2(dq * 16.0 + vec2<f32>(2.0, 5.0)));
    disc_col = mix(disc_col, vec3<f32>(0.62, 0.50, 0.42), pores * cup * 0.35);
    base = mix(base, disc_col, disc_mask);
    if (disc_vis) {
        let ring = exp(-pow((disc - 0.85) / 0.035, 2.0));
        base = mix(base, vec3<f32>(0.86, 0.74, 0.58), ring * 0.35);
        let cres = exp(-pow((disc - 0.95) / 0.07, 2.0)) * smoothstep(0.1, 0.9, dq.x / max(disc, 1e-3));
        base *= 1.0 - 0.45 * cres;
    }

    // Vessels on top (they run over the disc rim and the cup edge). Skipped in the interactive draft.
    var vr = vec4<f32>(0.0);
    if (u(18u) > -0.5) { vr = oc_vessels(q, oc_overlay_artery(dq)); }
    let a_on = select(0.0, 1.0, oc_vis(19));
    let v_on = select(0.0, 1.0, oc_vis(20));
    let va = vr.y * v_on;
    base = mix(base, vec3<f32>(0.19, 0.030, 0.036) * (0.80 + 0.20 * vr.w), va * 0.94);
    base += vec3<f32>(0.40, 0.22, 0.20) * vr.w * va * 0.10;
    let aa = vr.x * a_on;
    tissue = select(-1, 12, retina_vis);
    if (mac_vis && fovd < 2.75) { tissue = 13; }
    if (fovea_vis && fovd < 0.85) { tissue = 14; }
    if (disc_mask > 0.5) { tissue = 17; }
    if (va > 0.2) { tissue = 20; }
    if (aa > 0.2) { tissue = 19; }
    base = mix(base, vec3<f32>(0.60, 0.095, 0.042) * (0.82 + 0.18 * vr.z), aa * 0.94);
    base += vec3<f32>(1.0, 0.74, 0.54) * vr.z * aa * 0.34;
    let sel = i32(u(15u));
    let hov = i32(u(16u));
    if (sel == 19 || hov == 19) { base += select(vec3<f32>(0.95, 0.62, 0.25), vec3<f32>(0.18, 0.72, 0.68), sel == 19) * vr.x * 0.75; }
    if (sel == 20 || hov == 20) { base += select(vec3<f32>(0.95, 0.62, 0.25), vec3<f32>(0.18, 0.72, 0.68), sel == 20) * vr.y * 0.75; }
    if (retina_vis) { base = oc_overlay(base, q_in, max(aa, va)); }
    return base;
}

// ---------------------------------------------------------------------------
// Shading
// ---------------------------------------------------------------------------


// Procedural conjunctival / episcleral microvasculature on the anterior sclera, built from
// zero-crossings of domain-warped 3D gradient noise in a (periodic azimuth, meridional arc)
// frame, so vessels meander, branch and run mostly from the fornix toward the limbus, ending in
// the limbal arcades/palisades. Returns (fine arterioles, larger episcleral veins). Stylised —
// not a patient-specific angiogram.
fn oc_sclera_vessels(p: vec3<f32>) -> vec2<f32> {
    if (oc_lite()) { return vec2<f32>(0.0); }
    let z = p.z;
    // Conjunctival / episcleral vessels end at the fornix (~8-10 mm behind the limbus).
    let front = smoothstep(9.95, 8.75, z) * smoothstep(-0.5, 4.0, z);
    if (front <= 0.001) { return vec2<f32>(0.0, 0.0); }
    let rho = max(length(p.xy), 1e-3);
    let ca = p.xy / rho;
    let mer = atan2(rho, z) * 11.9;
    let pp = vec3<f32>(ca * 9.5, mer * 0.42);
    let warp = vec3<f32>(oc_noise3(pp * 0.45 + vec3<f32>(7.1, 0.0, 1.0)), oc_noise3(pp * 0.45 + vec3<f32>(2.3, 5.0, 0.0)), 0.0) * 1.7;
    let n1 = oc_noise3(pp * 0.55 + warp);
    let gate1 = smoothstep(-0.12, 0.22, oc_noise3(pp * 0.22 + vec3<f32>(11.0, 3.0, 2.0)));
    let vein = (1.0 - smoothstep(0.030, 0.070, abs(n1))) * gate1;
    let n2 = oc_noise3(pp * 1.30 + warp * 1.8 + vec3<f32>(5.0, 1.0, 3.0));
    let gate2 = smoothstep(-0.05, 0.30, oc_noise3(pp * 0.40 + vec3<f32>(1.0, 8.0, 4.0)));
    var fine = (1.0 - smoothstep(0.018, 0.045, abs(n2))) * gate2;
    let n3 = oc_noise3(pp * 2.6 + warp * 2.2 + vec3<f32>(9.0, 4.0, 7.0));
    fine = max(fine, (1.0 - smoothstep(0.015, 0.035, abs(n3))) * gate2 * 0.55);
    // Limbal palisades / arcade: short radial loops just behind the limbus.
    let ang = atan2(p.y, p.x);
    let pal = smoothstep(0.80, 0.97, sin(ang * 90.0 + 2.0 * oc_noise3(p * 1.4))) * exp(-pow((z - 9.35) / 0.32, 2.0));
    fine = max(fine, pal * 0.55);
    return vec2<f32>(clamp(fine * front, 0.0, 1.0), clamp(vein * front, 0.0, 1.0));
}

fn oc_sel_accent(id: i32, n: vec3<f32>, v: vec3<f32>, col: vec3<f32>) -> vec3<f32> {
    let sel = i32(u(15u));
    let hov = i32(u(16u));
    let ndv = clamp(dot(n, v), 0.0, 1.0);
    let part = id >= 33 && id <= 36;
    if (id == sel || (sel == 26 && part) || (sel == 8 && oc_parent(id) == 8)) {
        let rim = pow(1.0 - ndv, 2.4);
        return col * 1.10 + vec3<f32>(0.18, 0.72, 0.68) * (0.18 + 0.95 * rim);
    }
    if (id == hov || (hov == 26 && part)) {
        let rim = pow(1.0 - ndv, 2.4);
        return col + vec3<f32>(0.95, 0.62, 0.25) * (0.10 + 0.55 * rim);
    }
    return col;
}

// Parts of the wall, the ciliary body and the retina at the front of the globe.
fn oc_front_part(id: i32, p: vec3<f32>) -> i32 {
    if (id == 12) { return select(12, 42, p.z > OC_PLANA_BACK.y - 0.3); }
    if (id == 0 && p.z > 8.6 && p.z < 9.6) {
        let m = vec2<f32>(length(p.xy), p.z) - OC_SPUR;
        let wall = OC_SCHWALBE - OC_SPUR;
        let size = length(wall);
        // Along the wall from the spur, and outwards from the chamber.
        let q = vec2<f32>(dot(m, wall), dot(m, vec2<f32>(wall.y, -wall.x))) / size;
        if (length((q - vec2<f32>(0.24, 0.225)) / vec2<f32>(0.15, 0.04)) < 1.0) { return 39; }
        if (q.x < 0.06 && length(m) < 0.24) { return 37; }
        if (q.x > 0.0 && q.x < size && q.y < 0.174) { return 38; }
    }
    if (id == 8) {
        let q = p - vec3<f32>(0.0, 0.0, clamp(u(11u), 0.0, 1.0) * 2.2);
        let m = vec2<f32>(length(q.xy), q.z);
        let base = oc_ciliary_base(m);
        if (base > 0.02) { return 41; }
        // The front of the muscle thickens as the ring narrows.
        let belly = vec2<f32>(6.35 - 0.35 * (OC_RING_AT_REST - oc_f.curve.z), 8.20);
        let o = vec2<f32>(0.0);
        if (oc_front_poly(m, 4, array(OC_SPUR + vec2<f32>(0.10, -0.04), belly, vec2<f32>(9.90, 5.50), vec2<f32>(8.50, 9.95), o, o, o, o, o)) < 0.0) { return 40; }
        if (m.x > OC_PLANA_FRONT.x - 0.2 && base > -0.3) { return 43; }
    }
    return id;
}

fn oc_classify(id: i32, p: vec3<f32>) -> i32 {
    if (id == 12 && p.z < -7.5) {
        let fp = length(p.xy);
        if (fp < 0.92) {
            if (oc_vis(14)) { return 14; }
            if (oc_vis(13)) { return 13; }
        } else if (fp < 2.75) {
            if (oc_vis(13)) { return 13; }
        }
    }
    let sub = oc_front_part(id, p);
    if (sub != id && oc_vis(sub)) { return sub; }
    return id;
}

// Aura on V1, mm along the unfolded cortex (oculum-vision/src/field.rs; a test keeps them equal).
const OC_CSD_START: f32 = 27.84;
const OC_CSD_LAG: f32 = 24.0;
const OC_CSD_RISE: f32 = 3.0;
const OC_CSD_RECOVER: f32 = 6.0;
const OC_CSD_BAND: f32 = 3.0;

fn oc_shade(id: i32, p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, ro: vec3<f32>, rd: vec3<f32>, rc_in: vec3<f32>) -> OcSurf {
    let time = u(1u);
    let view_mode = i32(u(9u) + 0.5);
    let ex = clamp(u(11u), 0.0, 1.0);
    let rp = clamp(u(12u), 0.9, 4.4);
    let flow = clamp(u(14u), 0.0, 1.0);
    var col = vec3<f32>(0.5, 0.5, 0.5);
    var spec = 0.55;
    var shin = 42.0;

    if (id == 0) {
        // Sclera: dense collagen (white, slightly translucent) under a wet conjunctiva. Thin
        // anterior sclera lets the uvea show as a faint blue-grey; posterior sclera is creamier.
        let rho = length(p.xy);
        var mott = 0.0;
        if (!oc_lite()) { mott = oc_fbm3(p * 0.55); }
        var alb = vec3<f32>(0.80, 0.758, 0.705) * (1.0 + 0.12 * mott + 0.035 * oc_noise3(p * 3.3));
        let thin = smoothstep(4.0, 8.8, p.z) * smoothstep(3.6, 6.2, rho);
        alb = mix(alb, vec3<f32>(0.62, 0.64, 0.68), thin * 0.18);
        alb = mix(alb, vec3<f32>(0.80, 0.70, 0.58), smoothstep(2.0, -9.0, p.z) * 0.25);
        let limbus_flush = smoothstep(7.4, 9.4, p.z) * smoothstep(4.3, 5.9, rho) * (0.55 + 0.45 * mott);
        alb = mix(alb, vec3<f32>(0.72, 0.50, 0.46), limbus_flush * 0.22);
        let limbal_dark = smoothstep(8.4, 10.0, p.z) * smoothstep(4.4, 6.0, rho);
        alb = mix(alb, vec3<f32>(0.30, 0.31, 0.32), limbal_dark * 0.55);
        let ve = oc_sclera_vessels(p);
        if (oc_vis(24)) {
            let pulse = 0.90 + 0.10 * sin(time * 7.854 + p.x * 0.7 + p.y * 0.5); // 75 per minute
            alb = mix(alb, vec3<f32>(0.30, 0.035, 0.060), ve.y * 0.78);
            alb = mix(alb, vec3<f32>(0.62, 0.065, 0.045) * pulse, ve.x * 0.82);
        }
        let mat0 = OcMat(alb, 0.42, vec3<f32>(0.62, 0.30, 0.22), 0.85, 0.028, 0.0);
        let w0 = 1.0 - 0.30 * limbal_dark;
        var lit = vec3<f32>(0.0);
        let hov = i32(u(16u));
        let sel = i32(u(15u));
        let vmask = max(ve.x, ve.y);
        if ((hov == 24 || sel == 24) && vmask > 0.15) {
            let ac = select(vec3<f32>(0.95, 0.62, 0.25), vec3<f32>(0.18, 0.72, 0.68), sel == 24);
            lit += ac * vmask * 0.95;
        }
        if (sel == 4 || sel == 10 || sel == 11) {
            let edge = smoothstep(8.9, 10.0, p.z);
            lit += vec3<f32>(0.10, 0.62, 0.74) * edge * 0.22;
        }
        return OcSurf(mat0, w0, lit);
    }
    if (id == 16) {
        // Choroid: dense vascular bed — large choroidal veins converging toward the vortex
        // ampullae, dark melanocyte pigment between them.
        let rho = max(length(p.xy), 1e-3);
        let pp = vec3<f32>(p.xy / rho * 7.0, atan2(rho, p.z) * 11.1 * 0.5);
        let n1 = oc_noise3(pp * 0.65 + vec3<f32>(oc_noise3(pp * 0.3), 0.0, 0.0) * 1.3);
        let vess = 1.0 - smoothstep(0.05, 0.16, abs(n1));
        let mel = oc_fbm3(p * 1.3);
        var alb = mix(vec3<f32>(0.11, 0.022, 0.020), vec3<f32>(0.40, 0.050, 0.040), vess);
        alb *= 0.82 + 0.36 * mel;
        return oc_sp(oc_mat(alb, 0.42, vec3<f32>(0.95, 0.35, 0.30), 0.45));
    }
    if (id == 15) {
        // RPE: single layer of melanin-laden hexagonal cells — near-black brown, fine granularity.
        let alb = vec3<f32>(0.070, 0.036, 0.026) * (0.80 + 0.40 * oc_noise3(p * 7.0) + 0.15 * oc_noise3(p * 19.0));
        return oc_sp(oc_mat(alb, 0.40, vec3<f32>(0.5, 0.25, 0.2), 0.35));
    }
    if (id == 12 || id == 13 || id == 14) {
        var rc = rc_in;
        if (id == 14) { rc = mix(rc, vec3<f32>(0.10, 0.025, 0.015), 0.35); }
        if (id == 13) { rc = mix(rc, vec3<f32>(0.34, 0.12, 0.05), 0.18); }
        // Inner limiting membrane is glassy: wet clear coat over the fundus albedo.
        let kf = select(0.35, 0.85, view_mode == 1);
        return OcSurf(oc_mat(rc, 0.40, vec3<f32>(0.85, 0.35, 0.25), 0.55), 1.0 - kf, rc * 0.95 * kf);
    }
    if (id == 3) {
        // Corneoscleral limbus: a translucent grey-brown transition ring rather than a bright torus.
        let ang = atan2(p.y, p.x);
        let grain = 0.5 + 0.5 * sin(ang * 24.0 + 0.8 * sin(ang * 5.0));
        let col = mix(vec3<f32>(0.235, 0.195, 0.18), vec3<f32>(0.34, 0.285, 0.255), grain * 0.60);
        let soft = 0.78 + 0.22 * clamp(dot(n, normalize(vec3<f32>(0.46, 0.64, 0.62))), 0.0, 1.0);
        return oc_se(col * soft);
    }
    if (id == 5) {
        // Iris: hazel-brown stroma with a scalloped collarette, radial fibres, crypts and a dark
        // pupillary ruff / limbal ring. The aperture radius rp responds to the light slider.
        let q = p - vec3<f32>(0.0, 0.0, ex * 8.5);
        let rho = length(q.xy);
        let ang = atan2(q.y, q.x);
        let uu = clamp((rho - rp) / (OC_IRIS_ROOT.x - rp), 0.0, 1.0);
        let coll_r = 0.35 + 0.045 * sin(ang * 7.0 + 1.2 * sin(ang * 3.0 + 0.4)) + 0.022 * sin(ang * 17.0 - 0.8);
        let coll = exp(-pow((uu - coll_r) / 0.07, 2.0));
        let crypt_a = smoothstep(0.58, 0.92, 0.5 + 0.5 * sin(ang * 8.0 + 1.6 * sin(ang * 4.0 + uu * 4.5) + 0.9) * cos(ang * 3.0 - uu * 2.0));
        let crypt_band = smoothstep(0.20, 0.42, uu) * (1.0 - smoothstep(0.62, 0.86, uu));
        let crypt = crypt_a * crypt_band;
        let furrow = smoothstep(0.70, 0.98, 0.5 + 0.5 * sin(ang * 26.0 + 2.2 * sin(ang * 7.0 + uu * 5.0)))
            * smoothstep(0.50, 0.82, uu) * (1.0 - smoothstep(0.90, 0.99, uu));
        let warp = 1.9 * sin(ang * 9.0 + 0.8 * sin(uu * 3.0 + 0.7)) + 1.2 * sin(ang * 5.0 - 0.5 * sin(uu * 2.4));
        let fib1 = sin(ang * 57.0 + warp + 1.4 * sin(ang * 13.0 - uu * 2.2));
        let fib2 = sin(ang * 34.0 - warp * 0.8 - 1.1 * sin(ang * 7.0 + uu * 1.8));
        let fibmod = 0.50 + 0.50 * sin(ang * 5.0 + 0.9 * sin(uu * 4.5));
        let f1 = 0.5 + 0.5 * fib1;
        let f2 = 0.5 + 0.5 * fib2;
        let pup_zone = 1.0 - smoothstep(coll_r - 0.06, coll_r + 0.05, uu);
        var ic = mix(vec3<f32>(0.36, 0.225, 0.105), vec3<f32>(0.205, 0.105, 0.048), pup_zone);
        ic = mix(ic, vec3<f32>(0.50, 0.315, 0.145), 0.35 * (0.45 + 0.55 * f2) * (1.0 - pup_zone));
        ic = mix(ic, vec3<f32>(0.64, 0.435, 0.205), coll * (0.52 + 0.26 * f2));
        ic += vec3<f32>(0.14, 0.095, 0.045) * (f1 - 0.5) * fibmod * (0.45 + 0.55 * smoothstep(0.12, 0.65, uu));
        ic -= vec3<f32>(0.055, 0.035, 0.018) * f2 * (1.0 - pup_zone) * 0.7;
        let pigment = smoothstep(0.70, 0.95, 0.5 + 0.5 * sin(ang * 13.0 + 2.0 * sin(ang * 5.0 + uu * 6.0)) * sin(uu * 9.0 + ang * 3.0));
        ic = mix(ic, vec3<f32>(0.58, 0.36, 0.14), pigment * 0.22 * (1.0 - smoothstep(0.64, 0.90, uu)));
        ic = mix(ic, vec3<f32>(0.055, 0.028, 0.018), crypt * 0.74);
        ic = mix(ic, vec3<f32>(0.075, 0.042, 0.025), furrow * 0.46);
        ic += vec3<f32>(0.16, 0.11, 0.05) * exp(-pow((uu - (coll_r + 0.035)) / 0.032, 2.0)) * 0.42;
        ic *= 1.0 - 0.32 * smoothstep(0.62, 0.94, uu) * (0.45 + 0.55 * crypt_a);
        ic = mix(ic, vec3<f32>(0.085, 0.075, 0.070), smoothstep(0.88, 1.0, uu) * 0.78);
        let ruff = 1.0 - smoothstep(0.0, 0.085, uu);
        ic = mix(ic, vec3<f32>(0.035, 0.018, 0.012), ruff * 0.82);
        let ndv = clamp(dot(n, v), 0.0, 1.0);
        let depth_shadow = 1.0 - 0.28 * smoothstep(0.74, 1.0, uu);
        var lit = ic * depth_shadow * (0.72 + 0.34 * ndv);
        lit += ic * 0.38 * max(dot(n, normalize(vec3<f32>(0.46, 0.64, 0.62))), 0.0);
        lit += oc_studio_env(reflect(-v, n)) * pow(1.0 - ndv, 4.0) * 0.06;
        let sel = i32(u(15u));
        let hov = i32(u(16u));
        if (sel == 6 || hov == 6) {
            let rim = exp(-pow((rho - rp) / 0.22, 2.0));
            lit += vec3<f32>(0.95, 0.62, 0.25) * rim * 0.8;
        }
        return oc_se(lit);
    }
    if (id == 7) {
        // Crystalline lens: transparent, so it reads mostly through Fresnel reflections of the
        // studio, a faint amber nucleus, lamellar shimmer and the anterior upright / posterior
        // inverted Y sutures.
        let q = p - vec3<f32>(0.0, 0.0, ex * 4.6);
        let lq = q.xy / oc_f.lens.x;
        let rr = length(lq);
        let ang = atan2(lq.y, lq.x);
        let a0 = select(-1.5708, 1.5708, q.z > oc_f.lens.y);
        let sut = smoothstep(0.990, 1.0, cos(3.0 * (ang - a0))) * smoothstep(0.03, 0.10, rr) * (1.0 - smoothstep(0.38, 0.72, rr));
        let nuc = 1.0 - smoothstep(0.0, 0.62, rr);
        let lam = 0.5 + 0.5 * sin(rr * 46.0 + 3.0 * oc_noise3(q * 1.6));
        let tint = mix(vec3<f32>(0.70, 0.68, 0.60), vec3<f32>(0.78, 0.62, 0.32), nuc * 0.65);
        let ndv = clamp(dot(n, v), 0.0, 1.0);
        var lc = tint * (0.07 + 0.16 * pow(ndv, 2.0)) + tint * sut * 0.22 + tint * lam * 0.025 * (1.0 - nuc);
        let fr = 0.035 + 0.965 * pow(1.0 - ndv, 5.0);
        lc += oc_studio_env(reflect(-v, n)) * fr * 0.85;
        lc += vec3<f32>(oc_ggx(n, v, OC_LK, 0.06, 0.035)) * OC_KEY + vec3<f32>(oc_ggx(n, v, OC_LR, 0.08, 0.035)) * OC_RIM * 0.6;
        let cut_on = (u(10u) > 0.001) && (p.x > -0.6 && p.y > -0.6 && p.z > oc_cut_z());
        if (!cut_on && ex < 0.35) {
            let plane_z = oc_iris_margin(rp) + 0.5 * OC_IRIS_THICK.x + 8.5 * ex;
            if (abs(rd.z) > 0.05 && oc_vis(5)) {
                let tip = (plane_z - ro.z) / rd.z;
                if (tip > 0.0) {
                    let ip = ro.xy + rd.xy * tip;
                    let rho_i = length(ip);
                    let hole = 1.0 - smoothstep(rp - 0.10, rp + 0.10, rho_i);
                    lc = mix(lc, vec3<f32>(0.005, 0.004, 0.005) + tint * 0.02 * pow(ndv, 24.0), hole * 0.975);
                }
            }
        }
        let sel = i32(u(15u));
        if (sel == 6) { lc += vec3<f32>(0.95, 0.62, 0.25) * pow(1.0 - ndv, 3.0) * 0.3; }
        return oc_se(lc);
    }
    if (id == 8 || id == 41 || id == 43) {
        // Ciliary body: dark pigment, with paler, vascular crests on the processes.
        let crest = select(0.0, smoothstep(6.4, 5.0, length(p.xy)), id == 41);
        var alb = mix(vec3<f32>(0.075, 0.036, 0.026), vec3<f32>(0.42, 0.17, 0.12), 0.25 * f32(id == 41) + 0.65 * crest);
        if (id == 43) { alb = vec3<f32>(0.11, 0.055, 0.036); }
        alb *= 0.85 + 0.30 * oc_noise3(p * 4.0);
        return oc_sp(oc_mat(alb, 0.36, vec3<f32>(0.85, 0.30, 0.25), 0.65));
    }
    if (id == 40) {
        // Ciliary muscle: smooth muscle, fibres along the meridian.
        let alb = vec3<f32>(0.52, 0.17, 0.14) * (0.85 + 0.25 * oc_noise3(vec3<f32>(length(p.xy) * 9.0, p.z * 2.0, atan2(p.y, p.x) * 60.0)));
        return oc_sp(oc_mat(alb, 0.42, vec3<f32>(0.95, 0.32, 0.25), 0.6));
    }
    if (id == 37) { return oc_sp(oc_mat(vec3<f32>(0.86, 0.83, 0.76), 0.40, vec3<f32>(0.5, 0.3, 0.2), 0.6)); }
    if (id == 38) {
        // Meshwork: a pigmented sponge.
        let pore = smoothstep(-0.1, 0.25, oc_noise3(p * vec3<f32>(16.0)));
        return oc_sp(oc_mat(mix(vec3<f32>(0.24, 0.14, 0.09), vec3<f32>(0.62, 0.48, 0.34), pore), 0.5, vec3<f32>(0.6, 0.3, 0.2), 0.5));
    }
    if (id == 39) { return oc_sp(oc_mat(vec3<f32>(0.10, 0.22, 0.34), 0.35, vec3<f32>(0.3), 0.6)); }
    if (id == 42) { return oc_sp(oc_mat(vec3<f32>(0.62, 0.36, 0.26), 0.40, vec3<f32>(0.85, 0.35, 0.25), 0.55)); }
    if (id == 9) {
        // Zonule: pale fibrillin fibres with a satin sheen.
        return oc_sp(OcMat(vec3<f32>(0.80, 0.81, 0.83), 0.25, vec3<f32>(0.2), 0.35, 0.03, 0.8));
    }
    if (id == 18) {
        // Optic nerve in its dural sheath: white-pink collagen with longitudinal striations and a
        // fine network of pial/dural vessels.
        let c = oc_nerve_axis(p.z);
        let az = atan2(p.y - c.y, p.x - c.x);
        let cyl = vec3<f32>(cos(az) * 3.0, sin(az) * 3.0, p.z * 0.45);
        let stri = 0.5 + 0.5 * sin(az * 40.0 + 3.0 * oc_noise3(p * vec3<f32>(1.5, 1.5, 0.3)));
        var alb = mix(vec3<f32>(0.78, 0.69, 0.62), vec3<f32>(0.90, 0.84, 0.77), stri * 0.40);
        alb *= 0.92 + 0.16 * oc_noise3(p * 2.2);
        let warp = vec3<f32>(oc_noise3(cyl * 0.8 + vec3<f32>(3.0, 1.0, 0.0)), 0.0, 0.0) * 1.2;
        let pv = (1.0 - smoothstep(0.020, 0.050, abs(oc_noise3(cyl + warp)))) * smoothstep(-0.1, 0.3, oc_noise3(cyl * 0.5 + vec3<f32>(9.0, 2.0, 4.0)));
        alb = mix(alb, vec3<f32>(0.55, 0.075, 0.060), pv * 0.70);
        if (view_mode == 2) {
            // Pathway view: nasal (crossing) and temporal (uncrossed) halves coloured by the
            // hemifield they carry; strongest behind the canal where the dural sheath ends.
            alb = mix(alb, oc_field_col(oc_field_code(18, p)), mix(0.30, 0.64, smoothstep(-27.0, -36.0, p.z)));
        }
        let matn = OcMat(alb, 0.40, vec3<f32>(0.60, 0.28, 0.20), 0.70, 0.03, 0.45);
        let hov = i32(u(16u));
        let sel = i32(u(15u));
        var wn = 1.0;
        var en = vec3<f32>(0.0);
        if (sel == 21 || hov == 21) {
            let edge_f = exp(-pow((p.y + 0.9) / 0.5, 2.0)) * smoothstep(-17.0, -20.0, p.z) * smoothstep(-25.0, -21.0, p.z);
            wn = 1.0 - edge_f * 0.85;
            en = vec3<f32>(0.80, 0.10, 0.06) * edge_f * 0.85;
        }
        return OcSurf(matn, wn, en);
    }
    if (id == 21) {
        let da = oc_capsule(p, vec3<f32>(-6.2, -3.6, -23.4), vec3<f32>(-5.0, -0.75, -21.0), 0.13);
        let dvn = oc_capsule(p, vec3<f32>(-5.4, -3.9, -22.4), vec3<f32>(-4.5, -0.70, -20.2), 0.16);
        return oc_sp(oc_blood(da < dvn, 1.0));
    }
    if (id == 23) {
        // Vortex veins: dark deoxygenated blood seen through a thin wall (blue-purple cast).
        let alb_shift = 0.9 + 0.2 * oc_noise3(p * 2.0);
        let mv = oc_blood(false, alb_shift * 0.8);
        return oc_sp(OcMat(mv.albedo * vec3<f32>(0.75, 0.85, 1.20), mv.rough, mv.sss, mv.wet, mv.f0, mv.sheen));
    }
    if (id == 22) {
        return oc_sp(oc_blood(true, 0.92 + 0.16 * oc_noise3(p * 3.0)));
    }
    if (id == 25 || id == 31) {
        // Extraocular muscles: deep red striated muscle (myoglobin) with fascicles running along
        // the strap, faint white epimysial fascia, a wet sheen, and pearly fan-shaped tendons at
        // the scleral insertion (spiral of Tillaux).
        let rr = length(p);
        let ang = atan2(p.y, p.x);
        let cs = cos(ang);
        let sn = sin(ang);
        // Fibres run along the strap: high frequency across it (azimuth), very low along it (z).
        let radial = normalize(p.xy-oc_muscle_axis(p.z)+vec2<f32>(1e-6));
        let along = p.z*0.095;
        let fib = oc_noise3(vec3<f32>(radial * 53.0, along));
        let fib2 = oc_noise3(vec3<f32>(radial * 106.0, along*1.35) + vec3<f32>(2.0, 7.0, 1.0));
        let fasc = oc_noise3(vec3<f32>(radial * 18.0, along*0.46) + vec3<f32>(3.0, 0.0, 1.0));
        var alb = vec3<f32>(0.38, 0.058, 0.050) * (0.79 + 0.28 * fib + 0.12 * fib2 + 0.21 * fasc);
        let peri = smoothstep(0.15,0.46,fib);
        alb = mix(alb, vec3<f32>(0.62, 0.40, 0.36), peri * 0.18);
        let pol = atan2(length(p.xy), p.z);
        let ti = select(select(1.18, 1.08, p.y < 0.0), select(0.99, 1.11, p.x > 0.0), abs(cs) > abs(sn));
        // Musculotendinous junction interdigitates rather than ending in a straight line.
        let junc = pol + 0.016 * fasc + 0.012 * fib;
        let tendon = (1.0 - smoothstep(ti + 0.16, ti + 0.34, junc)) * (1.0 - smoothstep(12.3, 12.8, rr));
        let tend_alb = vec3<f32>(0.84, 0.80, 0.74) * (0.92 + 0.10 * fib);
        alb = mix(alb, tend_alb, tendon);
        let m = OcMat(alb, mix(0.34, 0.28, tendon), mix(vec3<f32>(1.0, 0.32, 0.25), vec3<f32>(0.5, 0.30, 0.25), tendon), 0.9, 0.03, mix(0.12, 0.85, tendon));
        return oc_sp(m);
    }
    if (id == 29) {
        // Cortical bone: ivory with fine porosity; slightly darker where the plate is thin.
        let por = oc_noise3(p * 2.4);
        let pores = smoothstep(0.38, 0.68, oc_noise3(p * 6.0));
        let alb = mix(vec3<f32>(0.38, 0.25, 0.13), vec3<f32>(0.78, 0.64, 0.42), 0.55 + 0.36 * oc_noise3(p * 0.45))
            * (0.93 + 0.15 * por - 0.30 * pores);
        return oc_sp(OcMat(alb, 0.62, vec3<f32>(0.35, 0.25, 0.18), 0.15, 0.03, 0.0));
    }
    if (id == 30) {
        // Lacrimal gland: pinkish lobulated serous gland.
        let lob = oc_noise3(p * 1.6);
        let sep = 1.0 - smoothstep(0.0, 0.08, abs(oc_noise3(p * 0.95)));
        var alb = mix(vec3<f32>(0.70, 0.42, 0.34), vec3<f32>(0.84, 0.58, 0.46), 0.5 + 0.5 * lob);
        alb = mix(alb, vec3<f32>(0.52, 0.30, 0.24), sep * 0.45);
        return oc_sp(OcMat(alb, 0.38, vec3<f32>(0.9, 0.4, 0.3), 0.7, 0.03, 0.0));
    }
    if (id == 32) {
        return oc_sp(oc_blood(false, 0.95 + 0.1 * oc_noise3(p * 2.0)));
    }
    if (id == 28) {
        // Short ciliary nerves: pale myelinated fascicles in a perineurial sheath; the ciliary
        // ganglion is warmer and more vascular.
        let band = 0.5 + 0.5 * sin(p.z * 3.8 + p.y * 2.6 + p.x * 1.7 + 2.0 * oc_noise3(p * 2.0));
        var alb = mix(vec3<f32>(0.74, 0.65, 0.46), vec3<f32>(0.88, 0.81, 0.63), 0.35 + 0.40 * band);
        let gang = length(p - vec3<f32>(-5.0, 0.4, -22.8));
        alb = mix(alb, vec3<f32>(0.66, 0.40, 0.30), exp(-pow(gang / 1.15, 2.0)) * 0.55);
        return oc_sp(OcMat(alb, 0.38, vec3<f32>(0.6, 0.40, 0.25), 0.6, 0.03, 0.55));
    }
    if (id == 26) {
        let pulse = 0.5 + 0.5 * sin(time * 2.2 - p.z * 0.22 + flow * 3.0);
        let flowc = vec3<f32>(0.22, 0.72, 0.86) * pulse * (0.25 + 0.55 * flow);
        let stri = 0.5 + 0.5 * sin(p.z * 2.0 + 3.0 * oc_noise3(p * 0.9));
        let alb = mix(vec3<f32>(0.76, 0.66, 0.56), vec3<f32>(0.88, 0.80, 0.70), stri * 0.4) * 0.9 + flowc * 0.2;
        return OcSurf(OcMat(alb, 0.40, vec3<f32>(0.6, 0.3, 0.22), 0.55, 0.03, 0.4), 1.0, flowc * 0.18);
    }
    if (id == 33 || id == 34 || id == 36) {
        // Myelinated pathway fibres (chiasm, tracts, radiations): white matter with fascicle
        // striation, tinted by the hemifield they carry (amber = right field, teal = left field).
        let fc = oc_field_code(id, p);
        let stri = 0.5 + 0.5 * sin(p.z * 2.4 + p.x * 0.8 + 3.0 * oc_noise3(p * vec3<f32>(0.8, 0.8, 0.25)));
        var alb = mix(vec3<f32>(0.80, 0.76, 0.70), vec3<f32>(0.93, 0.90, 0.85), 0.40 * stri);
        var fcol = oc_field_col(fc);
        if (id == 36) {
            // Quadrants: Meyer's loop (superior field) lighter, dorsal fibres (inferior field) deeper.
            let rr = oc_radiation_parts(p);
            if (rr.x < min(rr.y, rr.z)) { fcol = mix(fcol, vec3<f32>(1.0), 0.32); }
            if (rr.z < min(rr.x, rr.y)) { fcol *= 0.70; }
        }
        alb = mix(alb * 0.92, fcol, 0.64);
        // Impulses travelling back toward V1 (flow slider).
        let pulse = 0.5 + 0.5 * sin(time * 2.2 + p.z * 0.22 + flow * 3.0);
        let flowc = fcol * pulse * (0.10 + 0.40 * flow) * 0.25;
        return OcSurf(OcMat(alb, 0.40, vec3<f32>(0.55, 0.40, 0.30), 0.55, 0.03, 0.35), 1.0, flowc);
    }
    if (id == 35) {
        // LGN: six grey-matter laminae (1-2 magnocellular, 3-6 parvocellular) bent like a hat,
        // separated by thin fibre layers; tinted by the hemifield it relays.
        let q = p - OC_LGN;
        let lam = 0.5 + 0.5 * cos((q.y + 0.10 * q.x * q.x) * 6.2832);
        var alb = mix(vec3<f32>(0.62, 0.48, 0.46), vec3<f32>(0.86, 0.80, 0.74), 0.35 * lam);
        alb = mix(alb, oc_field_col(oc_field_code(35, p)), 0.45);
        return oc_sp(OcMat(alb, 0.40, vec3<f32>(0.8, 0.4, 0.35), 0.70, 0.03, 0.2));
    }
    if (id == 27) {
        // Striate cortex (V1): grey matter with pial vessels, tinted by the hemifield it maps.
        let fol = 0.5 + 0.5 * sin(p.z * 1.9 + 2.2 * oc_noise3(p * 0.35));
        var base = mix(vec3<f32>(0.58, 0.44, 0.42), vec3<f32>(0.74, 0.60, 0.56), fol * 0.6);
        base = mix(base, oc_field_col(oc_field_code(27, p)), 0.34);
        let piav = 1.0 - smoothstep(0.02, 0.05, abs(oc_noise3(p * 0.6 + vec3<f32>(oc_noise3(p * 0.3), 0.0, 0.0))));
        base = mix(base, vec3<f32>(0.45, 0.05, 0.06), piav * 0.55);
        let mat27 = oc_mat(base, 0.36, vec3<f32>(0.8, 0.4, 0.35), 0.75);
        var w27 = 1.0;
        var lit = vec3<f32>(0.0);
        if (u(26u) > 0.0 || u(24u) > 0.0) {
            // The folded model shows both hemispheres: u28 > 0 marks the left one.
            let hemi = select(select(1.0, 0.0, oc_left), select(0.0, 1.0, oc_left), u(28u) > 0.0);
            // Retinotopy along the calcarine: fovea at the occipital pole, periphery anteriorly.
            // The model V1 is 34 mm long; the unfolded map is 83 mm (17.3 mm x ln(1 + 90/0.75)).
            let d_mm = clamp((p.z + 149.0) * (83.0 / 34.0), 0.0, 83.0);
            var lost = 0.78 * u(26u);
            if (u(27u) < 0.5) {
                // Spreading depolarisation: the engine sends the front, these are its widths.
                let front = u(24u);
                lost = 0.55 * smoothstep(OC_CSD_START, OC_CSD_START + 2.0, d_mm)
                    * smoothstep(0.0, OC_CSD_RISE, front - d_mm)
                    * (1.0 - smoothstep(0.0, OC_CSD_RECOVER, front - OC_CSD_LAG - d_mm));
                lit = vec3<f32>(1.0, 0.68, 0.30) * exp(-pow((d_mm - front) / OC_CSD_BAND, 2.0)) * u(26u) * hemi * 1.2;
            }
            lit += vec3<f32>(0.10, 0.04, 0.05) * lost * hemi;
            w27 *= 1.0 - lost * hemi;
        }
        return OcSurf(mat27, w27, lit);
    }
    return oc_sp(oc_light(col, spec, shin));
}

// ---------------------------------------------------------------------------
// Fundus camera (inside the vitreous looking at the retina)
// ---------------------------------------------------------------------------

// Fundus camera geometry: where the camera ray (from inside the vitreous) meets the retina.
fn oc_fundus_hit(ro: vec3<f32>, rd: vec3<f32>) -> vec4<f32> {
    let R = 10.94;
    let b = dot(ro, rd);
    let h = b * b - (dot(ro, ro) - R * R);
    if (h < 0.0) { return vec4<f32>(0.0, 0.0, 0.0, -1.0); }
    let t = -b + sqrt(h);
    if (t < 0.0) { return vec4<f32>(0.0, 0.0, 0.0, -1.0); }
    return vec4<f32>(ro + rd * t, 1.0);
}

// Fundus camera shading around the retina albedo `rc` (flash falloff, ILM sheen, highlights).
fn oc_fundus_finish(p: vec3<f32>, v: vec3<f32>, rc: vec3<f32>) -> vec3<f32> {
    let n = normalize(p);
    let q = vec2<f32>(p.x, p.y);
    var col = rc;
    let sel = i32(u(15u));
    let hov = i32(u(16u));
    let ndv = clamp(dot(n, v), 0.0, 1.0);
    col *= 0.86 + 0.24 * ndv;
    let rp = length(q);
    col *= 1.0 - 0.55 * smoothstep(5.2, 10.5, rp);
    // Young-retina ILM sheen: soft, wispy reflex along the arcades (no studio reflections — a
    // fundus camera's coaxial flash does not mirror room lights).
    let arc_reflex = exp(-pow((abs(q.y) - 3.2) / 1.2, 2.0)) * smoothstep(1.0, 3.0, q.x + 5.0) * (0.5 + 0.5 * oc_noise2(q * 1.3));
    col += vec3<f32>(0.32, 0.26, 0.22) * arc_reflex * 0.10;
    col *= 0.95 + 0.12 * exp(-pow(rp / 5.0, 2.0));
    let discd = length(oc_fund_frame(q) - vec2<f32>(-4.10, 0.20));
    if (tissue >= 0 && tissue == hov) { col += vec3<f32>(0.19, 0.11, 0.024); }
    let ac = select(vec3<f32>(0.95, 0.62, 0.25), vec3<f32>(0.18, 0.72, 0.68), sel == 14 || sel == 13 || sel == 17 || sel == 12);
    if (sel == 14 || hov == 14) { col += ac * exp(-pow((rp - 1.05) / 0.22, 2.0)) * 0.9; }
    if (sel == 13 || hov == 13) { col += ac * exp(-pow((rp - 2.95) / 0.24, 2.0)) * 0.6; }
    if (sel == 17 || hov == 17) { col += ac * exp(-pow((discd - 1.02) / 0.16, 2.0)) * 0.9; }
    if (sel == 12 || hov == 12) { col += vec3<f32>(0.18, 0.72, 0.68) * exp(-pow((rp - 8.6) / 0.5, 2.0)) * 0.35; }
    return col;
}

// Textbook-style 2D section colours (flat fills + ink outlines), modelled on classic labelled
// horizontal-section diagrams: peach choroid, yellow retina, pale blue sclera / optics, salmon
// muscle, yellow orbital fat.
fn oc_slice_fill(id: i32) -> vec3<f32> {
    switch (id) {
        case 0: { return vec3<f32>(0.95, 0.93, 0.86); }
        case 1: { return vec3<f32>(0.78, 0.88, 0.94); }
        case 3: { return vec3<f32>(0.80, 0.80, 0.76); }
        case 5: { return vec3<f32>(0.55, 0.37, 0.24); }
        case 7: { return vec3<f32>(0.70, 0.84, 0.96); }
        case 8: { return vec3<f32>(0.93, 0.52, 0.44); }
        case 9: { return vec3<f32>(0.72, 0.80, 0.90); }
        case 12: { return vec3<f32>(0.97, 0.79, 0.30); }
        case 13: { return vec3<f32>(0.96, 0.70, 0.22); }
        case 14: { return vec3<f32>(0.93, 0.60, 0.20); }
        case 15: { return vec3<f32>(0.55, 0.33, 0.22); }
        case 16: { return vec3<f32>(0.97, 0.76, 0.64); }
        case 18: { return vec3<f32>(0.97, 0.80, 0.30); }
        case 21: { return vec3<f32>(0.82, 0.16, 0.14); }
        case 22: { return vec3<f32>(0.86, 0.20, 0.16); }
        case 23: { return vec3<f32>(0.25, 0.38, 0.72); }
        case 25: { return vec3<f32>(0.93, 0.55, 0.48); }
        case 28: { return vec3<f32>(0.98, 0.90, 0.45); }
        case 29: { return vec3<f32>(0.93, 0.91, 0.86); }
        case 27, 35: { return vec3<f32>(0.78, 0.62, 0.60); }
        case 37: { return vec3<f32>(0.99, 0.97, 0.90); }
        case 38: { return vec3<f32>(0.80, 0.62, 0.36); }
        case 39: { return vec3<f32>(0.24, 0.52, 0.78); }
        case 40: { return vec3<f32>(0.82, 0.34, 0.31); }
        case 41: { return vec3<f32>(0.96, 0.66, 0.56); }
        case 42: { return vec3<f32>(0.90, 0.62, 0.20); }
        case 43: { return vec3<f32>(0.88, 0.60, 0.50); }
        case 33, 34, 36: { return vec3<f32>(0.94, 0.90, 0.80); }
        case 30: { return vec3<f32>(0.90, 0.62, 0.55); }
        case 31: { return vec3<f32>(0.84, 0.38, 0.36); }
        case 32: { return vec3<f32>(0.25, 0.38, 0.72); }
        default: { return vec3<f32>(0.82, 0.82, 0.82); }
    }
}

// One engraved hatch line family: coverage of lines spaced `sp` with half-width fraction `w`.
fn oc_hatch(c: f32, sp: f32, w: f32) -> f32 {
    let h = abs(fract(c / sp) - 0.5) * 2.0;
    return 1.0 - smoothstep(w - 0.28, w + 0.28, h);
}

// Natural tissue colours for the 2D section (Realistic style): what a freshly cut eye and orbit
// look like — white sclera, dark red-brown uvea, translucent pink retina, yellow macula, cream
// nerve, red muscle, yellow orbital fat, clear media.
fn oc_slice_real(kind: i32, p: vec3<f32>, lat: f32, lob: f32) -> vec3<f32> {
    let n1 = oc_noise2(vec2<f32>(lat, p.z) * 2.2);
    let n2 = oc_noise2(vec2<f32>(lat, p.z) * 7.0);
    var c = vec3<f32>(0.5);
    switch (kind) {
        case 100: {
            let lob2 = oc_noise2(vec2<f32>(lat, p.z) * 1.1 + vec2<f32>(4.0, 1.0));
            c = mix(vec3<f32>(0.93, 0.78, 0.38), vec3<f32>(0.98, 0.88, 0.55), smoothstep(-0.2, 0.3, lob2));
            c = mix(c, vec3<f32>(0.86, 0.66, 0.40), (1.0 - smoothstep(0.0, 0.02, abs(lob2))) * 0.6);
        }
        case 101: { c = vec3<f32>(0.90, 0.86, 0.76) * (0.90 + 0.12 * n2); }
        case 102: { c = vec3<f32>(0.90, 0.70, 0.60) * (0.94 + 0.08 * n1); }
        case 103: { c = vec3<f32>(0.955, 0.962, 0.972); }
        case 104: { c = vec3<f32>(0.95, 0.955, 0.95); }
        case 105: { c = vec3<f32>(0.93, 0.95, 0.97); }
        case 0: { c = vec3<f32>(0.94, 0.92, 0.87) * (0.96 + 0.05 * n1); }
        case 1: { c = vec3<f32>(0.88, 0.92, 0.94); }
        case 3: { c = vec3<f32>(0.80, 0.78, 0.76); }
        case 5: { c = vec3<f32>(0.36, 0.20, 0.10) * (0.85 + 0.25 * n2); }
        case 7: { c = vec3<f32>(0.93, 0.91, 0.80); }
        case 8: { c = vec3<f32>(0.22, 0.09, 0.06) * (0.85 + 0.25 * n2); }
        case 9: { c = vec3<f32>(0.85, 0.86, 0.86); }
        case 12: { c = vec3<f32>(0.90, 0.66, 0.60); }
        case 13: { c = vec3<f32>(0.90, 0.74, 0.46); }
        case 14: { c = vec3<f32>(0.86, 0.62, 0.38); }
        case 15: { c = vec3<f32>(0.14, 0.07, 0.05); }
        case 16: { c = vec3<f32>(0.36, 0.08, 0.06) * (0.80 + 0.35 * n2); }
        case 18: { c = vec3<f32>(0.93, 0.88, 0.76) * (0.94 + 0.08 * n1); }
        case 21, 22, 200: { c = vec3<f32>(0.72, 0.06, 0.05); }
        case 23, 201: { c = vec3<f32>(0.32, 0.06, 0.12); }
        case 25: {
            let fl = 0.5 + 0.5 * sin(atan2(p.y, p.x) * 260.0 + n1 * 2.0);
            c = vec3<f32>(0.62, 0.13, 0.11) * (0.86 + 0.14 * fl);
        }
        case 28: { c = vec3<f32>(0.94, 0.88, 0.66); }
        case 37: { c = vec3<f32>(0.97, 0.95, 0.89); }
        case 38: { c = vec3<f32>(0.62, 0.47, 0.32) * (0.80 + 0.40 * n2); }
        case 39: { c = vec3<f32>(0.20, 0.38, 0.56); }
        case 40: { c = vec3<f32>(0.62, 0.27, 0.22) * (0.88 + 0.2 * n2); }
        case 41: { c = vec3<f32>(0.40, 0.17, 0.12); }
        case 42: { c = vec3<f32>(0.86, 0.58, 0.50); }
        case 43: { c = vec3<f32>(0.26, 0.11, 0.07); }
        default: { c = vec3<f32>(0.80, 0.78, 0.74); }
    }
    return c;
}

// Textbook style in 3D: flat atlas colours with a little shading and ink silhouettes.
fn oc_textbook3d(id: i32, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let lam = max(dot(n, OC_LK), 0.0);
    var c = oc_slice_fill(id) * (0.55 + 0.45 * lam) + vec3<f32>(0.03);
    let rim = 1.0 - smoothstep(0.12, 0.30, dot(n, v));
    c = mix(c, vec3<f32>(0.16, 0.17, 0.20), rim * 0.9);
    let sel = i32(u(15u));
    if (id == sel || (sel == 26 && id >= 33 && id <= 36)) { c = mix(c, vec3<f32>(0.18, 0.72, 0.68), 0.35); }
    return c;
}

// 2D section in the style of early-20th-century anatomical engravings (e.g. Testut's atlas):
// black ink on paper, each tissue with its own engraved texture — bone cross-hatched and
// stippled, fat as outlined lobules, muscle as lines along the fibres, sclera / cornea / lens in
// fine concentric lines, pigmented uvea densely cross-hatched — and blood vessels printed as
// solid scarlet (arteries) and blue (veins) with ink outlines.
fn oc_slice_engrave(kind: i32, p: vec3<f32>, d: f32, pxmm: f32, lat: f32, lob: f32, dc: vec2<f32>, skin_c: f32, sel: bool, hov: bool) -> vec3<f32> {
    let paper = vec3<f32>(0.962, 0.946, 0.900);
    let ink_c = vec3<f32>(0.10, 0.09, 0.08);
    let sp = 3.3 * max(pxmm, 1e-4);
    let r = length(p);
    let d1 = (lat + p.z) * 0.7071;
    let d2 = (lat - p.z) * 0.7071;
    var base = paper;
    var ink = 0.0;
    switch (kind) {
        case 101: {
            ink = max(oc_hatch(d1, sp, 0.42), oc_hatch(d2, sp * 1.2, 0.30));
            ink = max(ink, step(0.55, oc_noise2(vec2<f32>(lat, p.z) / (sp * 0.9))) * 0.8);
        }
        case 100: {
            // Orbital fat: thin lobule septa + sparse stipple (engraved, not cartoon cells).
            let lob2 = oc_noise2(vec2<f32>(lat, p.z) * 1.1 + vec2<f32>(4.0, 1.0));
            let septa = 1.0 - smoothstep(0.0, 0.010 + 0.6 * pxmm * 0.55, abs(lob2));
            ink = septa * 0.55;
            ink = max(ink, step(0.70, oc_noise2(vec2<f32>(lat, p.z) / (sp * 0.8))) * 0.45);
        }
        case 102: { ink = oc_hatch(skin_c, sp * 1.1, 0.22); }
        case 103, 105: { ink = 0.0; }
        case 104: { ink = step(0.74, oc_noise2(vec2<f32>(lat, p.z) / (sp * 2.2))) * 0.35; }
        case 0: { ink = oc_hatch(r, sp, 0.20); }
        case 1: { ink = oc_hatch(dc.x, sp * 0.9, 0.14); }
        case 3: { ink = oc_hatch(r, sp, 0.36); }
        case 5: { ink = max(oc_hatch(lat, sp * 0.8, 0.62), oc_hatch(p.z, sp, 0.4)); }
        case 7: {
            ink = oc_hatch(oc_lens_sd(vec2<f32>(length(p.xy), p.z)), sp * 0.9, 0.16);
        }
        case 38: { ink = max(oc_hatch(d1, sp * 0.6, 0.40), oc_hatch(d2, sp * 0.6, 0.40)); }
        case 39: { base = vec3<f32>(0.20, 0.32, 0.68); }
        case 40: { ink = oc_hatch(d2, sp * 0.7, 0.50); }
        case 42: { ink = oc_hatch(r, sp * 0.8, 0.38); }
        case 8, 41, 43: { ink = max(oc_hatch(d1, sp * 0.8, 0.58), oc_hatch(d2, sp * 0.9, 0.48)); }
        case 9: { ink = oc_hatch(d1, sp * 0.7, 0.25); }
        case 12: { ink = oc_hatch(r, sp * 0.8, 0.38); }
        case 13, 14: { ink = max(oc_hatch(r, sp * 0.8, 0.46), oc_hatch(lat, sp, 0.25)); }
        case 15: { ink = 0.88; }
        case 16: { ink = max(oc_hatch(d1, sp * 0.75, 0.55), oc_hatch(d2, sp * 0.85, 0.42)); }
        case 18: { ink = oc_hatch(lat - p.z * 0.06, sp, 0.30); }
        case 25: { ink = max(oc_hatch(r, sp * 0.75, 0.40), oc_hatch(d1, sp * 2.2, 0.12)); }
        case 28: { ink = oc_hatch(lat, sp * 0.8, 0.35); }
        case 21, 22, 200: { base = vec3<f32>(0.78, 0.13, 0.10); ink = oc_hatch(d1, sp * 0.8, 0.12) * 0.6; }
        case 23, 201: { base = vec3<f32>(0.20, 0.32, 0.68); ink = oc_hatch(d1, sp * 0.8, 0.12) * 0.6; }
        default: { ink = oc_hatch(r, sp, 0.30); }
    }
    var col = mix(base, ink_c, clamp(ink, 0.0, 1.0) * 0.88);
    // Ink contour at every tissue boundary (slightly heavier than the hatching) + the cornea.
    let edge = 1.0 - smoothstep(0.55, 1.5, abs(d) / max(pxmm, 1e-4));
    col = mix(col, ink_c, edge * 0.95);
    if (p.z > OC_SCHWALBE.y && length(p.xy) < 6.2 && oc_vis(1)) {
        let ce = 1.0 - smoothstep(0.55, 1.5, min(abs(dc.x), abs(dc.y)) / max(pxmm, 1e-4));
        col = mix(col, ink_c, ce * 0.95);
    }
    if (sel) { col = mix(col, vec3<f32>(0.18, 0.62, 0.60), 0.30); }
    if (hov && !sel) { col = mix(col, vec3<f32>(0.95, 0.62, 0.25), 0.25); }
    return col;
}

fn oc_slice_color(id_in: i32, p: vec3<f32>, d: f32, pxmm: f32) -> vec3<f32> {
    let r = length(p);
    let coronal = u(3u) > 0.5;
    let lat = dot(p.xy, vec2<f32>(cos(u(2u)), sin(u(2u))));
    // Context: orbital fat lobules filling the orbit, bony walls beyond, skin of the lids in front.
    let lob = oc_noise2(vec2<f32>(lat, p.z) * 0.55);
    // kind: tissue id, or context 100 fat, 101 bone, 102 skin, 103 air, 104 vitreous, 105 aqueous,
    // 200 artery / 201 vein lumen (used by the engraving style).
    var kind = 100;
    var skin_c = 0.0;
    var col = mix(vec3<f32>(0.97, 0.84, 0.52), vec3<f32>(0.99, 0.89, 0.62), smoothstep(-0.05, 0.25, lob));
    col = mix(col, vec3<f32>(0.93, 0.72, 0.36), (1.0 - smoothstep(0.0, 0.05, abs(lob - 0.1))) * 0.6);
    var wall = abs(lat) - (16.5 + 0.10 * (p.z + 5.0));
    if (coronal) {
        // Orbit outline narrows toward the apex (pyramid); roughly 35 x 35 mm at the rim.
        wall = length((p.xy - vec2<f32>(-1.0, 0.0)) * vec2<f32>(0.95, 1.05)) - clamp(17.5 + 0.22 * min(p.z, 4.0), 8.0, 18.5);
    }
    if (wall > 0.0) { col = vec3<f32>(0.93, 0.91, 0.86) * (0.92 + 0.08 * oc_noise2(p.xy * 2.5 + vec2<f32>(p.z))); kind = 101; }
    if (!coronal) {
        // Lids / periocular skin: the palpebral fissure is open in front of the cornea, the skin
        // surface curves back toward the orbital rims; air in front of it.
        let surf_z = 11.2 + 0.030 * lat * lat;
        let in_fissure = abs(lat) < 6.6;
        skin_c = p.z - surf_z;
        if (p.z > surf_z - 2.4 && !in_fissure) { col = vec3<f32>(0.97, 0.80, 0.68); kind = 102; }
        if (p.z > surf_z - 0.9 && !in_fissure) { col = vec3<f32>(0.98, 0.87, 0.78); }
        if (p.z > surf_z || (in_fissure && p.z > 12.2)) { kind = 103; }
    } else if (p.z > 13.0) {
        col = vec3<f32>(0.98, 0.86, 0.76);
        kind = 102;
    }
    // Fluids (no SDF of their own): vitreous body and aqueous humour.
    if (r < 11.02 && p.z < oc_f.lens.y) { col = vec3<f32>(0.995, 0.975, 0.945); kind = 104; }
    let dc = oc_cornea_sd(p);
    if (p.z >= oc_f.lens.y && (dc.y < 0.0 || r < 10.7)) { col = vec3<f32>(0.80, 0.91, 0.98); kind = 105; }
    var id = id_in;
    var inside = d < 0.0;
    // Optic canal: the nerve passes through retina, choroid and sclera (lamina cribrosa).
    let canal = length(p.xy - vec2<f32>(-4.02, 0.50));
    if (canal < 0.86 && r > 10.85 && r < 11.95 && p.z < -9.0 && oc_vis(18)) { id = 18; inside = true; }
    if (inside) {
        id = oc_classify(id, p);
        col = oc_slice_fill(id);
        kind = id;
        // New orbit structures reuse the textures of their tissue class.
        if (id == 31) { kind = 25; }
        if (id == 32) { kind = 23; }
        if (id == 29) { kind = 101; }
        if (id == 25) {
            // Muscle fibres drawn as fine darker lines along the strap.
            let fl = 0.5 + 0.5 * sin(atan2(p.y, p.x) * 260.0 + oc_noise2(vec2<f32>(lat, p.z) * 1.5) * 2.0);
            col *= 0.93 + 0.07 * fl;
        }
        if (id == 18) {
            // Central retinal artery (red) and vein (blue) in the axis of the nerve, entering ~10 mm
            // behind the globe; the dural sheath is drawn as a pale blue rim.
            let ax = oc_nerve_axis(p.z);
            let off = dot(p.xy - ax, vec2<f32>(cos(u(2u)), sin(u(2u))));
            let in_axis = p.z > -21.0;
            if (coronal) {
                if (in_axis && length(p.xy - ax - vec2<f32>(0.14, 0.0)) < 0.11) { col = vec3<f32>(0.82, 0.16, 0.14); kind = 200; }
                if (in_axis && length(p.xy - ax + vec2<f32>(0.14, 0.0)) < 0.13) { col = vec3<f32>(0.25, 0.38, 0.72); kind = 201; }
            } else {
                if (in_axis && abs(off - 0.13) < 0.11) { col = vec3<f32>(0.82, 0.16, 0.14); kind = 200; }
                if (in_axis && abs(off + 0.13) < 0.12) { col = vec3<f32>(0.25, 0.38, 0.72); kind = 201; }
            }
            if (length(p.xy - ax) > 1.32 && r > 11.9) { col = vec3<f32>(0.86, 0.92, 0.96); kind = 0; }
        }
    }
    // Cornea (analytic dome) — transparent, light blue-grey.
    if (oc_in_cornea(p) && oc_vis(1)) {
        col = vec3<f32>(0.70, 0.83, 0.90);
        id = 1;
        inside = true;
        kind = 1;
    }
    tissue = select(-1, id, inside);
    if (kind == 103) { return OC_STAGE; }
    if (kind == 104) { tissue = 11; }
    if (kind == 105) { tissue = 10; }
    if (kind == 101) { tissue = 29; }
    if (oc_style() == 1) {
        return oc_slice_engrave(kind, p, d, pxmm, lat, lob, dc, skin_c, tissue >= 0 && tissue == i32(u(15u)), tissue >= 0 && tissue == i32(u(16u)));
    }
    if (oc_style() == 0) {
        col = oc_slice_real(kind, p, lat, lob);
    }
    let sel = i32(u(15u));
    let hov = i32(u(16u));
    if (tissue >= 0 && tissue == sel) { col = mix(col, vec3<f32>(0.18, 0.72, 0.68), 0.45); }
    if (tissue >= 0 && tissue == hov && tissue != sel) { col = mix(col, vec3<f32>(0.95, 0.62, 0.25), 0.35); }
    // Outlines: dark ink at every material boundary (|d| ~ 0) and around the cornea.
    let ink = 1.0 - smoothstep(0.35, 1.25, abs(d) / max(pxmm, 1e-4));
    // Realistic: soft dark tissue boundaries instead of ink lines.
    // Realistic: crisp, thin anti-aliased tissue boundaries (darker shade of the tissue itself).
    let ink_r = 1.0 - smoothstep(0.45, 1.0, abs(d) / max(pxmm, 1e-4));
    if (oc_style() == 0) {
        col = mix(col, col * 0.55, ink_r * 0.85);
    } else {
        col = mix(col, vec3<f32>(0.30, 0.30, 0.34), ink * 0.80);
    }
    let cink = 1.0 - smoothstep(0.35, 1.25, min(abs(dc.x), abs(dc.y)) / max(pxmm, 1e-4));
    if (p.z > OC_SCHWALBE.y && length(p.xy) < 6.2 && oc_vis(1)) { col = mix(col, vec3<f32>(0.16, 0.18, 0.22), cink * 0.85); }
    return col;
}

// Tetrahedral sample directions for the SDF normal.
fn oc_tet(i: i32) -> vec3<f32> {
    return 0.5773 * (2.0 * vec3<f32>(f32(((i + 3) >> 1u) & 1), f32((i >> 1u) & 1), f32(i & 1)) - 1.0);
}



// @raster-begin
// Analytic ray / capsule intersection (returns t or -1).
fn oc_cap_hit(ro: vec3<f32>, rd: vec3<f32>, pa: vec3<f32>, pb: vec3<f32>, r: f32) -> f32 {
    let ba = pb - pa;
    let oa = ro - pa;
    let baba = dot(ba, ba);
    let bard = dot(ba, rd);
    let baoa = dot(ba, oa);
    let rdoa = dot(rd, oa);
    let oaoa = dot(oa, oa);
    let a = baba - bard * bard;
    let b = baba * rdoa - baoa * bard;
    let c = baba * oaoa - baoa * baoa - r * r * baba;
    let h = b * b - a * c;
    if (h >= 0.0) {
        let t = (-b - sqrt(h)) / a;
        let y = baoa + t * bard;
        if (y > 0.0 && y < baba) { return t; }
        let oc = select(ro - pb, oa, y <= 0.0);
        let b2 = dot(rd, oc);
        let c2 = dot(oc, oc) - r * r;
        let h2 = b2 * b2 - c2;
        if (h2 > 0.0) { return -b2 - sqrt(h2); }
    }
    return -1.0;
}

// Interactive hull shown while the camera moves: no ray marching at all — analytic globe,
// corneal cap with iris / pupil, and the optic nerve. Costs a few dozen ALU ops per pixel so
// orbit and zoom stay instant; the full SDF render returns as soon as the camera is still.
fn oc_draft(ro: vec3<f32>, rd: vec3<f32>) -> vec3<f32> {
    var tb = 1.0e9;
    var n = vec3<f32>(0.0, 0.0, 1.0);
    var kind = 0;
    let b = dot(ro, rd);
    let h = b * b - (dot(ro, ro) - 11.86 * 11.86);
    if (h > 0.0) {
        let t = -b - sqrt(h);
        if (t > 0.0) {
            tb = t;
            n = normalize(ro + rd * t);
            kind = 1;
        }
    }
    for (var sg = oc_zero(); sg < 3; sg = sg + 1) {
        let pa = select(select(OC_N2, OC_N1, sg == 1), OC_N0, sg == 0);
        let pb = select(select(OC_N3, OC_N2, sg == 1), OC_N1, sg == 0);
        let tn = oc_cap_hit(ro, rd, pa, pb, 1.6);
        if (tn > 0.0 && tn < tb && oc_vis(18)) {
            tb = tn;
            let p = ro + rd * tn;
            let ba = pb - pa;
            let hh = clamp(dot(p - pa, ba) / dot(ba, ba), 0.0, 1.0);
            n = normalize(p - (pa + ba * hh));
            kind = 3;
        }
    }
    if (kind == 0) { return OC_STAGE; }
    let p = ro + rd * tb;
    let v = -rd;
    let lam = max(dot(n, OC_LK), 0.0);
    let amb = mix(vec3<f32>(0.05, 0.045, 0.05), vec3<f32>(0.16, 0.18, 0.23), n.y * 0.5 + 0.5);
    let fr = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 5.0);
    if (kind == 3) {
        let alb = vec3<f32>(0.80, 0.71, 0.64);
        return alb * (amb + OC_KEY * lam + OC_FILL * max(dot(n, OC_LF), 0.0)) + oc_studio_env(reflect(-v, n)) * (0.03 + 0.5 * fr);
    }
    var alb = vec3<f32>(0.80, 0.758, 0.705);
    let rho = length(p.xy);
    if (p.z > 9.3 && rho < 6.0) {
        // Look through the cornea: iris plane with a dark pupil.
        let rp = clamp(u(12u), 0.9, 4.4);
        let ir = length(oc_iris_hit(ro, rd, rp).xy);
        let uu = clamp((ir - rp) / (OC_IRIS_ROOT.x - rp), 0.0, 1.0);
        alb = mix(vec3<f32>(0.20, 0.10, 0.045), vec3<f32>(0.40, 0.25, 0.11), smoothstep(0.2, 0.5, uu));
        alb *= 1.0 - 0.5 * smoothstep(0.85, 1.0, uu);
        alb = mix(vec3<f32>(0.01), alb, smoothstep(-0.02, 0.03, uu * f32(ir > rp)));
        let lit = alb * (0.55 + 0.45 * lam);
        return lit + oc_studio_env(reflect(-v, n)) * (0.04 + 0.9 * fr);
    }
    alb = mix(alb, vec3<f32>(0.30, 0.31, 0.32), smoothstep(8.4, 10.0, p.z) * smoothstep(4.4, 6.0, rho) * 0.55);
    var lit = alb * (amb + OC_KEY * mix(lam, (dot(n, OC_LK) + 0.6) / 1.6, 0.25) + OC_FILL * max(dot(n, OC_LF), 0.0) * 0.8);
    lit += oc_studio_env(reflect(-v, n)) * (0.02 + 0.9 * fr) * 0.85;
    if (!oc_vis(0)) {
        lit = mix(OC_STAGE, lit, 0.35);
    }
    return lit;
}

// @raster-end
fn oc_aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Anatomical engraving (after classic 19th/early-20th century atlas plates): ink hatching on
// paper whose line direction follows the form — concentric around the optic axis on the globe,
// along the fibres on muscles, lengthwise on nerves, radial on the iris — with line weight set
// by the lit tone, cross-hatching in shadow, inked silhouettes, and vessels printed in colour
// (scarlet arteries, blue veins).
fn oc_engrave(id: i32, p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, lit: vec3<f32>, alb: vec3<f32>, t: f32, pxs: f32, fovs: f32) -> vec3<f32> {
    let paper = vec3<f32>(0.965, 0.950, 0.905);
    let ink_c = vec3<f32>(0.11, 0.10, 0.09);
    let tm = oc_aces(lit * 1.18);
    let tone = pow(clamp(dot(tm, vec3<f32>(0.299, 0.587, 0.114)) * 1.25, 0.0, 1.0), 0.85);
    let mmpp = max(pxs * t / max(fovs, 0.2), 1e-4);
    let spacing = 3.4 * mmpp;
    let rho = length(p.xy);
    let ang = atan2(p.y, p.x);
    var c1 = atan2(rho, p.z) * length(p);
    var c2 = ang * rho;
    if (id == 25) {
        c1 = ang * rho;
        c2 = p.z;
    } else if (id == 18 || id == 26 || id == 28 || id == 21 || id == 22 || id == 23) {
        c1 = (p.x * 0.8 + p.y * 0.6) * 1.0;
        c2 = p.z;
    } else if (id == 5) {
        c1 = ang * 5.5;
        c2 = rho;
    } else if (id == 7 || id == 8 || id == 9) {
        c1 = ang * 5.0;
        c2 = p.z;
    }
    let aa = clamp(mmpp / spacing * 1.2, 0.05, 0.6);
    let w1 = clamp((1.0 - tone) * 1.05, 0.0, 0.92);
    let h1 = abs(fract(c1 / spacing) - 0.5) * 2.0;
    let ink1 = 1.0 - smoothstep(w1 - aa, w1 + aa, h1);
    let w2 = clamp((0.50 - tone) * 1.8, 0.0, 0.85);
    let h2 = abs(fract(c2 / (spacing * 1.15) + 0.25) - 0.5) * 2.0;
    let ink2 = (1.0 - smoothstep(w2 - aa, w2 + aa, h2)) * step(0.001, w2);
    let rim = 1.0 - smoothstep(0.10, 0.32, dot(n, v));
    var ink = max(max(ink1, ink2), rim);
    var base = paper;
    // Coloured vessels: by structure, or by the vessel tint baked into sclera / fundus albedo.
    let redness = alb.r - max(alb.g, alb.b);
    var vessel = 0;
    if (id == 22 || id == 19 || id == 24) { vessel = 1; }
    if (id == 23 || id == 20) { vessel = 2; }
    if (id == 21) { vessel = select(2, 1, alb.r > 0.4); }
    if ((id == 0 || id == 12 || id == 13 || id == 14) && redness > 0.22) { vessel = select(2, 1, alb.r > 0.42); }
    if (vessel == 1) { base = vec3<f32>(0.80, 0.14, 0.10) * mix(0.72, 1.05, tone); ink *= 0.55; }
    if (vessel == 2) { base = vec3<f32>(0.20, 0.33, 0.70) * mix(0.72, 1.05, tone); ink *= 0.55; }
    var col = mix(base, ink_c, clamp(ink, 0.0, 1.0) * 0.92);
    let sel = i32(u(15u));
    let hov = i32(u(16u));
    if (id == sel) { col = mix(col, vec3<f32>(0.18, 0.62, 0.60), 0.28); }
    if (id == hov && id != sel) { col = mix(col, vec3<f32>(0.95, 0.62, 0.25), 0.22); }
    return col;
}

fn oc_hash12(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

// Renders one sample at `uv`; returns display-referred (tone-mapped, gamma) colour.
fn oc_render(uv: vec2<f32>, quality: f32, ray_mode: bool, draft: bool, pxs: f32) -> vec3<f32> {
    tissue = -1;
    let aspect = max(u(0u), 0.2);
    let view_mode = i32(u(9u) + 0.5);
    let fovs = max(u(8u), 0.2);
    let cut = clamp(u(10u), 0.0, 1.0);
    let ex = clamp(u(11u), 0.0, 1.0);
    let q = vec2<f32>((uv.x * 2.0 - 1.0) * aspect, 1.0 - uv.y * 2.0);
    let yaw = u(2u);
    let pitch = u(3u);

    // Fundus camera (view 1): analytic hit on the retina from inside the vitreous.
    var f_rd = vec3<f32>(0.0, 0.0, -1.0);
    var f_hit = vec4<f32>(0.0, 0.0, 0.0, -1.0);
    if (view_mode == 1) {
        let rof = vec3<f32>(0.0, 0.0, 3.0);
        let fwd0 = normalize(vec3<f32>(sin(yaw) * cos(pitch), sin(pitch), -cos(yaw) * cos(pitch)));
        // Standard fundus orientation for a right eye: nasal retina (optic disc at world -X) on screen right.
        // A left eye (u25 = 1) is the mirror image: its disc appears on the left.
        let right0 = normalize(cross(fwd0, vec3<f32>(0.0, 1.0, 0.0))) * select(-1.0, 1.0, u(25u) > 0.5);
        let up0 = vec3<f32>(0.0, 1.0, 0.0);
        f_rd = normalize(fwd0 * fovs + right0 * q.x + up0 * q.y);
        f_hit = oc_fundus_hit(rof, f_rd);
    }
    // 2D section (view 3): plane through the optic axis, rotated by yaw (0 = horizontal section
    // through fovea and optic nerve head, viewed from above; anterior on the left).
    let s_e = vec3<f32>(cos(yaw), sin(yaw), 0.0);
    let s_n = vec3<f32>(-sin(yaw), cos(yaw), 0.0);
    let s_half = max(u(4u), 1.0);
    // u3 = 1 -> coronal plane z = u6 viewed from the front (temporal +X on screen left).
    let qsy = q.y - u(34u);
    var slice_p = s_e * (qsy * s_half) + vec3<f32>(0.0, 0.0, u(7u) - (q.x - u(5u)) * s_half) + s_n * u(6u);
    if (view_mode == 3 && u(3u) > 0.5) {
        slice_p = vec3<f32>(-(q.x - u(5u)) * s_half, qsy * s_half, u(6u));
    }
    let tgt = vec3<f32>(u(5u), u(6u), u(7u));
    let dist = u(4u);
    let ro = tgt + dist * vec3<f32>(sin(yaw) * cos(pitch), sin(pitch), cos(yaw) * cos(pitch));
    let fwd = normalize(tgt - ro);
    // Model space has +X = temporal of a RIGHT eye seen with a left-handed screen mapping; the
    // camera's right vector is mirrored so the image shows an anatomically correct right eye
    // (nasal side / optic disc toward the viewer's right when seen from the front). Lights are
    // mirrored with it, so the key light still comes from the upper left of the screen.
    let right = -normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let up = -cross(right, fwd);
    let rd = normalize(fwd * fovs + right * q.x + up * q.y);
    // @raster-begin
    let hull = draft && u(18u) > -1.5;
    if (hull && view_mode == 0) {
        let hull_color = oc_draft(ro, rd);
        if (all(hull_color == OC_STAGE)) { return OC_STAGE; }
        if (oc_style() != 0) {
            let dl = dot(oc_aces(hull_color * 1.18), vec3<f32>(0.299, 0.587, 0.114));
            return mix(vec3<f32>(0.965, 0.950, 0.905), vec3<f32>(0.11, 0.10, 0.09), clamp((0.62 - dl) * 1.4, 0.0, 0.9));
        }
        var dtm = oc_aces(hull_color * 1.18);
        dtm = pow(clamp(dtm, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
        return dtm * (1.0 - 0.26 * smoothstep(0.55, 1.45, length(q * vec2<f32>(0.55, 0.62))));
    }
    // @raster-end
    let sel = i32(u(15u));
    let hov = i32(u(16u));

    // Reject empty rays and skip empty space before the first possible hit.
    // The globe, posterior cone, optic canal and exploded cornea fit inside
    // these bounds even when the camera rotates, zooms or pans.
    var entry = 0.02;
    var exit_t = dist+160.0;
    if (view_mode == 0) {
        let orbit = u(35u)>0.5;
        let lo=select(vec3f(-20.5,-16.2,-41.),vec3f(-24.,-21.,-41.),orbit);
        let hi=vec3f(select(16.2,24.,orbit),select(16.2,21.,orbit),13.1+15.*ex);
        let safe=select(rd,vec3f(1e-7),abs(rd)<vec3f(1e-7));
        let a=(lo-ro)/safe;
        let b=(hi-ro)/safe;
        let near=min(a,b);
        let far=max(a,b);
        entry=max(entry,max(near.x,max(near.y,near.z))-0.12);
        exit_t=min(exit_t,min(far.x,min(far.y,far.z))+0.12);
        if (entry>exit_t) { return OC_STAGE; }
    }

    // Analytic wet cornea: refract the scene ray and record the glossy reflection layer.
    var ro_m = ro;
    var rd_m = rd;
    var cornea_refl = vec3<f32>(0.0);
    var cornea_fres = 0.0;
    var cornea_on = false;
    var cornea_edge = 0.0;
    if (oc_vis(1) && (view_mode == 0 || view_mode == 2)) {
        let off = vec3<f32>(0.0, 0.0, 15.0 * ex);
        {
            let t0 = oc_cornea_hit(ro - off, rd);
            if (t0 > 0.02) {
                let hp = ro + rd * t0;
                let loc = hp - off;
                let rho = length(loc.xy);
                let cut_on = ((cut > 0.001) && (hp.x > -0.6 && hp.y > -0.6 && hp.z > oc_cut_z())) || oc_slicer_sd(hp) > 0.0;
                if (rho < 6.18 && loc.z > 9.60 && !cut_on) {
                    let nl = oc_cornea_normal(loc);
                    let n2 = select(nl, -nl, dot(nl, rd) > 0.0);
                    let vv = -rd;
                    let ndv = clamp(dot(n2, vv), 0.0, 1.0);
                    let edge_f = select(0.028, 0.24, (cut > 0.001) || (ex > 0.01));
                    // Fade the grazing-angle mirror near the limbus so it blends into the sclera
                    // instead of drawing a hard silver bezel around the cornea.
                    let limb_fade = 1.0 - 0.93 * smoothstep(4.45, 5.85, rho);
                    let fr = (edge_f + (1.0 - edge_f) * pow(1.0 - ndv, 5.0)) * limb_fade;
                    let refl_dir = reflect(rd, n2);
                    let lk = normalize(vec3<f32>(0.46, 0.64, 0.62));
                    let ls = normalize(vec3<f32>(-0.70, 0.32, 0.60));
                    let hl = pow(max(dot(refl_dir, lk), 0.0), 520.0) * 5.5 + pow(max(dot(refl_dir, ls), 0.0), 140.0) * 1.1;
                    let sky = oc_studio_env(refl_dir);
                    cornea_refl = sky * (0.55 + 0.20 * (1.0 - ndv)) + vec3<f32>(1.0, 0.96, 0.90) * hl;
                    if (oc_vis(2)) {
                        cornea_refl += vec3<f32>(0.50, 0.82, 0.92) * pow(1.0 - ndv, 7.0) * 0.42 + vec3<f32>(0.9, 0.97, 1.0) * hl * 0.30;
                    }
                    if (sel == 1 || sel == 2 || hov == 1 || hov == 2) {
                        let ac = select(vec3<f32>(0.95, 0.62, 0.25), vec3<f32>(0.18, 0.72, 0.68), sel == 1 || sel == 2);
                        let ring_e = exp(-pow((rho - 5.55) / 0.16, 2.0));
                        cornea_refl += ac * (0.25 + ring_e * 1.6);
                        cornea_fres = max(cornea_fres, 0.20 * ring_e);
                    }
                    var rdir = refract(rd, n2, 1.0 / 1.376);
                    if (dot(rdir, rdir) < 0.25) { rdir = reflect(rd, n2); }
                    rd_m = normalize(rdir);
                    ro_m = hp - rd_m * 0.03;
                    cornea_fres = fr;
                    cornea_on = true;
                    cornea_edge = smoothstep(4.4, 6.10, rho);
                }
            }
        }
    }

    var max_steps: i32 = 46;
    if (draft) { max_steps = 30; } else if (quality > 1.5) { max_steps = 80; } else if (quality > 0.5) { max_steps = 62; }
    if (ray_mode) { max_steps += 24; }
    let far_t = select(exit_t,dist+160.,cornea_on);
    let do_ao = (quality > 1.5 || ray_mode) && view_mode != 3;
    if (view_mode == 1) { max_steps = 0; }
    // Single oc_map call site: march -> tetrahedral normal -> AO -> soft shadow run as phases of
    // one loop. GPU compilers inline the (large) scene SDF once instead of four times, which
    // roughly halves pipeline compile time on D3D/FXC-class compilers.
    var phase = 0;
    var k = 0;
    var t = select(entry,0.02,cornea_on);
    var hit_id = -1;
    var hit_p = vec3<f32>(0.0);
    var nacc = vec3<f32>(0.0);
    var n = vec3<f32>(0.0, 1.0, 0.0);
    var occ = 0.0;
    var sca = 1.0;
    var sh = 1.0;
    var st = 0.16;
    var ph = 1.0e10;
    var cap_d = 1.0e5;
    if (view_mode == 3) { phase = 5; }
    for (var it: i32 = oc_zero(); it < 220; it = it + 1) {
        if (phase == 0 && it >= max_steps) { break; }
        var pos = ro_m + rd_m * t;
        if (phase == 5) { pos = slice_p; }
        if (phase == 1) {
            pos = hit_p + oc_tet(k) * 0.0242;
        } else if (phase == 2) {
            pos = hit_p + n * (0.55 + 0.85 * f32(k + 1));
        } else if (phase == 3) {
            pos = hit_p + n * 0.08 + OC_LK * st;
        }
        if (phase == 6) {
            pos = hit_p;
            oc_noclip = true;
        }
        let hh = oc_map(pos);
        oc_noclip = false;
        if (phase == 6) {
            cap_d = hh.d;
            break;
        }
        if (phase == 5) { return oc_slice_color(hh.id, slice_p, hh.d, pxs * s_half); }
        if (phase == 0) {
            if (hh.d < 0.0024 + 0.0007 * t && hh.id == 1) {
                // Transparent cornea shell (slicer only): step through it.
                t += 0.7;
                continue;
            }
            if (hh.d < 0.0024 + 0.0007 * t) {
                hit_id = hh.id;
                hit_p = pos;
                phase = 1;
                k = 0;
                continue;
            }
            t += max(hh.d * 0.86, 0.004);
            if (t > far_t) { break; }
        } else if (phase == 1) {
            nacc += oc_tet(k) * hh.d;
            k = k + 1;
            if (k == 4) {
                n = normalize(nacc);
                k = 0;
                if (hit_id >= 64) { phase = 6; } else if (do_ao) { phase = 2; } else if (ray_mode) { phase = 3; } else { break; }
            }
        } else if (phase == 2) {
            occ += (0.55 + 0.85 * f32(k + 1) - hh.d) * sca;
            sca *= 0.62;
            k = k + 1;
            if (k == 3) {
                k = 0;
                if (ray_mode) { phase = 3; } else { break; }
            }
        } else {
            let h = hh.d;
            if (h < 0.004) { sh = 0.0; break; }
            let y = h * h / (2.0 * ph);
            let dd = sqrt(max(h * h - y * y, 0.0));
            sh = min(sh, 9.0 * dd / max(0.001, st - y));
            ph = h;
            st += clamp(h, 0.08, 1.5);
            k = k + 1;
            if (k >= 8 || st > 24.0) { break; }
        }
    }

    if (view_mode != 1 && hit_id < 0 && !cornea_on) { return OC_STAGE; }
    // Pathway view: hits on the mirrored (left) side are shaded in the folded frame.
    oc_left = view_mode == 2 && hit_id >= 0 && hit_p.x < OC_MID;
    var sp = hit_p;
    var sn = n;
    var sv = -rd_m;
    if (oc_left) {
        sp = oc_mirror(hit_p);
        sn.x = -sn.x;
        sv.x = -sv.x;
    }
    let path_view = view_mode == 2 && oc_vis(27);
    let t_geo = select(1.0e9, length(hit_p - ro), hit_id >= 0);
    var ghost = vec2<f32>(0.0);
    if (path_view) { ghost = oc_ghost(ro, rd, t_geo); }

    // Retina albedo (incl. the vessel tree) has exactly one call site for both the fundus camera
    // and the 3D cutaway — it is large, and every call site is inlined by GPU compilers.
    // Slicer cap: the cut face shows textbook section colours with ink outlines between tissues.
    if (hit_id >= 64) {
        let cid = oc_classify(hit_id - 64, sp);
        tissue = cid;
        let vv = -rd_m;
        var fill = oc_slice_fill(cid);
        if (oc_style() == 0) { fill = oc_slice_real(cid, sp, sp.x, 0.0); }
        let mmpp = max(pxs * length(hit_p - ro) / max(fovs, 0.2), 1e-4);
        let ink = 1.0 - smoothstep(0.4, 1.4, abs(cap_d) / mmpp);
        let lam = max(dot(n, OC_LK), 0.0);
        var cc = fill * (0.62 + 0.38 * lam) + vec3<f32>(0.02);
        cc = mix(cc, vec3<f32>(0.18, 0.18, 0.22), ink * 0.85);
        let sel_c = i32(u(15u));
        if (cid == sel_c) { cc = mix(cc, vec3<f32>(0.18, 0.72, 0.68), 0.35); }
        if (cid == hov) { cc = mix(cc, vec3<f32>(1.0, 0.78, 0.32), 0.36); }
        if (oc_style() != 0) { return cc; }
        // Displayed as-is (already display-referred), with the same vignette as the 3D view.
        return pow(cc, vec3<f32>(1.0)) * (1.0 - 0.26 * smoothstep(0.55, 1.45, length(q * vec2<f32>(0.55, 0.62))));
    }
    var eff = -1;
    if (hit_id >= 0) { eff = oc_classify(hit_id, sp); }
    tissue = eff;
    // Through the clear dome the visible iris and lens stay selectable.
    if (cornea_on && (eff < 0 || cornea_edge > 0.55 || (u(22u) > 0.5 && sel == 1))) { tissue = 1; }
    var need_rc = false;
    var rq = vec2<f32>(0.0);
    if (view_mode == 1 && f_hit.w > 0.0) { need_rc = true; rq = f_hit.xy; }
    if (view_mode != 1 && (eff == 12 || eff == 13 || eff == 14)) { need_rc = true; rq = sp.xy; }
    var rc = vec3<f32>(0.0);
    if (need_rc) { rc = oc_retina_color(rq); }
    if (view_mode == 1) {
        if (f_hit.w <= 0.0 || tissue < 0) { return OC_STAGE; }
        var fcol = oc_fundus_finish(f_hit.xyz, -f_rd, rc);
        let vg = length(uv * 2.0 - 1.0);
        fcol *= 1.0 - 0.62 * smoothstep(0.62, 1.30, vg);
        let ftm = oc_aces(fcol * 1.32);
        return pow(ftm, vec3<f32>(1.0 / 2.2));
    }

    let engr = oc_style() == 1 && view_mode != 1;
    let tbook = oc_style() == 2 && view_mode != 1;
    var base = pow(OC_STAGE,vec3f(2.2));
    if (hit_id >= 0) {
        let vv = -rd_m;
        if (tbook) {
            var tc = oc_textbook3d(eff, n, vv);
            if (tissue == hov) { tc = mix(tc, vec3<f32>(1.0, 0.73, 0.21), 0.40); }
            if (view_mode == 2) {
                let fc = oc_field_code(eff, sp);
                if (abs(fc) > 0.5) {
                    tc = mix(tc, oc_field_col(fc) * (0.62 + 0.38 * max(dot(n, OC_LK), 0.0)) + vec3<f32>(0.05), 0.72);
                }
                tc = mix(tc, vec3<f32>(0.80, 0.72, 0.74), ghost.y * 0.10 + ghost.x * 0.35);
            }
            return tc;
        }
        let surf = oc_shade(eff, sp, sn, sv, ro_m, rd_m, rc);
        var col = surf.extra;
        if (surf.pbr > 0.001) { col += oc_pbr(surf.m, n, vv) * surf.pbr; }
        if (engr) {
            var alb = surf.m.albedo;
            if (eff == 12 || eff == 13 || eff == 14) { alb = rc; }
            return oc_engrave(eff, sp, n, vv, col, alb, length(hit_p - ro_m) + select(0.0, length(ro_m - ro), cornea_on), pxs, fovs);
        }
        col = oc_sel_accent(eff, n, vv, col);
        if (do_ao) {
            col *= mix(0.55, 1.0, clamp(1.0 - 0.36 * occ, 0.22, 1.0));
        }
        if (ray_mode) {
            col *= mix(0.42, 1.0, clamp(sh, 0.0, 1.0));
            col += oc_studio_env(reflect(-vv, n)) * pow(1.0 - clamp(dot(n, vv), 0.0, 1.0), 3.0) * 0.22;
        }
        base = col;
        if (cornea_on) {
            base *= 1.0 - 0.32 * cornea_edge;
        }
    }
    if (path_view && oc_style() == 0) {
        // Glass brain: faint grey-matter tint plus a cool fresnel rim on the hemisphere surfaces.
        base = mix(base, vec3<f32>(0.20, 0.17, 0.18), ghost.y * 0.18) + vec3<f32>(0.16, 0.17, 0.21) * ghost.x * 0.30;
    }

    if (cornea_on) {
        let fr = clamp(cornea_fres, 0.0, 1.0);
        base = mix(base, cornea_refl, fr) + cornea_refl * 0.035 * (1.0 - fr);
    }

    var tm = oc_aces(base * 0.88);
    tm = pow(clamp(tm, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    let r2 = length(q * vec2<f32>(0.55, 0.62));
    tm *= 1.0 - 0.26 * smoothstep(0.55, 1.45, r2);
    if (tissue >= 0 && tissue == hov) { tm = mix(tm, vec3<f32>(1.0, 0.83, 0.43), 0.30); }
    return tm;
}

// Rotated-grid supersampling pattern (pixel units).
fn oc_ss_offset(i: i32, n: i32) -> vec2<f32> {
    if (n == 2) { return select(vec2<f32>(-0.25, -0.25), vec2<f32>(0.25, 0.25), i == 0); }
    if (i == 0) { return vec2<f32>(0.125, 0.375); }
    if (i == 1) { return vec2<f32>(-0.375, 0.125); }
    if (i == 2) { return vec2<f32>(0.375, -0.125); }
    return vec2<f32>(-0.125, -0.375);
}

fn oc_pixel(uv: vec2f, px: vec2f) -> vec3f {
    oc_front_setup();
    let qraw = u(18u);
    // quality -1 = hull draft (camera motion on the intact globe), -2 = lite draft (sliders /
    // modified scene): full geometry with fewer steps, no AO / supersampling.
    let draft = qraw < -0.5;
    let quality = clamp(qraw, 0.0, 2.0);
    let ray_mode = u(17u) > 0.5 && !draft;
    var n_s = 1;
    if (!draft) {
        // Balanced = 1 sample (fast refine); Cinematic / ray-traced = 4-sample supersampling.
        // The 2D section is cheap (one SDF sample per pixel), so it is always supersampled.
        if (ray_mode || quality > 1.5 || i32(u(9u) + 0.5) == 3) { n_s = 4; }
    }
    var acc = vec3<f32>(0.0);
    var ids = vec4i(-1);
    for (var i = oc_zero(); i < n_s; i = i + 1) {
        let off = select(vec2<f32>(0.0), oc_ss_offset(i, n_s), n_s > 1);
        acc += oc_render(uv + off * px, quality, ray_mode, draft, px.y * 2.0);
        if (n_s == 4) { ids[i] = tissue; }
    }
    // Coverage vote for the packed tile ID. Ties go to the first sample.
    if (n_s == 4) {
        tissue = ids.x;
        if (ids.y == ids.z && ids.z == ids.w) { tissue = ids.y; }
        else if (all(ids.xxx != ids.yzw)) {
            if (ids.y == ids.z || ids.y == ids.w) { tissue = ids.y; }
            else if (ids.z == ids.w) { tissue = ids.z; }
        }
    }
    var tm = acc / f32(n_s);
    // Fully uncovered samples bypass grain. Keep mixed-coverage edges and
    // non-pickable section anatomy (fat and skin) independent of the vote.
    if (all(tm == OC_STAGE)) { return OC_STAGE; }
    let grain = (oc_hash12(floor(uv * vec2<f32>(u(0u) * 900.0, 640.0))) - 0.5) * 0.012;
    tm = clamp(tm + vec3<f32>(grain), vec3<f32>(0.0), vec3<f32>(1.0));
    return tm;
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    return rune_from_srgb(vec4f(oc_pixel(in.uv, fwidth(in.uv)), 1.0));
}
