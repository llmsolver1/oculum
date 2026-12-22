//! Cutting a picture into rectangles that each take a short, even time to draw.

/// Rectangles are aligned to this many pixels, except at the right and bottom edges.
const CELL: u32 = 8;
/// Bands of narrow tiles are at most this tall, so a tile stays roughly square.
const BAND: u32 = 64;

/// Walks over a picture. Each call takes the next rectangle of about the size asked for.
pub struct Tiles {
    size: [u32; 2],
    at: [u32; 2],
    band: u32,
}

impl Tiles {
    pub fn new(size: [u32; 2]) -> Self {
        Self { size, at: [0, 0], band: 0 }
    }
    pub fn done(&self) -> bool {
        self.size[0] == 0 || self.at[1] >= self.size[1]
    }
    /// Share of the picture handed out so far.
    pub fn finished(&self) -> f32 {
        let [w, h] = self.size.map(|v| v as f32);
        if self.done() {
            return 1.;
        }
        (self.at[1] as f32 * w + (self.at[0] * self.band) as f32) / (w * h)
    }
    /// `[x, y, width, height]` of the next rectangle, of about `pixels` pixels. Not empty
    /// unless the picture is done.
    pub fn next(&mut self, pixels: f32) -> [u32; 4] {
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
pub struct Pace(f32);
impl Default for Pace {
    fn default() -> Self {
        Self(4096.)
    }
}
impl Pace {
    pub fn pixels(self) -> f32 {
        self.0
    }
    /// A tile of `pixels` took `ms`. Grows by at most a factor of two per tile, because the
    /// next part of the picture can be much harder; shrinks faster.
    pub fn observe(&mut self, pixels: u32, ms: f32, budget: f32) {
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

/// Work of one piece of a picture: a pass with so many triangles, or so many pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    pub pass: &'static str,
    pub triangles: u32,
    pub pixels: u32,
}
impl Load {
    /// Work in one number. A triangle counts like three pixels.
    fn units(self) -> f32 {
        (self.pixels as f32 + 3. * self.triangles as f32).max(1_000.)
    }
}

/// How fast each pass of a mesh renderer runs on this device, learned from every submission and
/// kept between pictures. It says how small to cut a picture and how much to send at once.
#[derive(Clone, Copy, Debug)]
pub struct Pieces {
    /// Each pass with its ms for a million units, and whether it shades pixels.
    rates: [Option<(&'static str, f32, bool)>; 24],
}
impl Default for Pieces {
    fn default() -> Self {
        Self { rates: [None; 24] }
    }
}
impl Pieces {
    /// Pieces of a picture on a device that is not known yet.
    const FIRST: [u32; 2] = [5_000, 3_000];
    const MOST: usize = 48;

    fn rate(&self, pass: &str) -> Option<f32> {
        self.rates.iter().flatten().find(|r| r.0 == pass).map(|r| r.1)
    }
    fn learn(&mut self, load: &Load, rate: f32) {
        let known = self.rates.iter().position(|r| r.is_some_and(|r| r.0 == load.pass));
        if let Some(i) = known.or_else(|| self.rates.iter().position(Option::is_none)) {
            self.rates[i] = Some((load.pass, rate.clamp(1e-3, 1e6), load.pixels > 0));
        }
    }
    /// Triangles and pixels of one piece, so that the slowest pass takes about half of `budget` ms.
    pub fn limits(&self, budget: f32) -> [u32; 2] {
        let units = |shades: bool| {
            let slowest = self.rates.iter().flatten().filter(|r| r.2 == shades).map(|r| r.1).fold(0., f32::max);
            (slowest > 0.).then(|| budget * 0.5 / slowest * 1e6)
        };
        let [triangles, pixels] = Self::FIRST;
        [
            units(false).map_or(triangles, |u| (u / 3.).clamp(500., 2e6) as u32),
            units(true).map_or(pixels, |u| u.clamp(1_024., 8e6) as u32),
        ]
    }
    /// How many of the `next` pieces to send together. At least one.
    pub fn batch(&self, next: impl IntoIterator<Item = Load>, budget: f32) -> usize {
        let (mut ms, mut count) = (0., 0);
        for load in next.into_iter().take(Self::MOST) {
            // A pass that has never run goes alone.
            let Some(rate) = self.rate(load.pass) else { return count.max(1) };
            ms += load.units() * rate * 1e-6;
            if count > 0 && ms > budget * 0.85 {
                break;
            }
            count += 1;
        }
        count.max(1)
    }
    /// These pieces took `ms` together.
    pub fn observe(&mut self, done: &[Load], ms: f32) {
        if done.is_empty() || !(ms > 0. && ms.is_finite()) {
            return;
        }
        let cost = |l: &Load| l.units() * 1e-6;
        let expected: f32 = done.iter().filter_map(|l| Some(cost(l) * self.rate(l.pass)?)).sum();
        // Slower than expected counts at once. Faster only step by step: a small piece or an easy
        // corner says little about the next one.
        let factor = (ms / expected.max(1e-6)).clamp(0.6, 12.);
        let fresh: f32 = done.iter().map(cost).sum();
        let mut seen = [""; 4];
        for load in done {
            if seen.contains(&load.pass) {
                continue;
            }
            seen.rotate_right(1);
            seen[0] = load.pass;
            let rate = self.rate(load.pass).map_or(ms / fresh, |rate| rate * factor);
            self.learn(load, rate);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pictures of meshes on devices of different speed, small and quick ones first: submissions
    /// stay short from the first large picture on, and a fast device does not need many.
    #[test]
    fn submissions_fit_the_device() {
        // Milliseconds for a million triangles and for a million pixels of the slowest pass.
        for (triangles, pixels) in [(0.5, 0.6), (4., 5.), (40., 60.), (400., 900.)] {
            let mut pieces = Pieces::default();
            let cost = |l: &Load| {
                let pixel = match l.pass { "light" => pixels, "present" => pixels * 0.1, _ => 0. };
                l.triangles as f32 * triangles * 1e-6 + l.pixels as f32 * pixel * 1e-6
            };
            for (picture, size) in [12_000, 12_000, 12_000, 12_000, 1_000_000, 12_000, 2_000_000, 2_000_000, 2_000_000].into_iter().enumerate() {
                let [t, p] = pieces.limits(4.);
                let cut = |pass, all: u32, each: u32| (0..all.div_ceil(each)).map(move |i| (pass, each.min(all - i * each)));
                let mut left: std::collections::VecDeque<Load> = cut("depth", 1_000_000, t)
                    .map(|(pass, triangles)| Load { pass, triangles, pixels: 0 })
                    .chain(cut("light", size, p).chain(cut("present", size, p)).map(|(pass, pixels)| Load { pass, triangles: 0, pixels }))
                    .collect();
                let (mut longest, mut waits, whole) = (0f32, 0, left.iter().map(cost).sum::<f32>());
                while !left.is_empty() {
                    let done: Vec<Load> = left.drain(..pieces.batch(left.iter().copied(), 4.)).collect();
                    let ms = 0.2 + done.iter().map(cost).sum::<f32>();
                    pieces.observe(&done, ms);
                    (longest, waits) = (longest.max(ms), waits + 1);
                }
                // The very first picture has to find out how fast the device is.
                let limit = if picture == 0 { 20. } else { 6.5 };
                assert!(longest < limit, "{triangles}, {pixels}: {longest} ms in picture {picture}");
                if picture > 6 {
                    assert!(waits as f32 <= 6. + whole * 0.9, "{triangles}, {pixels}: {waits} submissions for {whole} ms");
                }
            }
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
