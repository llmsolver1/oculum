//! Work on its way to the GPU. The next submission is sent while the one before it is still being
//! drawn, so the GPU has no gaps. Gaps cost more than their own time: a GPU that often waits
//! lowers its clock.

/// Submissions under way at once. Each is short, so somebody who needs the GPU waits for two of
/// them at most.
pub const IN_FLIGHT: usize = 2;

/// How long an answer of the GPU may take, in ms, before it counts as hung and a new device is made. A
/// piece of a picture takes some ms, and Windows itself ends a GPU after two seconds. `first`: a pipeline
/// is used for the first time, where some drivers still compile; the browser has done its part before.
/// `simulated`: the processor draws, and a whole pass can take a minute.
pub fn patience(first: bool, simulated: bool) -> f64 {
    match (simulated, first) {
        (true, _) => 180_000.,
        (_, true) => 30_000.,
        _ => 20_000.,
    }
}
/// The same for the browser's compiler.
pub fn patience_to_compile(simulated: bool) -> f64 {
    if simulated { f64::INFINITY } else { 60_000. }
}

/// Browsers round the times that a GPU notes, Chrome to 0.1 ms.
const TICK: f32 = 0.1;

/// GPU time of submissions that overlap.
#[derive(Clone, Copy, Debug, Default)]
pub struct Meter {
    /// When the last one was finished.
    ended: f64,
    /// The device has noted a time that makes sense, so a 0 from it is a very short time. Some
    /// drivers only ever note zeros.
    good: bool,
}
impl Meter {
    /// GPU time in ms of a submission sent at `sent` and finished at `ended` (wall time).
    /// `noted`: what the GPU says itself. Without that, it began when the one before had ended.
    pub fn read(&mut self, noted: Option<f32>, sent: f64, ended: f64) -> f32 {
        let wall = (ended - sent.max(self.ended)).max(0.05) as f32;
        let whole = (ended - sent) as f32;
        self.ended = self.ended.max(ended);
        match noted {
            Some(ms) if ms > 0. && ms <= whole + 2. * TICK => {
                self.good = true;
                ms
            }
            Some(0.) if self.good => TICK * 0.5,
            _ => wall,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_zero_is_a_short_time_and_not_a_long_one() {
        let mut m = Meter::default();
        assert_eq!(m.read(Some(3.2), 0., 5.), 3.2);
        // Drawn in 0.06 ms, answered after 5.
        assert!(m.read(Some(0.), 5., 10.) < TICK);
        // A driver that notes nothing useful.
        let mut m = Meter::default();
        assert_eq!(m.read(Some(0.), 0., 5.), 5.);
        assert_eq!(m.read(Some(1e9), 5., 9.), 4.);
        assert_eq!(m.read(Some(0.), 9., 12.), 3.);
    }

    /// A visitor once would have looked at a dead stage for three minutes.
    #[test]
    fn a_gpu_that_hangs_is_given_up_within_half_a_minute() {
        assert!(patience(true, false) <= 30_000. && patience(false, false) <= 20_000.);
        // Two tries, then the page says so.
        assert!(2. * patience(true, false) <= 60_000. && patience_to_compile(false) <= 60_000.);
        // Slow is not hung where the processor draws.
        assert!(patience(false, true) >= 180_000. && patience_to_compile(true).is_infinite());
    }

    #[test]
    fn overlapping_submissions_are_not_counted_twice() {
        // Three pieces of 4 ms, always two on their way, each answer 1 ms late.
        let mut m = Meter::default();
        let times = [(0., 5.), (0., 9.), (5., 13.)].map(|(sent, ended)| m.read(None, sent, ended));
        assert_eq!(times, [5., 4., 4.]);
    }
}
