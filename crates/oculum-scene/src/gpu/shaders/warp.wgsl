// Shows a finished picture from another camera. For each new pixel the ray is followed through
// the old picture's depth until it meets the surface seen there.
struct Warp {
  old_eye: vec4f,      // w: nearest distance to look at, from the new camera
  old_right: vec4f,    // w: tangent of half the horizontal field of view
  old_up: vec4f,       // w: the vertical one
  old_back: vec4f,     // w: distance of the plane that parts without depth move with
  new_eye: vec4f,      // w: furthest distance
  new_right: vec4f,
  new_up: vec4f,
  new_back: vec4f,     // w: width over height
  centre: vec4f,       // backdrop, w: exposure
  edge: vec4f,         // w: vignette
};
@group(0) @binding(0) var<uniform> w: Warp;
@group(0) @binding(1) var color: texture_2d<f32>;
@group(0) @binding(2) var depth: texture_2d<f32>;
@group(0) @binding(3) var smooth_clamp: sampler;

struct Screen { @builtin(position) at: vec4f, @location(0) uv: vec2f };
@vertex fn screen(@builtin(vertex_index) i: u32) -> Screen {
  let p = vec2f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1));
  return Screen(vec4f(p, 0., 1.), vec2f(p.x, -p.y) * .5 + .5);
}
const NOTHING = 1e9;
// Place in the old picture, and distance from the old camera.
fn old_at(p: vec3f) -> vec3f {
  let d = p - w.old_eye.xyz;
  let z = max(-dot(d, w.old_back.xyz), 1e-3);
  return vec3f(vec2f(dot(d, w.old_right.xyz) / w.old_right.w, -dot(d, w.old_up.xyz) / w.old_up.w) / z * .5 + .5, z);
}
// `shift` in depth pixels. A different one per pixel turns the steps of the half-size depth into
// a fine, soft edge. The nearer of two places counts, so edges stay closed.
var<private> shift: vec2f;
fn seen_at(uv: vec2f) -> f32 {
  let size = vec2f(textureDimensions(depth));
  let a = textureLoad(depth, vec2i(clamp(uv * size + shift, vec2f(0.), size - 1.)), 0).x;
  let b = textureLoad(depth, vec2i(clamp(uv * size - shift, vec2f(0.), size - 1.)), 0).x;
  return min(select(a, NOTHING, a <= 0.), select(b, NOTHING, b <= 0.));
}
fn picture(uv: vec2f) -> vec4f { return vec4f(textureSampleLevel(color, smooth_clamp, uv, 0.).rgb, 1.); }

// Only backdrop here and next to here, so the soft edge of a part is never taken for backdrop.
fn clear_at(uv: vec2f) -> bool {
  let e = 1.2 / vec2f(textureDimensions(depth));
  return min(min(seen_at(uv + e), seen_at(uv - e)), min(seen_at(uv + vec2f(e.x, -e.y)), seen_at(uv + vec2f(-e.x, e.y)))) >= NOTHING;
}
@fragment fn warp(in: Screen) -> @location(0) vec4f {
  shift = vec2f(fract(52.9829189 * fract(dot(in.at.xy, vec2f(.06711056, .00583715)))),
    fract(52.9829189 * fract(dot(in.at.yx, vec2f(.06711056, .00583715))))) - .5;
  let ndc = in.uv * 2. - 1.;
  let ray = w.new_right.xyz * (ndc.x * w.new_right.w) - w.new_up.xyz * (ndc.y * w.new_up.w) - w.new_back.xyz;
  let eye = w.new_eye.xyz;
  let near = 1. / w.old_eye.w;
  let far = 1. / w.new_eye.w;
  let size = vec2f(textureDimensions(depth));
  // One step for each pixel the point could have moved, within reason.
  let travel = length((old_at(eye + ray / far).xy - old_at(eye + ray / near).xy) * size);
  let steps = i32(clamp(ceil(travel), 2., 24.));
  var last = near;
  var behind = false;
  var beside = vec2f(-1.);
  var away = vec2f(0.);
  for (var i = 0; i <= steps; i++) {
    let now = mix(near, far, f32(i) / f32(steps));
    let p = old_at(eye + ray / now);
    let covered = p.z >= seen_at(p.xy);
    if (covered && !behind) {
      // A surface lies between the last step and this one.
      var a = last;
      var b = now;
      for (var k = 0; k < 5; k++) {
        let m = (a + b) * .5;
        let q = old_at(eye + ray / m);
        if (q.z >= seen_at(q.xy)) { b = m; } else { a = m; }
      }
      let q = old_at(eye + ray / b);
      let step_mm = abs(1. / a - 1. / b);
      beside = old_at(eye + ray / a).xy;
      away = normalize((beside - old_at(eye + ray / far).xy) * size + vec2f(1e-5, 0.)) / size;
      // A surface that turns away towards its edge goes on behind it, a flat one ends there.
      let edge = seen_at(q.xy);
      let turn = clamp(edge - seen_at(q.xy - away * 2.), 0., q.z * .03);
      if (q.z - edge < q.z * .006 + turn + step_mm) { return picture(q.xy); }
      // No: the ray passed behind the edge of something nearer. What it would show there was
      // hidden. `beside` is the last place before that edge.
      behind = true;
    } else if (!covered) {
      behind = false;
    }
    last = now;
  }
  // Next to a silhouette against the backdrop, the backdrop is what was hidden.
  if (behind && seen_at(beside + away * 1.5) < NOTHING && seen_at(beside + away * 3.) < NOTHING) {
    // Step clear of the soft edge, and blend a few places so the filling shows no lines.
    var sum = vec4f(0.);
    for (var i = 0; i < 4; i++) {
      let p = beside + away * (1.5 + f32(i) * 1.7) + vec2f(-away.y, away.x) * size.yx / size * (f32(i) - 1.5) * 1.3;
      if (seen_at(p) < NOTHING) { sum += picture(p); }
    }
    if (sum.w > 0.) { return sum / sum.w; }
  }
  // Backdrop. See-through parts and lines have no depth; they move with the middle of the scene.
  let middle = old_at(eye + ray * w.old_back.w).xy;
  if (clear_at(middle)) { return picture(middle); }
  let c = backdrop_at(in.uv, w.new_back.w, w.centre.rgb, w.edge.rgb);
  return vec4f(encode(tone(c * w.centre.w * vignette(in.uv, w.new_back.w, w.edge.w))), 1.);
}
