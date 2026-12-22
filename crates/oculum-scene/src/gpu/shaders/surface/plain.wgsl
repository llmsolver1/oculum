fn detail(r: Rest, m: Material) -> Look {
  var look = from_material(m);
  let fine = flow(r.p / .45, r.px / .45);
  look.slope = fine.yzw * .012 * seen(.45, r.px);
  look.rough = saturate(look.rough * (1. + .08 * fine.x));
  return look;
}
