// Pale cord with long bundles and the fine cross-bands seen on a relaxed nerve.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 8., r.px / 8.);
  let bundle = fibres(r, r.t, f * 2.8, 14., 0.);
  let fibre = fibres(r, r.t, f * .7, 14., 3.);
  let band = fibres(r, r.b, f * 3.4, 5., 6.);
  let s1 = seen(f * 2., r.px);
  let s2 = seen(f * .6, r.px);
  look.albedo = m.albedo * (1. + .08 * broad.x + .08 * band.x * s1 + .07 * fibre.x * s2);
  look.albedo = mix(look.albedo, m.accent, gaps(bundle, .3, .8) * .5 * s1);
  let web = mixed(flow(r.p / 2.1 + broad.yzw * .12, r.px / 2.1), flow(r.p / 3.3 + 2.9, r.px / 3.3), .6);
  look.albedo = mix(look.albedo, vec3f(.62, .14, .10), line(web, .045 * saturate(broad.x * 2. + .4), r.px / 2.1) * .4 * seen(1.2, r.px));
  look.slope = bundle.yzw * .07 * s1 + fibre.yzw * .03 * s2 + band.yzw * .02 * s1;
  look.film = .7;
  return look;
}
