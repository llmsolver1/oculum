// Parallel glossy fibres with a fine crimp that shows as bands across them.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 11., r.px / 11.);
  let strand = fibres(r, r.t, f * 3., 14., 0.);
  let fibre = fibres(r, r.t, f, 14., 2.3);
  let fine = fibres(r, r.t, f * .4, 14., 7.7);
  let crimp = fibres(r, r.b, f * 2.6, 5., 3.1);
  let s1 = seen(f * 2., r.px);
  let s2 = seen(f * .8, r.px);
  let s3 = seen(f * .35, r.px);
  let s4 = seen(f * 1.6, r.px);
  look.albedo = m.albedo * (1. + .09 * broad.x + .07 * strand.x * s1 + .09 * fibre.x * s2 + .07 * fine.x * s3 + .045 * crimp.x * s4);
  look.albedo = mix(look.albedo, m.accent, line(strand, .07, r.px / (f * 3.)) * .45 * s1);
  look.albedo = mix(look.albedo, look.albedo * vec3f(1., .82, .76), saturate(broad.x + .1) * .35);
  let rise = m.relief / f;
  look.slope = strand.yzw * rise * .55 * s1 + fibre.yzw * rise * 1.0 * s2 + fine.yzw * rise * .5 * s3
    + crimp.yzw * rise * .8 * s4;
  look.cavity = 1. - .16 * exp(-abs(strand.x) * 6.) * s1;
  look.film = .7;
  look.aniso = .0;
  look.wet = m.wet * saturate(.9 + .4 * broad.x);
  stain(&look, r.wear * (.8 + .5 * broad.x));
  return look;
}
