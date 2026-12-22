// Mirror finish with a trace of fine polishing marks.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let broad = flow(r.p / 9., r.px / 9.);
  let mark = fibres(r, r.t, .35, 14., 0.);
  look.rough = saturate(m.roughness * (1. + .25 * broad.x + .15 * mark.x * seen(.35, r.px)));
  look.slope = mark.yzw * .0016 * seen(.35, r.px);
  stain(&look, r.wear);
  look.metal *= 1. - saturate(r.wear * .9);
  return look;
}
