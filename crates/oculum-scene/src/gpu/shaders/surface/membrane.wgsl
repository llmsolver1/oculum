// Thin wet sheet: soft folds, fibres that shine through and a web of small vessels.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 13., r.px / 13.);
  let fold = flow(r.p / (f * 1.4) + broad.yzw * .25, r.px / (f * 1.4));
  let web = mixed(flow(r.p / (f * 2.3) + fold.yzw * .07 + 2., r.px / (f * 2.3)), fold, .30);
  let twig = mixed(flow(r.p / (f * .8) + fold.yzw * .08 + 5., r.px / (f * .8)), fold, .55);
  let strand = fibres(r, r.t, .9, 40., 1.3);
  let fibre = fibres(r, r.t, .34, 40., 4.1);
  let s1 = seen(f, r.px);
  let s2 = seen(.8, r.px);
  let s3 = seen(.32, r.px);
  look.albedo = m.albedo * (1. + .12 * broad.x + .07 * fold.x + .10 * strand.x * s2 + .08 * fibre.x * s3);
  look.albedo = mix(look.albedo, look.albedo * vec3f(.95, .72, .66), saturate(broad.x + .25) * .55);
  // Fibre bundles of the sheet are paler than what lies under it.
  look.albedo = mix(look.albedo, vec3f(.74, .62, .54), saturate(strand.x * 1.2 - .1) * .28 * s2);
  // Widths taper to nothing, so the web breaks into branches instead of closed rings.
  let thick = saturate(broad.x * 1.6 + .30);
  let thin = saturate(broad.x * -1.2 + fold.x * .8 + .15);
  let vessels = line(web, .050 * thick, r.px / (f * 2.3)) * smoothstep(0., .3, thick)
    + line(twig, .060 * thin, r.px / (f * .8)) * .5 * smoothstep(0., .35, thin);
  look.albedo = mix(look.albedo, m.accent, saturate(vessels) * .58 * s1);
  let rise = m.relief / f;
  look.slope = fold.yzw * rise * 1.1 + strand.yzw * .045 * s2 + fibre.yzw * .03 * s3;
  look.film = .75;
  look.aniso = .3;
  look.wet = m.wet * saturate(.9 + .4 * fold.x);
  stain(&look, r.wear * (.8 + .5 * broad.x));
  return look;
}
