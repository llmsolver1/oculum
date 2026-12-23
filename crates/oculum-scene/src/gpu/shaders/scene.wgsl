// Shared by every pass: frame data, part and material tables, skinning.
struct Frame {
  view_proj: mat4x4f,
  shadow_proj: mat4x4f,
  eye: vec4f,          // w: time in seconds
  right: vec4f,        // w: tangent of half the horizontal field of view
  up: vec4f,           // w: tangent of half the vertical field of view
  back: vec4f,         // w: near distance
  size: vec4f,         // render size in pixels, output size in pixels
  key: vec4f,          // direction to the key light, w: tangent of its half angle
  key_color: vec4f,    // w: exposure factor
  env_x: vec4f,        // world to studio rotation
  env_y: vec4f,
  env_z: vec4f,        // w: studio brightness
  shadow: vec4f,       // half width mm, depth range mm, texels, texel size mm
  ao: vec4f,           // radius mm, half-size pixels per mm at distance 1, strength, share of the shadow reads
  centre: vec4f,       // backdrop colour, w: grain
  edge: vec4f,         // w: vignette
  sample: vec4f,       // index, noise turn, weight of this sample, bloom
  mark: vec4f,         // highlight colour, w: strength
};
struct Joint {
  real: vec4f,
  dual: vec4f,
  diagonal: vec4f,     // stretch xx, yy, zz; w: 1 when there is any
  off: vec4f,          // xy, xz, yz
};
struct Part {
  lo: vec3f,
  material: u32,
  size: vec3f,
  id: u32,             // part index plus one, label in the high half
  opacity: f32,
  highlight: f32,
  cut: u32,            // index into cuts, or 0xffffffff
  top: u32,            // its four main joints, one per byte
  flow: f32,           // mm its pattern has travelled, below one period
  axis_x: f32,         // the way most of its fibres run, or 0
  axis_y: f32,
  axis_z: f32,
  glass: f32,          // 1 see-through context, 0 solid or dissolving
  pace: f32,           // mm its pattern travels in a second
};
struct Material {
  albedo: vec3f,
  roughness: f32,
  accent: vec3f,
  metal: f32,
  scatter: vec3f,
  wet: f32,
  relief: f32,
  feature: f32,
  surface: u32,
  spare: u32,
};
struct Cut {
  plane: vec4f,        // normal, offset
  toward: vec4f,       // direction, position reached
  width: vec4f,
};
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<uniform> joints: array<Joint, 64>;
@group(0) @binding(2) var<storage, read> parts: array<Part>;
@group(0) @binding(3) var<storage, read> materials: array<Material>;
@group(0) @binding(4) var<uniform> cuts: array<Cut, 16>;

struct VertexIn {
  @location(0) place: vec4f,     // fraction of the part's box, w: open
  @location(1) normal: vec2f,
  @location(2) tangent: vec2f,
  @location(3) joints: vec4u,
  @location(4) weights: vec4f,
  @location(5) baked: vec4f,     // thick, curve, wear
  @builtin(instance_index) part: u32,
};
fn octahedral(e: vec2f) -> vec3f {
  var n = vec3f(e, 1. - abs(e.x) - abs(e.y));
  if (n.z < 0.) {
    n = vec3f((1. - abs(e.yx)) * select(vec2f(-1.), vec2f(1.), e >= vec2f(0.)), n.z);
  }
  return normalize(n);
}
// Stretch, then rotation, then movement, as in `math::Affine`.
struct Pose { turn: vec4f, shift: vec3f, stretched: bool, a: vec3f, b: vec3f, c: vec3f };
fn stretch_of(p: ptr<function, Pose>, d: vec4f, o: vec4f) {
  (*p).stretched = d.w > 0.;
  (*p).a = vec3f(d.x, o.x, o.y);
  (*p).b = vec3f(o.x, d.y, o.z);
  (*p).c = vec3f(o.y, o.z, d.z);
}
// The same sum as `pose::blend`.
fn pose_of(j: vec4u, w: vec4f) -> Pose {
  let lead = joints[j.x];
  var out: Pose;
  if (w.x > 0.999) {
    let l = lead.real; let d = lead.dual;
    out.turn = l;
    out.shift = 2. * (d.xyz * l.w - l.xyz * d.w + cross(l.xyz, d.xyz));
    stretch_of(&out, lead.diagonal, lead.off);
    return out;
  }
  var real = lead.real * w.x;
  var dual = lead.dual * w.x;
  var diagonal = lead.diagonal * w.x;
  var off = lead.off * w.x;
  for (var k = 1; k < 4; k++) {
    let q = joints[j[k]];
    let s = select(w[k], -w[k], dot(q.real, lead.real) < 0.);
    real += q.real * s;
    dual += q.dual * s;
    diagonal += q.diagonal * w[k];
    off += q.off * w[k];
  }
  let l = 1. / max(length(real), 1e-6);
  real *= l;
  dual *= l;
  out.turn = real;
  out.shift = 2. * (dual.xyz * real.w - real.xyz * dual.w + cross(real.xyz, dual.xyz));
  stretch_of(&out, diagonal, off);
  return out;
}
fn turn(q: vec4f, v: vec3f) -> vec3f {
  let t = 2. * cross(q.xyz, v);
  return v + q.w * t + cross(q.xyz, t);
}
fn move_point(p: Pose, v: vec3f) -> vec3f {
  let s = select(v, p.a * v.x + p.b * v.y + p.c * v.z, p.stretched);
  return turn(p.turn, s) + p.shift;
}
fn move_direction(p: Pose, v: vec3f) -> vec3f {
  return turn(p.turn, select(v, p.a * v.x + p.b * v.y + p.c * v.z, p.stretched));
}
// Normals take the inverse of the stretch.
fn move_normal(p: Pose, n: vec3f) -> vec3f {
  if (!p.stretched) { return turn(p.turn, n); }
  return turn(p.turn, normalize(cross(p.b, p.c) * n.x + cross(p.c, p.a) * n.y + cross(p.a, p.b) * n.z));
}
// Opens the gap of a saw cut: faces next to the plane move to the walls of the kerf once the
// blade has passed.
fn opened(rest: vec3f, normal: vec3f, cut: u32) -> vec3f {
  if (cut == 0xffffffffu) { return rest; }
  let c = cuts[cut];
  let d = dot(c.plane.xyz, rest) - c.plane.w;
  let half = c.width.x * .5;
  let facing = dot(c.plane.xyz, normal);
  // A face that lies in the plane belongs to the side it looks away from.
  let side = select(select(-1., 1., d > 0.), -sign(facing), abs(facing) > .7);
  let behind = c.toward.w - dot(c.toward.xyz, rest);
  if (abs(d) >= half || behind <= 0.) { return rest; }
  return rest + c.plane.xyz * (side * half - d);
}
fn removed(rest: vec3f, cut: u32) -> bool {
  if (cut == 0xffffffffu) { return false; }
  let c = cuts[cut];
  let d = abs(dot(c.plane.xyz, rest) - c.plane.w);
  return d < c.width.x * .5 - .02 && dot(c.toward.xyz, rest) < c.toward.w;
}
// Repeats every 5.6 pixels in a pattern that looks even at any length of average.
fn dither(p: vec2f) -> f32 {
  return fract(52.9829189 * fract(dot(p + 5.588238 * frame.sample.x, vec2f(.06711056, .00583715))));
}
