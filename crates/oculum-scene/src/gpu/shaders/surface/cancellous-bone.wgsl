// Sawn spongy bone. The struts are a real three-dimensional field: the view ray continues into
// the open spaces until it meets a strut or the marrow that fills them.
fn sponge(p: vec3f, px: f32, dense: f32) -> f32 {
  let bend = flow(p * .40, px * .40);
  let main = blobs(p + bend.yzw * .16, px).w;
  let pits = blobs(p * 2.3 + vec3f(3.7, 1.9, 5.3) + bend.yzw * .2, px * 2.3).w;
  // Struts are thin plates and rods between rounded spaces; small pits pierce the plates.
  return min(main - .085, pits * .43 + .15) + bend.x * .07 + dense;
}
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let q = r.p / f;
  let px = r.px / f;
  let broad = flow(r.p / 11., r.px / 11.);
  let tone = flow(r.p / 3.1 + broad.yzw * .2, r.px / 3.1);
  // Dense towards the cortex, solid at the rim.
  let rim = smoothstep(.60, .84, r.wear + broad.x * .07 + tone.x * .05);
  let dense = rim * .9 + smoothstep(.05, .62, r.wear) * .13 + broad.x * .045;
  let top = sponge(q, px, dense);
  let soft = max(px * .5, .035);
  let bone = smoothstep(-soft, soft, top);
  let detailed = seen(.62, px);

  // Follow the ray down into the space.
  var fall = 0.;
  var hit = 0.;
  let down = -r.view / max(dot(r.view, r.n), .35);
  let deepest = 1.15;
  if (bone < .99 && detailed > .02) {
    var last = top;
    for (var i = 1; i <= MARROW_STEPS; i++) {
      let s = f32(i) / f32(MARROW_STEPS) * deepest;
      let d = sponge(q + down * s, px, dense);
      if (d > 0.) {
        hit = 1.;
        fall = s - deepest / f32(MARROW_STEPS) * saturate(d / max(d - last, 1e-3));
        break;
      }
      last = d;
      fall = s;
    }
  }
  let speck = flow(r.p / .7, r.px / .7);
  let saw = fibres(r, r.t, .34, 18., 0.);
  var cut_face = mix(m.albedo, m.albedo * vec3f(1.06, 1.08, 1.12), rim);
  cut_face *= 1. + .05 * speck.x + .05 * saw.x * seen(.34, r.px);
  // Blood is smeared over the struts, less over the dense rim.
  cut_face = mix(cut_face, vec3f(.62, .25, .15), saturate(.30 + tone.x * .5 + broad.x * .5) * (1. - rim * .85) * .62);
  let wall = mix(m.albedo, vec3f(.70, .36, .22), .45) * exp(-fall * 1.1);
  // Red marrow with islands of fat.
  let fatty = smoothstep(.0, .55, tone.x + broad.x * .7);
  let marrow = mix(m.accent * (1. + .45 * speck.x), vec3f(.50, .26, .085), fatty * .62);
  let level_of = .42 + .34 * flow(q * .31 + 2.1, px * .31).x;
  let filled = max(1. - hit, smoothstep(level_of - .08, level_of + .14, fall));
  look.albedo = mix(mix(wall, marrow, filled), cut_face, bone);
  // Seen from far away the net becomes an even tint.
  let mean = mix(mix(m.albedo, marrow, .52), cut_face, saturate(rim + .08));
  look.albedo = mix(mean, look.albedo, detailed);

  if (detailed > .02) {
    // The rounded edges of the struts turn the light; the sawn face itself is flat.
    let e = .06;
    let s = vec2f(sponge(q + r.t * e, px, dense), sponge(q + r.b * e, px, dense)) - top;
    let edge = (1. - smoothstep(.0, .11, abs(top - .015))) * detailed * detailed;
    look.slope = (r.t * s.x + r.b * s.y) / e * edge * .55;
  }
  look.slope += saw.yzw * .020 * seen(.34, r.px) * bone + speck.yzw * .05 * filled * (1. - bone) * detailed;
  // A narrow deep space gets little light, most of all next to its walls.
  let hidden = mix(.30, .95, smoothstep(.0, .42, -top)) * mix(1., .72, saturate(fall));
  look.cavity = mix(1., mix(hidden, 1., bone), detailed);
  look.wet = mix(.7, m.wet * saturate(.75 + .5 * tone.x), bone);
  look.rough = mix(.35, m.roughness, bone);
  look.film = mix(.6, .5, bone);
  look.scatter = m.scatter * mix(.6, 1., bone);
  return look;
}
