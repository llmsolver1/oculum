//! Where the pictures of the stage come from. Both sources draw on a canvas of their own, one
//! above the other, so a change is a fade and the stage is never empty in between.
//!
//! - **Live**: a renderer draws them on this device, as well as it can in time.
//! - **Film**: they were made at build time by the same renderer. They need no GPU at all.
//!
//! The choice follows measurements, never the name of a device.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
use std::rc::Rc;

/// A source of pictures. Everything it does is short; loading and drawing go on beside it.
pub(crate) trait PictureSource<V> {
    /// The stage shows `view` from now on. `active`: this source is the chosen one.
    fn show(&mut self, view: &Rc<V>, active: bool, now: f64);
    /// It has a picture of the open view.
    fn ready(&self, now: f64) -> bool;
    /// Puts its picture on its canvas, covering what is below by `opacity`. Returns whether
    /// the next display frame will look different by itself.
    fn paint(&mut self, opacity: f32, now: f64) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Live,
    Film,
}
/// What the browser offers for drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Adapter {
    /// Not asked yet.
    #[default]
    Unknown,
    /// No WebGPU.
    None,
    /// WebGPU that is computed on the CPU.
    Software,
    Hardware,
}

/// A live source that misses even its smallest budget for this long (ms) gives up.
const PATIENCE: f64 = 1_000.;
/// It may try again after this long, and after twice as long each time it fails again.
const RETRY: f64 = 30_000.;
const LONGEST_RETRY: f64 = 480_000.;
/// Keeping up for this long means that the trouble is over.
const PROVEN: f64 = 20_000.;

/// Chooses the source of the stage.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chooser {
    pub adapter: Adapter,
    /// Since when the live source is late, and since when it is not.
    late: Option<f64>,
    good: Option<f64>,
    /// It gave up, until then.
    until: f64,
    pause: f64,
}
impl Default for Chooser {
    fn default() -> Self {
        Self { adapter: Adapter::Unknown, late: None, good: None, until: 0., pause: RETRY }
    }
}
impl Chooser {
    /// The live source has drawn something. `late`: it took longer than its smallest budget
    /// allows, at its smallest size.
    pub(crate) fn measured(&mut self, late: bool, now: f64) {
        if !late {
            self.late = None;
            let since = *self.good.get_or_insert(now);
            if now - since > PROVEN {
                self.pause = RETRY;
            }
            return;
        }
        self.good = None;
        let since = *self.late.get_or_insert(now);
        if now - since >= PATIENCE {
            self.until = now + self.pause;
            self.pause = (self.pause * 2.).min(LONGEST_RETRY);
            self.late = None;
        }
    }
    /// The source for a view. `film`: there are pictures of it.
    pub(crate) fn choose(&self, film: bool, now: f64) -> Kind {
        let live = match self.adapter {
            Adapter::None => false,
            Adapter::Software => !film,
            Adapter::Unknown | Adapter::Hardware => now >= self.until || !film,
        };
        if live { Kind::Live } else { Kind::Film }
    }
}

/// Which layers are on the stage. The upper one is the film.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Cover {
    /// Share of the film that covers the live picture below.
    opacity: f32,
    at: f64,
}
/// Time one source takes to give way to the other, in ms.
const FADE: f64 = 200.;
impl Cover {
    /// The film's opacity at `now`. A source comes on only when it has a picture; the other one
    /// stays until then.
    pub(crate) fn step(&mut self, chosen: Kind, live_ready: bool, film_ready: bool, now: f64) -> f32 {
        let passed = ((now - self.at) / FADE).clamp(0., 1.) as f32;
        self.at = now;
        let goal = match chosen {
            Kind::Film if film_ready => 1.,
            Kind::Live if live_ready => 0.,
            // Nothing new to show yet: whatever has a picture stays.
            _ if film_ready && !live_ready => 1.,
            _ => self.opacity,
        };
        self.opacity += (goal - self.opacity).clamp(-passed, passed);
        self.opacity
    }
    pub(crate) fn changing(&self) -> bool {
        self.opacity > 0. && self.opacity < 1.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_without_a_gpu_gets_the_film_at_once() {
        for adapter in [Adapter::None, Adapter::Software] {
            let c = Chooser { adapter, ..Default::default() };
            assert_eq!(c.choose(true, 0.), Kind::Film);
        }
        let soft = Chooser { adapter: Adapter::Software, ..Default::default() };
        assert_eq!(soft.choose(false, 0.), Kind::Live, "slow pictures are better than none");
        assert_eq!(Chooser::default().choose(true, 0.), Kind::Live);
    }

    #[test]
    fn a_late_device_changes_after_a_second_and_tries_again_later() {
        let mut c = Chooser { adapter: Adapter::Hardware, ..Default::default() };
        // A hiccup is no reason.
        c.measured(true, 0.);
        c.measured(true, 600.);
        c.measured(false, 700.);
        c.measured(true, 1_500.);
        assert_eq!(c.choose(true, 1_500.), Kind::Live);
        c.measured(true, 2_600.);
        assert_eq!(c.choose(true, 2_600.), Kind::Film);
        assert_eq!(c.choose(false, 2_600.), Kind::Live, "a view without a film");
        assert_eq!(c.choose(true, 2_600. + RETRY), Kind::Live, "another try");
        // It fails again: the next try is twice as far away.
        let t = 40_000.;
        c.measured(true, t);
        c.measured(true, t + 1_100.);
        assert_eq!(c.choose(true, t + 1_100. + RETRY), Kind::Film);
        assert_eq!(c.choose(true, t + 1_100. + 2. * RETRY), Kind::Live);
        // It keeps up for a while: a later problem starts from the beginning.
        let t = 200_000.;
        c.measured(false, t);
        c.measured(false, t + PROVEN + 1.);
        c.measured(true, t + 30_000.);
        c.measured(true, t + 31_001.);
        assert_eq!(c.choose(true, t + 31_001. + RETRY), Kind::Live);
    }

    #[test]
    fn the_stage_is_never_empty_while_the_source_changes() {
        let mut cover = Cover::default();
        // Live gives way, but the film is not loaded yet.
        assert_eq!(cover.step(Kind::Film, true, false, 1_000.), 0.);
        let mut last = 0.;
        for i in 0..16 {
            let o = cover.step(Kind::Film, true, true, 1_016. + 16. * i as f64);
            assert!(o >= last && o - last <= 0.09, "a fade, not a jump");
            last = o;
        }
        assert_eq!(last, 1.);
        // Back to live: the film stays until the first live picture of this view.
        assert_eq!(cover.step(Kind::Live, false, true, 5_000.), 1.);
        for i in 0..30 {
            last = cover.step(Kind::Live, true, true, 5_000. + 16. * i as f64);
        }
        assert_eq!(last, 0.);
        assert!(!cover.changing());
        // Live is chosen but has nothing, the film has: better the film.
        assert!(cover.step(Kind::Live, false, true, 9_000.) > 0.9);
    }
}
