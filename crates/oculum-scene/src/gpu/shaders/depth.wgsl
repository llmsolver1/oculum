// Geometry passes that need no shading: depth, shadow, normals for ambient occlusion, ids.
struct Varying {
  @builtin(position) @invariant at: vec4f,
  @location(0) rest: vec3f,
  @location(1) normal: vec3f,
  @location(2) depth: f32,
  @location(3) @interpolate(flat, either) part: u32,
};
fn place(v: VertexIn, light: bool) -> Varying {
  let part = parts[v.part];
  let pose = pose_of(v.joints, v.weights);
  let n = octahedral(v.normal);
  let rest = opened(part.lo + part.size * v.place.xyz, n, part.cut);
  let world = move_point(pose, rest);
  var out: Varying;
  if (light) {
    out.at = frame.shadow_proj * vec4f(world, 1.);
  } else {
    out.at = frame.view_proj * vec4f(world, 1.);
  }
  out.rest = rest;
  out.normal = move_normal(pose, n);
  out.depth = dot(frame.eye.xyz - world, frame.back.xyz);
  out.part = v.part;
  return out;
}
@vertex fn vs(v: VertexIn) -> Varying { return place(v, false); }
@vertex fn vs_light(v: VertexIn) -> Varying { return place(v, true); }

// Shadow of a fading part: dots, which the soft filter of the shadow blends to a half shadow.
// None below half opacity, whole when solid.
fn covered(part: Part, at: vec2f) -> bool { return part.opacity * 2. - 1. >= dither(at); }
// Parts with an open cut, and parts that are fading.
@fragment fn holes(in: Varying) {
  let part = parts[in.part];
  if (removed(in.rest, part.cut) || !covered(part, in.at.xy)) { discard; }
}
// Depth of see-through and cut parts in the main picture: cuts only.
@fragment fn cut_only(in: Varying) {
  if (removed(in.rest, parts[in.part].cut)) { discard; }
}
// For passes whose colour attachments stay as they are.
@fragment fn nothing() {}
fn pack_normal(n: vec3f, front: bool) -> vec4f {
  let m = normalize(select(-n, n, front));
  let v = vec3f(dot(m, frame.right.xyz), dot(m, frame.up.xyz), dot(m, frame.back.xyz));
  return vec4f(v * .5 + .5, 1.);
}
@fragment fn normals(in: Varying, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  return pack_normal(in.normal, front);
}
@fragment fn normals_holes(in: Varying, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  let part = parts[in.part];
  if (removed(in.rest, part.cut)) { discard; }
  return pack_normal(in.normal, front);
}
@fragment fn ids(in: Varying) -> @location(0) vec2u {
  let part = parts[in.part];
  if (removed(in.rest, part.cut)) { discard; }
  return vec2u(part.id, bitcast<u32>(in.depth));
}
// Empties a rectangle: nothing there, infinitely far.
@vertex fn everywhere(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32((i << 1u) & 2u) * 2. - 1., f32(i & 2u) * 2. - 1., 0., 1.);
}
@fragment fn no_normal() -> @location(0) vec4f { return vec4f(0., 0., 0., 1.); }
