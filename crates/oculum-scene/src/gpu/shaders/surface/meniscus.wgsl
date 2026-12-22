// Dense fibres around the rim, redder at the outer edge where vessels enter.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 7., r.px / 7.);
  let strand = fibres(r, r.t, f * 2.4, 14., 0.);
  let fibre = fibres(r, r.t, f * .8, 14., 2.3);
  let s1 = seen(f * 1.8, r.fx);
  let s2 = seen(f * .6, r.fx);
  look.albedo = m.albedo * (1. + .08 * broad.x + .08 * strand.x * s1 + .06 * fibre.x * s2);
  look.albedo = mix(look.albedo, m.accent, saturate((r.thick - 5.) * .10 + broad.x * .3) * .5);
  look.slope = (strand.yzw * .05 * s1 + fibre.yzw * .035 * s2) * saturate(m.relief * 33.);
  look.film = .6;
  let torn = smoothstep(.3, .7, r.wear + broad.x * .2);
  look.albedo = mix(look.albedo, vec3f(.62, .42, .26), torn * .6);
  look.rough = mix(m.roughness, .55, torn);
  return look;
}
