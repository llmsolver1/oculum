// Lights one surface. A `surface/*.wgsl` file supplies `detail`.
@group(1) @binding(0) var flow_map: texture_3d<f32>;
@group(1) @binding(1) var cell_map: texture_3d<f32>;
@group(1) @binding(2) var blob_map: texture_3d<f32>;
@group(1) @binding(3) var wrap: sampler;
@group(1) @binding(4) var studio: texture_cube<f32>;
@group(1) @binding(5) var glow: texture_cube<f32>;
@group(1) @binding(6) var smooth_clamp: sampler;
@group(1) @binding(7) var shadow_map: texture_depth_2d;
@group(1) @binding(8) var shadow_test: sampler_comparison;
@group(1) @binding(9) var contact: texture_2d<f32>;
@group(1) @binding(10) var contact_depth: texture_depth_2d;

struct Varying {
  @builtin(position) @invariant at: vec4f,
  @location(0) rest: vec4f,      // w: open
  @location(1) world: vec4f,     // w: thick
  @location(2) normal: vec4f,    // w: curve
  @location(3) tangent: vec4f,   // w: wear
  @location(4) rest_normal: vec3f,
  @location(5) rest_tangent: vec3f,
  @location(6) @interpolate(flat, either) part: u32,
  @location(7) hold: vec4f,      // weight of each of the part's main joints
};
@vertex fn vs(v: VertexIn) -> Varying {
  let part = parts[v.part];
  let pose = pose_of(v.joints, v.weights);
  let n = octahedral(v.normal);
  let t = octahedral(v.tangent);
  let rest = opened(part.lo + part.size * v.place.xyz, n, part.cut);
  let world = move_point(pose, rest);
  var out: Varying;
  out.at = frame.view_proj * vec4f(world, 1.);
  out.rest = vec4f(rest, v.place.w);
  out.world = vec4f(world, v.baked.x);
  out.normal = vec4f(move_normal(pose, n), v.baked.y);
  out.tangent = vec4f(normalize(move_direction(pose, t)), v.baked.z);
  out.rest_normal = n;
  out.rest_tangent = t;
  out.part = v.part;
  let top = unpack4xU8(part.top);
  for (var k = 0; k < 4; k++) {
    // Repeated entries stay empty.
    if (k > 0 && top[k] == top[0]) { continue; }
    out.hold[k] = dot(v.weights, select(vec4f(0.), vec4f(1.), v.joints == vec4u(top[k])));
  }
  return out;
}

// What a detail function knows about the point. All vectors are in rest space.
struct Rest {
  p: vec3f,
  // The same place in the frame of the joint that holds it most. Where a flap is pulled open,
  // tissue between two joints stretches and so does any pattern in `p`; a pattern in `q` keeps
  // its shape. The two are equal wherever one joint holds everything.
  q: vec3f,
  qt: vec3f,           // `t` and `b` in that frame
  qb: vec3f,
  qx: f32,             // size of a pixel there in mm
  home: vec3f,         // middle of the part
  n: vec3f,
  t: vec3f,            // along the fibres
  b: vec3f,            // across the fibres
  view: vec3f,         // towards the eye
  px: f32,             // size of a pixel on the surface in mm
  fx: f32,             // the same across the fibres only, for patterns made by `fibres`
  axis: vec3f,         // the way most fibres of the part run, or 0
  open: f32,
  thick: f32,          // mm
  curve: f32,
  wear: f32,
  flow: f32,           // mm the pattern has travelled along `t`
  pace: f32,           // and travels in a second
};
// What it decides.
struct Look {
  albedo: vec3f,
  rough: f32,
  metal: f32,
  wet: f32,
  slope: vec3f,        // rise of the relief in mm per mm
  film: f32,           // how much of the relief shows through the fluid
  scatter: vec3f,      // mm
  cavity: f32,         // light reaching into the relief, 1 open
  aniso: f32,          // highlight stretched across the fibres
  glow: f32,           // unlit brightness
  emit: vec3f,         // light added to a lit surface
  veil: f32,           // opacity of a clear body; 0 for all others
  calm: f32,           // 1: reflects only the small bright lamps, not the large soft ones
  sheen: vec3f,
};

const PI = 3.14159265;
fn square(v: f32) -> f32 { return v * v; }
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(.2126, .7152, .0722)); }
// One whole mip level, chosen per pixel by chance: half the reads of blending two, and the grain
// between levels is lost in the pattern.
var<private> chance: f32;
fn level(px: f32) -> f32 { return max(floor(log2(max(px * 8., 1e-4)) + chance), 0.); }
// The volumes repeat every 8 features. Turned by this odd angle, no flat cut through them ever
// shows the period or the grid.
const SPIN = mat3x3f(.651855, .578202, -.490680, -.370768, .807431, .458897, .661526, -.117206, .740707);
// Smooth noise in x (-1 to 1) and its slope. `p` in features, `px` in features per pixel.
fn flow(p: vec3f, px: f32) -> vec4f {
  let s = textureSampleLevel(flow_map, wrap, SPIN * p / 8., level(px)) * 2. - 1.;
  return vec4f(s.x, (s.yzw * 3.) * SPIN);
}
// Distance to the nearest cell wall and its slope.
fn cells(p: vec3f, px: f32) -> vec4f {
  let s = textureSampleLevel(cell_map, wrap, SPIN * p / 8., level(px));
  return vec4f(s.x, ((s.yzw * 2. - 1.) * 3.) * SPIN);
}
// Distance to the cell centre, two random numbers, distance to round voids.
fn blobs(p: vec3f, px: f32) -> vec4f {
  let s = textureSampleLevel(blob_map, wrap, SPIN * p / 8., level(px));
  return vec4f(s.xyz, s.w * 2. - 1.);
}
// Steps of the rest position to the next pixel, right and down.
var<private> step_x: vec3f;
var<private> step_y: vec3f;
// Size of a pixel in mm as fibres along `t` see it. On a wall seen at a flat angle a pixel is short
// one way and very long the other. Along the fibres that is harmless, across them it skips whole
// fibres, and the average of the two would let them turn into stripes.
fn across(t: vec3f, long: f32) -> f32 {
  let k = 1. - 1. / long;
  let a = step_x - t * dot(step_x, t) * k;
  let b = step_y - t * dot(step_y, t) * k;
  return max(sqrt(dot(a, a) + dot(b, b)), 1e-4);
}
// Noise drawn out along `t` into fibres up to `long` features long. Plain stretched coordinates
// shear wherever `t` turns, because they depend on the distance to the origin. Here each point
// slides back along its own fibre by a sawtooth, so the position across the fibre stays exact; two
// teeth cross-fade to hide the jumps.
// The slide must grow by exactly 1 mm per mm of fibre, or streaks break into bricks. So it is
// measured along one axis for the whole part, where the rate is known: the cosine to that axis.
// Fibres that turn too far from it, and rings, use their own direction and get shorter streaks.
// A tooth is about 20 mm, because on a curved fibre the pattern drifts sideways with the distance;
// 50 mm for the long bundles of a muscle, where streaks that cross a little look natural.
fn fibres(r: Rest, t: vec3f, feature: f32, long: f32, seed: f32) -> vec4f {
  let q = r.p / feature + seed;
  let px = across(t, long) / feature;
  let tooth = min(long * 1.6, max(14., select(22., 48., long > 70.) / feature));
  let turned = dot(t, r.axis);
  let aligned = abs(turned) > .45;
  let rate = select(1., turned, aligned);
  let from_home = r.p - r.home;
  // Neighbouring fibres change teeth at different places. This varies only across the axis.
  let beside = from_home - r.axis * dot(from_home, r.axis);
  let stagger = select(0., dot(sin(beside.zxy * vec3f(.031, .027, .037) + vec3f(0., 1.7, 4.1)), vec3f(.5)), aligned);
  let along = dot(from_home, select(t, r.axis, aligned)) / (feature * tooth) + stagger + seed;
  let keep = (1. - 1. / long) * tooth / rate;
  let f1 = fract(along);
  let f2 = fract(along + .5);
  let w1 = 1. - abs(f1 * 2. - 1.);
  let w2 = 1. - w1;
  let s = (flow(q - t * ((f1 - .5) * keep), px) * w1 + flow(q - t * ((f2 - .5) * keep) + 3.7, px) * w2)
    / sqrt(w1 * w1 + w2 * w2);
  return vec4f(s.x, s.yzw - t * (dot(s.yzw, t) * (1. - 1. / long)));
}
// How much of a pattern of this size is still visible.
fn seen(feature: f32, px: f32) -> f32 { return 1. - smoothstep(.22, .75, px / feature); }
// The noise is zero at every point of its grid, so a line there would show the grid. Mixing in
// a second noise first moves the line off it: see `mixed`.
fn mixed(a: vec4f, b: vec4f, k: f32) -> vec4f { return a + b * k + vec4f(.07, 0., 0., 0.); }
// A thin line where `v` crosses zero, `width` in features, never thinner than a pixel.
fn line(v: vec4f, width: f32, px: f32) -> f32 {
  let d = abs(v.x) / max(length(v.yzw), .45);
  let w = max(width, px * .8) + 1e-4;
  return (1. - smoothstep(w * .4, w, d)) * min(width / w * 1.3, 1.) * smoothstep(.35, .95, length(v.yzw));
}
// The floor of the valleys in `fibres`: long gaps that taper at both ends.
fn gaps(v: vec4f, from_: f32, to: f32) -> f32 { return smoothstep(from_, to, -v.x); }
fn from_material(m: Material) -> Look {
  return Look(m.albedo, m.roughness, m.metal, m.wet, vec3f(0.), .45, m.scatter, 1., 0., 0., vec3f(0.), 0., 0., vec3f(0.));
}
// Blood on a surface.
fn stain(look: ptr<function, Look>, amount: f32) {
  let a = saturate(amount);
  (*look).albedo = mix((*look).albedo, vec3f(.24, .012, .010), a * .85);
  (*look).wet = mix((*look).wet, 1., a);
  (*look).slope *= 1. - .5 * a;
}

// ---- light

fn studio_dir(d: vec3f) -> vec3f {
  return vec3f(dot(d, frame.env_x.xyz), dot(d, frame.env_y.xyz), dot(d, frame.env_z.xyz));
}
fn reflection(d: vec3f, rough: f32) -> vec3f {
  return textureSampleLevel(studio, smooth_clamp, studio_dir(d), rough * STUDIO_LEVELS).rgb * frame.env_z.w;
}
// The large soft boxes lie as flat pale plates on a broad liquid surface. What is left of the
// studio then are its narrow, bright lamps.
fn calmed(c: vec3f, calm: f32) -> vec3f { return c * mix(1., smoothstep(1.6, 6.5, luma(c)), calm); }
fn ambient(d: vec3f) -> vec3f {
  return textureSampleLevel(glow, smooth_clamp, studio_dir(d), 0.).rgb * frame.env_z.w;
}
fn spiral(i: i32, count: i32, turn: f32) -> vec2f {
  let a = f32(i) * 2.39996323 + turn;
  return vec2f(cos(a), sin(a)) * sqrt((f32(i) + .5) / f32(count));
}
// `open`: share of the lamp that reaches the point. `depth`: mm of material in between.
// `gap`: mean distance in mm to what blocks it, 0 when nothing does.
struct Shade { open: f32, depth: f32, gap: f32 };
// A picture that is replaced within moments reads the shadow map less often.
fn taps(all: i32) -> i32 { return max(i32(f32(all) * frame.ao.w), 1); }
fn shade(world: vec3f, n: vec3f, ndl: f32, noise: f32) -> Shade {
  let texel = frame.shadow.w;
  let base = frame.shadow_proj * vec4f(world, 1.);
  let lifted = frame.shadow_proj * vec4f(world + n * texel * (1.2 + 1.8 * (1. - saturate(ndl))), 1.);
  let uv = vec2f(lifted.x, -lifted.y) * .5 + .5;
  if (any(uv <= vec2f(0.)) || any(uv >= vec2f(1.))) { return Shade(1., 0., 0.); }
  let to_uv = .5 / frame.shadow.x;
  let turn = noise * 6.2831853;
  // Depth of the surface's own plane at an offset, so a wide filter does not shade a slope with
  // itself. A curved body falls away behind its plane, which only helps.
  let m = frame.shadow_proj;
  let across = vec2f(dot(n, vec3f(m[0].x, m[1].x, m[2].x)), -dot(n, vec3f(m[0].y, m[1].y, m[2].y))) * frame.shadow.x;
  let plane = across / max(ndl, .25) / frame.shadow.y;
  // Wider in wide views, where a narrow edge would be a hard line.
  let search = clamp(frame.ao.x * .55, texel * SHADOW_SOFT * 1.5, 12.);
  let blockers = taps(BLOCKER_TAPS);
  var nearer = 0.;
  var count = 0.;
  var through = 0.;
  for (var i = 0; i < blockers; i++) {
    let o = spiral(i, blockers, turn) * search;
    let q = vec2i((uv + o * to_uv) * frame.shadow.z);
    let d = textureLoad(shadow_map, clamp(q, vec2i(0), vec2i(i32(frame.shadow.z) - 1)), 0);
    through += max(base.z - d, 0.);
    let gap = (lifted.z + dot(o, plane) - d) * frame.shadow.y;
    if (gap > texel * 1.5) { nearer += gap; count += 1.; }
  }
  let depth = through / f32(blockers) * frame.shadow.y;
  let gap = nearer / max(count, 1.);
  if (ndl <= 0.) { return Shade(0., depth, gap); }
  if (count == 0.) { return Shade(1., depth, 0.); }
  let radius = clamp(gap * LAMP_SIZE, texel * SHADOW_SOFT, search);
  let reads = taps(SHADOW_TAPS);
  var sum = 0.;
  for (var i = 0; i < reads; i++) {
    let o = spiral(i, reads, turn + 1.1) * radius;
    let level_ = lifted.z + dot(o, plane) - texel * .8 / frame.shadow.y;
    sum += textureSampleCompareLevel(shadow_map, shadow_test, uv + o * to_uv, level_);
  }
  return Shade(sum / f32(reads), depth, gap);
}
// Light on tissue, per colour. Where a surface turns away from the lamp its own body blocks the
// light, and the angle already accounts for that. The shadow map would darken it a second time,
// along a hard line that crawls with the mesh. So there the map only counts for blockers further
// away than the body itself can be.
fn tissue_light(ndl: f32, flat_ndl: f32, sun: Shade, ao: f32, radius: vec3f) -> vec3f {
  let own = 5. + 120. * max(-flat_ndl, 0.);
  let past_edge = ao * ao * (1. - smoothstep(own, own * 3.2, sun.gap));
  let open = mix(past_edge, sun.open, smoothstep(0., .32, flat_ndl));
  // Light diffuses past the edge, red furthest.
  let w = min(.06 + radius * .09, vec3f(.32)) * saturate(radius * 4.);
  let wide = pow(saturate((ndl + w) / (1. + w)), 1. + w);
  return wide * mix(vec3f(open), sqrt(vec3f(open)), w);
}
// Occlusion between parts, from the half-size picture, without bleeding over edges.
fn contacts(at: vec2f, depth: f32) -> f32 {
  let p = at * .5 - .5;
  let base = floor(p);
  let f = p - base;
  let last = vec2i(textureDimensions(contact)) - 1;
  var sum = 0.;
  var weight = 0.;
  for (var i = 0; i < 4; i++) {
    let o = vec2f(f32(i & 1), f32(i >> 1));
    let q = clamp(vec2i(base + o), vec2i(0), last);
    let z = frame.back.w / max(textureLoad(contact_depth, q, 0), 1e-7);
    let k = mix(1. - f, f, o);
    let w = (k.x * k.y + .02) / (1. + square((z - depth) * 60. / depth) * 40.);
    sum += textureLoad(contact, q, 0).x * w;
    weight += w;
  }
  return sum / max(weight, 1e-4);
}
fn visibility(ndv: f32, ndl: f32, a: f32) -> f32 {
  return .5 / max(mix(2. * ndl * ndv, ndl + ndv, a), 1e-4);
}
// Highlight of a round lamp: the mirror direction moves to the nearest point of the disc.
fn lamp(n: vec3f, v: vec3f, l: vec3f, rough: f32, f0: vec3f) -> vec3f {
  let size = frame.key.w;
  let r = reflect(-v, n);
  let off = r - dot(l, r) * l;
  let reach = length(off) / max(dot(l, r), 1e-3);
  let d = normalize(l + normalize(off + vec3f(1e-6)) * min(size, select(reach, size, dot(l, r) <= 0.)));
  let h = normalize(v + d);
  let ndl = saturate(dot(n, d));
  let ndv = clamp(dot(n, v), 1e-3, 1.);
  let a = max(rough * rough, .002);
  let wide = saturate(a + size * .5);
  let ndh = saturate(dot(n, h));
  let k = (ndh * a * a - ndh) * ndh + 1.;
  let ggx = a * a / (PI * k * k) * square(a / wide);
  let f = f0 + (1. - f0) * pow(1. - saturate(dot(v, h)), 5.);
  return f * (ggx * visibility(ndv, ndl, a) * ndl * PI);
}
// The same for brushed metal, stretched across the grain.
fn lamp_brushed(n: vec3f, v: vec3f, l: vec3f, t: vec3f, b: vec3f, rough: f32, aniso: f32, f0: vec3f) -> vec3f {
  let h = normalize(v + l);
  let a = max(rough * rough, .002);
  let at = max(a * (1. - aniso * .85), .002);
  let ab = min(a * (1. + aniso * 2.2) + frame.key.w * .5, 1.);
  let ndl = saturate(dot(n, l));
  let q = vec3f(ab * dot(t, h), at * dot(b, h), at * ab * saturate(dot(n, h)));
  let w = at * ab / max(dot(q, q), 1e-7);
  let ggx = at * ab * w * w / PI;
  let f = f0 + (1. - f0) * pow(1. - saturate(dot(v, h)), 5.);
  return f * (ggx * visibility(max(dot(n, v), 1e-3), ndl, a) * ndl * PI);
}
// Share of studio light a rough surface sends to the eye: scale and offset for f0.
fn studio_share(rough: f32, ndv: f32) -> vec2f {
  let r = rough * vec4f(-1., -.0275, -.572, .022) + vec4f(1., .0425, 1.04, -.04);
  let a = min(r.x * r.x, exp2(-9.28 * ndv)) * r.x + r.y;
  return vec2f(-1.04, 1.04) * a + r.zw;
}
fn reach_of(ao: f32, ndv: f32, rough: f32) -> f32 {
  return saturate(pow(ndv + ao, exp2(-16. * rough - 1.)) - 1. + ao);
}

fn back(q: vec4f, v: vec3f) -> vec3f { return turn(vec4f(-q.xyz, q.w), v); }
struct Held { p: vec3f, turn: vec4f };
// The joint that holds this point most. Noise makes the border between two joints ragged, so it
// disappears in the pattern.
fn holder(in: Varying, top: vec4u) -> Held {
  var best = 0;
  if (max(in.hold.x, max(in.hold.y, max(in.hold.z, in.hold.w))) < .98) {
    var score = -1.;
    for (var k = 0; k < 4; k++) {
      if (in.hold[k] < .02) { continue; }
      let s = in.hold[k] + .16 * flow(in.rest.xyz / 3. + f32(k) * 5.3, .1).x;
      if (s > score) { score = s; best = k; }
    }
  } else {
    for (var k = 1; k < 4; k++) { if (in.hold[k] > in.hold[best]) { best = k; } }
  }
  let j = joints[top[best]];
  let shift = 2. * (j.dual.xyz * j.real.w - j.real.xyz * j.dual.w + cross(j.real.xyz, j.dual.xyz));
  var p = back(j.real, in.world.xyz - shift);
  if (j.diagonal.w > 0.) {
    // Undo the joint's own stretch, so its tissue carries the pattern along.
    let a = vec3f(j.diagonal.x, j.off.x, j.off.y);
    let b = vec3f(j.off.x, j.diagonal.y, j.off.z);
    let c = vec3f(j.off.y, j.off.z, j.diagonal.z);
    let volume = dot(a, cross(b, c));
    p = vec3f(dot(p, cross(b, c)), dot(p, cross(c, a)), dot(p, cross(a, b))) / volume;
  }
  return Held(p, j.real);
}
// Relief can tip a normal past the horizon, where the light equations blow up.
fn towards(n: vec3f, v: vec3f) -> vec3f {
  let d = dot(n, v);
  return select(n, normalize(n + v * (.06 - d)), d < .06);
}

struct Lit {
  color: vec3f,
  received: vec3f,
  distance: f32,       // light diffuses this far, in mm
  neutral: bool,       // all colours alike, as in cartilage and plastic
  share: f32,          // diffuse share of the colour
  veil: f32,
};
fn light(in: Varying, front: bool) -> Lit {
  let part = parts[in.part];
  let m = materials[part.material];
  let v = normalize(frame.eye.xyz - in.world.xyz);
  let depth = dot(frame.eye.xyz - in.world.xyz, frame.back.xyz);
  let face = select(-1., 1., front);
  var n0 = normalize(in.normal.xyz) * face;
  let t0 = normalize(in.tangent.xyz - n0 * dot(n0, in.tangent.xyz) + vec3f(1e-6, 0., 0.));
  let b0 = cross(n0, t0);
  let rn = normalize(in.rest_normal) * face;
  let rt = normalize(in.rest_tangent - rn * dot(rn, in.rest_tangent) + vec3f(1e-6, 0., 0.));
  let rb = cross(rn, rt);
  chance = dither(in.at.xy + 41.);
  let dx = dpdx(in.rest.xyz);
  let dy = dpdy(in.rest.xyz);
  step_x = dx;
  step_y = dy;
  let la = length(dx);
  let lb = length(dy);
  let px = max(sqrt(la * lb), max(la, lb) * .4);
  let local = vec3f(dot(v, t0), dot(v, b0), dot(v, n0));
  // At the edge of a sliver triangle the pixel centre lies outside it, where baked values run
  // far past their range.
  let baked = saturate(vec4f(in.rest.w, in.world.w, in.normal.w, in.tangent.w));
  let wx = dpdx(in.world.xyz);
  let wy = dpdy(in.world.xyz);
  let world_px = max(sqrt(length(wx) * length(wy)), max(length(wx), length(wy)) * .4);
  let held = holder(in, unpack4xU8(part.top));
  let rest = Rest(in.rest.xyz, held.p, back(held.turn, t0), back(held.turn, b0), max(world_px, 1e-4),
    part.lo + part.size * .5, rn, rt, rb, rt * local.x + rb * local.y + rn * local.z, max(px, 1e-4), across(rt, 30.),
    vec3f(part.axis_x, part.axis_y, part.axis_z), baked.x, baked.y * 20., baked.z, baked.w, part.flow, part.pace);
  var look = from_material(m);
  if (PATTERN) { look = detail(rest, m); }
  // Faint context is smooth glass: fine relief on it would only be noise over what is inside.
  // A part that dissolves keeps its own colour, or it would turn pale on the way.
  let body = mix(1., smoothstep(.45, 1., part.opacity), part.glass);
  look.slope *= mix(.12, 1., body);
  look.cavity = mix(1., look.cavity, body);
  if (!front) {
    // Seen through an open cut: the raw inside of the part.
    look = from_material(m);
    look.albedo = m.accent * .6;
    look.metal = 0.;
  }

  let slope = vec2f(dot(look.slope, rt), dot(look.slope, rb));
  let n = towards(normalize(n0 - t0 * slope.x - b0 * slope.y), v);
  let film_slope = slope * look.film;
  let nc = towards(normalize(n0 - t0 * film_slope.x - b0 * film_slope.y), v);
  // Fast changes of direction inside a pixel make the highlight wider instead of noisy.
  let ddx = dpdx(n);
  let ddy = dpdy(n);
  let spread = min(.5 * (dot(ddx, ddx) + dot(ddy, ddy)), .18);
  let rough = sqrt(sqrt(saturate(square(look.rough * look.rough) + spread)));
  let cdx = dpdx(nc);
  let cdy = dpdy(nc);
  let film_rough = sqrt(sqrt(square(square(mix(.30, .085 + .02 * look.calm, look.wet))) + min(.5 * (dot(cdx, cdx) + dot(cdy, cdy)), .18)));
  // Only here: browsers reject derivatives after a branch that depends on the pixel.
  if (look.glow > 0.) { return Lit(look.albedo * look.glow, vec3f(0.), 0., false, 0., 0.); }

  let ndv = clamp(dot(n, v), .02, 1.);
  let l = frame.key.xyz;
  let noise = dither(in.at.xy);
  var sun = shade(in.world.xyz, n0, dot(n0, l), noise);
  // Shadows of what is inside would only soil the glass.
  sun = Shade(mix(1., sun.open, body), sun.depth * body, sun.gap * body);
  let near = mix(1., contacts(in.at.xy, depth), smoothstep(.8, 1., part.opacity));
  let ao = min(rest.open, near) * mix(1., max(rest.open, near), .5) * look.cavity;

  let base = mix(look.albedo * .5 + .35, look.albedo, body) * (1. - look.metal);
  let f0 = mix(vec3f(.04), look.albedo, look.metal);
  let wrapped = max(dot(n, l), 0.);
  let radius = max(look.scatter, vec3f(1e-3));
  var direct = tissue_light(dot(n, l), dot(n0, l), sun, ao, radius) * look.cavity;
  let soft = max(look.scatter.r, max(look.scatter.g, look.scatter.b));
  if (soft > 0.) {
    // Light that enters on the far side of a thin part.
    let deep = max(min(rest.thick, 20.), sun.depth * .8);
    let across = saturate(.35 - dot(n0, l) * .9);
    direct += exp(-deep / (radius * 2.4)) * across * .55;
  }
  // Light bounced inside a crevice takes the colour of the tissue.
  let a = 2.0404 * base - .3324;
  let b = -4.7951 * base + .6417;
  let c = 2.7552 * base + .6903;
  let bounce = max(vec3f(ao), ((ao * a + b) * ao + c) * ao);
  // The cool light of the room turns warm on its way through tissue, so shade never looks like a
  // bruise.
  let warmth = mix(vec3f(1.), vec3f(1.13, .98, .86), saturate((look.scatter.r - look.scatter.b) * .6));
  let received = direct * frame.key_color.rgb + ambient(n) * bounce * warmth;

  // Metal and wet film see the studio, and the tissue around them where that is hidden.
  let around = vec3f(.30, .085, .06) * (ambient(n) * .8 + frame.key_color.rgb * .10);
  let below = saturate(1. + dot(reflect(-v, n), n0) * 1.6);
  let share = studio_share(rough, ndv);
  let energy = 1. + f0 * (1. / max(share.x + share.y, .1) - 1.);
  var bent = n;
  if (look.aniso > 0.) {
    let across_grain = cross(cross(t0, v), t0);
    bent = normalize(mix(n, normalize(across_grain), look.aniso * .5 * saturate(5. * rough)));
  }
  let open_spec = reach_of(ao, ndv, rough) * below * below;
  let mirror = mix(around * (1. - .7 * look.calm), calmed(reflection(reflect(-v, bent), rough), look.calm), open_spec);
  var shine = mirror * (f0 * share.x + share.y) * energy;
  if (look.aniso > 0.) {
    // The lamp is wide enough that no flat piece of metal turns into one white sheet.
    shine += lamp_brushed(n, v, l, t0, b0, rough, look.aniso, f0) * mix(1., .45, look.metal) * energy * frame.key_color.rgb * sun.open;
  } else {
    shine += lamp(n, v, l, rough, f0) * energy * frame.key_color.rgb * sun.open;
  }
  var diffuse = base * received * (1. - f0 * .5);
  diffuse += look.sheen * pow(1. - ndv, 3.) * (ambient(n) * ao + frame.key_color.rgb * wrapped * sun.open * .5);
  if (look.wet > 0.) {
    let cv = clamp(dot(nc, v), .02, 1.);
    // Tissue is never smooth enough to mirror at a flat angle the way water does.
    let flat_share = mix(select(.45, .9, look.film > .95), .30, look.calm);
    let fresnel = (.04 + flat_share * pow(1. - cv, 5.)) * look.wet;
    let film_open = reach_of(ao, cv, film_rough) * square(saturate(1. + dot(reflect(-v, nc), n0) * 1.6));
    let film_share = studio_share(film_rough, cv);
    // The small lamps are flat discs and would lie on calm liquid like white chips. Blurred, they
    // are soft glints beside the crisp one of the main lamp.
    var sky = calmed(reflection(reflect(-v, nc), max(film_rough, .21 * look.calm)), look.calm);
    // The lamps are far brighter than the room; the film is where that shows.
    sky *= 1. + .9 * smoothstep(.2, 3., luma(sky));
    sky = mix(around, sky, film_open);
    let film = sky * (.04 * film_share.x + flat_share * film_share.y) * look.wet
      + lamp(nc, v, l, film_rough, vec3f(.04)) * look.wet * frame.key_color.rgb * sun.open;
    diffuse *= 1. - fresnel;
    shine = shine * (1. - fresnel) + film;
  }
  // Part under the pointer or label: a little brighter with a light edge.
  let mark = part.highlight * frame.mark.w;
  let rim = pow(1. - saturate(dot(n0, v)), 2.5);
  diffuse *= 1. + .16 * mark;
  shine += frame.mark.rgb * rim * mark * .7;
  shine += look.emit;
  let total = clamp(diffuse + shine, vec3f(0.), vec3f(14.));
  let part_soft = saturate(luma(diffuse) / max(luma(total), 1e-5));
  return Lit(total, received, soft, look.scatter.b > look.scatter.r * .6, part_soft, look.veil);
}

struct Target {
  // Edge samples are averaged after this, so every value must be an amount, not a ratio.
  // w: brightness of the diffuse part, negative where all colours diffuse alike.
  @location(0) color: vec4f,
  // Light received times diffusion distance, w: that distance in mm.
  @location(1) soft: vec4f,
};
@fragment fn solid_soft(in: Varying, @builtin(front_facing) front: bool) -> Target {
  let lit = light(in, front);
  let diffuse = lit.share * luma(lit.color);
  return Target(vec4f(lit.color, select(diffuse, -diffuse, lit.neutral)), vec4f(lit.received, 1.) * lit.distance);
}
@fragment fn solid(in: Varying, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  return vec4f(light(in, front).color, 0.);
}
// Glass is denser where the surface is seen edge-on, like a real shell, and keeps its highlights.
// A dissolving part is a plain mix with what lies behind. Colour is multiplied by the opacity.
fn film(in: Varying, front: bool) -> vec4f {
  let lit = light(in, front);
  let v = normalize(frame.eye.xyz - in.world.xyz);
  let slant = saturate(abs(dot(normalize(in.normal.xyz), v)));
  let opacity = min(parts[in.part].opacity, .9999);
  let glass = parts[in.part].glass;
  // Highlights and dense edges of a clear shell stay until the last tenth, then go too.
  let there = smoothstep(0., .1, opacity);
  let alpha = 1. - pow(1. - opacity, mix(1., 1. / max(slant, .14), there * glass));
  let shine = lit.color * (1. - lit.share);
  if (lit.veil > 0.) {
    let cover = lit.veil * opacity;
    return vec4f(lit.color * lit.share * cover + shine * there * opacity, cover);
  }
  let edge = pow(1. - slant, 3.) * (1. - opacity) * .22 * there * glass;
  return vec4f(lit.color * lit.share * alpha + shine * mix(alpha, there * mix(.45, 1., opacity), glass) + vec3f(.80, .86, 1.) * edge, alpha);
}
@fragment fn ghost_soft(in: Varying, @builtin(front_facing) front: bool) -> Target {
  return Target(film(in, front), vec4f(0.));
}
@fragment fn ghost(in: Varying, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  return film(in, front);
}
