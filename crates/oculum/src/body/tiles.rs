//! Cutting a picture into rectangles that each take a short, even time to draw.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

/// Rectangles are aligned to this many pixels, except at the right and bottom edges.
const CELL: u32 = 8;
/// Bands of narrow tiles are at most this tall, so a tile stays roughly square.
const BAND: u32 = 64;

/// Walks over a picture. Each call takes the next rectangle of about the size asked for.
pub(crate) struct Tiles {
    size: [u32; 2],
    at: [u32; 2],
    band: u32,
}

impl Tiles {
    pub(crate) fn new(size: [u32; 2]) -> Self {
        Self { size, at: [0, 0], band: 0 }
    }
    pub(crate) fn done(&self) -> bool {
        self.size[0] == 0 || self.at[1] >= self.size[1]
    }
    /// Share of the picture handed out so far.
    pub(crate) fn finished(&self) -> f32 {
        let [w, h] = self.size.map(|v| v as f32);
        if self.done() {
            return 1.;
        }
        (self.at[1] as f32 * w + (self.at[0] * self.band) as f32) / (w * h)
    }
    /// `[x, y, width, height]` of the next rectangle, of about `pixels` pixels. Not empty
    /// unless the picture is done.
    pub(crate) fn next(&mut self, pixels: f32) -> [u32; 4] {
        let [w, h] = self.size;
        if self.done() {
            return [0; 4];
        }
        let round = |v: f32| ((v / CELL as f32).round() as u32).max(1) * CELL;
        let [x, y] = self.at;
        if x == 0 {
            let whole = pixels / w as f32;
            self.band = if whole >= CELL as f32 { whole as u32 / CELL * CELL } else { round(pixels.sqrt()).min(BAND) }
                .min(h - y);
        }
        let width = if x == 0 && pixels >= (w * self.band) as f32 {
            w
        } else {
            round(pixels / self.band as f32).min(w - x)
        };
        let tile = [x, y, width, self.band];
        self.at = if x + width >= w { [0, y + self.band] } else { [x + width, y] };
        tile
    }
}

/// How many pixels of one shader fit into a time budget on this device. Learned from every
/// tile, and kept between pictures.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pace(f32);
impl Default for Pace {
    fn default() -> Self {
        Self(4096.)
    }
}
impl Pace {
    pub(crate) fn pixels(self) -> f32 {
        self.0
    }
    /// A tile of `pixels` took `ms`. Grows by at most a factor of two per tile, because the
    /// next part of the picture can be much harder; shrinks faster.
    pub(crate) fn observe(&mut self, pixels: u32, ms: f32, budget: f32) {
        if pixels == 0 || !ms.is_finite() {
            return;
        }
        let fit = pixels as f32 * budget / ms.max(0.01);
        // A clipped tile at the edge says little about larger ones.
        let small = (pixels as f32) < self.0 * 0.5 && fit > self.0;
        if !small {
            self.0 = fit.clamp(self.0 * 0.2, self.0 * 2.).clamp((CELL * CELL) as f32, 33_554_432.);
        }
    }
}

/// How much of a mesh guide's picture goes to the GPU between two waits. One level up is about
/// four times as much: more pieces at once, and on a fast device larger ones. Below zero the
/// pieces get smaller. Learned from every wait, and kept between pictures.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pieces(i8);
impl Pieces {
    /// Triangles and pixels in one piece.
    pub(crate) fn limits(self) -> [u32; 2] {
        let scale = |base: u32| if self.0 < 0 { base >> -self.0 } else { base << self.0 };
        [scale(40_000), scale(64 * 1024)]
    }
    /// Pieces before the next wait.
    pub(crate) fn batch(self) -> u32 {
        1 << self.0.max(0)
    }
    pub(crate) fn observe(&mut self, ms: f32, budget: f32) {
        let change = if ms > budget * 1.6 { -1 } else { i8::from(ms < budget * 0.4) };
        self.0 = (self.0 + change).clamp(-4, 5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A guide's picture on devices of different speed: waits stay short, and a fast device
    /// does not wait often.
    #[test]
    fn pieces_fit_the_device() {
        // Milliseconds for a million triangles and for a million pixels.
        for (triangles, pixels) in [(0.5, 0.6), (4., 5.), (40., 60.), (400., 900.)] {
            let mut pieces = Pieces::default();
            let (mut waits, mut longest) = (0, 0f32);
            for picture in 0..12 {
                let [t, p] = pieces.limits();
                let count = |all: f32, each: u32| (all / each as f32).ceil() as u32;
                let work: Vec<f32> = (0..count(2e6, t))
                    .map(|_| t.min(2_000_000) as f32 * triangles * 1e-6)
                    .chain((0..count(1e6, p)).map(|_| p.min(1_000_000) as f32 * pixels * 1e-6))
                    .collect();
                (waits, longest) = (0, 0.);
                let mut left = &work[..];
                while !left.is_empty() {
                    let (now, rest) = left.split_at(left.len().min(pieces.batch() as usize));
                    let ms = 0.2 + now.iter().sum::<f32>();
                    pieces.observe(ms, 4.);
                    (waits, longest) = (waits + 1, longest.max(ms));
                    left = rest;
                }
                let _ = picture;
            }
            assert!(longest < 16., "{triangles}, {pixels}: a wait of {longest} ms");
            let whole = 2. * triangles + pixels;
            assert!(waits as f32 <= 3. + whole * 1.3, "{triangles}, {pixels}: {waits} waits for {whole} ms");
        }
    }

    #[test]
    fn tiles_cover_every_pixel_once_at_any_pace() {
        for (w, h) in [(1, 1), (7, 300), (96, 64), (333, 211), (900, 20)] {
            for start in [1., 64., 700., 5e3, 1e7] {
                let mut seen = vec![0u8; (w * h) as usize];
                let mut tiles = Tiles::new([w, h]);
                let (mut pixels, mut last) = (start, 0.);
                while !tiles.done() {
                    let [x, y, tw, th] = tiles.next(pixels);
                    assert!(tw > 0 && th > 0 && x + tw <= w && y + th <= h);
                    for j in y..y + th {
                        for i in x..x + tw {
                            seen[(j * w + i) as usize] += 1;
                        }
                    }
                    assert!(tiles.finished() > last);
                    last = tiles.finished();
                    // The pace changes from tile to tile.
                    pixels = if pixels > 3e3 { pixels * 0.3 } else { pixels * 1.7 };
                }
                assert!(seen.iter().all(|&n| n == 1), "{w}x{h} from {start}");
                assert_eq!(last, 1.);
            }
        }
        assert!(Tiles::new([0, 0]).done());
    }

    /// RENDER-3: whatever the device, tiles soon take about the budget and never much more.
    #[test]
    fn tiles_settle_near_the_budget() {
        // Milliseconds per pixel, from a fast desktop to a software GPU; 0.3 ms per submission.
        for cost in [1e-7, 1e-5, 1e-3, 0.03] {
            let mut pace = Pace::default();
            let mut longest: f32 = 0.;
            for picture in 0..6 {
                let mut tiles = Tiles::new([1280, 800]);
                let mut n = 0;
                while !tiles.done() && n < 400 {
                    let [x, y, w, h] = tiles.next(pace.pixels());
                    // The subject in the middle is four times as hard as the backdrop.
                    let hard = (x + w / 2).abs_diff(640) < 300 && (y + h / 2).abs_diff(400) < 250;
                    let ms = 0.3 + (w * h) as f32 * cost * if hard { 4. } else { 1. };
                    pace.observe(w * h, ms, 4.);
                    n += 1;
                    if picture > 0 {
                        longest = longest.max(ms);
                    }
                }
                if cost <= 1e-6 && picture > 2 {
                    assert!(n <= 2, "a fast device draws the picture at once, not in {n} tiles");
                }
            }
            assert!(longest <= 4. * 4. * 2. + 0.5, "{cost}: a step of {longest} ms");
        }
    }
}
