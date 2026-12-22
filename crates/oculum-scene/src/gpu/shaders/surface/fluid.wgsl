// Clear body fluid, such as tears: see-through, with a bright rim and soft lights inside that
// travel along the tangent by `flow`. `wear` makes it denser.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let f = m.feature;
  let s = slide(r);
  let swell = stream(r, s, f * .8, 0.);
  let drift = stream(r, s, f * .62, 4.3);
  look.slope = swell.yzw * m.relief / f * seen(f * .6, r.px);
  let slant = saturate(dot(r.n, r.view));
  let rim = pow(1. - slant, 2.6);
  // Soft lights drift with the fluid, brightest in the middle of the body.
  let spots = smoothstep(.16, .62, drift.x) * smoothstep(.2, .75, slant) * seen(f * .4, r.px);
  look.emit = m.accent * (.20 + rim * 1.15 + spots * 1.05);
  look.veil = saturate(.24 + .58 * rim + .34 * spots + .45 * r.wear);
  look.film = 1.;
  return look;
}
