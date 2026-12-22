// The studio around the scene: soft boxes on a dark room, blurred once for each roughness.
struct Face { side: vec4f };    // x: cube face, y: roughness, z: size of the source
@group(0) @binding(0) var<uniform> face: Face;
@group(0) @binding(1) var source: texture_cube<f32>;
@group(0) @binding(2) var smooth_clamp: sampler;
const PI = 3.14159265;
struct Screen { @builtin(position) at: vec4f, @location(0) uv: vec2f };
@vertex fn screen(@builtin(vertex_index) i: u32) -> Screen {
  let p = vec2f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1));
  return Screen(vec4f(p, 0., 1.), vec2f(p.x, -p.y) * .5 + .5);
}
fn direction(uv: vec2f) -> vec3f {
  let p = uv * 2. - 1.;
  switch (i32(face.side.x)) {
    case 0: { return normalize(vec3f(1., -p.y, -p.x)); }
    case 1: { return normalize(vec3f(-1., -p.y, p.x)); }
    case 2: { return normalize(vec3f(p.x, 1., p.y)); }
    case 3: { return normalize(vec3f(p.x, -1., -p.y)); }
    case 4: { return normalize(vec3f(p.x, -p.y, 1.)); }
    default: { return normalize(vec3f(-p.x, -p.y, -1.)); }
  }
}
// A rectangular light facing the scene. `half`: size as tangents of its half angles.
fn box(d: vec3f, toward: vec3f, half: vec2f, turn: f32, edge: f32) -> f32 {
  let z = normalize(toward);
  let depth = dot(d, z);
  if (depth <= .02) { return 0.; }
  let x0 = normalize(cross(vec3f(0., 1., .001), z));
  let y0 = cross(z, x0);
  let c = cos(turn);
  let s = sin(turn);
  let p = vec2f(dot(d, x0 * c + y0 * s), dot(d, y0 * c - x0 * s)) / depth;
  let q = abs(p) - half;
  let out = length(max(q, vec2f(0.))) + min(max(q.x, q.y), 0.);
  // Brighter in the middle, like a diffuser over a lamp.
  let middle = 1. - .35 * saturate(dot(p / half, p / half) * .5);
  return (1. - smoothstep(-edge, edge, out)) * middle;
}
// The small round lamps of a theatre light. They add little light but a glint on every wet bump.
const LAMPS = array<vec3f, 7>(
  vec3f(.35, .80, .75), vec3f(.92, .25, .80), vec3f(.55, -.10, 1.), vec3f(-.25, .42, 1.),
  vec3f(-.70, -.15, .90), vec3f(.10, -.55, .90), vec3f(.95, -.35, .35));
fn lamps(d: vec3f) -> f32 {
  var sum = 0.;
  for (var i = 0; i < 7; i++) {
    let c = dot(d, normalize(LAMPS[i]));
    sum += smoothstep(.99855, .99930, c);
  }
  return sum;
}
// x right, y up, z towards the camera.
fn studio(d: vec3f) -> vec3f {
  let up = d.y * .5 + .5;
  var c = mix(vec3f(.034, .027, .027), vec3f(.13, .142, .165), smoothstep(.15, 1., up));
  c += vec3f(.07, .07, .075) * exp(-square(d.y * 3.5)) * smoothstep(-.4, .8, d.z);
  c += vec3f(2.3, 2.24, 2.12) * box(d, vec3f(.15, 1., .30), vec2f(.46, .26), .1, .04);       // ceiling
  c += vec3f(6.4, 6.1, 5.6) * box(d, vec3f(-.95, .35, .62), vec2f(.085, .62), -.12, .02);   // left strip
  c += vec3f(1.05, 1.25, 1.55) * box(d, vec3f(1., .12, .42), vec2f(.26, .55), .08, .06);   // right, cool
  c += vec3f(6.0, 6.3, 6.8) * box(d, vec3f(-.72, .42, -.85), vec2f(.12, .80), .15, .04);   // rim left
  c += vec3f(5.2, 5.6, 6.4) * box(d, vec3f(.85, .30, -.75), vec2f(.10, .75), -.15, .04);   // rim right
  c += vec3f(13., 12.8, 12.4) * lamps(d);
  c += vec3f(.24, .21, .20) * box(d, vec3f(.1, -1., .35), vec2f(.9, .7), 0., .3);          // floor
  return c;
}
fn square(v: f32) -> f32 { return v * v; }
@fragment fn draw(in: Screen) -> @location(0) vec4f {
  // Four points per texel keep the box edges smooth.
  var sum = vec3f(0.);
  let e = .25 / face.side.z;
  for (var i = 0; i < 4; i++) {
    sum += studio(direction(in.uv + vec2f(f32(i & 1) * 2. - 1., f32(i >> 1) * 2. - 1.) * e));
  }
  return vec4f(sum * .25, 1.);
}
fn radical(i: u32) -> f32 { return f32(reverseBits(i)) * 2.3283064365386963e-10; }
fn frame_of(n: vec3f) -> mat3x3f {
  let up = select(vec3f(0., 1., 0.), vec3f(1., 0., 0.), abs(n.y) > .9);
  let x = normalize(cross(up, n));
  return mat3x3f(x, cross(n, x), n);
}
// GGX blur with the view along the normal. Samples read a level that matches their footprint.
@fragment fn blur(in: Screen) -> @location(0) vec4f {
  let n = direction(in.uv);
  let m = frame_of(n);
  let a = max(face.side.y * face.side.y, .0005);
  let count = 96u;
  var sum = vec3f(0.);
  var weight = 0.;
  for (var i = 0u; i < count; i++) {
    let u = (f32(i) + .5) / f32(count);
    let phi = radical(i) * 2. * PI;
    let c2 = (1. - u) / (1. + (a * a - 1.) * u);
    let c = sqrt(c2);
    let s = sqrt(max(1. - c2, 0.));
    let h = m * vec3f(cos(phi) * s, sin(phi) * s, c);
    let l = 2. * dot(n, h) * h - n;
    let ndl = dot(n, l);
    if (ndl > 0.) {
      let k = c2 * (a * a - 1.) + 1.;
      let pdf = a * a / (PI * k * k) * .25;
      let texels = 4. * PI / (6. * face.side.z * face.side.z);
      let lod = max(.5 * log2(1. / (f32(count) * pdf * texels)) + .7, 0.);
      sum += textureSampleLevel(source, smooth_clamp, l, lod).rgb * ndl;
      weight += ndl;
    }
  }
  return vec4f(sum / max(weight, 1e-4), 1.);
}
// Light a matt surface receives, divided by pi.
@fragment fn receive(in: Screen) -> @location(0) vec4f {
  let d = direction(in.uv);
  let m = frame_of(d);
  let count = 192u;
  var sum = vec3f(0.);
  for (var i = 0u; i < count; i++) {
    let u = (f32(i) + .5) / f32(count);
    let phi = radical(i) * 2. * PI;
    let r = sqrt(u);
    sum += textureSampleLevel(source, smooth_clamp, m * vec3f(cos(phi) * r, sin(phi) * r, sqrt(1. - u)), 3.).rgb;
  }
  // A large warm reflector beside the camera. Only here, so it shows in no highlight.
  let fill = vec3f(.150, .128, .108) * square(saturate(.5 + .5 * d.z));
  return vec4f(sum / f32(count) + fill, 1.);
}
@fragment fn halve(in: Screen) -> @location(0) vec4f {
  // One bilinear fetch in the middle of four texels of the level above.
  return textureSampleLevel(source, smooth_clamp, direction(in.uv), 0.);
}
