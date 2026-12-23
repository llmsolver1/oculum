//! What a picture will cost, before it is drawn. The time of a renderer is close to
//! `a + b * x`, where `x` is pixels times samples: `a` is the part that does not depend on the
//! size, such as moving vertices. Both are learned from every finished picture.

/// Older pictures count this much less each time.
const MEMORY: f64 = 0.88;

/// A running least-squares line, and how much slower than that line the device is just now.
#[derive(Clone, Copy, Debug)]
pub struct Fit {
    n: f64,
    x: f64,
    y: f64,
    xx: f64,
    xy: f64,
    load: f32,
    seen: u32,
}
impl Default for Fit {
    fn default() -> Self {
        Self { n: 0., x: 0., y: 0., xx: 0., xy: 0., load: 1., seen: 0 }
    }
}
impl Fit {
    /// Work is counted in millions, so that the sums stay near one.
    const UNIT: f64 = 1e-6;

    pub fn known(&self) -> bool {
        self.seen > 0
    }
    /// Few pictures so far: every one can change the estimate a lot.
    pub fn learning(&self) -> bool {
        self.seen < 4
    }
    fn line(&self) -> (f64, f64) {
        let (mx, my) = (self.x / self.n, self.y / self.n);
        let (var, cov) = (self.xx / self.n - mx * mx, self.xy / self.n - mx * my);
        // Pictures of one size cannot tell the two parts apart: assume that work decides.
        let b = if var > mx * mx * 0.02 { cov / var } else { my / mx };
        let b = b.clamp(my / mx * 0.02, my / mx);
        (my - b * mx, b)
    }
    /// Expected GPU time in ms for `work` (pixels times samples).
    pub fn predict(&self, work: f32) -> Option<f32> {
        self.known().then(|| {
            let (a, b) = self.line();
            (a + b * f64::from(work) * Self::UNIT) as f32 * self.load
        })
    }
    /// The work that fits into `budget` ms. When the fixed part alone is over the budget, a
    /// tiny picture would be hardly faster, so it stops at one and a half times that part.
    pub fn reach(&self, budget: f32) -> Option<f32> {
        self.known().then(|| {
            let (a, b) = self.line();
            let spare = (f64::from(budget / self.load) - a).max(a * 0.5);
            (spare / b / Self::UNIT) as f32
        })
    }
    /// A picture of `work` took `ms`.
    pub fn observe(&mut self, work: f32, ms: f32) {
        if !(work > 0. && ms > 0. && work.is_finite() && ms.is_finite()) {
            return;
        }
        if let Some(expected) = self.predict(work) {
            // Something else uses the GPU: react to the first slow picture, forget slowly.
            let now = (ms / (expected / self.load).max(1e-3)).clamp(1., 12.);
            self.load = if now > self.load { now } else { self.load + (now - self.load) * 0.25 };
        }
        let (x, y) = (f64::from(work) * Self::UNIT, f64::from(ms / self.load.max(1.)));
        for sum in [&mut self.n, &mut self.x, &mut self.y, &mut self.xx, &mut self.xy] {
            *sum *= MEMORY;
        }
        self.n += 1.;
        self.x += x;
        self.y += y;
        self.xx += x * x;
        self.xy += x * y;
        self.seen = self.seen.saturating_add(1);
        // A load that stays is the device. Move it into the line, a little each time.
        if self.load > 1. {
            let part = self.load.powf(0.12);
            self.load /= part;
            self.y *= f64::from(part);
            self.xy *= f64::from(part);
        }
    }
}

/// A device that needs more and more time for the same work is getting hot, or saves its
/// battery. Working less lets it cool down, before it slows down for everything.
#[derive(Clone, Copy, Debug)]
pub struct Heat {
    /// Time for a fixed amount of work when cool, and in the last seconds.
    cool: f32,
    warm: f32,
    at: f64,
    share: f32,
}
impl Default for Heat {
    fn default() -> Self {
        Self { cool: 0., warm: 0., at: 0., share: 1. }
    }
}
/// The amount of work that is compared.
const PROBE: f32 = 300_000.;
impl Heat {
    /// Share of the usual budget to use.
    pub fn share(&self) -> f32 {
        self.share
    }
    pub fn observe(&mut self, fit: &Fit, now: f64) {
        let Some(cost) = fit.predict(PROBE).filter(|_| !fit.learning()) else { return };
        if self.cool == 0. {
            (self.cool, self.warm, self.at) = (cost, cost, now);
            return;
        }
        let seconds = ((now - self.at) / 1000.).clamp(0., 5.) as f32;
        self.at = now;
        // A few seconds decide, not a single picture.
        self.warm += (cost - self.warm) * (seconds / 4.).min(1.);
        // The cool value follows downwards; upwards only over many minutes.
        let pace = if self.warm < self.cool { 0.5 } else { 0.001 };
        self.cool += (self.warm - self.cool) * (seconds * pace).min(1.);
        let hot = self.warm / self.cool.max(1e-6) / 1.2;
        let goal = if hot > 1. { (1. / hot).max(0.35) } else { 1. };
        // Down within some seconds, up again in a minute or so.
        self.share += (goal - self.share).clamp(-0.08 * seconds, 0.012 * seconds);
    }
}

/// The size of pictures that have to be ready in time. Falls at once, rises step by step.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    /// Half-octaves below the full stage.
    step: u32,
    /// Pictures in a row that left room for a better one, and that were too slow.
    good: u32,
    slow: u32,
    /// How many of them it takes to grow by one step. Doubles when growing was a mistake.
    patience: u32,
    /// Pictures since the size last grew.
    grown: u32,
    set: bool,
}
impl Default for Size {
    fn default() -> Self {
        Self { step: 0, good: 0, slow: 0, patience: PATIENCE, grown: u32::MAX, set: false }
    }
}
const PATIENCE: u32 = 6;
const MOST_PATIENCE: u32 = 48;
/// Falling again this soon after growing means that growing was a mistake.
const TRIAL: u32 = 40;
/// Pixels of the first picture on an unknown device.
const UNKNOWN: f32 = 40_000.;
const FEWEST: f32 = 12_000.;

fn scaled(full: f32, step: u32) -> f32 {
    full * 0.5f32.powf(step as f32 * 0.5)
}
/// The fewest steps down from `full` to at most `pixels`.
fn step_for(full: f32, pixels: f32) -> u32 {
    let most = ((full / FEWEST).log2().max(0.) * 2.).ceil() as u32;
    (((full / pixels.max(1.)).log2() * 2. - 1e-3).ceil().max(0.) as u32).min(most)
}

impl Size {
    /// Pixels for the next picture on a stage of `full` pixels.
    pub fn pixels(&mut self, fit: &Fit, full: f32, budget: f32) -> f32 {
        let fits = step_for(full, fit.reach(budget).unwrap_or(UNKNOWN));
        if !self.set || fit.learning() {
            (self.step, self.good, self.set) = (fits, 0, true);
        } else if fits > self.step + 1 || fits > self.step && self.slow > 2 {
            // Far too slow counts at once, a little only the third time in a row: it can be chance.
            if self.grown < TRIAL {
                self.patience = (self.patience * 2).min(MOST_PATIENCE);
            }
            (self.step, self.good, self.slow, self.grown) = (fits, 0, 0, u32::MAX);
        } else if self.good >= self.patience && self.step > 0 {
            (self.step, self.good, self.grown) = (self.step - 1, 0, 0);
        }
        scaled(full, self.step)
    }
    /// A picture of the current size has been measured.
    pub fn judge(&mut self, fit: &Fit, full: f32, budget: f32) {
        let better = self.step > 0
            && fit.predict(scaled(full, self.step - 1)).is_some_and(|ms| ms <= budget * 0.8);
        self.good = if better { self.good + 1 } else { 0 };
        let slow = fit.reach(budget).is_some_and(|pixels| step_for(full, pixels) > self.step);
        self.slow = if slow { self.slow + 1 } else { 0 };
        self.grown = self.grown.saturating_add(1);
        if self.grown == TRIAL * 3 {
            self.patience = PATIENCE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32, part: f32) -> bool {
        (a - b).abs() <= part * b.abs().max(0.05)
    }

    #[test]
    fn the_line_is_found_from_pictures_of_different_size() {
        for (a, b) in [(0.4, 3.), (6., 2.), (0., 40.), (30., 300.)] {
            let time = |work: f32| a + b * work * 1e-6;
            let mut fit = Fit::default();
            assert!(fit.predict(1e6).is_none() && fit.reach(8.).is_none());
            for i in 0..24 {
                let work = [40_000., 250_000., 1_000_000., 500_000.][i % 4];
                fit.observe(work, time(work));
            }
            for work in [60_000., 700_000., 2_000_000.] {
                let ms = fit.predict(work).unwrap();
                assert!(near(ms, time(work), 0.12), "{a} + {b}x at {work}: {ms} for {}", time(work));
            }
        }
    }

    #[test]
    fn one_size_gives_a_proportional_guess_and_a_fixed_part_is_not_chased() {
        let mut fit = Fit::default();
        for _ in 0..5 {
            fit.observe(1e6, 20.);
        }
        assert!(near(fit.predict(5e5).unwrap(), 10., 0.01));
        // 12 ms of vertices: no size meets 8 ms, so it stops at 18 ms instead of a stamp.
        let mut fit = Fit::default();
        for i in 0..20 {
            let work = [1e5, 1e6][i % 2];
            fit.observe(work, 12. + 12. * work * 1e-6);
        }
        let reach = fit.reach(8.).unwrap();
        assert!(near(reach, 5e5, 0.15), "{reach}");
    }

    #[test]
    fn a_sudden_load_counts_at_once_and_is_forgotten_slowly() {
        let mut fit = Fit::default();
        for i in 0..12 {
            let work = [2e5, 1e6][i % 2];
            fit.observe(work, work * 6e-6);
        }
        fit.observe(1e6, 24.);
        assert!(fit.predict(1e6).unwrap() > 18., "{:?}", fit.predict(1e6));
        fit.observe(5e5, 3.);
        assert!(fit.predict(1e6).unwrap() > 9., "one good picture is no proof");
        for _ in 0..30 {
            fit.observe(1e6, 6.);
        }
        assert!(near(fit.predict(1e6).unwrap(), 6., 0.1), "{:?}", fit.predict(1e6));
    }

    /// Draws for `n` pictures; `time(i, work)` is the real cost. Returns (pixels, ms) of each.
    fn play(fit: &mut Fit, size: &mut Size, n: usize, budget: f32, time: impl Fn(usize, f32) -> f32) -> Vec<(f32, f32)> {
        const FULL: f32 = 1_024_000.;
        (0..n)
            .map(|i| {
                let pixels = size.pixels(fit, FULL, budget);
                let ms = time(i, pixels);
                fit.observe(pixels, ms);
                size.judge(fit, FULL, budget);
                (pixels, ms)
            })
            .collect()
    }
    /// How often the size turned from growing to shrinking.
    fn swings(run: &[(f32, f32)]) -> usize {
        let mut last = 0.;
        let mut n = 0;
        for w in run.windows(2) {
            let change = w[1].0 - w[0].0;
            if change < 0. && last > 0. {
                n += 1;
            }
            if change != 0. {
                last = change;
            }
        }
        n
    }
    fn noise(i: usize) -> f32 {
        1. + 0.12 * ((i * 37 % 17) as f32 / 8. - 1.)
    }

    #[test]
    fn every_device_finds_its_size_and_stays_there() {
        // Fixed ms and ms per megapixel, from a desktop card to a software renderer.
        for (a, b) in [(0.2, 0.8), (0.5, 4.), (1., 9.), (2., 20.), (3., 80.), (5., 600.), (40., 3_000.)] {
            let (mut fit, mut size) = Default::default();
            let run = play(&mut fit, &mut size, 400, 8., |i, px| (a + b * px * 1e-6) * noise(i));
            let settled = &run[60..];
            let late = settled.iter().filter(|r| r.1 > 8. * 1.25).count();
            let smallest = settled.iter().all(|r| r.0 <= FEWEST * 1.5);
            let fixed = a * 1.5 > 8.;
            assert!(late <= 4 || smallest || fixed, "{a}+{b}x: {late} late pictures");
            assert!(swings(settled) <= 2, "{a}+{b}x: {} swings", swings(settled));
            // It also uses what the device can do: the next half-octave would not fit well.
            let last = settled.last().unwrap().0;
            assert!(last >= 1_000_000. || a + b * last * 1.5 * 1e-6 > 8. * 0.68, "{a}+{b}x stays at {last}");
        }
    }

    #[test]
    fn quality_falls_at_once_and_rises_slowly_when_the_load_changes() {
        for (a, b) in [(0.3, 5.), (1., 15.), (2., 60.)] {
            let (mut fit, mut size) = Default::default();
            // Three times slower between pictures 100 and 200.
            let load = |i: usize| if (100..200).contains(&i) { 3. } else { 1. };
            let run = play(&mut fit, &mut size, 400, 8., |i, px| (a + b * px * 1e-6) * load(i) * noise(i));
            let late = run[100..200].iter().filter(|r| r.1 > 11.).count();
            assert!(late <= 3, "{a}+{b}x: {late} late pictures after the load came");
            assert!(run[102].0 < run[99].0, "it did not fall");
            assert!(run[205].0 <= run[199].0 * 1.5, "it rose at once");
            assert!(run[330].0 >= run[99].0 * 0.7, "{a}+{b}x: it never came back: {} of {}", run[330].0, run[99].0);
            assert!(swings(&run[60..]) <= 4, "{} swings", swings(&run[60..]));
        }
    }

    /// A phone that heats up under load and slows down when it is hot.
    #[test]
    fn a_hot_device_works_less_and_recovers_slowly() {
        let run = |careful: bool| {
            let (mut fit, mut size, mut heat) = <(Fit, Size, Heat)>::default();
            let (mut now, mut temperature, mut slowest, mut shares) = (0f64, 0f32, 1f32, Vec::new());
            // Ten minutes of dragging, then five of looking at still pictures.
            while now < 900_000. {
                let budget = 8. * if careful { heat.share() } else { 1. };
                let busy = now < 600_000.;
                let slow = 1. + (temperature - 0.55).max(0.) * 4.;
                let pixels = size.pixels(&fit, 1_600_000., budget);
                let ms = (1. + 18. * pixels * 1e-6) * slow * noise((now / 17.) as usize);
                fit.observe(pixels, ms);
                size.judge(&fit, 1_600_000., budget);
                heat.observe(&fit, now);
                let step = if busy { 16.7f64.max(f64::from(ms)) } else { 400. };
                temperature += (f64::from(ms) / step * 0.000028 * step - f64::from(temperature) * 0.0000095 * step) as f32;
                now += step;
                if busy && now > 60_000. {
                    slowest = slowest.max(slow);
                }
                shares.push((now, heat.share()));
            }
            (slowest, shares)
        };
        let (careless, _) = run(false);
        let (careful, shares) = run(true);
        println!("hot phone: {careless:.2} times slower without the rule, {careful:.2} with it; budget share {:.2} after 10 minutes, {:.2} five minutes later", shares.iter().rfind(|s| s.0 < 600_000.).unwrap().1, shares.last().unwrap().1);
        assert!(careless > 1.35 && careful < careless - 0.08, "{careless} {careful}");
        assert!(shares.iter().rfind(|s| s.0 < 600_000.).unwrap().1 < 0.95);
        assert!(shares.last().unwrap().1 > 0.97, "it does not recover");
        // A steady device is left alone.
        let (mut fit, mut heat) = <(Fit, Heat)>::default();
        for i in 0..5_000 {
            let work = [2e5, 6e5][i % 2];
            fit.observe(work, (0.5 + work * 9e-6) * noise(i) * if i % 211 == 7 { 4. } else { 1. });
            heat.observe(&fit, i as f64 * 17.);
            assert!(heat.share() > 0.93, "{i}: {}", heat.share());
        }
    }

    #[test]
    fn single_hiccups_do_not_start_a_swing() {
        let (mut fit, mut size) = Default::default();
        let run = play(&mut fit, &mut size, 600, 8., |i, px| (0.5 + 7. * px * 1e-6) * if i % 97 == 50 { 5. } else { 1. });
        assert!(swings(&run[40..]) <= 6, "{} swings for 6 hiccups", swings(&run[40..]));
        let full = run[40..].iter().filter(|r| r.0 >= 700_000.).count();
        assert!(full > 380, "only {full} of 560 pictures at a good size");
    }
}
