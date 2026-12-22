// Dense white plastic that lets light a little way in.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let broad = flow(r.p / 10., r.px / 10.);
  let turned = fibres(r, r.t, .3, 14., 0.);
  look.albedo = mix(m.albedo, m.accent, saturate(exp(-r.thick * .35) * .8));
  look.albedo *= 1. + .015 * broad.x;
  look.slope = turned.yzw * .006 * seen(.3, r.fx);
  look.rough = saturate(m.roughness * (1. + .10 * broad.x));
  return look;
}
