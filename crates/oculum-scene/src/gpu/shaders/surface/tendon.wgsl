// Parallel pearly fibres in flat bundles, with a fine crimp that shows as soft bands across them.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 13., r.px / 13.);
  // Four sizes, so fibres show at any distance.
  let band = fibres(r, r.t, f * 9., 40., 4.9);
  let strand = fibres(r, r.t, f * 3.2, 60., 0.);
  let fibre = fibres(r, r.t, f, 60., 2.3);
  let fine = fibres(r, r.t, f * .4, 60., 7.7);
  let crimp = fibres(r, r.b, f * 4., 5., 3.1);
  let s0 = seen(f * 7., r.px);
  let s1 = seen(f * 2.6, r.px);
  let s2 = seen(f * .8, r.px);
  let s3 = seen(f * .35, r.px);
  let s4 = seen(f * 2.4, r.px);
  let gap = gaps(strand, .35, .85) * s1;
  let wide = gaps(band, .30, .85) * s0;
  look.albedo = m.albedo * (1. + .07 * broad.x + .11 * band.x * s0 + .11 * strand.x * s1 + .11 * fibre.x * s2 + .08 * fine.x * s3 + .04 * crimp.x * s4);
  // Red-brown loose tissue lies in the furrows and in thin patches on top.
  look.albedo = mix(look.albedo, m.accent, gap * .42 + wide * .34);
  look.albedo = mix(look.albedo, look.albedo * vec3f(.98, .80, .73), saturate(broad.x * 1.1 + .12) * .45);
  // A thin leaflet lets the dark blood and muscle behind it through.
  look.albedo = mix(look.albedo, look.albedo * mix(vec3f(1.), m.accent * 1.5, .75), exp(-r.thick * 1.1) * .55 * (1. - .5 * saturate(strand.x + broad.x)));
  let rise = m.relief / f;
  look.slope = band.yzw * rise * 1.0 * s0 + strand.yzw * rise * 1.0 * s1 + fibre.yzw * rise * 1.1 * s2 + fine.yzw * rise * .5 * s3
    + crimp.yzw * rise * .28 * s4;
  look.cavity = 1. - .24 * gap - .18 * wide;
  look.film = .75;
  look.aniso = .7;
  // Aligned fibres shine like silk, brighter towards the edge of the form.
  look.sheen = vec3f(.115, .125, .135) * (1. + .5 * strand.x * s1 + .4 * band.x * s0);
  look.wet = m.wet * saturate(.9 + .5 * broad.x);
  stain(&look, r.wear * (.8 + .5 * broad.x));
  return look;
}
