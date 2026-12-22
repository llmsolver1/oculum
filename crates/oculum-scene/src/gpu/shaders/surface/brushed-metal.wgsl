// Fine grain along the tangent; the highlight stretches across it.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let broad = flow(r.p / 12., r.px / 12.);
  let grain = fibres(r, r.t, .26, 14., 0.);
  let fine = fibres(r, r.t, .10, 14., 3.);
  look.rough = saturate(m.roughness * (1. + .14 * broad.x + .22 * grain.x * seen(.26, r.px)));
  look.albedo *= 1. + .05 * grain.x * seen(.26, r.px) + .04 * fine.x * seen(.10, r.px);
  look.slope = grain.yzw * .010 * seen(.26, r.px) + fine.yzw * .008 * seen(.10, r.px);
  look.aniso = .72;
  look.metal *= 1. - saturate(r.wear * .9);
  stain(&look, r.wear);
  return look;
}
