//! Small sums on colours.
/// Linear red, green and blue.
pub type C = [f32; 3];
pub(crate) fn sat(v: f32) -> f32 {
    v.clamp(0., 1.)
}
pub(crate) fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = sat((x - a) / (b - a));
    t * t * (3. - 2. * t)
}
pub(crate) fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
pub(crate) fn mix3(a: C, b: C, k: f32) -> C {
    std::array::from_fn(|i| mix(a[i], b[i], k))
}
pub(crate) fn mul(a: C, k: f32) -> C {
    a.map(|v| v * k)
}
pub(crate) fn luma(c: C) -> f32 {
    c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722
}
