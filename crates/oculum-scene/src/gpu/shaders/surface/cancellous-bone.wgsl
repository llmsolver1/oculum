// Sawn spongy bone. The struts are a real three-dimensional field: the view ray continues into
// the open spaces until it meets a strut or the marrow that fills them.
fn sponge(p: vec3f, px: f32, dense: f32) -> f32 {
  let bend = flow(p * .43, px * .43);
  let wide = blobs(p * .62 + bend.yzw * .10, px * .62).w;
  let small = blobs(p * 1.31 + vec3f(3.7, 1.9, 5.3) + bend.yzw * .07, px * 1.31).w;
  // Struts thin out and join in an uneven net; the rim is solid.
  return min(wide + .030, small * .62 + .125) + bend.x * .05 + dense;
}
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let q = r.p / f;
  let px = r.px / f;
  let broad = flow(r.p / 11., r.px / 11.);
  let rim = smoothstep(.42, .72, r.wear + broad.x * .10);
  let dense = rim * .9 + smoothstep(.0, .42, r.wear) * .11 + broad.x * .05;
  let top = sponge(q, px, dense);
  let soft = max(px * .5, .03);
  let bone = smoothstep(-soft, soft, top);
  let detailed = seen(.55, px);

  // Follow the ray down into the space.
  var fall = 0.;
  var hit = 0.;
  let down = -r.view / max(dot(r.view, r.n), .35);
  let deepest = .95;
  if (bone < .99 && detailed > .02) {
    var last = top;
    for (var i = 1; i <= MARROW_STEPS; i++) {
      let s = f32(i) / f32(MARROW_STEPS) * deepest;
      let d = sponge(q + down * s, px, dense);
      if (d > 0.) {
        hit = 1.;
        fall = s - deepest / f32(MARROW_STEPS) * d / max(d - last, 1e-3);
        break;
      }
      last = d;
      fall = s;
    }
  }
  let grain = flow(r.p / .38, r.px / .38);
  let saw = fibres(r, r.t, .30, 14., 0.);
  var cut_face = mix(m.albedo, m.albedo * vec3f(1.12, 1.14, 1.16), rim);
  cut_face *= 1. + .07 * grain.x * seen(.38, r.px) + .06 * saw.x * seen(.30, r.px);
  cut_face = mix(cut_face, cut_face * vec3f(.95, .66, .54), saturate(.30 + broad.x * .9) * (1. - rim) * .8);
  let shade = exp(-fall * 1.5);
  let wall = m.albedo * vec3f(.86, .60, .46) * shade;
  let marrow = m.accent * (1. + .5 * grain.x);
  let level_of = .34 + .30 * flow(q * .31 + 2.1, px * .31).x;
  let filled = max(1. - hit, smoothstep(level_of - .10, level_of + .16, fall));
  let inside = mix(wall, marrow, filled);
  look.albedo = mix(inside, cut_face, bone);
  // Seen from far away the net becomes an even tint.
  let mean = mix(m.albedo * .62 + m.accent * .38, cut_face, saturate(rim + .12));
  look.albedo = mix(mean, look.albedo, detailed);

  if (detailed > .02) {
    // The walls of the spaces turn the light; the sawn face itself is flat.
    let e = .07;
    let s = vec2f(sponge(q + r.t * e, px, dense), sponge(q + r.b * e, px, dense)) - top;
    let edge = (1. - smoothstep(0., .13, abs(top - .02))) * detailed;
    look.slope = (r.t * s.x + r.b * s.y) / e * edge * .85;
  }
  look.slope += saw.yzw * .022 * seen(.30, r.px) * bone;
  look.cavity = mix(1., mix(mix(.62, .42, saturate(fall)), 1., bone), detailed);
  look.wet = mix(1., m.wet * (.55 + .3 * grain.x), bone);
  look.rough = mix(.32, m.roughness, bone);
  look.film = mix(.8, .5, bone);
  return look;
}
