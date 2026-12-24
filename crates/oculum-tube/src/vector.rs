pub type V3 = [f32; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, s: f32) -> V3 {
    a.map(|x| x * s)
}
/// `a + b * s`
pub fn mad(a: V3, b: V3, s: f32) -> V3 {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
pub fn dist(a: V3, b: V3) -> f32 {
    len(sub(a, b))
}
/// Length 1, or 0 for no direction.
pub fn unit(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-20 { mul(a, 1. / l) } else { [0.; 3] }
}
pub fn lerp(a: V3, b: V3, t: f32) -> V3 {
    mad(a, sub(b, a), t)
}
/// A direction across `a`.
pub fn across(a: V3) -> V3 {
    let k = (0..3).min_by(|&i, &j| a[i].abs().total_cmp(&a[j].abs())).unwrap();
    let mut e = [0.; 3];
    e[k] = 1.;
    unit(cross(a, e))
}
