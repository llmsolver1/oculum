// Cut heart wall: soft and dense, with short fine strokes along the tangent that come and go.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 14., r.px / 14.);
  let mottle = flow(r.p / 4.3 + broad.yzw * .2, r.px / 4.3);
  let stroke = fibres(r, r.t, f, 7., 0.);
  let hair = fibres(r, r.t, f * .42, 13., 2.9);
  let s1 = seen(f * .8, r.fx);
  let s2 = seen(f * .36, r.fx);
  let here = smoothstep(-.35, .55, mottle.x + broad.x * .8);
  look.albedo = m.albedo * (1. + .16 * broad.x + .13 * mottle.x);
  look.albedo *= 1. + (.20 * stroke.x * s1 + .20 * hair.x * s2) * mix(.45, 1., here);
  let light = smoothstep(.20, .85, stroke.x * .75 * s1 + hair.x * .55 * s2);
  look.albedo = mix(look.albedo, m.accent, light * here * .42);
  let rise = m.relief / f;
  look.slope = stroke.yzw * rise * s1 + hair.yzw * rise * .55 * s2 + mottle.yzw * .035;
  look.cavity = 1. - .14 * gaps(stroke, .3, .9) * s1;
  look.film = .5;
  look.wet = m.wet * saturate(.7 + .6 * mottle.x);
  stain(&look, r.wear * (.8 + .5 * mottle.x));
  return look;
}
