// OCULUM zoom ladder: shared ray marcher for the explore levels below the atlas meshes.
// Each chain file (heart.wgsl, lung.wgsl, ...) is appended to this one and defines
//   fn sdf(p: vec3f, scene: i32) -> vec2f          distance and material id
//   fn paint(id: i32, p: vec3f, n: vec3f, scene: i32) -> Mat
//   fn tint(scene: i32) -> vec3f                   backdrop colour of the scene
// Scenes are authored in a unit space that fits a radius of about 1.2 around the origin.
//
// Uniform slots (see body/zoom.rs `uniforms`):
// 0 aspect | 1 time (s) | 2 scene A | 3 scene B | 4 blend A→B (0 only A, 1 only B)
// 5 quality (<0 draft, 0 normal, 1 settled: 4 samples) | 6 highlighted material id (-1 none)
// 7 focal scale (1/tan(fov/2)) | 8..10 eye A | 11..13 look A | 14..16 eye B | 17..19 look B
// 20 motion (0 frozen, 1 live) | 21 viewport x offset of the centre column (-1..1, in NDC)
// 22..25 logical viewport size and text margins
// 26 signed zoom direction | 27..29 focus in outer scene | 30 progress
// 31 available stage height / window height | 32 vertical offset in NDC
// 33 registered parent and child occupy a common coordinate system
// 34..35 worked example field quadrant, in the patient's view (+right, +up)
// 36..37 scene pan, in fractions of the viewport
// 38 material IDs for annotation tracking (1 enables)
// The body's clock, the same in every scene (oculum-physiology):
// 39 heartbeat phase (0..1 from the closure of the inlet valves) | 40 breath (0 out, 1 in)
// 41 inlet valves | 42 outlet valves (0 closed, 1 open) | 43 blood line, in cells
// 44 shortening of heart muscle | left ventricle 45 radial, 46 long, 47 wall (mm) | right ventricle
// 48, 49, 50 | left atrium 51 radial, 52 long | right atrium 53, 54

struct Mat { albedo: vec3f, wet: f32, sss: f32, glow: f32, bump: f32, freq: f32 }

fn U(i: u32) -> f32 { return rune_param(i); }
fn T() -> f32 { return U(1u) * U(20u); }
// Fill of the lungs, 0 out to 1 in.
fn breathing() -> f32 { return U(40u); }
// Arterial pressure wave, 0..1. It arrives `delay` beats after it leaves the heart.
fn pulse(delay: f32) -> f32 {
    let t = fract(U(39u) - 0.05 - delay);
    return smoothstep(0.0, 0.14, t) * (1.0 - smoothstep(0.14, 0.80, t));
}
fn mat(albedo: vec3f, wet: f32, sss: f32) -> Mat { return Mat(albedo, wet, sss, 0.0, 0.25, 9.0); }
// Same with surface relief: `bump` strength (0..1) at spatial frequency `freq`.
fn matb(albedo: vec3f, wet: f32, sss: f32, bump: f32, freq: f32) -> Mat { return Mat(albedo, wet, sss, 0.0, bump, freq); }

// ------------------------------------------------------------------ helpers
fn hash1(p: f32) -> f32 { return fract(sin(p * 127.1) * 43758.5453); }
fn hash2(p: vec2f) -> f32 {
    var p3 = fract(vec3f(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}
fn hash3(p: vec3f) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}
fn noise3(p: vec3f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3f(1., 0., 0.)), w.x), mix(hash3(i + vec3f(0., 1., 0.)), hash3(i + vec3f(1., 1., 0.)), w.x), w.y);
    let b = mix(mix(hash3(i + vec3f(0., 0., 1.)), hash3(i + vec3f(1., 0., 1.)), w.x), mix(hash3(i + vec3f(0., 1., 1.)), hash3(i + vec3f(1., 1., 1.)), w.x), w.y);
    return mix(a, b, w.z);
}
fn fbm(p: vec3f) -> f32 {
    return 0.55 * noise3(p) + 0.28 * noise3(p * 2.03 + 7.1) + 0.17 * noise3(p * 4.11 + 3.7);
}
fn rot(a: f32) -> mat2x2f { let c = cos(a); let s = sin(a); return mat2x2f(c, s, -s, c); }
fn sat(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }

// ------------------------------------------------------------------ distance primitives
fn sd_sphere(p: vec3f, r: f32) -> f32 { return length(p) - r; }
fn sd_ell(p: vec3f, r: vec3f) -> f32 {
    let k0 = length(p / r);
    let k1 = length(p / (r * r));
    return k0 * (k0 - 1.0) / max(k1, 1e-5);
}
fn sd_cap(p: vec3f, a: vec3f, b: vec3f, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h) - r;
}
// Capsule whose radius tapers from ra at a to rb at b.
fn sd_cone_cap(p: vec3f, a: vec3f, b: vec3f, ra: f32, rb: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h) - mix(ra, rb, h);
}
fn sd_box(p: vec3f, b: vec3f, r: f32) -> f32 {
    let q = abs(p) - b + r;
    return length(max(q, vec3f(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0) - r;
}
fn sd_torus(p: vec3f, R: f32, r: f32) -> f32 { return length(vec2f(length(p.xz) - R, p.y)) - r; }
// Cylinder along x, half length h, radius r.
fn sd_cyl_x(p: vec3f, h: f32, r: f32) -> f32 {
    let d = abs(vec2f(length(p.yz), p.x)) - vec2f(r, h);
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2f(0.0)));
}
fn sd_cyl_y(p: vec3f, h: f32, r: f32) -> f32 {
    let d = abs(vec2f(length(p.xz), p.y)) - vec2f(r, h);
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2f(0.0)));
}
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}
fn smax(a: f32, b: f32, k: f32) -> f32 { return -smin(-a, -b, k); }
// Union of (distance, id) pairs.
fn U2(a: vec2f, b: vec2f) -> vec2f { return select(a, b, b.x < a.x); }
// Red blood cell (biconcave disc) of radius r, axis y.
fn sd_rbc(p: vec3f, r: f32) -> f32 {
    let q = vec2f(length(p.xz), p.y);
    let rr = q.x / r;
    let thick = r * (0.20 + 0.30 * rr * rr) * sqrt(max(1.0 - rr * rr, 0.0)) + r * 0.04;
    let d = max(abs(q.y) - thick, q.x - r);
    return d * 0.8;
}

// ------------------------------------------------------------------ marching
// Compile time on some drivers grows with every inlined copy of the scene, so `sdf` has exactly
// one call site (the phase loop in `render`), `render` one (the camera loop in `shade`) and
// `shade` one (the sample loop in `fs_main`). Loop bounds start at a runtime zero so they are
// not unrolled.
fn cz() -> i32 { return i32(min(U(0u), 0.0)); }

// Size of one pixel per unit of ray distance (set per fragment), for filtering relief.
var<private> pixel_angle: f32 = 0.002;
// World direction for packs that supply an out-of-focus surround in tint().
var<private> background_ray: vec3f;
var<private> ray_hit: bool;
var<private> surface_id: i32;
var<private> surface_position: vec3f;

// Dark surround with a soft glow of the scene's colour, blotched as if out of focus.
fn backdrop(rd: vec3f, uv: vec2f, scene: i32) -> vec3f {
    background_ray = rd;
    let base = tint(scene);
    let r2 = dot(uv, uv);
    let blot = noise3(vec3f(uv * 1.7, 0.7)) * 0.6 + noise3(vec3f(uv * 3.9 + 2.0, 1.9)) * 0.4;
    let glow = exp(-0.6 * r2) * (0.5 + 0.9 * blot);
    let sky = 0.85 + 0.15 * sat(0.5 + 0.5 * rd.y);
    return (base * (0.1 + glow) + vec3f(0.01, 0.008, 0.008)) * sky;
}

fn tetra(k: i32) -> vec3f {
    switch k {
        case 0: { return vec3f(1.0, -1.0, -1.0); }
        case 1: { return vec3f(-1.0, -1.0, 1.0); }
        case 2: { return vec3f(-1.0, 1.0, -1.0); }
        default: { return vec3f(1.0, 1.0, 1.0); }
    }
}

const KEY = vec3f(-0.4319, 0.7198, 0.5438);

// Moist dielectrics. The broad diffuse lobe approximates light returning from
// below the surface; the sharper specular lobe follows only the local normal.
fn glint(n:vec3f,v:vec3f,l:vec3f,rough:f32)->f32 {
    let h=normalize(l+v+vec3f(0.0,0.0,0.00001));
    let nl=sat(dot(n,l));
    let nv=max(dot(n,v),0.0001);
    let nh=sat(dot(n,h));
    let a=rough*rough;
    let a2=a*a;
    let d=nh*nh*(a2-1.0)+1.0;
    let vis=0.5/(nl*sqrt(nv*nv*(1.0-a2)+a2)+nv*sqrt(nl*nl*(1.0-a2)+a2)+0.00001);
    let f=0.04+0.96*pow(1.0-sat(dot(h,v)),5.0);
    return nl*vis*f*a2/(3.141593*d*d);
}

// Shade one ray of `scene` seen from `eye` towards `look`; returns linear colour.
fn render(uv: vec2f, scene: i32, eye: vec3f, look: vec3f) -> vec3f {
    ray_hit=false;
    surface_id=0;
    surface_position=vec3f(0.0);
    let fw = normalize(look - eye);
    let rt = normalize(cross(fw, vec3f(0.0, 1.0, 0.0)));
    let up = cross(rt, fw);
    let rd = normalize(fw * U(7u) + rt * uv.x + up * uv.y);
    let bg = backdrop(rd, uv, scene);
    let draft = U(5u) < 0.0;
    let economical = U(5u) < -1.5;
    let steps = select(180,select(76,54,economical),draft);
    // At high DPI a fixed world-space threshold visibly inflates fibres
    // and bridges adjacent silhouettes. Limit it to a fraction of a pixel.
    let tolerance = select(clamp(0.18 * pixel_angle, 0.000035, 0.00055), clamp(0.28*pixel_angle,0.00065,0.0016), draft);
    // Start at the bounding sphere instead of the eye. Its radius is 2.6, and more where a very
    // wide or tall picture shows more of the scene.
    let aspect = clamp(U(0u), 0.4, 2.5);
    let bound = 2.6 * max(1.0, 0.74 * max(aspect, 1.0 / aspect));
    let b = dot(eye, rd);
    let disc = b * b - dot(eye, eye) + bound * bound;
    if (disc < 0.0) { return bg; }
    var t = max(-b - sqrt(disc), 0.0);
    let far = -b + sqrt(disc);
    // Phases: 0 march, 1 normal, 2 occlusion, 3 shadow.
    var phase = 0;
    var k = 0;
    var marched = 0;
    var pos = vec3f(0.0);
    var id = -1;
    var nacc = vec3f(0.0);
    var n = vec3f(0.0, 1.0, 0.0);
    var occ = 0.0;
    var w = 1.0;
    var sh = 1.0;
    var st = 0.02;
    var e = 0.001;
    for (var i = cz(); i < 210; i++) {
        var q = eye + rd * t;
        if (phase == 1) { q = pos + tetra(k) * e; }
        else if (phase == 2) { q = pos + n * (0.035 * f32((k + 1) * (k + 1))); }
        else if (phase == 3) { q = pos + n * 0.004 + KEY * st; }
        let h = sdf(q, scene);
        if (phase == 0) {
            if (abs(h.x) < tolerance * max(t, 0.3)) {
                pos = q;
                id = i32(h.y + 0.5);
                e = clamp(pixel_angle * 0.38, 0.00009, 0.0008) * max(t, 0.3);
                phase = 1;
                k = 0;
                continue;
            }
            // A dive or a deliberate lumen camera may start inside a solid.
            // Trace forward to the surface on either side of the zero crossing.
            t += abs(h.x) * 0.9;
            marched++;
            if (t > far || marched >= steps) { break; }
        } else if (phase == 1) {
            nacc += tetra(k) * h.x;
            k++;
            if (k == 4) {
                n = normalize(nacc + vec3f(0.0,0.0,1e-8));
                if(dot(n,rd)>0.0){n = -n;}
                if(economical){ break; }
                phase = 2; k = 0;
            }
        } else if (phase == 2) {
            occ += w * (0.035 * f32((k + 1) * (k + 1)) - h.x);
            w *= 0.6;
            k++;
            if (k == 4) {
                if (draft || dot(n, KEY) <= 0.0) { break; }
                phase = 3;
                k = 0;
            }
        } else {
            sh = min(sh, 9.0 * h.x / st);
            st += clamp(h.x, 0.02, 0.25);
            k++;
            if (sh < 0.02 || st > 2.5 || k >= 18) { break; }
        }
    }
    if (id < 0) { return bg; }
    ray_hit=true;
    surface_id=id;
    surface_position=pos;
    let m = paint(id, pos, n, scene);
    // Relief: tilt the normal along the gradient of a noise field (cheap next to the scene).
    // Fade relief finer than about two pixels: it would only sparkle.
    let footprint = length(pos - eye) * pixel_angle;
    let detail = 1.0 - smoothstep(0.08, 0.35, footprint * m.freq);
    if (!draft && m.bump > 0.0 && detail > 0.0) {
        let f = m.freq;
        let g0 = fbm(pos * f);
        let gx = fbm((pos + vec3f(0.004, 0.0, 0.0)) * f) - g0;
        let gy = fbm((pos + vec3f(0.0, 0.004, 0.0)) * f) - g0;
        let gz = fbm((pos + vec3f(0.0, 0.0, 0.004)) * f) - g0;
        let grad = vec3f(gx, gy, gz) / 0.004;
        n = normalize(n - m.bump * detail * 0.08 * (grad - n * dot(grad, n)));
    }
    let v = -rd;
    let fill = normalize(vec3f(0.6, -0.25, 0.4));
    let ndl = dot(n, KEY);
    let wrap = sat((ndl + m.sss) / (1.0 + m.sss));
    sh = sat(sh);
    let ao = select(sat(1.0 - 2.2 * occ), 0.85, draft);
    let relief=select(0.5,noise3(pos*max(m.freq*1.7,1.0)),detail>0.0);
    let rough=clamp(0.56-0.29*m.wet+0.09*(relief-0.5),0.23,0.65);
    let rim=normalize(vec3f(0.7,0.34,-0.65));
    let spec=(1.34*glint(n,v,KEY,rough)*sh+0.6*glint(n,v,rim,rough))
        *(0.38+0.62*ao)*(0.25+0.75*m.wet);
    let fres = pow(1.0 - sat(dot(n, v)), 3.0);
    let base=pow(max(m.albedo,vec3f(0.0)),vec3f(1.48))*(1.0+detail*0.22*(relief-0.5));
    var col = base * (vec3f(1.0, 0.92, 0.84) * 1.15 * wrap * mix(0.21, 1.0, sh)
        + vec3f(0.32, 0.38, 0.5) * 0.32 * sat(0.5 + 0.5 * dot(n, fill))
        + vec3f(0.48,0.23,0.14)*sat(dot(n,rim))
        + bg * 0.48) * ao;
    // Light scattered through tissue: warm, strongest away from the light.
    col += base * m.sss * vec3f(1.0, 0.35, 0.25) * 0.24 * (1.0 - sat(ndl)) * ao;
    col += vec3f(1.0, 0.95, 0.9) * (spec/(1.0+spec*0.85));
    col += mix(bg * 1.6, vec3f(1.0, 0.8, 0.6) * 0.18, 0.4) * fres * ao * (0.4 + m.wet);
    if (U(6u) >= 0.0 && id == i32(U(6u) + 0.5)) {
        col += vec3f(1.0, 0.72, 0.38) * (0.12 + 0.55 * fres);
    }
    col += m.albedo * m.glow;
    // Depth haze toward the backdrop. It starts behind the point looked at, so the subject
    // keeps its own colour at any camera distance.
    let haze = 1.0 - exp(-max(length(pos - eye) - length(look - eye), 0.0) * 0.32);
    return mix(col, bg, sat(haze));
}

fn shade(frag: vec2f) -> vec3f {
    var blend = sat(U(4u));
    let aspect = max(U(0u), 0.2);
    var uv = vec2f((frag.x * 2.0 - 1.0) * aspect, 1.0 - frag.y * 2.0);
    uv.x -= (U(21u)+2.*U(36u)) * aspect;
    uv.y += 2.*U(37u)-U(32u);
    uv /= select(min(aspect,1.),U(31u),U(31u)>0.);
    // Keep parent tissue behind the incoming geometry until late in the
    // approach. A registered child shares its parent's ray exactly.
    let direction=U(26u);
    var origin=vec2f(0.);
    let travel=select(U(30u),1.-U(30u),direction<0.);
    if (abs(direction)>0.5 && U(33u)<0.5) {
        let index=select(8u,14u,direction<0.);
        let eye=vec3f(U(index),U(index+1u),U(index+2u));
        let fw=normalize(vec3f(U(index+3u),U(index+4u),U(index+5u))-eye);
        let rt=normalize(cross(fw,vec3f(0.,1.,0.)));
        let point=vec3f(U(27u),U(28u),U(29u))-eye;
        let projected=vec2f(dot(point,rt),dot(point,cross(rt,fw)))*U(7u)/max(0.01,dot(point,fw));
        origin=clamp(projected,vec2f(-0.88),vec2f(0.88))*(1.-smoothstep(0.35,0.67,travel));
    }
    var col = vec3f(0.0);
    var other = vec3f(0.0);
    let first = select(0, 1, blend > 0.999);
    let last = select(1, 0, blend < 0.001);
    for (var c = cz() + first; c <= last; c++) {
        let o = 8u + u32(c) * 6u;
        let scene = i32(U(2u + u32(c)) + 0.5);
        let inside=(direction>0.5 && c==1) || (direction< -0.5 && c==0);
        let view_uv=select(uv,uv-origin,inside);
        let rgb = render(view_uv, scene, vec3f(U(o), U(o + 1u), U(o + 2u)), vec3f(U(o + 3u), U(o + 4u), U(o + 5u)));
        if(inside && first!=last) {
            let weight=select(smoothstep(0.49,0.73,travel),smoothstep(0.38,0.6,travel),ray_hit);
            blend=select(weight,1.-weight,direction<0.);
        }
        if (c == 0) { col = rgb; } else { other = rgb; }
    }
    if (first == 1) { col = other; }
    else if (last == 1) { col = mix(col, other, blend); }
    return col;
}

fn sat3(v: vec3f) -> vec3f { return clamp(v, vec3f(0.0), vec3f(1.0)); }
fn tonemap(c: vec3f) -> vec3f {
    let x = max(c, vec3f(0.0));
    let t = x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14);
    return pow(sat3(t), vec3f(1.0 / 2.2));
}

fn sample_offset(k: i32) -> vec2f {
    switch k {
        case 0: { return vec2f(0.125, 0.375); }
        case 1: { return vec2f(-0.375, 0.125); }
        case 2: { return vec2f(0.375, -0.125); }
        default: { return vec2f(-0.125, -0.375); }
    }
}

fn scene_colour(uv:vec2f, fw:vec2f, pos:vec2f) -> vec4f {
    let height = select(clamp(U(0u),0.2,1.0),U(31u),U(31u)>0.);
    pixel_angle = 2.0 * max(fw.y, 1e-5) / (max(U(7u), 0.1)*height);
    // Settled frames take four rotated-grid samples per pixel; moving frames one.
    let n = select(select(1,2,U(5u)>0.25), 4, U(5u) > 0.5);
    var c = vec3f(0.0);
    for (var k = cz(); k < n; k++) {
        let off = select(vec2f(0.0), sample_offset(select(k,2*k,n==2)), n > 1);
        c += shade(uv + fw * off);
    }
    c /= f32(n);
    // Fine grain keeps the dark gradients from banding.
    let g = (hash2(pos) - 0.5) / 255.0;
    let area=vec4f(U(22u),U(23u),U(24u),U(25u));
    return vec4f(atlas_contrast(tonemap(c) + g,uv,area), 1.0);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4f {
    return rune_from_srgb(scene_colour(in.uv,fwidth(in.uv),in.pos.xy));
}
