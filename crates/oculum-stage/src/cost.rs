//! What a picture will cost, before it is drawn. The time of a renderer is close to
//! `a + b * x`, where `x` is pixels times samples: `a` is the part that does not depend on the
//! size, such as moving vertices. Both are learned from the last pictures.
//!
//! A single time can be wrong by any factor: the first use of a shader, an upload, a driver that
//! notes nonsense. So the middle of several decides, never one of them.

const KEPT: usize = 9;
/// A time so many times away from what was expected is not believed, unless it stays so.
const ODD: f32 = 10.;
const STAYS: u8 = 3;

/// A line through the last pictures, by the middle of all slopes between them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fit {
    /// Work and ms of the last pictures, the newest first.
    last: [(f32, f32); KEPT],
    seen: u32,
    odd: u8,
    /// The part of a large picture's time that does not depend on its size, from the last time that
    /// pictures of different size told it.
    fixed: Option<f32>,
    /// The last picture of quite another size. Many small ones in a row would push it out of `last`, and
    /// then nothing tells how long a large one takes.
    other: Option<(f32, f32)>,
}
/// The same for a device that has drawn only one size so far. Smaller pictures would seem too cheap.
const FIXED: f32 = 0.3;
fn middle(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}
impl Fit {
    /// Work is counted in millions, so that the numbers stay near one.
    const UNIT: f32 = 1e-6;

    fn all(&self) -> &[(f32, f32)] {
        &self.last[..(self.seen as usize).min(KEPT)]
    }
    pub fn known(&self) -> bool {
        self.seen > 0
    }
    /// Few pictures so far: every one can change the estimate a lot.
    pub fn learning(&self) -> bool {
        self.seen < 4
    }
    /// A picture of about this work, or more, has been measured. Without one a guess from smaller
    /// pictures can be far too high.
    pub fn tested(&self, work: f32) -> bool {
        self.all().iter().any(|p| p.0 >= work * Self::UNIT * 0.7)
    }
    /// ms for no work and for a million.
    fn line(&self) -> (f32, f32) {
        let all = self.all();
        let mut slopes = [0f32; KEPT * KEPT];
        let mut n = 0;
        for (i, p) in all.iter().enumerate() {
            for q in &all[..i] {
                if (p.0 - q.0).abs() > 0.3 * p.0.max(q.0) {
                    slopes[n] = (p.1 - q.1) / (p.0 - q.0);
                    n += 1;
                }
            }
        }
        if n == 0
            && let Some(q) = self.other
        {
            for p in all.iter().filter(|p| (p.0 - q.0).abs() > 0.3 * p.0.max(q.0)) {
                slopes[n] = (p.1 - q.1) / (p.0 - q.0);
                n += 1;
            }
        }
        let mut one = [0f32; KEPT];
        let mut of = |f: &dyn Fn(&(f32, f32)) -> f32| {
            all.iter().zip(&mut one).for_each(|(p, v)| *v = f(p));
            middle(&mut one[..all.len()])
        };
        let whole = of(&|p| p.1 / p.0);
        // Pictures of one size cannot tell the two parts apart.
        let b = if n > 0 { middle(&mut slopes[..n]).clamp(whole * 0.02, whole) } else { whole * (1. - self.fixed.unwrap_or(FIXED)) };
        (of(&|p| p.1 - b * p.0).max(0.), b)
    }
    /// Expected GPU time in ms for `work` (pixels times samples).
    pub fn predict(&self, work: f32) -> Option<f32> {
        self.known().then(|| {
            let (a, b) = self.line();
            a + b * work * Self::UNIT
        })
    }
    /// Expected ms that do not depend on the size, or 0.
    pub fn fixed(&self) -> f32 {
        if self.known() { self.line().0 } else { 0. }
    }
    /// The work that fits into `budget` ms. When the fixed part alone is over the budget, a
    /// tiny picture would be hardly faster, so it stops at one and a half times that part.
    pub fn reach(&self, budget: f32) -> Option<f32> {
        self.known().then(|| {
            let (a, b) = self.line();
            (budget - a).max(a * 0.5) / b / Self::UNIT
        })
    }
    /// A picture of `work` took `ms`. Leave out those in which something was made for the first time.
    pub fn observe(&mut self, work: f32, ms: f32) {
        if !(work > 0. && ms > 0. && work.is_finite() && ms.is_finite()) {
            return;
        }
        let strange = self.predict(work).is_some_and(|p| self.tested(work) && (ms > ODD * p.max(0.1) || ms * ODD < p));
        if strange {
            self.odd += 1;
            if self.odd < STAYS {
                return;
            }
            // It stays: what was known is of no use any more.
            *self = Self::default();
        }
        self.odd = 0;
        // The first ones can include all kinds of first uses.
        let before = self.last[0];
        if self.seen >= 4 && (before.0 - work * Self::UNIT).abs() > 0.3 * before.0.max(work * Self::UNIT) {
            self.other = Some(before);
        }
        self.last.rotate_right(1);
        self.last[0] = (work * Self::UNIT, ms);
        self.seen = self.seen.saturating_add(1);
        let (least, most) = self.all().iter().fold((f32::MAX, 0f32), |(a, b), p| (a.min(p.0), b.max(p.0)));
        if self.seen >= 4 && least < most * 0.7 {
            let (a, b) = self.line();
            self.fixed = Some((a / (a + b * most).max(1e-6)).min(0.95));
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
        // Smaller pictures say little about a sharp one. The first of those is the test.
        if !fit.tested(least) {
            return full;
        }
        let goal = match fit.predict(full) {
            None => full,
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
        assert!(near(fit.predict(5e5).unwrap(), 13., 0.01), "a part that is always there is assumed");
        assert!(fit.tested(1.2e6) && !fit.tested(2e6));
        // 12 ms of vertices: no size meets 8 ms, so it stops at 18 ms instead of a stamp.
        let mut fit = Fit::default();
        for i in 0..20 {
            let work = [1e5, 1e6][i % 2];
            fit.observe(work, 12. + 12. * work * 1e-6);
        }
        let reach = fit.reach(8.).unwrap();
        assert!(near(reach, 5e5, 0.15), "{reach}");
    }

    /// What the owner's laptop did: one picture took seconds, because everything in it was new.
    #[test]
    fn a_wrong_time_does_not_decide() {
        // The first one is wrong already. A few right ones correct that.
        let mut fit = Fit::default();
        fit.observe(2e6, 4_000.);
        for _ in 0..4 {
            fit.observe(2e6, 60.);
        }
        assert!(near(fit.predict(2e6).unwrap(), 60., 0.1), "{:?}", fit.predict(2e6));
        // Later ones change nothing, also when a few come close together.
        for i in 0..60 {
            fit.observe(2e6, if i % 20 < 2 { 3_000. } else if i % 7 == 0 { 180. } else { 60. });
            assert!(near(fit.predict(2e6).unwrap(), 60., 0.1), "{i}: {:?}", fit.predict(2e6));
        }
        // A device that really has become slow is believed after some pictures.
        for _ in 0..8 {
            fit.observe(2e6, 900.);
        }
        assert!(near(fit.predict(2e6).unwrap(), 900., 0.1));
    }

    fn noise(i: usize) -> f32 {
        1. + 0.12 * ((i * 37 % 17) as f32 / 8. - 1.)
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
}
