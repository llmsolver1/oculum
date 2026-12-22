// Heart valve leaflet: thin ivory sheet, darker where blood shows through, with fibres along the
// tangent. `wear` is the firm band at the ring.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 7., r.px / 7.);
  let fold = fibres(r, r.t, f * 7., 12., 4.9);
  let strand = fibres(r, r.t, f * 2.2, 40., 0.);
  let fibre = fibres(r, r.t, f * .7, 40., 2.3);
  let s0 = seen(f * 5., r.px);
  let s1 = seen(f * 1.8, r.px);
  let s2 = seen(f * .6, r.px);
  look.albedo = m.albedo * (1. + .10 * broad.x + .13 * fold.x * s0 + .11 * strand.x * s1 + .08 * fibre.x * s2);
  let sheer = exp(-r.thick * .9) * (1. - r.wear) * saturate(.62 - .45 * fold.x * s0 - .25 * strand.x * s1);
  look.albedo = mix(look.albedo, m.accent, sheer);
  look.albedo = mix(look.albedo, m.albedo * vec3f(1.16, 1.15, 1.10) * (1. + .06 * strand.x * s1), saturate(r.wear));
  let rise = m.relief / f;
  look.slope = (fold.yzw * 2.4 * s0 + strand.yzw * 1.2 * s1 + fibre.yzw * .7 * s2) * rise * (1. - .5 * r.wear);
  look.film = .75;
  look.aniso = .4;
  look.sheen = vec3f(.07, .065, .06);
  look.wet = m.wet * saturate(.9 + .4 * broad.x);
  return look;
}
