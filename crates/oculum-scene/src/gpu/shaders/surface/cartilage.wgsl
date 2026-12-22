// Glass-smooth and bluish; `wear` frays it, then bares polished bone.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let broad = flow(r.p / 9., r.px / 9.);
  let mottle = flow(r.p / 2.6 + broad.yzw * .2, r.px / 2.6);
  let loss = r.wear + (broad.x * .16 + mottle.x * .09) * smoothstep(.03, .3, r.wear) * (1. - smoothstep(.9, 1., r.wear));
  let frayed = smoothstep(.22, .50, loss);
  let bare = smoothstep(.60, .70, loss);
  let nap = fibres(r, r.t, m.feature, 14., 0.);
  let tuft = cells(r.p / 1.7 + mottle.yzw * .16, r.px / 1.7);
  look.albedo = m.albedo * (1. + .05 * broad.x + .03 * mottle.x) * mix(vec3f(1.), vec3f(1.05, 1., .92), saturate(broad.x * 1.5));
  // Thin cartilage lets the bone below show through.
  look.albedo = mix(look.albedo, vec3f(.80, .70, .56), exp(-r.thick * .9) * .45);
  let torn = mix(vec3f(.76, .66, .46), vec3f(.62, .46, .30), saturate(.5 + mottle.x));
  look.albedo = mix(look.albedo, torn, frayed * .85);
  look.albedo *= 1. - .22 * frayed * (1. - smoothstep(0., .16, tuft.x)) * seen(.5, r.px);
  // Eburnated bone: dense, polished, with red points where vessels reach the surface.
  let point_ = blobs(r.p / 1.9, r.px / 1.9);
  let points = (1. - smoothstep(.05, .17, point_.x)) * step(.35, point_.y) * seen(.5, r.px);
  let groove = fibres(r, r.t, .8, 14., 4.4);
  var ivory = vec3f(.80, .68, .47) * (1. + .10 * mottle.x);
  ivory = mix(ivory, vec3f(.58, .16, .11), points * .6 + saturate(broad.x) * .16);
  look.albedo = mix(look.albedo, ivory, bare);
  look.slope = mottle.yzw * .006
    + (nap.yzw * .10 * seen(m.feature, r.px) - tuft.yzw * .16 * (1. - smoothstep(0., .3, tuft.x)) * seen(1., r.px)) * frayed * (1. - bare)
    + groove.yzw * .035 * bare * seen(.8, r.px);
  // The broken edge of the layer catches the light.
  let edge = bare * (1. - bare) * 4.;
  look.albedo *= 1. - .28 * edge;
  look.rough = mix(mix(m.roughness, .46, frayed), .15, bare);
  look.wet = m.wet * mix(1., .8, frayed);
  look.film = mix(.5, .75, frayed);
  look.scatter = mix(m.scatter, vec3f(.9, .6, .35), max(bare, frayed * .5));
  return look;
}
