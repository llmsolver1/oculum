use crate::{Knot, V3, vector::*};

/// A smooth curve through its knots: cubic pieces that share direction and speed at each knot, so
/// it has no kinks. Only the knots are stored.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// The part it belongs to.
    pub part: u32,
    pub knots: Vec<Knot>,
}

/// Where the curve is at a parameter.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub at: V3,
    /// Direction, length 1.
    pub along: V3,
    pub radius: f32,
}

/// A piece between two knots, ready to evaluate.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    ends: [Knot; 2],
    /// Change over the whole piece at each end.
    slopes: [V3; 2],
    swell: [f32; 2],
}

/// Slope at the middle one of three points, from the parabola through them.
fn slope(a: V3, b: V3, c: V3, before: f32, after: f32) -> V3 {
    let (u, v) = (mul(sub(b, a), 1. / before), mul(sub(c, b), 1. / after));
    mul(mad(mul(u, after), v, before), 1. / (before + after))
}

impl Line {
    pub fn pieces(&self) -> Vec<Piece> {
        let k = &self.knots;
        let n = k.len();
        if n < 2 {
            return vec![];
        }
        let gap: Vec<f32> = k.windows(2).map(|w| dist(w[0].at, w[1].at).max(1e-9)).collect();
        let slopes: Vec<V3> = (0..n)
            .map(|i| match i {
                _ if n == 2 => mul(sub(k[1].at, k[0].at), 1. / gap[0]),
                0 => {
                    let inner = slope(k[0].at, k[1].at, k[2].at, gap[0], gap[1]);
                    sub(mul(sub(k[1].at, k[0].at), 2. / gap[0]), inner)
                }
                _ if i == n - 1 => {
                    let inner = slope(k[i - 2].at, k[i - 1].at, k[i].at, gap[i - 2], gap[i - 1]);
                    sub(mul(sub(k[i].at, k[i - 1].at), 2. / gap[i - 1]), inner)
                }
                _ => slope(k[i - 1].at, k[i].at, k[i + 1].at, gap[i - 1], gap[i]),
            })
            .collect();
        // The radius never goes beyond its knots.
        let rise: Vec<f32> = (0..n - 1).map(|i| (k[i + 1].radius - k[i].radius) / gap[i]).collect();
        let swell = |i: usize| match i {
            0 => rise[0],
            _ if i == n - 1 => rise[i - 1],
            _ if rise[i - 1] * rise[i] <= 0. => 0.,
            _ => 2. * rise[i - 1] * rise[i] / (rise[i - 1] + rise[i]),
        };
        (0..n - 1)
            .map(|i| Piece {
                ends: [k[i], k[i + 1]],
                slopes: [mul(slopes[i], gap[i]), mul(slopes[i + 1], gap[i])],
                swell: [swell(i) * gap[i], swell(i + 1) * gap[i]],
            })
            .collect()
    }

    /// Places along the whole curve, `n` for each piece, and its end.
    pub fn sample(&self, n: usize) -> Vec<Place> {
        let pieces = self.pieces();
        let mut out: Vec<Place> = pieces.iter().flat_map(|p| (0..n).map(|i| p.place(i as f32 / n as f32))).collect();
        out.extend(pieces.last().map(|p| p.place(1.)));
        out
    }
}

impl Piece {
    /// A box around the tube of this piece.
    pub fn bounds(&self) -> [V3; 2] {
        let [a, b] = self.ends;
        let grow = a.radius.max(b.radius);
        // The curve lies within the hull of its Bézier points.
        let hull = [a.at, mad(a.at, self.slopes[0], 1. / 3.), mad(b.at, self.slopes[1], -1. / 3.), b.at];
        let side = |f: fn(f32, f32) -> f32, by: f32| std::array::from_fn(|k| hull.iter().map(|p| p[k]).reduce(f).unwrap() + by);
        [side(f32::min, -grow), side(f32::max, grow)]
    }
    pub fn place(&self, t: f32) -> Place {
        let [a, b] = self.ends;
        let (t2, t3) = (t * t, t * t * t);
        let w = [2. * t3 - 3. * t2 + 1., t3 - 2. * t2 + t, 3. * t2 - 2. * t3, t3 - t2];
        let d = [6. * t2 - 6. * t, 3. * t2 - 4. * t + 1., 6. * t - 6. * t2, 3. * t2 - 2. * t];
        let mix = |w: [f32; 4]| -> V3 {
            std::array::from_fn(|k| w[0] * a.at[k] + w[1] * self.slopes[0][k] + w[2] * b.at[k] + w[3] * self.slopes[1][k])
        };
        let mut along = unit(mix(d));
        if along == [0.; 3] {
            along = unit(sub(b.at, a.at));
        }
        Place {
            // From the first knot, so that nothing is lost between large numbers.
            at: {
                let step = sub(b.at, a.at);
                std::array::from_fn(|k| a.at[k] + w[1] * self.slopes[0][k] + w[2] * step[k] + w[3] * self.slopes[1][k])
            },
            along,
            radius: w[0] * a.radius + w[1] * self.swell[0] + w[2] * b.radius + w[3] * self.swell[1],
        }
    }
}
