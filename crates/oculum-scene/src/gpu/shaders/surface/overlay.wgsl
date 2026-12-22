// A glowing guide line, brighter in the middle.
fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  look.glow = .85 + .65 * square(saturate(dot(r.n, r.view)));
  return look;
}
