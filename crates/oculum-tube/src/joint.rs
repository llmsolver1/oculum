//! Where a line ends at another one.
use crate::{Line, curve::Place, vector::*};

/// What is at an end of a line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum End {
    /// Nothing: a round end.
    #[default]
    Free,
    /// It leaves the side of another line.
    Branch(u32),
    /// Another line goes on from here.
    Follows(u32),
    /// It stops short of the side of another line by so many metres.
    Short(u32, f32),
}

#[derive(Clone)]
pub struct Tree {
    pub lines: Vec<Line>,
    pub ends: Vec<[End; 2]>,
    /// Coarse samples of each line, to measure distances to it.
    pub(crate) rough: Vec<Vec<Place>>,
    /// A box around each tube.
    pub bounds: Vec<[V3; 2]>,
}

/// Distance of a point from the side of a line, negative inside, and the way out.
pub(crate) fn side(rough: &[Place], p: V3) -> (f32, V3) {
    let mut best = (f32::INFINITY, [0.; 3]);
    for w in rough.windows(2) {
        let axis = sub(w[1].at, w[0].at);
        let t = (dot(sub(p, w[0].at), axis) / dot(axis, axis).max(1e-20)).clamp(0., 1.);
        let out = sub(p, mad(w[0].at, axis, t));
        let d = len(out) - (w[0].radius + (w[1].radius - w[0].radius) * t);
        if d < best.0 {
            best = (d, unit(out));
        }
    }
    best
}

impl Tree {
    /// The ends of a line when only some parts are shown: without its vessel a branch has an end of
    /// its own.
    pub fn ends_among(&self, i: usize, shown: impl Fn(u32) -> bool) -> [End; 2] {
        self.ends[i].map(|e| match e {
            End::Branch(j) | End::Follows(j) | End::Short(j, _) if !shown(self.lines[j as usize].part) => End::Free,
            e => e,
        })
    }
    /// `kin`: whether lines of two parts can be joined, such as artery with artery.
    pub fn new(lines: Vec<Line>, kin: impl Fn(u32, u32) -> bool) -> Self {
        let rough: Vec<Vec<Place>> = lines.iter().map(|l| l.sample(6)).collect();
        let bounds: Vec<[V3; 2]> = rough
            .iter()
            .map(|r| {
                let grow = r.iter().map(|p| p.radius).fold(0., f32::max) + 0.002;
                let side = |f: fn(f32, f32) -> f32, by: f32| std::array::from_fn(|k| r.iter().map(|p| p.at[k]).reduce(f).unwrap_or(0.) + by);
                [side(f32::min, -grow), side(f32::max, grow)]
            })
            .collect();
        let end = |i: usize, last: bool| {
            let own = &rough[i];
            let here = if last { own[own.len() - 1] } else { own[0] };
            let away = if last { here.along } else { mul(here.along, -1.) };
            let mut near: Option<(f32, usize)> = None;
            for (j, b) in bounds.iter().enumerate() {
                if j == i || !(0..3).all(|k| b[0][k] <= here.at[k] && here.at[k] <= b[1][k]) || !kin(lines[i].part, lines[j].part) {
                    continue;
                }
                let r = &rough[j];
                // End to end, and in the same direction.
                for (q, out) in [(r[0], -1.), (r[r.len() - 1], 1.)] {
                    let ratio = here.radius / q.radius;
                    if dist(q.at, here.at) < 0.6 * here.radius.max(q.radius) && dot(away, mul(q.along, out)) < -0.6 && (0.6..1.67).contains(&ratio) {
                        return End::Follows(j as u32);
                    }
                }
                let d = side(r, here.at).0;
                if near.is_none_or(|n| d < n.0) {
                    near = Some((d, j));
                }
            }
            match near {
                Some((d, j)) if d < 0. => End::Branch(j as u32),
                // Less than its own radius outside: its rim still touches.
                Some((d, j)) if d < 0.002 => End::Short(j as u32, d),
                _ => End::Free,
            }
        };
        let ends: Vec<_> = (0..lines.len()).map(|i| [end(i, false), end(i, true)]).collect();
        Self { lines, ends, rough, bounds }
    }
}
