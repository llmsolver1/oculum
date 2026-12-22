// Plain weave. The threads follow the rest-pose axes that lie best in the surface.
fn weave(at: vec2f, px: f32) -> vec4f {
  // x height, yz slope, w shading of the gaps.
  let cell = floor(at);
  let u = fract(at) - .5;
  let over = fract((cell.x + cell.y) * .5) < .25;
  let along = select(u.yx, u.xy, over);
  let arch = cos(along.x * PI);
  let bulge = sqrt(max(1. - along.y * along.y * 3.4, 0.));
  let d = vec2f(-sin(along.x * PI) * .9, -along.y * 2.2 / max(bulge, .35));
  return vec4f(arch * bulge, select(d.yx, d.xy, over), saturate(arch * .65 + .35) * bulge) * vec4f(1., 1., 1., 1.);
}
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let a = abs(r.n);
  var u = vec3f(1., 0., 0.);
  var w = vec3f(0., 1., 0.);
  if (a.x > a.y && a.x > a.z) { u = vec3f(0., 0., 1.); }
  else if (a.y > a.z) { w = vec3f(0., 0., 1.); }
  let broad = flow(r.p / 23., r.px / 23.);
  let crumple = flow(r.p / 8., r.px / 8.);
  let slub = flow(r.p / (f * 2.), r.px / (f * 2.));
  let bent = r.p + (crumple.yzw * .25 + slub.yzw * .02) * f;
  let thread = weave(vec2f(dot(bent, u), dot(bent, w)) / f, r.px / f);
  let s = seen(f * .9, r.px);
  look.albedo = mix(m.accent, m.albedo, mix(.72, thread.w, s)) * (1. + .10 * broad.x + .10 * slub.x * s);
  look.slope = (u * thread.y + w * thread.z) * -.42 * s + crumple.yzw * .05;
  look.cavity = mix(.9, .45 + .55 * thread.w, s);
  look.sheen = m.albedo * .5 + vec3f(.02);
  stain(&look, smoothstep(.35, .7, r.wear + crumple.x * .2));
  return look;
}
