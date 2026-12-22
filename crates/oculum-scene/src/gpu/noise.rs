//! Tiling noise volumes, computed once on the CPU a slice at a time. Three-dimensional textures
//! give the detail shaders value and slope in one filtered fetch, and mip levels fade the
//! pattern out before it can shimmer.
use crate::math::{V3, v3};

/// Texels along each side.
pub const SIZE: usize = 64;
/// Pattern cells along each side; the shaders use the same number.
pub const CELLS: usize = 8;
pub const LEVELS: u32 = 6;
/// Slopes are stored divided by this.
pub const SLOPE: f32 = 3.;

/// Each volume holds RGBA bytes, z-major.
/// `flow`: smooth noise, slope. `cells`: distance to the cell wall, slope.
/// `blobs`: distance to the cell centre, two random numbers per cell, signed distance to a union
/// of round voids of varied size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Volume {
    Flow,
    Cells,
    Blobs,
}
pub const VOLUMES: [Volume; 3] = [Volume::Flow, Volume::Cells, Volume::Blobs];

fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let w = |v: i32| v.rem_euclid(CELLS as i32) as u32;
    let mut h = seed ^ w(x).wrapping_mul(0x8da6_b343) ^ w(y).wrapping_mul(0xd816_3841) ^ w(z).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}
fn unit(h: u32) -> f32 {
    (h & 0xff_ffff) as f32 / 16_777_216.
}
fn random(x: i32, y: i32, z: i32) -> V3 {
    v3(unit(hash(x, y, z, 11)), unit(hash(x, y, z, 23)), unit(hash(x, y, z, 47)))
}
fn floor(p: V3) -> [i32; 3] {
    [p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32]
}

/// Gradient noise and its exact slope. `p` in cells.
pub fn flow(p: V3) -> (f32, V3) {
    let c = floor(p);
    let f = p - v3(c[0] as f32, c[1] as f32, c[2] as f32);
    let ease = |t: f32| (t * t * t * (t * (t * 6. - 15.) + 10.), 30. * t * t * (t * (t - 2.) + 1.));
    let [(ux, dx), (uy, dy), (uz, dz)] = [ease(f.x), ease(f.y), ease(f.z)];
    let (mut value, mut slope) = (0., V3::ZERO);
    for i in 0..8 {
        let o = [i & 1, i >> 1 & 1, i >> 2];
        // A random direction on the unit sphere per lattice point.
        let r = random(c[0] + o[0], c[1] + o[1], c[2] + o[2]);
        let (z, a) = (r.x * 2. - 1., r.y * std::f32::consts::TAU);
        let ring = (1. - z * z).max(0.).sqrt();
        let g = v3(ring * a.cos(), ring * a.sin(), z);
        let d = g.dot(f - v3(o[0] as f32, o[1] as f32, o[2] as f32));
        let pick = |o: i32, u: f32, du: f32| if o == 1 { (u, du) } else { (1. - u, -du) };
        let [(wx, sx), (wy, sy), (wz, sz)] = [pick(o[0], ux, dx), pick(o[1], uy, dy), pick(o[2], uz, dz)];
        value += d * wx * wy * wz;
        slope = slope + g * (wx * wy * wz) + v3(d * sx * wy * wz, d * wx * sy * wz, d * wx * wy * sz);
    }
    (value * 1.4, slope * 1.4)
}

/// `(offset to the feature point, its lattice cell)` for the cells around `p`.
fn points(p: V3, reach: i32) -> impl Iterator<Item = (V3, [i32; 3])> {
    let c = floor(p);
    let side = 2 * reach + 1;
    (0..side * side * side).map(move |i| {
        let o = [i % side - reach, i / side % side - reach, i / side / side - reach];
        let q = [c[0] + o[0], c[1] + o[1], c[2] + o[2]];
        let r = random(q[0], q[1], q[2]);
        // Full jitter leaves slivers; 80% keeps cells rounded.
        let at = v3(q[0] as f32 + 0.1 + 0.8 * r.x, q[1] as f32 + 0.1 + 0.8 * r.y, q[2] as f32 + 0.1 + 0.8 * r.z);
        (at - p, q)
    })
}
fn nearest(p: V3) -> (V3, [i32; 3]) {
    points(p, 1).min_by(|a, b| a.0.dot(a.0).total_cmp(&b.0.dot(b.0))).unwrap()
}
/// Distance to the nearest cell wall and its slope.
pub fn wall(p: V3) -> (f32, V3) {
    let (a, home) = nearest(p);
    let (mut best, mut slope) = (f32::MAX, V3::ZERO);
    for (b, cell) in points(p, 2) {
        // Points further than this cannot own the closest wall.
        if cell == home || b.dot(b) > 5.3 {
            continue;
        }
        let across = (b - a).unit();
        let d = ((a + b) * 0.5).dot(across);
        if d < best {
            (best, slope) = (d, -across);
        }
    }
    (best, slope)
}
/// Distance to the cell centre, two random numbers of the cell, and the void field.
pub fn blob(p: V3) -> [f32; 4] {
    let (a, home) = nearest(p);
    let mut sum = 0.;
    for (b, c) in points(p, 1) {
        let radius = 0.30 + 0.34 * unit(hash(c[0], c[1], c[2], 71));
        sum += (-(b.len() - radius) * 9.).exp();
    }
    let id = |seed| unit(hash(home[0], home[1], home[2], seed));
    [a.len(), id(5), id(83), -sum.ln() / 9.]
}

fn byte(v: f32) -> u8 {
    (v.clamp(0., 1.) * 255.).round() as u8
}
/// One z slice of a volume at full size.
pub fn slice(volume: Volume, z: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(SIZE * SIZE * 4);
    let at = |i: usize| (i as f32 + 0.5) * CELLS as f32 / SIZE as f32;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let p = v3(at(x), at(y), at(z));
            let slope = |s: V3| s.arr().map(|v| byte(v / SLOPE * 0.5 + 0.5));
            out.extend(match volume {
                Volume::Flow => {
                    let (v, s) = flow(p);
                    let s = slope(s);
                    [byte(v * 0.5 + 0.5), s[0], s[1], s[2]]
                }
                Volume::Cells => {
                    let (v, s) = wall(p);
                    let s = slope(s);
                    [byte(v), s[0], s[1], s[2]]
                }
                Volume::Blobs => {
                    let [d, a, b, void] = blob(p);
                    [byte(d), byte(a), byte(b), byte(void * 0.5 + 0.5)]
                }
            });
        }
    }
    out
}
/// Halves a volume in every direction.
pub fn halve(from: &[u8], size: usize) -> Vec<u8> {
    let n = size / 2;
    let mut out = Vec::with_capacity(n * n * n * 4);
    for i in 0..n * n * n {
        let (x, y, z) = (i % n * 2, i / n % n * 2, i / n / n * 2);
        for c in 0..4 {
            let sum: u32 = (0..8)
                .map(|k| from[((x + (k & 1)) + ((y + (k >> 1 & 1)) + (z + (k >> 2)) * size) * size) * 4 + c] as u32)
                .sum();
            out.push(((sum + 4) / 8) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn noise_tiles_and_slopes_match_the_values() {
        for i in 0..200 {
            let p = v3((i as f32 * 0.713) % 8., (i as f32 * 1.317) % 8., (i as f32 * 2.171) % 8.);
            let far = p + v3(8., -8., 16.);
            assert!((flow(p).0 - flow(far).0).abs() < 1e-3);
            assert!((wall(p).0 - wall(far).0).abs() < 1e-3);
            let e = 1e-2;
            let d = |a: V3| (flow(p + a * e).0 - flow(p - a * e).0) / (2. * e);
            assert!((v3(d(V3::X), d(V3::Y), d(V3::Z)) - flow(p).1).len() < 0.03, "{p:?}");
        }
    }
    #[test]
    fn values_fit_the_stored_range() {
        let mut max: (f32, f32, f32) = (0., 0., 0.);
        for i in 0..4000 {
            let p = v3((i as f32 * 0.377) % 8., (i as f32 * 0.911) % 8., (i as f32 * 1.713) % 8.);
            let (v, s) = flow(p);
            max = (max.0.max(v.abs()), max.1.max(s.x.abs().max(s.y.abs()).max(s.z.abs())), max.2.max(wall(p).0));
        }
        assert!(max.0 < 1. && max.1 < SLOPE && max.2 < 1., "{max:?}");
    }
    #[test]
    fn mip_levels_keep_the_mean() {
        let full: Vec<u8> = (0..SIZE).flat_map(|z| slice(Volume::Flow, z)).collect();
        let half = halve(&full, SIZE);
        assert_eq!(half.len() * 8, full.len());
        let mean = |v: &[u8]| v.iter().step_by(4).map(|&b| b as f64).sum::<f64>() / (v.len() / 4) as f64;
        assert!((mean(&full) - mean(&half)).abs() < 0.6);
        assert!((mean(&full) - 127.5).abs() < 4., "noise is centred, so distant detail fades to nothing");
    }
}
