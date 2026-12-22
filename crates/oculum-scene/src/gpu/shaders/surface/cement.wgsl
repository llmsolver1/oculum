// Set bone cement: matt, lumpy, with small burst bubbles.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 8., r.px / 8.);
  let lump = flow(r.p / (f * 1.8), r.px / (f * 1.8));
  let grit = flow(r.p / (f * .35), r.px / (f * .35));
  let bubble = blobs(r.p / f, r.px / f);
  let size = .10 + .13 * bubble.z;
  let holes = (1. - smoothstep(size * .75, size, bubble.x)) * step(.62, bubble.y) * seen(f * .4, r.px);
  look.albedo = m.albedo * (1. + .06 * broad.x + .05 * lump.x + .05 * grit.x * seen(f * .35, r.px));
  look.albedo = mix(look.albedo, m.accent, holes * .7);
  look.slope = lump.yzw * m.relief / f * .55 + grit.yzw * .06 * seen(f * .35, r.px);
  look.cavity = 1. - .5 * holes;
  look.wet = .12;
  return look;
}
