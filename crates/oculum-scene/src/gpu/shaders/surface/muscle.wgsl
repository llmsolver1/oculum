// Bundles along the fibres, separated by pale septa, with finer fibres inside each bundle.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 17., r.px / 17.);
  let mottle = flow(r.p / 5.5, r.px / 5.5);
  let bundle = fibres(r, r.t, f, 12., 0.);
  let part_ = fibres(r, r.t, f * .36, 14., 1.7);
  let fine = fibres(r, r.t, f * .13, 14., 5.1);
  let s1 = seen(f * .8, r.px);
  let s2 = seen(f * .30, r.px);
  let s3 = seen(f * .12, r.px);
  let septum = line(bundle, .085, r.px / f) * s1;
  let groove = exp(-abs(bundle.x) * 3.2);
  look.albedo = m.albedo * (1. + .22 * broad.x + .20 * mottle.x);
  look.albedo = mix(look.albedo, look.albedo * vec3f(1.45, 1.9, 1.8), saturate(bundle.x * .5 + .25) * .35 * s1);
  look.albedo *= 1. + .20 * part_.x * s2 + .16 * fine.x * s3;
  look.albedo = mix(look.albedo, m.accent, septum * saturate(.42 + .35 * mottle.x));
  // A thin sheet of fascia lies over parts of the belly.
  let sheet = smoothstep(.05, .55, broad.x + .35 * mottle.x) * .22;
  look.albedo = mix(look.albedo, m.accent, sheet);
  let rise = m.relief / f;
  look.slope = bundle.yzw * sign(bundle.x) * groove * rise * 2.6 * s1
    + part_.yzw * rise * .55 * s2 + fine.yzw * rise * .30 * s3;
  look.cavity = 1. - .34 * exp(-abs(bundle.x) * 7.) * s1;
  look.film = .55;
  look.rough = saturate(m.roughness * (1. + .15 * mottle.x));
  look.wet = m.wet * saturate(.85 + .4 * mottle.x);
  stain(&look, r.wear * (.8 + .5 * mottle.x));
  return look;
}
