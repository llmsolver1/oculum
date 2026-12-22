// A body of fresh blood: opaque, deep and heavy. Broad slow swells and darker threads travel along
// the tangent; ripples rise only where it flows fast.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let s = slide(r);
  let fast = smoothstep(90., 260., r.pace);
  let swell = stream(r, s, f * 1.5, 0.);
  let thread = streaks(r, s, f * .5, 4.3);
  let s1 = seen(f * 1.2, r.px);
  let s2 = seen(f * .4, r.px);
  look.slope = (swell.yzw * 1.05 * s1 + thread.yzw * mix(.05, .13, fast) * s2) * m.relief / f;
  if (fast > 0.) {
    let ripple = stream(r, s, f * .30, 8.1);
    look.slope += ripple.yzw * .10 * fast * seen(f * .25, r.px) * smoothstep(-.2, .5, swell.x) * m.relief / f;
  }
  // The eye looks into the crests and past the troughs. Towards the rim it looks through ever more
  // blood, so that gets dark; only a thin sheet lets light through.
  let slant = saturate(dot(r.n, r.view));
  let rim = pow(1. - slant, 1.7);
  look.albedo = m.albedo * (1. + .30 * swell.x * s1 + .40 * thread.x * s2);
  look.albedo = mix(look.albedo, m.accent, saturate(exp(-r.thick * .8) * .45 + .10 * saturate(swell.x)) * (1. - rim));
  look.albedo *= 1. - .62 * rim;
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
  look.calm = 1.;
  return look;
}
