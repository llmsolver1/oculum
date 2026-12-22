// Parallel glossy fibres with a fine crimp that shows as soft bands across them.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 11., r.px / 11.);
  let strand = fibres(r, r.t, f * 3., 60., 0.);
  let fibre = fibres(r, r.t, f, 60., 2.3);
  let fine = fibres(r, r.t, f * .4, 60., 7.7);
  let crimp = fibres(r, r.b, f * 3.2, 5., 3.1);
  let s1 = seen(f * 2., r.px);
  let s2 = seen(f * .8, r.px);
  let s3 = seen(f * .35, r.px);
  let s4 = seen(f * 1.6, r.px);
  let gap = gaps(strand, .35, .85) * s1;
  look.albedo = m.albedo * (1. + .08 * broad.x + .09 * strand.x * s1 + .10 * fibre.x * s2 + .08 * fine.x * s3 + .035 * crimp.x * s4);
  look.albedo = mix(look.albedo, m.accent, gap * .45);
  look.albedo = mix(look.albedo, look.albedo * vec3f(1., .82, .76), saturate(broad.x + .1) * .35);
  let rise = m.relief / f;
  look.slope = strand.yzw * rise * .9 * s1 + fibre.yzw * rise * 1.1 * s2 + fine.yzw * rise * .5 * s3
    + crimp.yzw * rise * .22 * s4;
  look.cavity = 1. - .22 * gap;
  look.film = .7;
  look.aniso = .65;
  look.wet = m.wet * saturate(.9 + .4 * broad.x);
  stain(&look, r.wear * (.8 + .5 * broad.x));
  return look;
}
