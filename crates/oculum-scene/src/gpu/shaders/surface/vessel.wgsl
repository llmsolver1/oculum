// Smooth wall with fine rings and its own small vessels, which `relief` makes stronger.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let broad = flow(r.p / 6., r.px / 6.);
  let ring = fibres(r, r.b, m.feature, 5., 0.);
  let web = mixed(flow(r.p / 2.4 + broad.yzw * .12, r.px / 2.4), flow(r.p / 3.7 + 2.9, r.px / 3.7), .6);
  look.albedo = m.albedo * (1. + .16 * broad.x + .06 * ring.x * seen(m.feature, across(r.b, 5.)));
  look.albedo = mix(look.albedo, m.accent, saturate(.18 + .3 * broad.x));
  look.albedo = mix(look.albedo, m.albedo * vec3f(1., .35, .4), line(web, .06 * saturate(broad.x * 2. + .3), r.px / 2.4) * .45 * seen(1.2, r.px) * saturate(m.relief * 50.));
  look.slope = ring.yzw * .010 * seen(m.feature, across(r.b, 5.)) + web.yzw * .018;
  // Faint long bands in the outer coat, and a slightly uneven surface.
  let coat = fibres(r, r.t, 2.6, 14., 5.7);
  look.albedo *= 1. + .10 * coat.x * seen(2.2, r.fx);
  look.slope += coat.yzw * .035 * seen(2.2, r.fx) + broad.yzw * .05;
  look.film = .8;
  // `wear` is the cut edge: cream, dry and dense.
  look.albedo = mix(look.albedo, vec3f(.74, .61, .49) * (1. + .08 * ring.x), saturate(r.wear));
  look.wet = m.wet * (1. - .6 * saturate(r.wear));
  return look;
}
