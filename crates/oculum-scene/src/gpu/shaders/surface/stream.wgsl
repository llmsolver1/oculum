// A pattern that travels along the tangent by `flow` mm. For `blood.wgsl` and `fluid.wgsl`.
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
