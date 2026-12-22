// Pieces in the air: bone chips as small rough crystals, droplets as glossy beads drawn out along
// their path. No textures and no shadows, so a few hundred cost next to nothing.
@group(1) @binding(4) var studio: texture_cube<f32>;
@group(1) @binding(5) var glow: texture_cube<f32>;
@group(1) @binding(6) var smooth_clamp: sampler;
struct MoteIn {
  @location(0) at: vec4f,        // w: radius in mm
  @location(1) velocity: vec4f,  // w: seed
  @location(2) more: vec4f,      // age, kind (1: droplet)
};
struct Piece {
  @builtin(position) at: vec4f,
  @location(0) world: vec3f,
  @location(1) normal: vec3f,
  @location(2) uv: vec2f,
  @location(3) @interpolate(flat, either) kind: vec2f,   // droplet, tone
};
fn wobble(seed: f32, i: f32) -> f32 { return fract(sin(seed * 91.7 + i * 12.9898) * 43758.5453); }
// The eight faces of an octahedron.
fn corner(i: u32) -> vec3f {
  let face = i / 3u;
  let s = vec3f(select(-1., 1., (face & 1u) == 0u), select(-1., 1., (face & 2u) == 0u), select(-1., 1., (face & 4u) == 0u));
  let flip = s.x * s.y * s.z < 0.;
  let k = select(i % 3u, 2u - i % 3u, flip);
  return vec3f(select(0., s.x, k == 0u), select(0., s.y, k == 1u), select(0., s.z, k == 2u));
}
@vertex fn vs(m: MoteIn, @builtin(vertex_index) i: u32) -> Piece {
  var out: Piece;
  let seed = m.velocity.w;
  let toward = frame.eye.xyz - m.at.xyz;
  // Never thinner than a pixel, so nothing flickers.
  let pixel = dot(toward, frame.back.xyz) * frame.up.w * 2. / frame.size.y;
  let size = max(m.at.w, pixel * .6);
  var world: vec3f;
  if (m.more.y > .5) {
    let quad = array<vec2f, 6>(vec2f(-1., -1.), vec2f(1., -1.), vec2f(1., 1.), vec2f(-1., -1.), vec2f(1., 1.), vec2f(-1., 1.));
    let uv = select(vec2f(0.), quad[min(i, 5u)], i < 6u);
    let v = normalize(toward);
    let path = m.velocity.xyz - v * dot(m.velocity.xyz, v);
    let along = normalize(path + vec3f(0., -1e-3, 0.));
    let stretch = 1. + min(length(path) * .0022, 1.3);
    world = m.at.xyz + (along * uv.y * stretch + cross(along, v) * uv.x) * size;
    out.uv = uv;
    out.normal = along;
  } else {
    let c = corner(i);
    let axis = normalize(vec3f(wobble(seed, 1.), wobble(seed, 2.), wobble(seed, 3.)) - .5);
    let half = (seed * 6.28 + m.more.x * (6. + 16. * wobble(seed, 4.))) * .5;
    let q = vec4f(axis * sin(half), cos(half));
    let shape = vec3f(.55 + .9 * wobble(seed, 5.), .35 + .5 * wobble(seed, 6.), .5 + .6 * wobble(seed, 7.));
    world = m.at.xyz + turn(q, c * shape) * size;
    let face = i / 3u;
    let s = vec3f(select(-1., 1., (face & 1u) == 0u), select(-1., 1., (face & 2u) == 0u), select(-1., 1., (face & 4u) == 0u));
    out.normal = turn(q, normalize(s / shape));
    out.uv = vec2f(0.);
  }
  out.at = frame.view_proj * vec4f(world, 1.);
  out.world = world;
  out.kind = vec2f(m.more.y, wobble(seed, 8.));
  return out;
}
fn studio_dir(d: vec3f) -> vec3f { return vec3f(dot(d, frame.env_x.xyz), dot(d, frame.env_y.xyz), dot(d, frame.env_z.xyz)); }
fn lit(in: Piece) -> vec3f {
  let v = normalize(frame.eye.xyz - in.world);
  var n = normalize(in.normal);
  var albedo = mix(vec3f(.74, .62, .44), vec3f(.86, .78, .62), in.kind.y);
  // A few chips carry blood.
  albedo = mix(albedo, vec3f(.45, .09, .06), step(.86, in.kind.y) * .7);
  var shine = vec3f(0.);
  if (in.kind.x > .5) {
    let side = cross(n, v);
    n = normalize(side * in.uv.x + n * in.uv.y + v * sqrt(max(1. - dot(in.uv, in.uv), 0.)));
    albedo = vec3f(.33, .010, .010);
    let fresnel = .04 + .96 * pow(1. - saturate(dot(n, v)), 5.);
    shine = textureSampleLevel(studio, smooth_clamp, studio_dir(reflect(-v, n)), 0.).rgb * frame.env_z.w * fresnel * 1.6;
  }
  let sun = saturate(dot(n, frame.key.xyz)) * .9 + .1;
  return albedo * (frame.key_color.rgb * sun + textureSampleLevel(glow, smooth_clamp, studio_dir(n), 0.).rgb * frame.env_z.w) + shine;
}
struct Target { @location(0) color: vec4f, @location(1) soft: vec4f };
@fragment fn mote_soft(in: Piece) -> Target {
  let c = lit(in);
  if (in.kind.x > .5 && dot(in.uv, in.uv) > 1.) { discard; }
  return Target(vec4f(c, 0.), vec4f(0.));
}
@fragment fn mote(in: Piece) -> @location(0) vec4f {
  let c = lit(in);
  if (in.kind.x > .5 && dot(in.uv, in.uv) > 1.) { discard; }
  return vec4f(c, 0.);
}
