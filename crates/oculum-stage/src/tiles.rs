//! Cutting a picture into rectangles that each take a short, even time to draw.

/// GPU time (ms) one submission should take. A GPU that is simulated in software draws only the
/// stage, not the interface, so nothing waits for it; and there every piece is a pass over whole
/// textures, so that small pieces cost far more than the picture.
pub fn step_ms(software: bool) -> f32 {
    if software { 60. } else { 4. }
}

/// Which times pass `i` of the `count` in a submission notes: the start, the end. The passes in
/// between must have no entry at all. WebGPU refuses one with neither, and then drops the whole
/// submission without telling anybody.
pub fn stamps(i: usize, count: usize) -> Option<[bool; 2]> {
    let times = [i == 0, i + 1 == count];
    times.contains(&true).then_some(times)
}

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

/// What every submission costs, however little is in it: the way to the GPU and back. Learned from
/// pairs of submissions of different size. Without it such a device looks slow at any size, and
/// its pictures are cut into more and more ever smaller pieces.
#[derive(Clone, Copy, Debug, Default)]
struct Way {
    ms: f32,
    guesses: [f32; 7],
    guessed: u32,
    /// Pass, work and ms of the last submission.
    last: Option<(&'static str, f32, f32)>,
}
impl Way {
    /// This much work of one pass took `ms`.
    fn observe(&mut self, pass: &'static str, work: f32, ms: f32) {
        let now = (pass, work, ms);
        if let Some(last) = self.last.replace(now).filter(|l| l.0 == pass) {
            let (small, large) = if last.1 < work { (last, now) } else { (now, last) };
            if large.1 >= 1.5 * small.1 {
                let guess = (small.2 * large.1 - large.2 * small.1) / (large.1 - small.1);
                self.guesses.rotate_right(1);
                self.guesses[0] = guess.clamp(0., small.2);
                self.guessed = self.guessed.saturating_add(1);
                // The middle one: a single submission can take long by chance.
                let mut sorted = self.guesses;
                sorted.sort_by(f32::total_cmp);
                self.ms = sorted[sorted.len() / 2];
            }
        }
        self.ms = self.ms.min(ms);
    }
    /// ms of work to send at once. More than `budget` leaves where it would mostly be waiting.
    fn room(self, budget: f32) -> f32 {
        (budget - self.ms).max(2. * self.ms)
    }
    /// The part of `ms` that was work.
    fn work(self, ms: f32) -> f32 {
        (ms - self.ms).max(0.1 * ms)
    }
}

/// How many pixels of one shader fit into a time budget on this device. Learned from every
/// tile, and kept between pictures.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    pixels: f32,
    way: Way,
}
impl Default for Pace {
    fn default() -> Self {
        Self { pixels: 4096., way: Way::default() }
    }
}
impl Pace {
    pub fn pixels(self) -> f32 {
        self.pixels
    }
    /// A tile of `pixels` took `ms`. Grows by at most a factor of two per tile, because the
    /// next part of the picture can be much harder; shrinks faster.
    pub fn observe(&mut self, pixels: u32, ms: f32, budget: f32) {
        if pixels == 0 || !ms.is_finite() {
            return;
        }
        self.way.observe("", pixels as f32, ms);
        let fit = pixels as f32 * self.way.room(budget) / self.way.work(ms).max(0.01);
        // A clipped tile at the edge says little about larger ones.
        let small = (pixels as f32) < self.pixels * 0.5 && fit > self.pixels;
        if !small {
            self.pixels = fit.clamp(self.pixels * 0.2, self.pixels * 2.).clamp((CELL * CELL) as f32, 33_554_432.);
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
#[derive(Clone, Copy, Debug, Default)]
pub struct Pieces {
    /// Each pass with its ms for a million units, and whether it shades pixels.
    rates: [Option<(&'static str, f32, bool)>; 24],
    /// Of passes that draw shapes, and of those that shade the screen. The first write out all targets,
    /// with several samples for a pixel: on a phone or tablet that costs more than what they draw.
    ways: [Way; 2],
    /// Submissions so far.
    sent: u32,
}
impl Pieces {
    /// Pieces of a picture on a device that is not known yet.
    const FIRST: [u32; 2] = [5_000, 3_000];
    const MOST: usize = 48;
    /// Measured with the knee at 1920 x 1080: 12 tiles draw 1.2 million triangles in the main pass, 40
    /// draw 2.7 and 510 draw 22.4.
    pub const TILES: u32 = 12;
    /// Every so many submissions one has another size than it should, to learn from.
    const TRY: u32 = 8;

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
    /// `picture`: pixels of a picture whose tiles each draw the meshes in them again, or 0. It is not
    /// cut into more than [`Self::TILES`]: with many small ones nearly all time goes into triangles.
    pub fn limits(&self, budget: f32, picture: u32) -> [u32; 2] {
        let [triangles, pixels] = self.even(budget);
        // On a device that is known to be very slow, the page still needs its turn now and then: twice
        // as many tiles then, but never more.
        let known = self.rates.iter().flatten().any(|r| r.2);
        let least = if known { pixels.saturating_mul(8).max(picture.div_ceil(2 * Self::TILES)) } else { u32::MAX };
        [triangles, pixels.max(picture.div_ceil(Self::TILES).min(least))]
    }
    fn even(&self, budget: f32) -> [u32; 2] {
        let units = |shades: bool| {
            let slowest = self.rates.iter().flatten().filter(|r| r.2 == shades).map(|r| r.1).fold(0., f32::max);
            (slowest > 0.).then(|| self.ways[usize::from(shades)].room(budget) * 0.5 / slowest * 1e6)
        };
        let [triangles, pixels] = Self::FIRST.map(|v| (v as f32 * (budget / 4.).max(1.)) as u32);
        [
            units(false).map_or(triangles, |u| (u / 3.).clamp(Self::FIRST[0] as f32, 2e6) as u32),
            units(true).map_or(pixels, |u| u.clamp(1_024., 8e6) as u32),
        ]
    }
    /// How many of the `next` pieces to send together. At least one.
    pub fn batch(&self, next: impl IntoIterator<Item = Load>, budget: f32) -> usize {
        let mut next = next.into_iter().peekable();
        let way = self.ways[next.peek().map_or(0, |l| usize::from(l.pixels > 0))];
        let (mut ms, mut count, most) = (0., 0, way.room(budget) * 0.85);
        let kind = next.peek().is_some_and(|l| l.pixels > 0);
        let other = self.sent % Self::TRY == Self::TRY - 1;
        let (mut pass, mut second) = ("", false);
        for load in next.take(Self::MOST) {
            // A pass that has never run goes alone.
            let Some(rate) = self.rate(load.pass) else { return count.max(1) };
            if count > 0 && (load.pixels > 0) != kind {
                break;
            }
            ms += load.units() * rate * 1e-6;
            if count > 0 && ms > most {
                // Two pieces that seem slow already are sent only to find out whether it is the way.
                let open = way.guessed < way.guesses.len() as u32 || load.units() <= 1_600.;
                second = count == 1 && load.pass == pass && (ms < 1.3 * most || open);
                break;
            }
            (pass, count) = (load.pass, count + 1);
        }
        match count {
            0 | 1 if other && second => 2,
            0 | 1 => 1,
            _ if other => count.div_ceil(2),
            _ => count,
        }
    }
    /// These pieces took `ms` together.
    pub fn observe(&mut self, done: &[Load], ms: f32) {
        if done.is_empty() || !(ms > 0. && ms.is_finite()) {
            return;
        }
        self.sent = self.sent.wrapping_add(1);
        let cost = |l: &Load| l.units() * 1e-6;
        // A submission with both costs what its shapes need.
        let way = &mut self.ways[usize::from(done.iter().all(|l| l.pixels > 0))];
        if done.iter().all(|l| l.pass == done[0].pass) {
            way.observe(done[0].pass, done.iter().map(cost).sum(), ms);
        }
        let ms = way.work(ms);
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

    /// A slow first use once made pieces of 500 triangles and 8192 pixels, and one picture into 1698
    /// pieces. Whatever is learned, there are never more than on an unknown device, or twice the tiles.
    #[test]
    fn a_slow_device_does_not_drown_in_pieces() {
        for budget in [4., 60.] {
            let mut pieces = Pieces::default();
            for _ in 0..50 {
                pieces.observe(&[Load { pass: "depth", triangles: 5_000, pixels: 0 }], 2_000.);
                pieces.observe(&[Load { pass: "main", triangles: 0, pixels: 33_334 }], 5_000.);
            }
            for picture in [40_000, 400_000, 2_073_600, 8_294_400] {
                let [triangles, pixels] = pieces.limits(budget, picture);
                assert!(triangles >= 5_000 && picture.div_ceil(pixels) <= 24, "{budget}: {triangles}, {pixels} of {picture}");
            }
        }
    }

    /// Pictures of meshes on devices of different speed, small and quick ones first: submissions
    /// stay short from the first large picture on, and a fast device does not need many.
    #[test]
    fn submissions_fit_the_device() {
        // Milliseconds for a million triangles and for a million pixels of the slowest pass.
        for (triangles, pixels, way) in [(0.5, 0.6, 0.2), (4., 5., 0.2), (40., 60., 0.2), (400., 900., 0.2), (4., 12., 8.), (400., 900., 15.)] {
            let mut pieces = Pieces::default();
            let cost = |l: &Load| {
                let pixel = match l.pass { "light" => pixels, "present" => pixels * 0.1, _ => 0. };
                l.triangles as f32 * triangles * 1e-6 + l.pixels as f32 * pixel * 1e-6
            };
            for (picture, size) in [12_000, 12_000, 12_000, 12_000, 1_000_000, 12_000, 2_000_000, 2_000_000, 2_000_000].into_iter().enumerate() {
                let [t, p] = pieces.limits(4., 0);
                let cut = |pass, all: u32, each: u32| (0..all.div_ceil(each)).map(move |i| (pass, each.min(all - i * each)));
                let mut left: std::collections::VecDeque<Load> = cut("depth", 1_000_000, t)
                    .map(|(pass, triangles)| Load { pass, triangles, pixels: 0 })
                    .chain(cut("light", size, p).chain(cut("present", size, p)).map(|(pass, pixels)| Load { pass, triangles: 0, pixels }))
                    .collect();
                let (mut longest, mut waits, whole) = (0f32, 0, left.iter().map(cost).sum::<f32>());
                while !left.is_empty() {
                    let done: Vec<Load> = left.drain(..pieces.batch(left.iter().copied(), 4.)).collect();
                    let ms = way + done.iter().map(cost).sum::<f32>();
                    pieces.observe(&done, ms);
                    (longest, waits) = (longest.max(ms), waits + 1);
                }
                // The very first picture has to find out how fast the device is.
                let limit = if picture == 0 { 20. } else { 6.5 } + 4. * way;
                assert!(longest < limit, "{triangles}, {pixels}, {way}: {longest} ms in picture {picture}");
                if picture > 6 {
                    assert!(waits as f32 <= 6. + whole * 0.9, "{triangles}, {pixels}, {way}: {waits} submissions for {whole} ms");
                    // At least as much of the time is work as is waiting, apart from the last pieces.
                    assert!(waits as f32 * way <= whole * 1.2 + 8. * way, "{triangles}, {pixels}, {way}: {waits} submissions for {whole} ms");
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
        // Milliseconds per pixel, from a fast desktop to a software GPU, and per submission.
        for (cost, way) in [(1e-7, 0.3), (1e-5, 0.3), (1e-3, 0.3), (0.03, 0.3), (1e-5, 8.), (1e-3, 15.)] {
            let mut pace = Pace::default();
            let mut longest: f32 = 0.;
            for picture in 0..6 {
                let mut tiles = Tiles::new([1280, 800]);
                let mut n = 0;
                while !tiles.done() && n < 400 {
                    let [x, y, w, h] = tiles.next(pace.pixels());
                    // The subject in the middle is four times as hard as the backdrop.
                    let hard = (x + w / 2).abs_diff(640) < 300 && (y + h / 2).abs_diff(400) < 250;
                    let ms = way + (w * h) as f32 * cost * if hard { 4. } else { 1. };
                    pace.observe(w * h, ms, 4.);
                    n += 1;
                    if picture > 0 {
                        longest = longest.max(ms);
                    }
                }
                if cost >= 1e-3 && way > 10. && picture > 2 {
                    assert!(n < 120, "{n} tiles of {way} ms and more for a picture of {} ms", 1_024_000. * cost);
                }
                if cost <= 1e-6 && picture > 2 {
                    assert!(n <= 2, "a fast device draws the picture at once, not in {n} tiles");
                }
            }
            assert!(longest <= 4. * 4. * 2. + 0.5 + 9. * way, "{cost}, {way}: a step of {longest} ms");
        }
    }
}
