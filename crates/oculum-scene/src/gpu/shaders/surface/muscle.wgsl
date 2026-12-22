// Long parallel bundles along the tangent with finer fibres inside and pale septa between them.
// `wear` is the share of white tendon sheet; it runs into the red along the same fibres.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 21., r.px / 21.);
  let mottle = flow(r.p / 6., r.px / 6.);
  let belly = fibres(r, r.t, f * 3.4, 80., 3.3);
  let bundle = fibres(r, r.t, f, 80., 0.);
  let strand = fibres(r, r.t, f * .36, 60., 1.7);
  let fine = fibres(r, r.t, f * .13, 60., 5.1);
  let s0 = seen(f * 2.8, r.fx);
  let s1 = seen(f * .8, r.fx);
  let s2 = seen(f * .30, r.fx);
  let s3 = seen(f * .11, r.fx);
  let gap = gaps(bundle, .30, .80) * s1;
  let slit = gaps(strand, .40, .90) * s2;

  // Crests are thin and pale, furrows deep and dark.
  var red = m.albedo * (1. + .20 * broad.x + .10 * mottle.x);
  red *= 1. + .44 * belly.x * s0 + .42 * bundle.x * s1 + .30 * strand.x * s2 + .22 * fine.x * s3;
  let pale = smoothstep(.15, .85, bundle.x * .7 * s1 + strand.x * .5 * s2 + belly.x * mix(.95, .40, s1) * s0);
  red = mix(red, m.accent, pale * (.20 + .14 * broad.x));
  red = mix(red, m.accent * .8, gap * saturate(.18 + .55 * mottle.x) + slit * .10);

  let white = vec3f(.575, .57, .555) * (1. + .20 * belly.x * s0 + .30 * bundle.x * s1 + .22 * strand.x * s2 + .15 * fine.x * s3);
  let ragged = .42 * bundle.x * s1 + .42 * belly.x * s0 + .22 * strand.x * s2 + .14 * broad.x;
  let share = smoothstep(.22, .80, r.wear + ragged * saturate(r.wear * 4.) * saturate((1. - r.wear) * 4.));
  look.albedo = mix(red, mix(white, vec3f(.42, .22, .18), gap * .45), share);

  let rise = m.relief / f;
  look.slope = (belly.yzw * 1.3 * s0 + bundle.yzw * 1.7 * s1 + strand.yzw * 1.0 * s2 + fine.yzw * .5 * s3) * rise;
  look.cavity = 1. - .34 * gap * (1. - .5 * share) - .12 * slit;
  look.film = .66;
  look.aniso = mix(.5, .72, share);
  look.sheen = mix(vec3f(.035, .018, .016), vec3f(.13, .14, .15), share) * (1. + .6 * bundle.x * s1);
  look.rough = saturate(m.roughness * (1. + .12 * mottle.x) - .05 * share);
  look.wet = m.wet * saturate(.82 + .4 * mottle.x);
  look.scatter = mix(m.scatter, vec3f(1.7, 1.3, .95), share);
  return look;
}
