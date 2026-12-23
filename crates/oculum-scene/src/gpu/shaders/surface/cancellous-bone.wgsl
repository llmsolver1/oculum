// Sawn spongy bone: a net of thin walls around cells of uneven size, smaller and closed towards
// the ivory rim, which `wear` marks. The cells are a real three-dimensional field: the view ray
// goes on into each one until it meets a wall or marrow.
struct Cell {
  hole: f32,           // depth inside a space, in features; negative is bone
  slope: vec3f,        // away from the nearest wall
  tone: f32,           // a random number of the cell
};
fn cell_at(p: vec3f, px: f32, dense: f32) -> Cell {
  let wall = cells(p, px);
  let middle = blobs(p, px);
  let radius = .40 + .26 * middle.y;
  // Corners between cells stay solid, so the spaces are round.
  let hole = min(wall.x - .045 - .03 * middle.z, (radius - middle.x) * .85) - dense;
  // A few cells are closed.
  return Cell(select(hole, -.1, middle.z > .93), wall.yzw, middle.y);
}
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let broad = flow(r.p / 11., r.px / 11.);
  let tone = flow(r.p / 3.1 + broad.yzw * .2, r.px / 3.1);
  let bend = flow(r.p / (f * 2.3), r.px / (f * 2.3));
  let q = r.p / f + bend.yzw * .13;
  let px = r.px / f;
  let rim = smoothstep(.55, .82, r.wear + tone.x * .06);
  let dense = rim * .9 + smoothstep(.02, .60, r.wear) * .11 + max(broad.x, 0.) * .05;
  let big = cell_at(q, px, dense);
  // Small spaces pierce the thicker corners.
  let q2 = q * 2.7 + 3.3;
  let tiny = cell_at(q2, px * 2.7, dense * 1.4 + .02);
  let pit = min(tiny.hole / 2.7, -big.hole - .03);
  let hole = max(big.hole, pit);
  let slope = select(big.slope, tiny.slope, pit > big.hole);
  let soft = max(px * .5, .018);
  let bone = 1. - smoothstep(-soft, soft, hole);
  let detailed = seen(.7, px);

  // Follow the ray down into the cell.
  var fall = 0.;
  if (bone < .99 && detailed > .02) {
    let down = -r.view / max(dot(r.view, r.n), .35);
    let deepest = select(.8, .25, pit > big.hole);
    var last = max(big.hole, .01);
    for (var i = 1; i <= MARROW_STEPS; i++) {
      let s = f32(i) / f32(MARROW_STEPS) * deepest;
      let d = cell_at(q + down * s, px, dense).hole;
      if (d < 0. && pit <= big.hole) {
        fall = s + deepest / f32(MARROW_STEPS) * d / max(last - d, 1e-3);
        break;
      }
      last = d;
      fall = s;
    }
  }
  let saw = fibres(r, r.t, .34, 18., 0.);
  let speck = flow(r.p / .7, r.px / .7);
  let ivory = m.albedo * vec3f(1.08, 1.10, 1.13) * (1. + .04 * tone.x);
  // Walls of the net are blood-stained, the rim is clean.
  let net = mix(m.albedo, vec3f(.74, .43, .31), saturate(.42 + .35 * tone.x + .25 * broad.x));
  var face = mix(net, ivory, rim);
  face *= 1. + .05 * speck.x + .04 * saw.x * seen(.34, r.fx);
  // Down the cell the pink wall turns to dark marrow; some cells hold more fat, some more blood.
  let wall = mix(vec3f(.62, .27, .19), vec3f(.70, .42, .27), saturate(big.tone * 1.4 - .4));
  let marrow = mix(m.accent, vec3f(.36, .085, .05), smoothstep(.55, .95, big.tone)) * (1. + .3 * speck.x);
  let inside = mix(wall, marrow, smoothstep(.06, .52, fall + (1. - saturate(hole * 9.)) * -.05));
  look.albedo = mix(inside, face, bone);
  // Seen from far away the net becomes an even tint.
  let mean = mix(mix(net, marrow, .46), ivory, saturate(rim + .06));
  look.albedo = mix(mean, look.albedo, detailed);

  // Rounded wall tops and hollow cells turn the light; the rim is flat.
  let lip = (1. - smoothstep(0., .05, abs(hole + .008))) * bone;
  look.slope = -slope * (lip * .55 + (1. - bone) * .75) * detailed * (1. - rim) + saw.yzw * .016 * seen(.34, r.fx) * bone;
  look.cavity = mix(1., mix(mix(.88, .30, saturate(fall * 1.5)), 1., bone), detailed);
  look.wet = mix(.85, m.wet * saturate(.75 + .5 * tone.x), bone);
  look.rough = mix(.30, m.roughness, bone);
  look.film = mix(.55, .5, bone);
  look.scatter = m.scatter * mix(.5, 1., bone);
  return look;
}
