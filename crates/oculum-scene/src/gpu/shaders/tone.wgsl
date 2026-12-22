// From scene light to display colour, and the backdrop. Shared by the last pass and the warp.
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(.2126, .7152, .0722)); }
fn backdrop_at(uv: vec2f, aspect: f32, centre: vec3f, edge: vec3f) -> vec3f {
  let p = (uv - vec2f(.5, .46)) * vec2f(min(aspect, 1.), min(1. / aspect, 1.)) * 2.;
  return mix(centre, edge, smoothstep(0., 1.05, length(p)));
}
fn vignette(uv: vec2f, aspect: f32, amount: f32) -> f32 {
  let p = (uv - .5) * vec2f(min(aspect, 1.), min(1. / aspect, 1.));
  return 1. - amount * smoothstep(.1, .95, dot(p, p) * 2.6);
}
// Compresses the brightest channel and lets very bright light turn white, so blood stays red
// and bone keeps its tone instead of clipping one channel at a time.
fn tone(c: vec3f) -> vec3f {
  let peak = max(c.r, max(c.g, c.b));
  if (peak <= 1e-6) { return vec3f(0.); }
  // Slight toe, straight middle, and a long shoulder that still separates 2 from 10 times white.
  let x = peak * peak / (peak + .025);
  let y = select(x, 1. - .48 * pow(1. + max(x - .52, 0.) / (.48 * 1.15), -1.15), x > .52);
  let bleach = saturate(1. - 1. / (1. + max(peak - .72, 0.) * .20));
  return mix(c / peak, vec3f(1.), bleach) * y;
}
fn encode(c: vec3f) -> vec3f {
  let v = saturate(c);
  return select(1.055 * pow(v, vec3f(1. / 2.4)) - .055, v * 12.92, v <= vec3f(.0031308));
}
