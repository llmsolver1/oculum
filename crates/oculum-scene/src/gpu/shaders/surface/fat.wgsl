// Soft rounded lobules that press against each other, glossy, with deeper colour between them.
// Height of a union of balls of different size, and its slope along the surface.
fn mounds(r: Rest, p: vec3f, px: f32) -> vec4f {
  let e = .14;
  let h = -blobs(p, px).w;
  let s = vec2f(-blobs(p + r.qt * e, px).w, -blobs(p + r.qb * e, px).w) - h;
  return vec4f(h, (r.t * s.x + r.b * s.y) / e);
}
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 15., r.px / 15.);
  // Lobules never stretch with the flap: they are placed in the frame of the joint.
  let bend = flow(r.q / (f * 1.9), r.qx / (f * 1.9));
  let big = mounds(r, r.q / f + bend.yzw * .13, r.qx / f);
  let small = mounds(r, r.q / (f * .47) + bend.yzw * .2 + 3.3, r.qx / (f * .47));
  let s1 = seen(f * .8, r.qx);
  let s2 = seen(f * .36, r.qx);
  let rise = m.relief / f;
  look.slope = big.yzw * rise * 2.6 * s1 + small.yzw * rise * 1.5 * s2;
  let valley = (1. - smoothstep(-.12, .22, big.x)) * s1;
  let fold = (1. - smoothstep(-.10, .16, small.x)) * s2;
  look.cavity = 1. - .30 * valley - .12 * fold;
  // Light crosses the lobules: crests are pale, valleys glow orange rather than going dark.
  look.albedo = m.albedo * (1. + .10 * broad.x) * mix(vec3f(.98, .94, .84), vec3f(1.05, 1.10, 1.28), smoothstep(.05, .55, big.x) * s1);
  look.albedo = mix(look.albedo, m.albedo * vec3f(.95, .78, .55), valley * .55 + fold * .25);
  // Thin septa in some of the valleys, and patches coloured by capillaries.
  look.albedo = mix(look.albedo, m.accent, (1. - smoothstep(.0, .06, abs(big.x + .04))) * saturate(bend.x * 1.5) * .45 * s1);
  look.albedo = mix(look.albedo, look.albedo * vec3f(1., .76, .58), saturate(bend.x * .7 + broad.x * .8) * .38);
  look.film = .9;
  look.wet = m.wet;
  stain(&look, r.wear * (.7 + .6 * broad.x + .5 * valley));
  return look;
}
