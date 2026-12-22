// Fine pores, faint streaks along the shaft and a few larger openings for vessels.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 14., r.px / 14.);
  let mottle = flow(r.p / 4.2 + broad.yzw * .12, r.px / 4.2);
  let streak = fibres(r, r.t, f * .34, 14., 0.);
  let pore = blobs(r.p / (f * .8) + mottle.yzw * .05, r.px / (f * .8));
  let hole = blobs(r.p / (f * 6.), r.px / (f * 6.));
  let pores = (1. - smoothstep(.07, .20 + .10 * pore.z, pore.x)) * step(.42, pore.y) * seen(f * .5, r.px);
  let openings = (1. - smoothstep(.030, .075, hole.x)) * step(.72, hole.y) * seen(f * .8, r.px);
  look.albedo = mix(m.albedo, m.albedo * vec3f(1.10, 1.08, 1.05), saturate(.5 + broad.x));
  look.albedo = mix(look.albedo, look.albedo * vec3f(.93, .80, .68), saturate(mottle.x * 1.2 + .15) * .55);
  look.albedo *= 1. + .055 * streak.x * seen(f * .34, r.px);
  look.albedo = mix(look.albedo, m.accent, pores * .55 + openings * .9);
  // Bone near a joint or a cut keeps a pink stain.
  look.albedo = mix(look.albedo, look.albedo * vec3f(1., .72, .62), saturate(mottle.x - .1) * .5 * m.wet);
  look.slope = (streak.yzw * .035 * seen(f * .34, r.px) + mottle.yzw * .03) * saturate(m.relief * 25.);
  look.cavity = 1. - .55 * pores - .8 * openings;
  look.rough = saturate(m.roughness * (1. + .18 * mottle.x));
  look.wet = m.wet * saturate(.75 + .5 * broad.x);
  stain(&look, r.wear * 1.2 - .2 + .3 * mottle.x * r.wear);
  return look;
}
