//! How far the stage is with opening a view: one bar over everything it waits for. The steps count
//! as much as they took on this device the last times.

/// What the stage waits for, in this order. A view needs only some of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Download,
    Upload,
    Shaders,
    /// The first picture, which may be a soft one.
    Draw,
    /// The first sharp picture after a soft one.
    Sharpen,
}
const STEPS: usize = 5;

/// ms that each step takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Times(pub [f32; STEPS]);
impl Default for Times {
    fn default() -> Self {
        // A guide of 5 MB on 4G and a small GPU.
        Self([4_000., 300., 1_500., 600., 600.])
    }
}
impl Times {
    /// Learns from one opening. Half of the old value stays: connections and caches vary.
    fn learn(&mut self, took: [f32; STEPS]) {
        for (known, ms) in self.0.iter_mut().zip(took) {
            // A step that was not needed says nothing.
            if ms > 0. {
                *known = (*known + ms.clamp(10., 60_000.)) / 2.;
            }
        }
    }
    /// For the browser's storage.
    pub fn save(&self) -> String {
        self.0.map(|ms| format!("{ms:.0}")).join(" ")
    }
    pub fn load(text: &str) -> Option<Self> {
        let list: Vec<f32> = text.split(' ').map(|v| v.parse().ok().filter(|v| (1. ..=60_000.).contains(v))).collect::<Option<_>>()?;
        Some(Self(list.try_into().ok()?))
    }
}

/// The bar of one opening.
#[derive(Clone, Debug)]
pub struct Bar {
    times: Times,
    took: [f32; STEPS],
    step: Step,
    /// Where the bar was when this step began, and since when the step runs.
    from: f32,
    since: f64,
    shown: f32,
}
impl Bar {
    pub fn new(times: Times, step: Step, now: f64) -> Self {
        Self { times, took: [0.; STEPS], step, from: 0., since: now, shown: 0. }
    }
    /// `share` of `step` is done. Each step gets its part of what is left of the bar, so one that is
    /// not needed leaves no jump, and one that comes again never moves the bar back.
    pub fn report(&mut self, step: Step, share: f32, now: f64) -> f32 {
        if step != self.step {
            self.count(now);
            (self.step, self.from) = (step, self.shown);
        }
        let share = if share.is_finite() { share.clamp(0., 1.) } else { 0. };
        let left: f32 = self.times.0[step as usize..].iter().sum();
        let part = self.times.0[step as usize] / left;
        self.shown = self.shown.max(self.from + (1. - self.from) * part * share);
        self.shown
    }
    fn count(&mut self, now: f64) {
        self.took[self.step as usize] += (now - self.since).max(0.) as f32;
        self.since = now;
    }
    pub fn step(&self) -> Step {
        self.step
    }
    pub fn value(&self) -> f32 {
        self.shown
    }
    /// The sharp picture is there. Returns the times for the next opening.
    pub fn end(mut self, now: f64) -> Times {
        self.count(now);
        self.times.learn(self.took);
        self.times
    }
}

#[cfg(test)]
mod tests {
    use super::{Step::*, *};

    #[test]
    fn the_bar_goes_from_0_to_1_and_never_back() {
        let mut bar = Bar::new(Times::default(), Download, 0.);
        let mut last = 0.;
        // Shaders come twice, a picture starts over, a share is nonsense.
        let all = [(Download, 0.), (Download, 0.5), (Download, 1.), (Upload, 0.4), (Shaders, 0.5), (Draw, 0.6), (Shaders, 0.2), (Shaders, 1.), (Draw, 0.8), (Draw, 0.1), (Draw, f32::NAN), (Draw, 1.), (Sharpen, 0.5), (Sharpen, 1.)];
        for (i, (step, share)) in all.into_iter().enumerate() {
            let now = bar.report(step, share, i as f64 * 100.);
            assert!(now >= last && now <= 1., "{step:?} {share}: {last} {now}");
            last = now;
        }
        assert!((last - 1.).abs() < 1e-5);
    }
    #[test]
    fn it_does_not_wait_at_the_end_while_steps_are_left() {
        let mut bar = Bar::new(Times::default(), Download, 0.);
        for step in [Download, Upload, Shaders, Draw] {
            let before = bar.report(step, 1., 0.);
            let left: f32 = Times::default().0[step as usize + 1..].iter().sum();
            assert!((1. - before - left / 7_000.).abs() < 1e-4, "{step:?} {before}");
        }
    }
    #[test]
    fn a_view_that_needs_no_download_uses_the_whole_bar() {
        let mut bar = Bar::new(Times([9_000., 9_000., 100., 300., 100.]), Shaders, 0.);
        assert!((bar.report(Shaders, 1., 0.) - 0.2).abs() < 1e-5);
        assert!((bar.report(Draw, 0.5, 0.) - 0.5).abs() < 1e-5);
    }
    #[test]
    fn it_learns_the_times_of_the_device() {
        let mut bar = Bar::new(Times([1_000.; STEPS]), Download, 0.);
        bar.report(Shaders, 0., 3_000.);
        bar.report(Draw, 0., 3_500.);
        let times = bar.end(3_600.);
        assert_eq!(times, Times([2_000., 1_000., 750., 550., 1_000.]));
        assert_eq!(Times::load(&times.save()), Some(times));
        for bad in ["", "1 2 3", "1 2 3 4 x", "1 2 3 4 0", "1 2 3 4 inf", "1 2 3 4 5 6"] {
            assert_eq!(Times::load(bad), None, "{bad}");
        }
    }
}
