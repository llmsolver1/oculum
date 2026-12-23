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
    /// Expected ms that do not depend on the size, or 0.
    pub fn fixed(&self) -> f32 {
        if self.known() { self.line().0.max(0.) as f32 * self.load } else { 0. }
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
///
/// A GPU with little to do lowers its clock, and then needs more time as well. Less work would
/// make that worse, so only times from a GPU that has been at work without gaps count.
#[derive(Clone, Copy, Debug)]
pub struct Heat {
    /// Share of the last half second or so in which the GPU was at work, and when that was noted.
    usage: f32,
    ended: f64,
    /// Time for a fixed amount of work when cool, and in the last seconds.
    cool: f32,
    warm: f32,
    at: f64,
    share: f32,
}
impl Default for Heat {
    fn default() -> Self {
        Self { usage: 0., ended: 0., cool: 0., warm: 0., at: 0., share: 1. }
    }
}
/// The amount of work that is compared.
const PROBE: f32 = 300_000.;
/// From this use on the clock is up, and a time says how fast the device can be.
const AT_WORK: f32 = 0.75;
impl Heat {
    /// Share of the usual budget to use.
    pub fn share(&self) -> f32 {
        self.share
    }
    /// Share of the time in which the GPU was at work lately.
    pub fn usage(&self, now: f64) -> f32 {
        self.usage * (-(now - self.ended).max(0.) / 400.).exp() as f32
    }
    /// A picture that took `ms` was finished at `now`.
    pub fn observe(&mut self, fit: &Fit, ms: f32, now: f64) {
        let passed = (now - self.ended).max(1e-3) as f32;
        let part = 1. - (-passed / 400.).exp();
        self.usage += ((ms / passed).min(1.) - self.usage) * part;
        self.ended = now;
        // It may be this rule that leaves gaps.
        if self.usage < AT_WORK * self.share.max(0.7) {
            // Time without work lets a hot device cool down.
            self.share += (1. - self.share).min(0.012 * passed.min(5_000.) / 1000.);
            self.at = now;
            return;
        }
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

/// The size of pictures that show a motion nobody steers. They stay as sharp as a still view, and
/// a slower device shows fewer of them. Only below a rate that no longer looks like motion do they
/// get smaller. The size is chosen when a step begins and then kept: a picture that turns from
/// sharp to soft is seen at once, a lower rate hardly.
#[derive(Clone, Copy, Debug, Default)]
pub struct Steady {
    pixels: f32,
    full: f32,
    /// Since when another size would suit much better.
    wrong: Option<f64>,
}
/// Within a step a size that is wrong for this long (ms) changes after all: another program uses
/// the GPU, or has stopped doing so.
const WRONG: f64 = 4_000.;
impl Steady {
    /// The size of the last picture, or as large as it gets.
    pub fn size(&self) -> f32 {
        if self.pixels > 0. { self.pixels } else { f32::INFINITY }
    }
    /// Pixels for the next picture: `full`, or what takes at most `limit` ms, but never fewer
    /// than `least`. `fresh`: a step begins, or a hand has just let go.
    pub fn pixels(&mut self, fit: &Fit, full: f32, least: f32, limit: f32, fresh: bool, now: f64) -> f32 {
        let least = least.min(full);
        let goal = match fit.predict(full) {
            None => UNKNOWN.min(full),
            Some(ms) if ms <= limit => full,
            // In eighths of an octave, so that a little noise does not count.
            Some(_) => {
                let below = (full / fit.reach(limit).unwrap_or(full).max(1.)).log2().max(0.);
                (full * 0.5f32.powf((below * 8.).ceil() / 8.)).max(least)
            }
        };
        let old = std::mem::replace(&mut self.full, full) != full || self.pixels == 0. || fit.learning();
        // A size that already plays may be a little too slow, and growing needs some room.
        let slow = self.pixels > least && fit.predict(self.pixels).is_some_and(|ms| ms > limit * 1.15);
        let room = goal > self.pixels && fit.predict(goal).is_some_and(|ms| ms < limit * 0.95);
        if old || fresh && (slow || room) {
            (self.pixels, self.wrong) = (goal, None);
        } else if room || slow && fit.predict(self.pixels).is_some_and(|ms| ms > limit * 1.8) {
            if now - *self.wrong.get_or_insert(now) > WRONG {
                // One step down at a time.
                (self.pixels, self.wrong) = (goal.max(self.pixels * 0.7), None);
            }
        } else {
            self.wrong = None;
        }
        self.pixels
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
            let (mut fit, mut heat) = <(Fit, Heat)>::default();
            let (mut now, mut temperature, mut slowest, mut shares) = (0f64, 0f32, 1f32, Vec::new());
            // Ten minutes of a motion that plays, then five of looking at still pictures.
            while now < 900_000. {
                let share = 0.88 * if careful { heat.share() } else { 1. };
                let busy = now < 600_000.;
                let slow = 1. + (temperature - 0.55).max(0.) * 4.;
                let ms = (1. + 18. * 1.6) * slow * noise((now / 17.) as usize);
                fit.observe(1_600_000., ms);
                heat.observe(&fit, ms, now);
                let step = if busy { f64::from(ms / share) } else { 4_000. };
                temperature += (f64::from(ms) * 0.000011 - f64::from(temperature) * 0.0000095 * step) as f32;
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
            heat.observe(&fit, 16., i as f64 * 17.);
            assert!(heat.share() > 0.93, "{i}: {}", heat.share());
        }
    }

    /// A GPU that is half idle lowers its clock. That is no reason to give it even less to do.
    #[test]
    fn a_clock_that_falls_with_little_to_do_is_not_heat() {
        let (mut fit, mut heat, mut clock, mut now) = (Fit::default(), Heat::default(), 1f32, 0.);
        for i in 0..20_000 {
            let work = [2e5, 3e5][i % 2] * heat.share();
            let ms = (0.5 + 26e-6 * work) / clock;
            let period = 16.7f32.max(ms);
            clock = (clock + if ms / period > 0.94 { 0.02 } else if ms / period < 0.6 { -0.02 } else { 0. }).clamp(0.4, 1.);
            now += f64::from(period);
            fit.observe(work, ms);
            heat.observe(&fit, ms, now);
        }
        assert!(heat.share() > 0.98, "{} of the budget is left", heat.share());
    }

    /// Pictures of a motion: sharp from the start, and no change while it plays.
    #[test]
    fn a_motion_keeps_its_size() {
        const FULL: f32 = 2e6;
        for (a, b) in [(0.5, 3.), (3., 8.), (8., 20.), (8., 28.), (9., 60.)] {
            let (mut fit, mut size) = <(Fit, Steady)>::default();
            let (mut now, mut sizes) = (0., vec![]);
            for i in 0..2_000 {
                let pixels = size.pixels(&fit, FULL, FULL * 0.5, 58., i % 400 == 0, now);
                let ms = (a + b * pixels * 1e-6) * noise(i) * if i % 97 == 50 { 3. } else { 1. };
                fit.observe(pixels, ms);
                now += f64::from(ms) * 1.15;
                sizes.push(pixels);
            }
            let changes = sizes[4..].windows(2).filter(|w| w[0] != w[1]).count();
            assert!(changes <= 1, "{a}+{b}x: {changes} changes");
            let last = *sizes.last().unwrap();
            assert!(last == FULL || a + b * FULL * 1e-6 > 50., "{a}+{b}x stays at {last}");
            assert!(last >= FULL * 0.5);
        }
        // Another program takes the GPU for ten seconds: one or two steps down, and back later.
        let (mut fit, mut size, mut now) = (Fit::default(), Steady::default(), 0.);
        let mut at = [0f32; 3];
        for i in 0..4_000 {
            let load = if (10_000. ..20_000.).contains(&now) { 6. } else { 1. };
            let pixels = size.pixels(&fit, FULL, FULL * 0.3, 58., false, now);
            let ms = (2. + 10. * pixels * 1e-6) * load * noise(i);
            fit.observe(pixels, ms);
            now += f64::from(ms) * 1.15;
            at[if now < 10_000. { 0 } else if now < 20_000. { 1 } else { 2 }] = pixels;
        }
        assert!(at[0] == FULL && at[1] < FULL && at[2] == FULL, "{at:?}");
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
