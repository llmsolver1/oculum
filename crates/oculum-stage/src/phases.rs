//! Pictures of a motion that repeats, one for each moment of its period. Every time round,
//! each moment gets one more sample, so after a few periods the whole motion is sharp and
//! showing it costs nothing. A still view is a period with one moment.
//!
//! This module only keeps the books. It does not know what a picture is.

/// A motion that looks the same again after `period` seconds. Two moments `1 / rate` seconds
/// apart are so alike that a blend of both shows the time between them.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Cycle {
    pub period: f32,
    pub rate: f32,
}
impl Cycle {
    /// How many moments to keep, and how many pixels each may have, so that all of them fit
    /// into `memory` bytes. `None`: they would have to be much smaller than `full`.
    pub fn plan(self, full: f32, memory: f32) -> Option<(usize, f32)> {
        if !(self.period > 0. && self.period.is_finite() && self.rate > 0.) {
            return None;
        }
        let count = (self.period * self.rate - 1e-3).ceil().max(2.);
        let most = memory / (count * BYTES);
        (most >= full * 0.5).then(|| (count as usize, most.min(full)))
    }
}
/// Bytes of one pixel that is kept.
const BYTES: f32 = 4.;

struct Slot<T> {
    picture: Option<T>,
    pixels: f32,
    samples: u32,
}

/// The next picture to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Task {
    pub slot: usize,
    pub pixels: f32,
    /// 1 starts a new picture, 2 and more add to the one that is there.
    pub sample: u32,
    /// Nothing can be shown for this moment yet.
    pub empty: bool,
}

/// What to show for a moment: a picture, and the next one with its share.
#[derive(Debug, PartialEq)]
pub struct Blend<'a, T> {
    pub picture: &'a T,
    pub next: Option<(&'a T, f32)>,
}

pub struct Phases<T> {
    slots: Vec<Slot<T>>,
}
impl<T> Phases<T> {
    pub fn new(count: usize) -> Self {
        Self { slots: (0..count.max(1)).map(|_| Slot { picture: None, pixels: 0., samples: 0 }).collect() }
    }
    #[allow(clippy::len_without_is_empty)] // There is always at least one.
    pub fn len(&self) -> usize {
        self.slots.len()
    }
    /// The moment of a slot, 0..1 of the period.
    pub fn moment(&self, slot: usize) -> f64 {
        slot as f64 / self.len() as f64
    }
    fn place(&self, phase: f64) -> f64 {
        phase.rem_euclid(1.) * self.len() as f64 % self.len() as f64
    }
    /// The picture to show at `phase` (0..1 of the period). Until a moment has its own, the
    /// last one before it stays.
    pub fn at(&self, phase: f64) -> Option<Blend<'_, T>> {
        let (n, place) = (self.len(), self.place(phase));
        let here = place as usize;
        if n > 1
            && let (Some(picture), Some(next)) = (&self.slots[here].picture, &self.slots[(here + 1) % n].picture)
        {
            return Some(Blend { picture, next: Some((next, (place - here as f64) as f32)) });
        }
        (0..n).find_map(|back| self.slots[(here + n - back) % n].picture.as_ref()).map(|picture| Blend { picture, next: None })
    }
    /// What to draw next: moments without a picture, then larger pictures, then more samples,
    /// each time the nearest one after `phase`. `larger` gives the size that should replace a
    /// picture of the given size.
    pub fn next(&self, phase: f64, goal: u32, larger: impl Fn(f32) -> Option<f32>) -> Option<Task> {
        let (n, place) = (self.len(), self.place(phase).ceil() as usize);
        (0..n)
            .filter_map(|ahead| {
                let slot = (place + ahead) % n;
                let s = &self.slots[slot];
                let task = |pixels, sample| Task { slot, pixels, sample, empty: s.picture.is_none() };
                let (rank, task) = match larger(s.pixels) {
                    Some(pixels) => ((0, s.pixels as u32), task(pixels, 1)),
                    None if s.samples < goal => ((1, s.samples), task(s.pixels, s.samples + 1)),
                    None => return None,
                };
                Some((rank, ahead, task))
            })
            .min_by_key(|&(rank, ahead, _)| (rank, ahead))
            .map(|(.., task)| task)
    }
    /// The picture that a task with `sample > 1` adds to.
    pub fn picture(&self, slot: usize) -> Option<&T> {
        self.slots.get(slot)?.picture.as_ref()
    }
    pub fn store(&mut self, task: Task, picture: T) {
        if let Some(s) = self.slots.get_mut(task.slot) {
            *s = Slot { picture: Some(picture), pixels: task.pixels, samples: task.sample };
        }
    }
    /// Leaves out every picture of fewer than `pixels`: its neighbours stand in for it.
    pub fn drop_below(&mut self, pixels: f32) {
        for s in &mut self.slots {
            if s.picture.is_some() && s.pixels < pixels {
                *s = Slot { picture: None, pixels: 0., samples: 0 };
            }
        }
    }
    /// The smallest size and the fewest samples of any moment.
    pub fn quality(&self) -> (f32, u32) {
        let samples = self.slots.iter().map(|s| s.samples).min().unwrap_or(0);
        (self.slots.iter().map(|s| s.pixels).fold(f32::INFINITY, f32::min), samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEART: Cycle = Cycle { period: 0.8, rate: 30. };

    #[test]
    fn the_number_of_moments_follows_the_period_and_the_memory() {
        let mb = 1024. * 1024.;
        assert_eq!(HEART.plan(1_024_000., 256. * mb), Some((24, 1_024_000.)));
        assert_eq!(Cycle { rate: 15., ..HEART }.plan(1.6e6, 96. * mb), Some((12, 1.6e6)), "a phone");
        // A sharp screen: a little smaller than the stage, so that all moments fit.
        let (n, pixels) = HEART.plan(3.2e6, 256. * mb).unwrap();
        assert!(n == 24 && pixels > 2.5e6 && pixels < 3.2e6, "{pixels}");
        // Eight seconds with instruments need 192 pictures: better drawn live.
        assert_eq!(Cycle { period: 8., rate: 24. }.plan(1e6, 256. * mb), None);
        assert_eq!(Cycle { period: 0., rate: 24. }.plan(1e6, 256. * mb), None);
        assert_eq!(Cycle { period: f32::NAN, rate: 24. }.plan(1e6, 256. * mb), None);
    }

    /// Runs `rounds` periods; one task is finished every `each` of a period.
    fn run(phases: &mut Phases<(usize, u32)>, each: f64, rounds: f64, goal: u32) -> usize {
        let larger = |pixels: f32| [50., 400.].into_iter().find(|&p| p > pixels);
        let (mut phase, mut drawn) = (0.03, 0);
        while phase < rounds {
            phase += each;
            let Some(task) = phases.next(phase, goal, larger) else { continue };
            if task.sample > 1 {
                assert_eq!(phases.picture(task.slot), Some(&(task.slot, task.sample - 1)), "adds to its own picture");
            }
            phases.store(task, (task.slot, task.sample));
            drawn += 1;
        }
        drawn
    }

    #[test]
    fn after_a_few_periods_every_moment_is_sharp_and_nothing_is_left_to_do() {
        // From a device that draws 5 pictures per moment to one that draws 3 per period.
        for each in [0.008, 0.05, 0.13, 1. / 24., 0.3] {
            let mut phases = Phases::new(24);
            let drawn = run(&mut phases, each, 300. * each.max(0.05), 8);
            assert_eq!(phases.quality(), (400., 8), "{each}");
            assert_eq!(drawn, 24 * 9, "{each}: a small picture, a large one and seven samples each");
            assert_eq!(phases.next(0.4, 8, |_| None), None);
        }
    }

    #[test]
    fn a_moment_shows_its_own_picture_or_the_last_one() {
        let mut p = Phases::new(4);
        assert!(p.at(0.3).is_none());
        let task = |slot| Task { slot, pixels: 1., sample: 1, empty: true };
        p.store(task(1), 'b');
        assert_eq!(p.at(0.3), Some(Blend { picture: &'b', next: None }));
        assert_eq!(p.at(0.1), Some(Blend { picture: &'b', next: None }), "from the last round");
        p.store(task(2), 'c');
        let b = p.at(0.375).unwrap();
        assert_eq!(b.picture, &'b');
        assert!(b.next.is_some_and(|(p, share)| *p == 'c' && (share - 0.5).abs() < 1e-6));
        p.store(task(3), 'd');
        p.store(task(0), 'a');
        assert_eq!(p.at(0.9).unwrap().next.unwrap().0, &'a', "the last moment runs into the first");
        assert_eq!(p.at(1. - 1e-17).unwrap().picture, &'a');
        assert_eq!(p.at(-0.7).unwrap().picture, &'b');
        assert_eq!(p.moment(3), 0.75);
    }

    #[test]
    fn empty_moments_come_first_and_the_nearest_ahead() {
        let mut p = Phases::new(8);
        let larger = |pixels: f32| (pixels < 10.).then_some(10.);
        assert_eq!(p.next(0.26, 4, larger).unwrap().slot, 3);
        for slot in [3, 4, 5] {
            p.store(Task { slot, pixels: 10., sample: 1, empty: true }, ());
        }
        let task = p.next(0.26, 4, larger).unwrap();
        assert_eq!((task.slot, task.empty), (6, true));
        // A still view is a period with one moment.
        let mut still = Phases::new(1);
        for sample in 1..=4 {
            let task = still.next(0.77, 4, larger).unwrap();
            assert_eq!((task.slot, task.sample), (0, sample));
            still.store(task, sample);
            assert_eq!(still.at(0.2), Some(Blend { picture: &sample, next: None }));
        }
        assert_eq!(still.next(0.77, 4, larger), None);
    }
}
