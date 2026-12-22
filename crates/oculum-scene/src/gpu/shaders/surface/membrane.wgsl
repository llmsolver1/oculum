// Thin wet sheet: soft folds, scattered fibres and a web of small vessels.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 13., r.px / 13.);
  let fold = flow(r.p / (f * 1.4) + broad.yzw * .25, r.px / (f * 1.4));
  let web = flow(r.p / (f * 1.9) + fold.yzw * .10 + 2., r.px / (f * 1.9));
  let twig = flow(r.p / (f * .7) + fold.yzw * .12 + 5., r.px / (f * .7));
  let fibre = fibres(r, r.t, .5, 14., 0.);
  let s1 = seen(f, r.px);
  look.albedo = m.albedo * (1. + .14 * broad.x + .09 * fold.x + .07 * fibre.x * seen(.5, r.px));
  look.albedo = mix(look.albedo, look.albedo * vec3f(.95, .72, .66), saturate(broad.x + .25) * .6);
  // Widths taper to nothing, so the web breaks into branches instead of closed rings.
  let thick = saturate(broad.x * 1.6 + fold.x * .7 + .25);
  let thin = saturate(fold.x * 1.8 - broad.x * .5 + .1);
  let vessels = line(web, .060 * thick, r.px / (f * 1.9)) * smoothstep(0., .3, thick)
    + line(twig, .075 * thin, r.px / (f * .7)) * .6 * smoothstep(0., .35, thin);
  look.albedo = mix(look.albedo, m.accent, saturate(vessels) * .62 * s1);
  let rise = m.relief / f;
  look.slope = fold.yzw * rise * 1.1 + twig.yzw * rise * .30 * s1 + fibre.yzw * .03 * seen(.5, r.px);
  look.film = .7;
  look.wet = m.wet * saturate(.9 + .4 * fold.x);
  stain(&look, r.wear * (.8 + .5 * broad.x));
  return look;
}
