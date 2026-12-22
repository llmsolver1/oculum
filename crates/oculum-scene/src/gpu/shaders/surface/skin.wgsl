// Pores, a net of fine creases, uneven colour and faint veins below.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 26., r.px / 26.);
  let mottle = flow(r.p / 7. + broad.yzw * .1, r.px / 7.);
  let speck = flow(r.p / 1.9, r.px / 1.9);
  let bend = flow(r.p / (f * 2.5), r.px / (f * 2.5));
  let crease = cells(r.p / (f * 1.25) + bend.yzw * .16, r.px / (f * 1.25));
  let fine = cells(r.p / (f * .5) + 2.7, r.px / (f * .5));
  let pore = blobs(r.p / (f * 1.5) + 1.3, r.px / (f * 1.5));
  let s1 = seen(f, r.px);
  let s2 = seen(f * .4, r.px);
  let pores = (1. - smoothstep(.04, .15, pore.x)) * step(.35, pore.y) * seen(f * .6, r.px);
  look.albedo = m.albedo * (1. + .07 * broad.x + .05 * speck.x);
  look.albedo = mix(look.albedo, m.accent, saturate(.15 + .30 * mottle.x + .22 * broad.x + .16 * speck.x) * .55);
  // Freckles and small warm marks.
  let mark = blobs(r.p / 4.3 + 6.1, r.px / 4.3);
  look.albedo = mix(look.albedo, look.albedo * vec3f(.80, .62, .50), (1. - smoothstep(.05, .16 + .14 * mark.z, mark.x)) * step(.70, mark.y) * .55);
  look.albedo = mix(look.albedo, look.albedo * vec3f(1.05, 1.0, .82), saturate(broad.x) * .4);
  let vein = mixed(flow(r.p / 21. + mottle.yzw * .05 + 4., r.px / 21.), broad, .5);
  look.albedo = mix(look.albedo, look.albedo * vec3f(.74, .86, .98), (1. - smoothstep(0., .075, abs(vein.x))) * .28);
  look.albedo *= 1. - .22 * pores;
  let rise = m.relief / f;
  look.slope = crease.yzw * exp(-crease.x * 7.) * rise * 2.6 * s1 + fine.yzw * exp(-fine.x * 7.) * rise * 1.5 * s2
    + speck.yzw * rise * .18;
  look.cavity = 1. - .45 * pores - .26 * exp(-crease.x * 13.) * s1 - .12 * exp(-fine.x * 13.) * s2;
  look.rough = saturate(m.roughness * (1. + .14 * mottle.x) - .05 * exp(-crease.x * 7.) * s1);
  // Nearly dry, with patches of moisture next to a wound, which `wear` marks.
  look.film = .8;
  look.wet = max(m.wet, .5 * smoothstep(.02, .35, r.wear)) * saturate(.75 + .7 * mottle.x + .4 * speck.x);
  look.sheen = vec3f(.045, .032, .028);
  stain(&look, smoothstep(.45, .8, r.wear + .25 * mottle.x));
  return look;
}
