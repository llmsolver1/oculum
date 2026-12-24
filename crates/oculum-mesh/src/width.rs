//! How thick a tube is, from its mesh alone.

/// Bytes of a vertex: the position is first, as three floats.
const STRIDE: usize = 24;

/// The mean diameter of a closed tube, in the unit of its points: four times its volume by its surface.
/// `None` for a surface with a hole, whose volume means nothing. `indices`: triangles, 32 bits each.
pub fn width(vertices: &[u8], indices: &[u8]) -> Option<f32> {
    measure(vertices, indices).map(|m| m[0] as f32)
}
/// The same for a string, such as the tendon of a finger, and `None` for a sheet: a sheath or an
/// aponeurosis has far more surface than a tube of its length.
pub fn string(vertices: &[u8], indices: &[u8]) -> Option<f32> {
    let [width, area, length] = measure(vertices, indices)?;
    (length > 6. * width && area < 3. * std::f64::consts::PI * width * length).then_some(width as f32)
}
/// Mean diameter, surface, and the diagonal of the box around it.
fn measure(vertices: &[u8], indices: &[u8]) -> Option<[f64; 3]> {
    let point = |i: &[u8; 4]| -> Option<[f64; 3]> {
        let at = u32::from_le_bytes(*i) as usize * STRIDE;
        let p = vertices.get(at..at + 12)?;
        Some(std::array::from_fn(|k| f64::from(f32::from_le_bytes([p[k * 4], p[k * 4 + 1], p[k * 4 + 2], p[k * 4 + 3]]))))
    };
    let (mut volume, mut area, mut sum, mut origin) = (0., 0., [0f64; 3], None);
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for t in indices.as_chunks::<4>().0.as_chunks::<3>().0 {
        let [a, b, c] = [point(&t[0])?, point(&t[1])?, point(&t[2])?];
        // Near the mesh, so that large coordinates do not eat the digits.
        let o = *origin.get_or_insert(a);
        let [a, b, c] = [a, b, c].map(|p| [p[0] - o[0], p[1] - o[1], p[2] - o[2]]);
        for p in [a, b, c] {
            (0..3).for_each(|k| (low[k], high[k]) = (low[k].min(p[k]), high[k].max(p[k])));
        }
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        area += (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() * 0.5;
        volume += (a[0] * n[0] + a[1] * n[1] + a[2] * n[2]) / 6.;
        (0..3).for_each(|k| sum[k] += n[k] * 0.5);
    }
    // The faces of a closed surface point everywhere equally.
    let open = sum.iter().map(|v| v * v).sum::<f64>().sqrt();
    (area > 0. && open < 0.01 * area && volume != 0.).then(|| {
        let length = (0..3).map(|k| (high[k] - low[k]).powi(2)).sum::<f64>().sqrt();
        [4. * volume.abs() / area, area, length]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tube along x with `sides`, with or without its ends.
    fn tube(sides: u32, radius: f32, length: f32, closed: bool) -> (Vec<u8>, Vec<u8>) {
        let (mut v, mut i) = (vec![], vec![]);
        let mut add = |p: [f32; 3]| {
            p.iter().for_each(|c| v.extend(c.to_le_bytes()));
            v.extend([0; 12]);
        };
        for k in 0..sides {
            let (s, c) = (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            add([1.2, 0.9 + radius * c, radius * s]);
            add([1.2 + length, 0.9 + radius * c, radius * s]);
        }
        add([1.2, 0.9, 0.]);
        add([1.2 + length, 0.9, 0.]);
        for k in 0..sides {
            let (a, b) = (k * 2, (k + 1) % sides * 2);
            let mut t: Vec<u32> = vec![a, b, a + 1, a + 1, b, b + 1];
            if closed {
                t.extend([sides * 2, b, a, sides * 2 + 1, a + 1, b + 1]);
            }
            t.iter().for_each(|n| i.extend(n.to_le_bytes()));
        }
        (v, i)
    }
    /// A closed box from the origin.
    fn slab(size: [f32; 3]) -> (Vec<u8>, Vec<u8>) {
        let (mut v, mut i) = (vec![], vec![]);
        for k in 0..8u32 {
            for (a, side) in size.iter().enumerate() {
                v.extend((if k >> a & 1 == 1 { *side } else { 0. }).to_le_bytes());
            }
            v.extend([0; 12]);
        }
        for t in [[0u32, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]] {
            t.iter().for_each(|n| i.extend(n.to_le_bytes()));
        }
        (v, i)
    }
    #[test]
    fn a_sheath_is_no_string() {
        let (v, i) = tube(12, 0.0015, 0.12, true);
        assert!((string(&v, &i).unwrap() / 0.003 - 1.).abs() < 0.1, "the tendon of a finger");
        let (v, i) = slab([0.1, 0.3, 0.002]);
        assert!(width(&v, &i).is_some_and(|w| w < 0.006), "by its width alone it would be one");
        assert_eq!(string(&v, &i), None, "the sheath of a muscle");
        let (v, i) = slab([0.006, 0.2, 0.002]);
        assert!(string(&v, &i).is_some(), "a narrow band breaks up like a tendon");
    }
    #[test]
    fn a_tube_tells_its_width() {
        for (sides, off) in [(5, 0.2), (24, 0.03)] {
            let (v, i) = tube(sides, 0.0004, 0.2, true);
            let w = width(&v, &i).unwrap();
            assert!((w / 0.0008 - 1.).abs() < off, "{sides} sides: {w}");
        }
        // Half a tube: a sheet with a hole has no width.
        let (v, i) = tube(24, 0.0004, 0.2, true);
        assert_eq!(width(&v, &i[..i.len() / 2]), None);
        assert_eq!(width(&v, &[255; 12]), None, "an index past the end");
    }
}
