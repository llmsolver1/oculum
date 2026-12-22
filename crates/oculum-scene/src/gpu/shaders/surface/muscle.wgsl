// Bundles along the fibres with pale gaps between them, and finer fibres inside each bundle.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 17., r.px / 17.);
  let mottle = flow(r.p / 5.5, r.px / 5.5);
  let belly = fibres(r, r.t, f * 4.2, 40., 3.3);
  let bundle = fibres(r, r.t, f, 60., 0.);
  let strand = fibres(r, r.t, f * .42, 60., 1.7);
  let fine = fibres(r, r.t, f * .14, 60., 5.1);
  let s0 = seen(f * 3.4, r.px);
  let s1 = seen(f * .8, r.px);
  let s2 = seen(f * .34, r.px);
  let s3 = seen(f * .12, r.px);
  let gap = gaps(bundle, .28, .78) * s1;
  let slit = gaps(strand, .40, .90) * s2;
  look.albedo = m.albedo * (1. + .24 * broad.x + .16 * mottle.x);
  look.albedo *= 1. + .22 * belly.x * s0 + .26 * bundle.x * s1 + .24 * strand.x * s2 + .20 * fine.x * s3;
  // Connective tissue in the gaps, thicker in some places than in others.
  look.albedo = mix(look.albedo, m.accent, gap * saturate(.30 + .55 * mottle.x) + slit * .16);
  // A thin sheet of fascia lies over parts of the belly.
  let sheet = smoothstep(.05, .6, broad.x + .35 * mottle.x) * .13;
  look.albedo = mix(look.albedo, m.accent, sheet);
  let rise = m.relief / f;
  look.slope = belly.yzw * rise * .9 * s0 + bundle.yzw * rise * 1.7 * s1 + strand.yzw * rise * 1.1 * s2 + fine.yzw * rise * .55 * s3;
  look.cavity = 1. - .40 * gap - .14 * slit;
  look.film = .62;
  look.aniso = .45;
  look.rough = saturate(m.roughness * (1. + .15 * mottle.x));
  look.wet = m.wet * saturate(.80 + .5 * mottle.x);
  stain(&look, r.wear * (.8 + .5 * mottle.x));
  return look;
}
