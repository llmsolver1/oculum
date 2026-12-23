//! How much detail the reader wants against how long it may take: one number, from 0 (faster) to
//! 1 (finer), and everything that follows from it. Without a choice of the reader the device
//! decides, by the time its own pictures take.

/// How well light, shadow and shaded corners are drawn. Another level needs other shaders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum Level {
    Light,
    #[default]
    Medium,
    High,
}
impl Level {
    /// Time of a guide's picture against the one at `High`: `oculum-preview passes` on a software
    /// driver, knee `distal-femur`.
    pub fn cost(self) -> f32 {
        match self {
            Self::Light | Self::Medium => 0.9,
            Self::High => 1.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Detail(pub f32);
impl Default for Detail {
    fn default() -> Self {
        Self::MIDDLE
    }
}
fn between(points: &[[f32; 2]], x: f32) -> f32 {
    let i = points.iter().position(|p| p[0] >= x).unwrap_or(points.len() - 1).max(1);
    let ([x0, y0], [x1, y1]) = (points[i - 1], points[i]);
    y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0., 1.)
}
impl Detail {
    const LOW: Self = Self(0.1);
    const MIDDLE: Self = Self(0.3);
    const HIGH: Self = Self(0.5);

    pub fn new(v: f32) -> Self {
        Self(if v.is_finite() { v.clamp(0., 1.) } else { Self::MIDDLE.0 })
    }
    pub fn level(self) -> Level {
        match self.0 {
            v if v < 0.2 => Level::Light,
            v if v < 0.4 => Level::Medium,
            _ => Level::High,
        }
    }
    /// Time in ms from rest to the finished picture, if the device needs that long.
    pub fn finish(self) -> f32 {
        200. * 2f32.powf(5. * self.0)
    }
    /// Pictures a second of a motion, below which they get smaller instead of fewer.
    pub fn rate(self) -> f32 {
        between(&[[0., 30.], [0.4, 15.], [1., 10.]], self.0)
    }
    /// Device pixels of the stage: at most so many for each point of the page, and in all.
    pub fn density(self) -> f32 {
        between(&[[0., 1.], [0.3, 2.]], self.0)
    }
    pub fn pixels(self, handheld: bool) -> f32 {
        let most = if handheld { 1_600_000. } else { 3_200_000. };
        most * between(&[[0., 0.4], [0.3, 1.]], self.0)
    }
    /// Samples for each pixel of a finished picture.
    pub fn samples(self, most: u32) -> u32 {
        (between(&[[0., 0.3], [0.5, 1.]], self.0) * most as f32).ceil() as u32
    }
}

/// Finds the detail that suits the device. The first pictures are the test; after that it changes
/// rarely, and only when the caller says that nothing plays.
#[derive(Clone, Copy, Debug, Default)]
pub struct Auto {
    now: Detail,
    judged: Option<f64>,
}
/// A picture of a playing motion may take so long (ms) at `High` and at `Medium`: 24 and 15
/// pictures a second with [`crate::plan`]'s share of the time.
const GOOD: f32 = 36.;
const FAIR: f32 = 58.;
/// Time between two changes, in ms.
const PATIENCE: f64 = 60_000.;
impl Auto {
    /// Starts with what suited this device last time.
    pub fn new(last: Option<Detail>) -> Self {
        Self { now: last.unwrap_or_default(), judged: None }
    }
    pub fn detail(&self) -> Detail {
        self.now
    }
    /// A picture of a guide at full size takes `ms` with the present detail. Returns whether the
    /// detail has changed.
    pub fn judge(&mut self, ms: f32, now: f64) -> bool {
        if self.judged.is_some_and(|at| now - at < PATIENCE) || !(ms > 0. && ms.is_finite()) {
            return false;
        }
        let first = self.judged.is_none();
        let time = |d: Detail| ms * d.level().cost() / self.now.level().cost();
        // Going up needs some room, so that it does not go up and down in turns.
        let fits = |d: Detail, most: f32| time(d) <= if d.0 > self.now.0 && !first { most * 0.8 } else { most };
        let best = if fits(Self::BEST, GOOD) {
            Self::BEST
        } else if fits(Detail::MIDDLE, FAIR) {
            Detail::MIDDLE
        } else {
            Detail::LOW
        };
        self.judged = Some(now);
        std::mem::replace(&mut self.now, best) != best
    }
    const BEST: Detail = Detail::HIGH;
}

/// Pictures a second of a motion whose pictures take `ms`.
pub fn rate(ms: f32) -> f32 {
    (1_000. * crate::plan::SHARE / ms.max(1.)).min(60.)
}
/// "Sharp in 0.4 s, 28 pictures a second": what a reader gets for the detail. `ms`: one picture
/// at full size. `samples`: how many the finished one has.
pub fn promise(ms: f32, samples: u32, rate: f32) -> String {
    let sharp = (crate::plan::SETTLE as f32 + ms * samples.max(1) as f32) / 1000.;
    let sharp = if sharp < 0.95 { format!("{:.1}", sharp.max(0.1)) } else { format!("{sharp:.0}") };
    format!("Sharp in {sharp} s, {:.0} pictures a second", rate.clamp(1., 60.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_detail_never_gives_less() {
        let all: Vec<Detail> = (0..=20).map(|i| Detail::new(i as f32 / 20.)).collect();
        for w in all.windows(2) {
            let (a, b) = (w[0], w[1]);
            assert!(a.finish() < b.finish() && a.rate() >= b.rate() && a.level() <= b.level());
            assert!(a.density() <= b.density() && a.pixels(true) <= b.pixels(true) && a.samples(17) <= b.samples(17));
        }
        assert!((all[0].finish() - 200.).abs() < 1. && all[20].finish() > 5_000.);
        assert_eq!((all[20].samples(17), all[0].density()), (17, 1.));
        assert_eq!(Detail::new(f32::NAN), Detail::default());
    }

    #[test]
    fn the_device_finds_its_detail_and_keeps_it() {
        // ms at `High` for a full picture, and what suits.
        for (high, wanted) in [(6., Level::High), (30., Level::High), (58., Level::Medium), (98., Level::Light), (400., Level::Light)] {
            let mut auto = Auto::default();
            let (mut now, mut changes) = (0., 0);
            for i in 0..600 {
                let noise = 1. + 0.1 * ((i * 37 % 17) as f32 / 8. - 1.);
                changes += u32::from(auto.judge(high * auto.detail().level().cost() * noise, now));
                now += 1_000.;
            }
            assert_eq!(auto.detail().level(), wanted, "{high} ms");
            assert!(changes <= 2, "{high} ms: {changes} changes in ten minutes");
        }
    }

    #[test]
    fn the_promise_is_plain() {
        assert_eq!(promise(24., 16, 28.2), "Sharp in 0.4 s, 28 pictures a second");
        assert_eq!(promise(300., 17, 3.), "Sharp in 5 s, 3 pictures a second");
        assert_eq!(promise(1., 1, 400.), "Sharp in 0.1 s, 60 pictures a second");
    }
}
