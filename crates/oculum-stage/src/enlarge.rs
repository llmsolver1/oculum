//! Enlarging a small picture so that it is soft and never shows blocks: a cubic B-spline over four by
//! four pixels, as `smooth_look` in the stage's shader. A browser's own enlargement keeps the edges of
//! single pixels visible.

/// The largest difference between two neighbours in a picture of `to` pixels made of `from`, as a
/// share of the largest one in the small picture.
#[cfg(test)]
fn steepest(from: usize, to: usize) -> f32 {
    0.75 * from as f32 / to as f32
}

/// For each target pixel the first of four source pixels, and their weights.
fn looks(from: usize, to: usize) -> Vec<([usize; 4], [f32; 4])> {
    let last = from as isize - 1;
    (0..to)
        .map(|i| {
            let at = (i as f32 + 0.5) * from as f32 / to as f32 - 0.5;
            let (base, f) = (at.floor() as isize, at - at.floor());
            let (a, d) = ((1. - f).powi(3) / 6., f.powi(3) / 6.);
            let b = (4. - 6. * f * f + 3. * f * f * f) / 6.;
            (std::array::from_fn(|k| (base - 1 + k as isize).clamp(0, last) as usize), [a, b, 1. - a - b - d, d])
        })
        .collect()
}
/// `rgba` of `from` pixels as an opaque picture of `to` pixels.
pub fn smooth(rgba: &[u8], from: [usize; 2], to: [usize; 2]) -> Vec<u8> {
    let ([w, h], [tw, th]) = (from, to);
    if w * h == 0 || tw * th == 0 || rgba.len() < w * h * 4 {
        return vec![0; tw * th * 4];
    }
    let (across, down) = (looks(w, tw), looks(h, th));
    let mut rows = Vec::with_capacity(tw * h);
    for line in rgba.chunks_exact(w * 4).take(h) {
        rows.extend(across.iter().map(|(at, weight)| -> [f32; 3] {
            std::array::from_fn(|c| at.iter().zip(weight).map(|(&x, k)| f32::from(line[x * 4 + c]) * k).sum())
        }));
    }
    let mut out = Vec::with_capacity(tw * th * 4);
    for (at, weight) in &down {
        let four = at.map(|y| &rows[y * tw..(y + 1) * tw]);
        for x in 0..tw {
            for c in 0..3 {
                let v: f32 = four.iter().zip(weight).map(|(line, k)| line[x][c] * k).sum();
                out.push((v + 0.5) as u8);
            }
            out.push(255);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hardest pictures there are: single white pixels, lines and noise on black.
    #[test]
    fn an_enlarged_picture_has_no_blocks() {
        let (w, h) = (60, 40);
        let kinds: [fn(usize, usize) -> bool; 4] = [|x, y| (x + y) % 2 == 0, |x, _| x > 30, |x, y| (x * 7 + y * 13) % 11 < 3, |x, y| x == 20 && y == 20];
        for kind in kinds {
            let small: Vec<u8> = (0..w * h).flat_map(|i| { let v = if kind(i % w, i / w) { 255 } else { 0 }; [v, v, v, 255] }).collect();
            for k in [2, 5, 8] {
                let (tw, th) = (w * k, h * k);
                let large = smooth(&small, [w, h], [tw, th]);
                assert_eq!(large.len(), tw * th * 4);
                let at = |x: usize, y: usize| f32::from(large[(y * tw + x) * 4]);
                let limit = 255. * steepest(w, tw) + 1.5;
                for y in 1..th {
                    for x in 1..tw {
                        let step = (at(x, y) - at(x - 1, y)).abs().max((at(x, y) - at(x, y - 1)).abs());
                        assert!(step <= limit, "{k} times: a step of {step} at {x}, {y}, allowed {limit}");
                    }
                }
            }
        }
        // An even colour stays, also at the edges.
        assert!(smooth(&[90; 4 * 4 * 4], [4, 4], [13, 9]).chunks(4).all(|p| p == [90, 90, 90, 255]));
    }
}
