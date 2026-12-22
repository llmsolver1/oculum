// A body of fresh blood: opaque, deep and glossy, with slow swells and finer ripples that travel
// along the tangent.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let s = slide(r);
  let swell = stream(r, s, f, 0.);
  let fold = stream(r, s, f * .44, 4.3);
  let ripple = stream(r, s, f * .17, 8.1);
  let s1 = seen(f * .8, r.px);
  let s2 = seen(f * .36, r.px);
  let s3 = seen(f * .15, r.px);
  look.slope = (swell.yzw * s1 + fold.yzw * .20 * s2 + ripple.yzw * .035 * s3) * m.relief / f;
  // Light gets a little way in: thin edges and crests glow, the depth is dark.
  let edge = pow(1. - saturate(dot(r.n, r.view)), 2.5);
  let thin = exp(-r.thick * .8);
  look.albedo = m.albedo * (1. + .22 * swell.x + .10 * fold.x);
  look.albedo = mix(look.albedo, m.accent, saturate(edge * .55 + thin * .45 + .10 * saturate(swell.x)));
  // Foam and fast streaks where a valve has just opened.
  if (r.wear > .01) {
    let line = streaks(r, s, f * .22, 2.2);
    let froth = blobs((r.p - r.t * select(s.b, s.a, s.wa > s.wb)) / (f * .16), r.px / (f * .16));
    let reach = r.wear * 1.5 - .9;
    let foam = smoothstep(.0, .5, line.x * .8 + reach) * mix(1., smoothstep(.55, .25, froth.x), .5 * seen(f * .1, r.px));
    look.albedo = mix(look.albedo, mix(m.accent, vec3f(.86, .52, .47), .62), foam * .75);
    look.rough = mix(look.rough, .42, foam);
    look.slope += line.yzw * .05 * r.wear;
  }
  look.film = 1.;
  return look;
}
