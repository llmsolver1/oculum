// Rounded lobules with thin septa between them.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 15., r.px / 15.);
  let bend = flow(r.p / (f * 1.7), r.px / (f * 1.7));
  let q = r.p / f + bend.yzw * .16;
  let lobule = cells(q, r.px / f);
  let tone = blobs(q, r.px / f);
  let q2 = r.p / (f * .43) + bend.yzw * .2 + 3.3;
  let small = cells(q2, r.px / (f * .43));
  let fine = flow(r.p / .5, r.px / .5);
  let s1 = seen(f * .8, r.px);
  let s2 = seen(f * .34, r.px);
  let rise = m.relief / f;
  let round1 = exp(-lobule.x * 5.5);
  let round2 = exp(-small.x * 6.);
  look.slope = lobule.yzw * round1 * rise * 4.4 * s1 + small.yzw * round2 * rise * 1.7 * s2 + fine.yzw * .02 * seen(.5, r.px);
  look.cavity = 1. - .42 * exp(-lobule.x * 11.) * s1 - .16 * exp(-small.x * 11.) * s2;
  look.albedo = m.albedo * mix(vec3f(.92, .84, .66), vec3f(1.08, 1.10, 1.18), tone.y);
  look.albedo *= 1. + .12 * broad.x + .05 * fine.x;
  look.albedo = mix(look.albedo, m.accent, (1. - smoothstep(.015, .085, lobule.x)) * .55 * s1);
  // Capillaries give patches an orange cast.
  look.albedo = mix(look.albedo, look.albedo * vec3f(1., .72, .5), saturate(bend.x + broad.x * .6) * .5);
  look.film = .75;
  look.wet = m.wet;
  stain(&look, r.wear * (.7 + .6 * broad.x) + (1. - smoothstep(0., .10, lobule.x)) * r.wear * .5);
  return look;
}
