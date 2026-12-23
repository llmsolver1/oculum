//! What the worker draws next, and what it shows meanwhile. Pure rules over a clock and
//! measured times; the same code runs in the tests on simulated devices.
//!
//! - A view under the reader's hand gets a picture that is ready in time, however small.
//! - A view that stays gets a sharp picture and more samples until nothing is left to improve.
//! - A motion that repeats is drawn once for each moment of its period, then only shown.
//! - Any other motion is drawn live, as sharp as a still view. A slower device shows fewer
//!   pictures of it, not softer ones.
use crate::{
    cost::{Fit, Heat, Size, Steady},
    phases::{Blend, Cycle, Phases, Task},
    reproject,
};
use std::collections::HashMap;

/// GPU time of a picture under the reader's hand: one after the other, without gaps, at about 60 a
/// second. A GPU with gaps lowers its clock, or never raises it after a rest, and then the same time
/// is worth a third of the pixels. The page gets its turn between the short pieces.
const BUDGET: f32 = 16.;
/// The same while the interface moves too, which needs the GPU as well.
const BUDGET_BUSY: f32 = 5.;
/// A view that has come to rest gets a better picture within this time, then its best one.
const SOON: f32 = 450.;
const BEST: f32 = 9_000.;
/// A change under a camera that stands still, such as a highlight, may take this long: the
/// picture before it is sharp and in place, and should not give way to a soft one.
const GENTLE: f32 = 120.;
/// A view has to stay this long (ms) before better pictures are worth starting.
pub(crate) const SETTLE: f64 = 50.;
/// Moving things are drawn at most this often (ms).
const FRAME: f64 = 15.5;
/// A camera that has not moved for so long (ms) is at rest, even if the hand still holds it.
/// Labels follow the same rule. A sharp picture of a motion is drawn a little earlier.
pub const REST: f64 = 250.;
const PAUSE: f64 = 120.;
/// Share of the GPU's time for a motion that plays. The rest is for the page and the browser.
pub(crate) const SHARE: f32 = 0.88;
/// The same while the interface moves.
const SHARE_BUSY: f32 = 0.6;
/// Fewer samples than this do not make a picture better, only different.
const FEW: u32 = 3;

/// The time a view shows, in seconds. Wall time is in ms, the same for page and worker.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Clock {
    pub t: f64,
    /// Wall time at `t`.
    pub at: f64,
    pub playing: bool,
    /// The moment at which it stops by itself.
    pub end: Option<f64>,
}
impl Clock {
    pub fn time(&self, now: f64) -> f64 {
        let t = if self.playing { self.t + (now - self.at).max(0.) / 1000. } else { self.t };
        // The page's copy can run a little past the end before it is told.
        self.end.map_or(t, |end| t.min(end))
    }
    pub fn runs(&self, now: f64) -> bool {
        self.playing && self.end.is_none_or(|end| self.time(now) < end)
    }
}

/// What the stage shows, as far as planning goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Everything that changes the picture, except the clock.
    pub key: u64,
    /// The camera alone. While it stays, the last picture is in the right place.
    pub camera: u64,
    /// Views with the same cost per pixel.
    pub kind: u32,
    /// Pixels to shade for the best single picture, and how many of them are kept.
    pub full: f32,
    pub kept: f32,
    pub clock: Clock,
    /// The motion repeats.
    pub cycle: Option<Cycle>,
    /// The moment to stand still at on a device that cannot show the motion.
    pub still: Option<f64>,
    /// What it is a view of. Within one subject, pictures of a motion keep their size.
    pub subject: u64,
    /// The reader moves the view.
    pub hand: bool,
    /// The fewest pixels of a picture that nobody's hand hurries: about one for each point of
    /// the page.
    pub least: f32,
    /// Pictures a second below which they get smaller.
    pub rate: f32,
    /// Time in ms from rest to the finished picture.
    pub finish: f32,
    /// A motion that repeats is drawn live, not kept, if a picture takes at most so many ms.
    pub live: f32,
    /// A single picture is good enough: a device that can draw it in time needs no others.
    pub single: bool,
    /// The interface is moving.
    pub busy: bool,
    /// Samples per pixel that make it as good as it gets.
    pub samples: u32,
    /// Bytes for the pictures of one period.
    pub memory: f32,
}

/// One picture to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw {
    pub key: u64,
    kind: u32,
    pub pixels: f32,
    /// Seconds on the view's clock.
    pub t: f64,
    /// 1 starts a picture, 2 and more add to `Planner::base`.
    pub sample: u32,
    /// Somebody waits for it. Otherwise it only improves what is there.
    pub urgent: bool,
    /// It is replaced within moments: a hand moves the view.
    pub brief: bool,
    /// One moment of a period: only movement that repeats may be drawn.
    pub looped: bool,
    home: Home,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Home {
    Live,
    Still(Task),
    Cycle(Task),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    Draw(Draw),
    /// Nothing to do for so many ms.
    Later(f64),
    Nothing,
}

/// What is known about one kind of view.
#[derive(Clone, Copy, Debug, Default)]
struct Cost {
    fit: Fit,
    /// Sizes for a view under the reader's hand, and for all others.
    hand: Size,
    play: Steady,
    heat: Heat,
    /// Too slow to show anything moving.
    frozen: bool,
}
/// A device needs longer than this (ms) for the smallest picture: it shows the still. It
/// moves again when that gets much faster.
const FROZEN: f32 = 250.;
const THAWED: f32 = 100.;
const SMALLEST: f32 = 12_000.;
/// The smallest picture that is sharp takes longer than this (ms): nothing here looks like motion.
const CRAWLS: f32 = 400.;
/// The smallest picture takes so many budgets: this device cannot follow a hand.
const LATE: f32 = 4.;

/// `T` is a finished picture. It is cheap to copy.
pub struct Planner<T> {
    view: Option<View>,
    /// When the view last changed, and when a hand last moved it.
    changed: f64,
    moved: f64,
    /// The subject and the end of the last hand movement that the size of moving pictures is for.
    sized: Option<(u64, f64)>,
    /// Times of the motion, in order, between which nothing in the picture changes.
    /// `None`: nobody has said yet.
    quiet: Option<Vec<[f64; 2]>>,
    /// Samples that the still view gets, once that is decided, and since when it is at rest.
    goal: Option<u32>,
    rested_at: f64,
    costs: HashMap<u32, Cost>,
    /// The view at one moment of its clock.
    still: Phases<T>,
    still_at: Option<f64>,
    /// The view through its period.
    cycle: Option<(Phases<T>, f32)>,
    /// The newest picture of any view, for as long as the open one has none.
    last: Option<T>,
    /// Start and duration of the last picture of something that moves by itself.
    live: (f64, f32),
    /// The motion is drawn live now, not shown from the pictures of its period.
    is_live: bool,
    /// The view changed under a camera that stood still.
    gentle: bool,
    /// The last picture that somebody waited for was late, although pictures cannot get smaller.
    late: bool,
    /// Another source has had the stage since.
    rested: bool,
}

/// GPU time for a picture under the reader's hand. What every picture costs at any size, mostly
/// its triangles, is paid less often: then there are fewer pictures with more pixels, and the last
/// one moves with the hand in between.
fn budget(v: &View, heat: Heat, fit: &Fit) -> f32 {
    heat.share() * if v.busy { BUDGET_BUSY } else { (BUDGET + 2. * fit.fixed()).min(2. * BUDGET) }
}
/// Share of the GPU's time for something that moves by itself. A hot device shows fewer pictures.
fn share(v: &View, heat: Heat) -> f32 {
    heat.share() * if v.busy { SHARE_BUSY } else { SHARE }
}

impl<T: Clone> Default for Planner<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T: Clone> Planner<T> {
    pub fn new() -> Self {
        Self { view: None, changed: 0., moved: f64::MIN, sized: None, quiet: None, goal: None, rested_at: 0., costs: HashMap::new(), still: Phases::new(1), still_at: None, cycle: None, last: None, live: (0., 0.), is_live: false, gentle: false, late: false, rested: false }
    }
    pub fn view(&self) -> Option<&View> {
        self.view.as_ref()
    }
    /// Shows `view` from now on. Returns whether a picture that is being drawn for `running`
    /// should be given up. One that somebody waits for is always finished: while the view
    /// changes faster than pictures are ready, those are what makes the change visible.
    pub fn show(&mut self, view: View, now: f64, running: Option<&Draw>) -> bool {
        if std::mem::take(&mut self.rested) {
            // The last pictures show another moment, perhaps from another side.
            self.hide();
        }
        let old = self.view.replace(view);
        let same = old.is_some_and(|o| (o.key, o.kind, o.full) == (view.key, view.kind, view.full));
        if !same {
            self.last = self.at(now, old.as_ref()).map(|b| b.picture.clone()).or(self.last.take());
            self.still = Phases::new(1);
            (self.still_at, self.cycle) = (None, None);
            self.changed = now;
            self.goal = None;
            self.gentle = self.last.is_some() && old.is_some_and(|o| (o.camera, o.full) == (view.camera, view.full));
            if view.hand && old.is_some_and(|o| o.camera != view.camera) {
                self.moved = now;
            }
        }
        if old.is_none_or(|o| o.subject != view.subject) {
            self.quiet = None;
        }
        self.freeze();
        let v = &view;
        let plan = v.cycle.and_then(|c| c.plan(v.kept, v.memory)).map(|(n, kept)| (n, v.full * kept / v.kept.max(1.)));
        if let Some((count, most)) = plan
            && self.cycle.as_ref().is_none_or(|(p, _)| p.len() != count)
        {
            self.cycle = Some((Phases::new(count), most));
        } else if plan.is_none() {
            self.cycle = None;
        }
        running.is_some_and(|draw| !self.wants(draw, now))
    }
    /// Between these times of its motion nothing in the open view changes. It is told once for
    /// each subject, when [`Self::asks_for_pauses`].
    pub fn quiet(&mut self, spans: Vec<[f64; 2]>) {
        self.quiet = Some(spans);
    }
    pub fn asks_for_pauses(&self) -> bool {
        self.view.is_some() && self.quiet.is_none()
    }
    /// The time of the picture that a view shows as long as nothing in it moves, and how many
    /// seconds that will last.
    fn still_time(&self, v: &View, now: f64) -> Option<(f64, f64)> {
        let t = v.clock.time(now);
        if !v.clock.runs(now) {
            return Some((t, f64::INFINITY));
        }
        // Kept moments show the pause as well.
        if self.cycle.is_some() && !self.is_live {
            return None;
        }
        let t = v.cycle.map_or(t, |c| t.rem_euclid(f64::from(c.period).max(1e-3)));
        self.quiet.iter().flatten().find(|s| (s[0]..s[1]).contains(&t)).map(|s| (s[0], s[1] - t))
    }
    /// Stops the clock of a view that the device cannot show moving.
    fn freeze(&mut self) {
        if let Some(v) = &mut self.view
            && let Some(t) = v.still
            && self.costs.get(&v.kind).is_some_and(|c| c.frozen)
        {
            v.clock = Clock { t, playing: false, ..v.clock };
        }
    }
    /// Another source has the stage from now on.
    pub fn rest(&mut self) {
        self.rested = true;
    }
    /// Nothing is shown any more. The measured times are kept.
    pub fn hide(&mut self) {
        (self.view, self.last, self.cycle, self.still_at) = (None, None, None, None);
        self.still = Phases::new(1);
    }
    /// The device was lost, and every picture with it.
    pub fn forget_pictures(&mut self) {
        let view = self.view;
        self.hide();
        self.view = view;
    }
    fn wants(&self, draw: &Draw, now: f64) -> bool {
        let Some(v) = &self.view else { return false };
        if draw.urgent {
            return draw.kind == v.kind;
        }
        draw.key == v.key
            && match draw.home {
                Home::Live => true,
                Home::Still(_) => self.still_at == Some(draw.t) && self.still_time(v, now).is_some_and(|s| s.0 == draw.t),
                Home::Cycle(_) => self.runs(now),
            }
    }
    /// How far a picture may be pulled out of shape to stand in for another camera. A view that
    /// moves by itself has a new one within moments, and lagging behind would be seen as a jerk.
    pub fn bears(&self, now: f64) -> f32 {
        let brief = now - self.moved > REST && now - self.live.0 < 200.;
        if self.frozen() { reproject::PARALLAX_COARSE } else if brief { reproject::PARALLAX_BRIEF } else { reproject::PARALLAX }
    }
    /// The device cannot even keep up with its smallest pictures.
    pub fn late(&self) -> bool {
        self.late
    }
    /// The device is too slow for motion, and shows a still.
    pub fn frozen(&self) -> bool {
        self.view.as_ref().and_then(|v| self.costs.get(&v.kind)).is_some_and(|c| c.frozen)
    }
    /// The interface has come to rest, and the reader's hand with it.
    pub fn calm(&mut self) {
        if let Some(v) = &mut self.view {
            (v.busy, v.hand) = (false, false);
        }
    }
    /// Expected ms of a picture of the open view: of its full size, and of the size that plays.
    pub fn expects(&self) -> Option<[f32; 2]> {
        let v = self.view.as_ref()?;
        let cost = self.costs.get(&v.kind).filter(|c| !c.fit.learning())?;
        Some([v.full, v.full.min(cost.play.size())].map(|pixels| cost.fit.predict(pixels).unwrap_or(0.)))
    }
    /// How many samples of so many ms the finished picture of the open view will have.
    pub fn affords(&self, ms: f32) -> u32 {
        self.view.as_ref().map_or(1, |v| match (v.finish / ms.max(0.1)) as u32 {
            n if n < FEW => 1,
            n => n.min(v.samples),
        })
    }
    /// Expected ms that no picture of the open view goes below, and for a megapixel.
    pub fn line(&self) -> Option<[f32; 2]> {
        let fit = &self.costs.get(&self.view.as_ref()?.kind)?.fit;
        let fixed = fit.fixed();
        fit.predict(1e6).map(|ms| [fixed, ms - fixed])
    }
    /// Share of the time in which the GPU was at work lately.
    pub fn usage(&self, now: f64) -> f32 {
        self.view.as_ref().and_then(|v| self.costs.get(&v.kind)).map_or(0., |c| c.heat.usage(now))
    }
    /// The samples that the picture on its way will have when it is finished.
    pub fn samples(&self) -> u32 {
        let most = self.view.map_or(0, |v| v.samples);
        self.goal.unwrap_or(most).min(most)
    }
    /// The picture is animated by the clock.
    pub fn runs(&self, now: f64) -> bool {
        self.view.as_ref().is_some_and(|v| v.clock.runs(now))
    }
    fn phase(v: &View, now: f64) -> f64 {
        v.cycle.map_or(0., |c| v.clock.time(now) / f64::from(c.period))
    }

    /// What to draw now.
    pub fn next(&mut self, now: f64) -> Next {
        let Some(v) = self.view else { return Next::Nothing };
        let runs = v.clock.runs(now);
        let fit = self.costs.entry(v.kind).or_default().fit;
        self.is_live = runs
            && (self.cycle.is_none() || (v.single && fit.predict(v.full).is_some_and(|ms| ms <= v.live)));
        let still = self.still_time(&v, now);
        let live = self.is_live && still.is_none();
        let kept = runs && still.is_none() && !live;
        let settled = now - self.changed;
        let cost = self.costs.get_mut(&v.kind).unwrap();
        // A camera that a hand has just moved goes before everything else.
        let hurry = now - self.moved < if runs { PAUSE } else { SETTLE };
        // A device that needs very long shows something small first.
        let crawls = fit.predict(v.least).is_some_and(|ms| ms > CRAWLS);
        let quick = if hurry || crawls {
            cost.hand.pixels(&fit, v.full, budget(&v, cost.heat, &fit))
        } else {
            // More than one shaded point for a pixel is for still views, and for fast devices.
            let easy = fit.predict(v.full).is_some_and(|ms| ms <= v.live);
            let full = if easy { v.full } else { v.full.min(v.kept) };
            let now_for = (v.subject, self.moved);
            let fresh = self.sized.replace(now_for) != Some(now_for);
            cost.play.pixels(&fit, full, v.least, 1_000. * SHARE / v.rate.max(1.), fresh, now)
        };
        // Leave the GPU some rest. Only a hand cannot wait for that.
        let pause = {
            let (start, ms) = self.live;
            let due = start + FRAME.max(f64::from(ms / share(&v, cost.heat))).min(1_000.);
            (!hurry && now < due).then_some(Next::Later(due - now))
        };
        let ahead = |pixels: f32| now + f64::from(fit.predict(pixels).unwrap_or(0.).min(400.));
        let draw = |pixels, t, sample, urgent, home| {
            Next::Draw(Draw { key: v.key, kind: v.kind, pixels, t, sample, urgent, brief: hurry && urgent, looped: matches!(home, Home::Cycle(_)), home })
        };

        if live {
            if let Some(later) = pause {
                return later;
            }
            self.live = (now, 0.);
            return draw(quick, v.clock.time(ahead(quick)), 1, true, Home::Live);
        }
        let cycle = self.cycle.as_ref().filter(|_| kept);
        let most = cycle.map_or(v.full, |c| c.1);
        // Many moments share the time that one still picture could take.
        let count = cycle.map_or(1, |c| c.0.len()) as f32;
        let larger = |pixels: f32| {
            let reach = |ms: f32| fit.reach(ms / count.sqrt()).map_or(pixels, |w| w.min(most));
            let (soon, best) = (reach(SOON), reach(BEST));
            if pixels == 0. {
                Some(if self.gentle { quick.max(reach(GENTLE)) } else { quick }.min(most))
            } else if soon > pixels * 1.4 && best > soon * 1.4 {
                Some(soon)
            } else {
                (best > pixels * 1.1).then_some(best)
            }
        };
        let task = if let Some((phases, _)) = cycle {
            phases.next(Self::phase(&v, ahead(quick)), v.samples, larger)
        } else {
            let (t, lasts) = still.expect("neither live nor kept");
            if self.still_at != Some(t) {
                self.last = self.at(now, Some(&v)).map(|b| b.picture.clone()).or(self.last.take());
                self.still = Phases::new(1);
                self.still_at = Some(t);
                (self.goal, self.rested_at) = (None, now);
            }
            // As many samples as fit into the time that the reader wants to wait.
            let (_, have) = self.still.quality();
            if self.goal.is_none()
                && have > 0
                && !fit.learning()
                && let Some(ms) = fit.predict(v.full).map(f64::from)
            {
                let left = self.rested_at.max(self.changed) + f64::from(v.finish) - now;
                let more = if have == 1 { f64::from(FEW - 1) } else { 1. };
                if ms * more > left && (have == 1 || have >= FEW) {
                    self.goal = Some(have);
                }
            }
            let goal = self.samples();
            let task = self.still.next(0., goal, larger);
            // The motion goes on before this picture would be finished.
            if let Some(task) = task.filter(|t| !t.empty)
                && fit.predict(task.pixels).is_some_and(|ms| f64::from(ms) > lasts * 1_000.)
            {
                return Next::Later((lasts * 1_000.).max(1.));
            }
            if task.is_none() && lasts.is_finite() {
                return Next::Later((lasts * 1_000.).max(1.));
            }
            task
        };
        let Some(task) = task else { return Next::Nothing };
        if !task.empty && settled < SETTLE {
            return Next::Later(SETTLE - settled);
        }
        // Better pictures of a view at rest need not wait, unless the interface moves.
        if (task.empty || runs || v.busy)
            && let Some(later) = pause
        {
            return later;
        }
        self.live = (now, 0.);
        if let Some((phases, _)) = &self.cycle.as_ref().filter(|_| kept) {
            let t = phases.moment(task.slot) * f64::from(v.cycle.unwrap().period);
            draw(task.pixels, t, task.sample, task.empty, Home::Cycle(task))
        } else {
            draw(task.pixels, self.still_at.unwrap(), task.sample, task.empty, Home::Still(task))
        }
    }
    /// The picture that a draw with `sample > 1` adds to.
    pub fn base(&self, draw: &Draw) -> Option<&T> {
        match draw.home {
            Home::Live => None,
            Home::Still(task) => self.still.picture(task.slot),
            Home::Cycle(task) => self.cycle.as_ref()?.0.picture(task.slot),
        }
    }
    /// A picture is finished. `ms`: its GPU time, unless something else is included.
    pub fn done(&mut self, draw: Draw, picture: T, ms: Option<f32>, now: f64) {
        if let Some(ms) = ms {
            let cost = self.costs.entry(draw.kind).or_default();
            cost.fit.observe(draw.pixels, ms);
            cost.heat.observe(&cost.fit, ms, now);
            if draw.urgent && let Some(v) = &self.view {
                cost.hand.judge(&cost.fit, v.full, budget(v, cost.heat, &cost.fit));
                self.late = cost.fit.predict(SMALLEST).is_some_and(|ms| ms > BUDGET * LATE);
            }
            let least = cost.fit.predict(SMALLEST).unwrap_or(0.);
            cost.frozen = least > if cost.frozen { THAWED } else { FROZEN };
            self.freeze();
        }
        self.live.1 = ms.unwrap_or(0.);
        let current = self.view.is_some_and(|v| v.key == draw.key);
        match draw.home {
            Home::Still(task) if current && self.still_at == Some(draw.t) => self.still.store(task, picture),
            Home::Cycle(task) if current && self.cycle.is_some() => self.cycle.as_mut().unwrap().0.store(task, picture),
            // Late, but still the newest there is.
            _ => self.last = Some(picture),
        }
    }
    /// What to show now.
    pub fn now(&self, now: f64) -> Option<Blend<'_, T>> {
        self.at(now, self.view.as_ref()).or(self.last.as_ref().map(|picture| Blend { picture, next: None }))
    }
    fn at(&self, now: f64, view: Option<&View>) -> Option<Blend<'_, T>> {
        let v = view?;
        if self.still_time(v, now).is_none() {
            return self.cycle.as_ref().filter(|_| !self.is_live)?.0.at(Self::phase(v, now));
        }
        // In a pause of a motion the picture before it stays until the still one is there.
        self.still.at(0.).filter(|_| !v.clock.runs(now) || self.still_time(v, now).map(|s| s.0) == self.still_at)
    }
    /// The open view has a picture of its own.
    pub fn has_own(&self, now: f64) -> bool {
        self.at(now, self.view.as_ref()).is_some()
    }
    /// Pixels and samples of the view's worst moment.
    pub fn quality(&self, now: f64) -> (f32, u32) {
        let phases = if self.runs(now) { self.cycle.as_ref().map(|c| &c.0) } else { Some(&self.still) };
        phases.map_or((0., 0), Phases::quality)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: f32 = 1_024_000.;
    const SLICE: f32 = 4.;

    /// A GPU: fixed ms, ms per megapixel, and how much slower it is at a given time.
    #[derive(Clone, Copy)]
    struct Device(f32, f32, fn(f64) -> f32);
    fn steady(_: f64) -> f32 {
        1.
    }
    #[derive(Clone, Debug)]
    struct Picture {
        key: u64,
        t: f64,
        pixels: f32,
        samples: u32,
    }
    #[derive(Debug, Default)]
    struct Log {
        /// (start, end, picture, urgent)
        drawn: Vec<(f64, f64, Picture, bool)>,
        longest_slice: f64,
        /// Time from each change of view to the first display frame that shows it moved.
        response: Vec<f64>,
        busy_ms: f64,
    }

    struct Sim {
        planner: Planner<Picture>,
        device: Device,
        now: f64,
        log: Log,
        running: Option<(Draw, f64, f32)>,
    }
    impl Sim {
        fn new(device: Device) -> Self {
            Self { planner: Planner::new(), device, now: 1_000., log: Log::default(), running: None }
        }
        fn show(&mut self, view: View) {
            let running = self.running.as_ref().map(|r| r.0);
            if self.planner.show(view, self.now, running.as_ref()) {
                self.running = None;
            }
            // The last picture is moved to the new camera in the next display frame. It waits
            // for at most the slice that is running.
            if self.planner.now(self.now).is_some() {
                self.log.response.push(16.7 - self.now % 16.7);
            }
        }
        /// Runs until `until`, with `view` giving the view at each display frame.
        fn run(&mut self, until: f64, mut view: impl FnMut(f64) -> Option<View>) {
            while self.now < until {
                if let Some(v) = view(self.now) {
                    self.show(v);
                }
                let frame = self.now + 16.7;
                while self.now < frame {
                    if self.running.is_none() {
                        match self.planner.next(self.now) {
                            Next::Draw(draw) => {
                                let Device(a, b, load) = self.device;
                                let ms = (a + b * draw.pixels * 1e-6) * load(self.now);
                                self.running = Some((draw, self.now, ms));
                            }
                            Next::Later(ms) => {
                                assert!(ms > 0.);
                                self.now = (self.now + ms).min(frame);
                                continue;
                            }
                            Next::Nothing => {
                                self.now = frame;
                                continue;
                            }
                        }
                    }
                    let (draw, start, left) = self.running.as_mut().unwrap();
                    let slice = left.min(SLICE);
                    *left -= slice;
                    self.now += f64::from(slice) + 0.2;
                    self.log.busy_ms += f64::from(slice);
                    self.log.longest_slice = self.log.longest_slice.max(f64::from(slice));
                    if *left <= 0. {
                        let (draw, start) = (*draw, *start);
                        self.running = None;
                        let base = if draw.sample > 1 { self.planner.base(&draw).expect("a picture to add to").samples } else { 0 };
                        assert_eq!(base + 1, draw.sample);
                        let picture = Picture { key: draw.key, t: draw.t, pixels: draw.pixels, samples: draw.sample };
                        let Device(a, b, load) = self.device;
                        let ms = (a + b * draw.pixels * 1e-6) * load(start);
                        self.planner.done(draw, picture.clone(), Some(ms), self.now);
                        self.log.drawn.push((start, self.now, picture, draw.urgent));
                    }
                }
            }
        }
    }
    fn view(key: u64) -> View {
        View {
            key,
            camera: key,
            kind: 1,
            full: FULL,
            kept: FULL,
            clock: Clock::default(),
            cycle: None,
            still: None,
            subject: 1,
            hand: true,
            least: FULL * 0.5,
            rate: 15.,
            finish: 1e9,
            live: 10.,
            single: false,
            busy: false,
            samples: 8,
            memory: 256e6,
        }
    }
    fn playing(key: u64, cycle: Option<Cycle>) -> View {
        View { clock: Clock { t: 0., at: 1_000., playing: true, end: None }, cycle, hand: false, ..view(key) }
    }
    const HEART: Cycle = Cycle { period: 0.8, rate: 30. };
    const DEVICES: [(&str, Device); 5] = [
        ("desktop card", Device(0.3, 2., steady)),
        ("laptop", Device(1., 12., steady)),
        ("phone", Device(2., 45., steady)),
        ("old phone", Device(5., 250., steady)),
        ("software GPU", Device(40., 2_500., steady)),
    ];

    /// The numbers the owner asked for, on five devices. Run with `--nocapture` to see them.
    #[test]
    fn a_drag_is_followed_and_ends_sharp() {
        for (name, device) in DEVICES {
            let mut sim = Sim::new(device);
            sim.run(3_000., |now| (now <= 1_000.).then(|| view(1)));
            let before = sim.log.drawn.len();
            sim.log.response.clear();
            // Two seconds of dragging: a new camera with every display frame.
            sim.run(5_000., |now| Some(view(now as u64)));
            let release = sim.now;
            let last = view(999_999);
            let mut first = true;
            sim.run(release + 60_000., |_| std::mem::take(&mut first).then_some(last));
            let drag: Vec<_> = sim.log.drawn[before..].iter().filter(|d| d.1 <= release).collect();
            let shown = drag.iter().filter(|d| d.3).count();
            let after: Vec<_> = sim.log.drawn.iter().filter(|d| d.2.key == 999_999).collect();
            let one = after.iter().find(|d| d.2.pixels >= FULL * 0.999).map(|d| d.1 - release);
            let sharp = after.iter().find(|d| d.2.pixels >= FULL * 0.999 && d.2.samples == 8).map(|d| d.1 - release);
            let response = sim.log.response.iter().copied().fold(0., f64::max);
            println!(
                "{name:>13}: input to moved picture {response:.0} ms at most, {shown} new pictures in a 2 s drag ({:.0} kpx), longest slice {:.1} ms, release to full size {} ms, to 8 samples {} ms",
                drag.last().unwrap().2.pixels / 1e3,
                sim.log.longest_slice,
                one.map_or("-".into(), |v| format!("{v:.0}")),
                sharp.map_or("-".into(), |v| format!("{v:.0}")),
            );
            assert!(response <= 16.8 && sim.log.longest_slice <= 4.01);
            let Device(a, b, _) = device;
            // Pictures keep coming; how many depends on the smallest picture the device can do.
            let quickest = a * 1.5 + b * 0.012 + 0.5;
            assert!(shown as f32 >= (2_000f32 / 17.).min(2_000. / quickest) * 0.6, "{name}: only {shown} pictures");
            let full = a + b * FULL * 1e-6;
            assert!(sharp.unwrap() < f64::from(full * 9.) * 1.15 + 700., "{name}: sharp after {sharp:?} ms");
            assert!(after.windows(2).all(|w| w[1].2.pixels >= w[0].2.pixels * 0.999), "{name}: a picture at rest got worse");
            assert_eq!(sim.planner.next(sim.now), Next::Nothing, "{name}: it draws on for ever");
        }
    }

    #[test]
    fn a_beating_heart_becomes_sharp_and_then_costs_nothing() {
        for (name, device) in DEVICES {
            let mut sim = Sim::new(device);
            let mut first = true;
            sim.run(4_000., |_| std::mem::take(&mut first).then(|| playing(7, Some(HEART))));
            let moving = sim.log.drawn.iter().filter(|d| d.1 < 1_900.).count();
            let mut sharp = None;
            while sharp.is_none() && sim.now < 900_000. {
                sim.run(sim.now + 100., |_| None);
                if sim.planner.next(sim.now) == Next::Nothing && sim.running.is_none() {
                    sharp = Some(sim.now - 1_000.);
                }
            }
            let (pixels, samples) = sim.planner.quality(sim.now);
            println!("{name:>13}: {moving} moments in the first beat, all 24 sharp ({:.0} kpx, {samples} samples) after {:.1} s", pixels / 1e3, sharp.unwrap() / 1e3);
            assert_eq!(samples, 8);
            // Then it plays from the pictures: nothing is drawn, and it still moves.
            let busy = sim.log.busy_ms;
            sim.run(sim.now + 5_000., |_| None);
            assert_eq!(sim.log.busy_ms, busy, "{name}");
            let a = sim.planner.now(sim.now).unwrap().picture.t;
            let b = sim.planner.now(sim.now + 400.).unwrap().picture.t;
            assert!((a - b).abs() > 0.3, "half a beat apart");
        }
    }

    /// Turning the heart while it beats: the pictures of the old camera go, the picture on the
    /// stage does not.
    #[test]
    fn the_stage_is_never_empty_after_the_first_picture() {
        let mut sim = Sim::new(DEVICES[3].1);
        let mut first = true;
        sim.run(6_000., |_| std::mem::take(&mut first).then(|| playing(1, Some(HEART))));
        for key in 2..60 {
            sim.show(playing(key, Some(HEART)));
            assert!(sim.planner.now(sim.now).is_some());
            sim.run(sim.now + 16., |_| None);
        }
        // Pause: the moment stays and gets sharp. Play: the beat goes on.
        sim.run(sim.now + 4_000., |_| None);
        let t = sim.planner.view().unwrap().clock.time(sim.now);
        let paused = View { clock: Clock { t, at: sim.now, playing: false, end: None }, ..playing(59, Some(HEART)) };
        sim.show(paused);
        assert!(sim.planner.now(sim.now).is_some());
        sim.run(sim.now + 8_000., |_| None);
        let shown = sim.planner.now(sim.now).unwrap().picture;
        assert_eq!((shown.t, shown.pixels, shown.samples), (t, FULL, 8));
        let kept = sim.log.drawn.len();
        sim.show(View { clock: Clock { t, at: sim.now, playing: true, end: None }, ..paused });
        assert!(sim.planner.has_own(sim.now), "the beat was kept during the pause");
        sim.planner.hide();
        assert!(sim.planner.now(sim.now).is_none() && sim.planner.next(sim.now) == Next::Nothing);
        assert!(kept > 0);
    }

    /// A step of a guide: no short period, so it is drawn live, then holds its end.
    #[test]
    fn a_motion_that_does_not_repeat_is_live_and_its_end_is_refined() {
        for (name, device) in &DEVICES[..4] {
            let mut sim = Sim::new(*device);
            let v = View {
                clock: Clock { t: 0., at: 1_000., playing: true, end: Some(3.) },
                cycle: Some(Cycle { period: 8., rate: 24. }),
                ..view(5)
            };
            let mut first = true;
            sim.run(4_000., |_| std::mem::take(&mut first).then_some(v));
            let live = sim.log.drawn.len();
            assert!(live > if *name == "old phone" { 15 } else { 50 }, "{name}: {live} pictures in 3 s");
            // Each picture shows the moment at which it appears.
            for d in &sim.log.drawn[8..] {
                assert!((d.2.t * 1e3 + 1_000. - d.1).abs() < 14. || d.2.t == 3., "{name}: {} ms late", d.1 - 1_000. - d.2.t * 1e3);
            }
            sim.run(9_000., |_| None);
            let end = sim.planner.now(sim.now).unwrap().picture;
            assert_eq!((end.t, end.pixels, end.samples), (3., FULL, 8), "{name}");
        }
    }

    /// A guide on a software GPU shows the moment its text describes, sharp, instead of a
    /// few soft pictures of something half done.
    #[test]
    fn a_device_that_cannot_keep_up_shows_the_still() {
        let guide = |at: f64| View {
            clock: Clock { t: 0., at, playing: true, end: Some(8.) },
            still: Some(6.5),
            single: true,
            ..view(9)
        };
        let mut sim = Sim::new(Device(300., 900., steady));
        let mut first = true;
        sim.run(20_000., |now| std::mem::take(&mut first).then(|| guide(now)));
        let shown = sim.planner.now(sim.now).unwrap().picture;
        assert_eq!((shown.t, shown.pixels, shown.samples), (6.5, FULL, 8));
        assert_eq!(sim.planner.next(sim.now), Next::Nothing);
        // The next step is known to be too slow from the start.
        sim.show(View { key: 10, still: Some(2.), ..guide(sim.now) });
        sim.run(sim.now + 3_000., |_| None);
        assert_eq!(sim.planner.now(sim.now).unwrap().picture.t, 2.);
        // A fast device plays it.
        let mut sim = Sim::new(Device(2., 6., steady));
        let mut first = true;
        sim.run(5_000., |now| std::mem::take(&mut first).then(|| guide(now)));
        assert!((sim.planner.now(sim.now).unwrap().picture.t - 4.).abs() < 0.05);
    }

    /// The body breathes: a fast device draws it live at its best, a slower one keeps a
    /// picture for each moment.
    #[test]
    fn moments_are_kept_only_where_live_pictures_would_be_soft() {
        let breath = Cycle { period: 4., rate: 6. };
        for (device, live) in [(DEVICES[0].1, true), (DEVICES[2].1, false)] {
            let mut sim = Sim::new(device);
            let mut first = true;
            let v = View { single: true, samples: 4, ..playing(3, Some(breath)) };
            sim.run(60_000., |_| std::mem::take(&mut first).then_some(v));
            let late = sim.log.drawn.iter().filter(|d| d.0 > 55_000.).count();
            assert_eq!(late > 200, live, "{late} pictures in the last 5 s");
            assert!(sim.planner.now(sim.now).unwrap().picture.pixels >= FULL * 0.99);
        }
    }

    #[test]
    fn a_sudden_load_makes_pictures_smaller_not_later() {
        fn load(now: f64) -> f32 {
            if (3_000. ..5_000.).contains(&now) { 4. } else { 1. }
        }
        let mut sim = Sim::new(Device(0.5, 9., load));
        sim.run(8_000., |now| Some(view(now as u64)));
        let count = |from: f64, to: f64| sim.log.drawn.iter().filter(|d| d.1 >= from && d.1 < to).count() as f64 / (to - from) * 1e3;
        let size = |at: f64| sim.log.drawn.iter().rfind(|d| d.1 < at).unwrap().2.pixels;
        println!("load x4 at 3 s: {:.0} pictures/s before, {:.0} during, {:.0} after; {:.0}, {:.0}, {:.0} kpx", count(1_500., 3_000.), count(3_050., 5_000.), count(6_000., 8_000.), size(3_000.) / 1e3, size(4_900.) / 1e3, size(8_000.) / 1e3);
        assert!(count(3_050., 5_000.) > count(1_500., 3_000.) * 0.75);
        assert!(size(4_900.) < size(3_000.) * 0.6 && size(8_000.) > size(3_000.) * 0.65);
    }

    /// Pointing at things marks them. The stage stays sharp meanwhile.
    #[test]
    fn a_highlight_does_not_make_the_picture_soft() {
        for (name, device) in &DEVICES[..3] {
            let mut sim = Sim::new(*device);
            let mut first = true;
            sim.run(4_000., |_| std::mem::take(&mut first).then(|| view(1)));
            let before = sim.log.drawn.len();
            for i in 0..10 {
                sim.show(View { camera: 1, ..view(100 + i) });
                sim.run(sim.now + 150., |_| None);
                assert_eq!(sim.planner.now(sim.now).unwrap().picture.key, 100 + i, "{name}: the mark is not there after 150 ms");
            }
            let softest = sim.log.drawn[before..].iter().map(|d| d.2.pixels).fold(FULL, f32::min);
            assert!(softest >= FULL * 0.99, "{name}: {softest}");
        }
    }

    #[test]
    fn a_busy_interface_gets_more_of_the_gpu() {
        let mut sim = Sim::new(DEVICES[1].1);
        sim.run(4_000., |now| Some(view(now as u64)));
        let calm = sim.log.drawn.last().unwrap().2.pixels;
        sim.run(6_000., |now| Some(View { busy: true, ..view(now as u64) }));
        assert!(sim.log.drawn.last().unwrap().2.pixels < calm);
    }
}
