// Front of the eye: cornea, lens, iris, ciliary body and zonule. Used by the eye model, its preview
// and the eye scenes of the guides. mm; m = (distance from the axis, z), z positive to the front.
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
const OC_FRONT_STEPS = 16.0;
const OC_FRONT_TABLE = array<OcFront, 17>(
    OcFront(vec4f(4.4000, 7.5500, 1.6800, 2.3200), vec4f(-0.0649, -0.1954, 5.5350, 7.7200), vec4f(4.1936, 8.1544, 4.0518, 6.7954), vec4f(4.9984, 7.9288, 5.1016, 7.6266), vec4f(4.9275, 7.2493, 5.8032, 7.7032)),
    OcFront(vec4f(4.3768, 7.5551, 1.7022, 2.3507), vec4f(-0.0889, -0.1888, 5.5038, 7.7262), vec4f(4.1689, 8.1598, 4.0390, 6.7951), vec4f(4.9614, 7.8952, 5.0815, 7.5850), vec4f(4.9479, 7.1749, 5.7758, 7.7087)),
    OcFront(vec4f(4.3544, 7.5602, 1.7234, 2.3799), vec4f(-0.1107, -0.1817, 5.4727, 7.7325), vec4f(4.1462, 8.1638, 4.0257, 6.7940), vec4f(4.9287, 7.8728, 5.0590, 7.5684), vec4f(4.9437, 7.1480, 5.7483, 7.7142)),
    OcFront(vec4f(4.3323, 7.5653, 1.7436, 2.4079), vec4f(-0.1300, -0.1740, 5.4415, 7.7387), vec4f(4.1231, 8.1692, 4.0135, 6.7941), vec4f(4.8988, 7.8619, 5.0362, 7.5563), vec4f(4.9383, 7.1257, 5.7209, 7.7197)),
    OcFront(vec4f(4.3105, 7.5703, 1.7630, 2.4346), vec4f(-0.1468, -0.1658, 5.4103, 7.7449), vec4f(4.1010, 8.1744, 4.0014, 6.7943), vec4f(4.8693, 7.8509, 5.0133, 7.5465), vec4f(4.9310, 7.1079, 5.6935, 7.7251)),
    OcFront(vec4f(4.2890, 7.5752, 1.7815, 2.4602), vec4f(-0.1611, -0.1575, 5.3791, 7.7512), vec4f(4.0800, 8.1794, 3.9894, 6.7948), vec4f(4.8403, 7.8395, 4.9905, 7.5379), vec4f(4.9226, 7.0928, 5.6660, 7.7306)),
    OcFront(vec4f(4.2681, 7.5800, 1.7992, 2.4846), vec4f(-0.1733, -0.1490, 5.3480, 7.7574), vec4f(4.0601, 8.1841, 3.9778, 6.7958), vec4f(4.8118, 7.8277, 4.9680, 7.5298), vec4f(4.9137, 7.0795, 5.6386, 7.7361)),
    OcFront(vec4f(4.2479, 7.5846, 1.8160, 2.5078), vec4f(-0.1836, -0.1406, 5.3168, 7.7636), vec4f(4.0408, 8.1892, 3.9658, 6.7961), vec4f(4.7838, 7.8173, 4.9458, 7.5220), vec4f(4.9035, 7.0686, 5.6112, 7.7416)),
    OcFront(vec4f(4.2283, 7.5890, 1.8320, 2.5299), vec4f(-0.1922, -0.1324, 5.2856, 7.7699), vec4f(4.0222, 8.1946, 3.9550, 6.7980), vec4f(4.7562, 7.8077, 4.9240, 7.5142), vec4f(4.8947, 7.0575, 5.5838, 7.7471)),
    OcFront(vec4f(4.2095, 7.5933, 1.8472, 2.5509), vec4f(-0.1994, -0.1245, 5.2545, 7.7761), vec4f(4.0050, 8.1993, 3.9433, 6.7982), vec4f(4.7291, 7.7970, 4.9026, 7.5064), vec4f(4.8838, 7.0489, 5.5563, 7.7526)),
    OcFront(vec4f(4.1914, 7.5975, 1.8617, 2.5709), vec4f(-0.2055, -0.1168, 5.2233, 7.7823), vec4f(3.9884, 8.2041, 3.9330, 6.8001), vec4f(4.7025, 7.7870, 4.8817, 7.4986), vec4f(4.8744, 7.0400, 5.5289, 7.7581)),
    OcFront(vec4f(4.1741, 7.6015, 1.8755, 2.5899), vec4f(-0.2106, -0.1094, 5.1921, 7.7886), vec4f(3.9726, 8.2090, 3.9225, 6.8014), vec4f(4.6762, 7.7775, 4.8612, 7.4908), vec4f(4.8644, 7.0324, 5.5015, 7.7635)),
    OcFront(vec4f(4.1576, 7.6053, 1.8886, 2.6081), vec4f(-0.2150, -0.1023, 5.1609, 7.7948), vec4f(3.9581, 8.2130, 3.9119, 6.8020), vec4f(4.6504, 7.7669, 4.8412, 7.4832), vec4f(4.8538, 7.0258, 5.4740, 7.7690)),
    OcFront(vec4f(4.1417, 7.6090, 1.9012, 2.6255), vec4f(-0.2186, -0.0955, 5.1298, 7.8010), vec4f(3.9437, 8.2180, 3.9019, 6.8030), vec4f(4.6250, 7.7584, 4.8216, 7.4756), vec4f(4.8436, 7.0195, 5.4466, 7.7745)),
    OcFront(vec4f(4.1265, 7.6125, 1.9133, 2.6422), vec4f(-0.2217, -0.0890, 5.0986, 7.8073), vec4f(3.9304, 8.2219, 3.8924, 6.8045), vec4f(4.6000, 7.7489, 4.8024, 7.4683), vec4f(4.8338, 7.0137, 5.4192, 7.7800)),
    OcFront(vec4f(4.1119, 7.6159, 1.9249, 2.6582), vec4f(-0.2243, -0.0827, 5.0674, 7.8135), vec4f(3.9178, 8.2258, 3.8834, 6.8065), vec4f(4.5754, 7.7399, 4.7836, 7.4612), vec4f(4.8243, 7.0083, 5.3917, 7.7855)),
    OcFront(vec4f(4.0980, 7.6192, 1.9360, 2.6736), vec4f(-0.2266, -0.0767, 5.0362, 7.8197), vec4f(3.9051, 8.2306, 3.8742, 6.8076), vec4f(4.5509, 7.7326, 4.7651, 7.4544), vec4f(4.8143, 7.0037, 5.3643, 7.7910)),
);
// @numbers-end
// The numbers at the present place of the accommodation slider. Every entry point sets them first.
var<private> oc_f: OcFront;

fn oc_front_setup() {
    let at = clamp(u(13u), 0.0, 1.0) * OC_FRONT_STEPS;
    let i = u32(min(at, OC_FRONT_STEPS - 1.0));
    let k = at - f32(i);
    var table = OC_FRONT_TABLE;
    let a = table[i];
    let b = table[i + 1u];
    oc_f = OcFront(
        mix(a.lens, b.lens, k), mix(a.curve, b.curve, k), mix(a.capsule, b.capsule, k),
        mix(a.hang, b.hang, k), mix(a.tail, b.tail, k));
}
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
