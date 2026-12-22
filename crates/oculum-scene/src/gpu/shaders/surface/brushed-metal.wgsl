// Grain along the tangent at three sizes, faint smears from handling; the highlight stretches
// across the grain.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let broad = flow(r.p / 12., r.px / 12.);
  let smear = flow(r.p / 5. + broad.yzw * .3 + 2., r.px / 5.);
  let coarse = fibres(r, r.t, 1.1, 40., 1.);
  let grain = fibres(r, r.t, .26, 40., 0.);
  let fine = fibres(r, r.t, .10, 40., 3.);
  let s1 = seen(1., r.px);
  let s2 = seen(.26, r.px);
  let s3 = seen(.10, r.px);
  look.rough = saturate(m.roughness * (1. + .20 * broad.x + .22 * smear.x + .16 * coarse.x * s1 + .22 * grain.x * s2));
  look.albedo *= 1. - .10 * saturate(smear.x * 1.5) + .09 * coarse.x * s1 + .09 * grain.x * s2 + .05 * fine.x * s3;
  look.slope = coarse.yzw * .012 * s1 + grain.yzw * .012 * s2 + fine.yzw * .008 * s3;
  look.aniso = .72;
  look.metal *= 1. - saturate(r.wear * .9);
  stain(&look, r.wear);
  return look;
}
