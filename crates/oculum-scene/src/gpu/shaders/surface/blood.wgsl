// A body of fresh blood: opaque, deep and glossy, with slow swells and finer ripples that travel
// along the tangent.
struct Slide { a: f32, b: f32, wa: f32, wb: f32 };
// Two copies of the pattern slide over one period each, half a period apart, and each fades out
// before it jumps back. So nothing stretches and nothing snaps, however long it flows, and the
// surface rests when the flow does.
fn slide(r: Rest) -> Slide {
  // Neighbouring places jump back at different moments; the offset varies slowly, or it would
  // bend the pattern.
  let phase = r.flow / FLOW_PERIOD + .22 * dot(sin(r.p.zxy * vec3f(.021, .017, .026) + vec3f(0., 1.7, 4.1)), vec3f(.5));
  let a = fract(phase);
  let b = fract(phase + .5);
  let wa = 1. - abs(a * 2. - 1.);
  let k = 1. / sqrt(wa * wa + (1. - wa) * (1. - wa));
  return Slide((a - .5) * FLOW_PERIOD, (b - .5) * FLOW_PERIOD, wa * k, (1. - wa) * k);
}
fn stream(r: Rest, s: Slide, feature: f32, seed: f32) -> vec4f {
  let px = r.px / feature;
  return flow((r.p - r.t * s.a) / feature + seed, px) * s.wa + flow((r.p - r.t * s.b) / feature + seed + 11.3, px) * s.wb;
}
// The same drawn out along the stream.
fn streaks(r: Rest, s: Slide, feature: f32, seed: f32) -> vec4f {
  var one = r;
  one.p = r.p - r.t * s.a;
  var two = r;
  two.p = r.p - r.t * s.b;
  return fibres(one, r.t, feature, 9., seed) * s.wa + fibres(two, r.t, feature, 9., seed + 6.1) * s.wb;
}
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
