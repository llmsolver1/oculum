//! From the many samples of a source to the few knots of a smooth curve.
use crate::{Knot, Line, vector::*};

/// How far the new line may leave the source.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Metres that kinks may be smoothed by.
    pub smooth: f32,
    /// Metres between the smoothed line and the curve through the knots.
    pub error: f32,
}
impl Default for Limits {
    fn default() -> Self {
        Self { smooth: 0.000_15, error: 0.000_04 }
    }
}

/// Points at even distances of about `step`, with both ends.
fn even(source: &[Knot], step: f32) -> Vec<Knot> {
    let mut at = vec![0.];
    for w in source.windows(2) {
        at.push(at[at.len() - 1] + dist(w[0].at, w[1].at));
    }
    let total = at[at.len() - 1];
    let n = ((total / step).ceil() as usize).clamp(2, 4000);
    let mut i = 1;
    (0..=n)
        .map(|k| {
            let d = total * k as f32 / n as f32;
            while i < source.len() - 1 && at[i] < d {
                i += 1;
            }
            let (a, b) = (source[i - 1], source[i]);
            let t = ((d - at[i - 1]) / (at[i] - at[i - 1]).max(1e-12)).clamp(0., 1.);
            Knot { at: lerp(a.at, b.at, t), radius: a.radius + (b.radius - a.radius) * t }
        })
        .collect()
}

/// Rounds off kinks. Ends stay, and no point moves by more than `most`.
fn soften(points: &mut [Knot], most: f32) {
    let first: Vec<_> = points.to_vec();
    for round in 0..12 {
        // Shrinking and swelling in turns keeps bends where they are.
        let by = if round % 2 == 0 { 0.5 } else { -0.52 };
        let old = points.to_vec();
        for i in 1..points.len() - 1 {
            let middle = lerp(old[i - 1].at, old[i + 1].at, 0.5);
            let to = lerp(old[i].at, middle, by);
            let off = sub(to, first[i].at);
            points[i].at = mad(first[i].at, off, (most / len(off).max(1e-12)).min(1.));
        }
    }
}

/// The curve through as few of the samples as the limits allow. `None`: no length.
pub fn fit(part: u32, source: &[Knot], limits: Limits) -> Option<Line> {
    let mut points: Vec<Knot> = vec![];
    for p in source {
        if points.last().is_none_or(|q| dist(q.at, p.at) > 1e-7) {
            points.push(Knot { radius: p.radius.abs(), ..*p });
        }
    }
    if points.len() < 2 {
        return None;
    }
    let thin = points.iter().map(|p| p.radius).fold(f32::INFINITY, f32::min);
    let mut points = even(&points, (thin * 0.7).clamp(0.000_1, 0.001_5));
    soften(&mut points, limits.smooth);
    let last = points.len() - 1;
    let mut keep = vec![0, last / 2, last];
    keep.dedup();
    loop {
        let line = Line { part, knots: keep.iter().map(|&i| points[i]).collect() };
        // Each piece may get one more knot in a round, where it is furthest off.
        let mut more = vec![];
        for (piece, w) in line.pieces().iter().zip(keep.windows(2)) {
            const N: usize = 12;
            let curve: Vec<_> = (0..=N).map(|i| piece.place(i as f32 / N as f32)).collect();
            let worst = (w[0] + 1..w[1])
                .map(|i| {
                    let p = points[i];
                    let off = curve.windows(2).map(|c| {
                        let axis = sub(c[1].at, c[0].at);
                        let t = (dot(sub(p.at, c[0].at), axis) / dot(axis, axis).max(1e-20)).clamp(0., 1.);
                        let r = c[0].radius + (c[1].radius - c[0].radius) * t;
                        (dist(p.at, mad(c[0].at, axis, t)), (p.radius - r).abs())
                    });
                    let (d, r) = off.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
                    (d.max(r), i)
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((off, i)) = worst
                && off > limits.error
            {
                more.push(i);
            }
        }
        if more.is_empty() {
            return Some(line);
        }
        keep.extend(more);
        keep.sort_unstable();
    }
}
