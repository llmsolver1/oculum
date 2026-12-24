//! What the worker draws next, and what it shows meanwhile. Pure rules over a clock and
//! measured times; the same code runs in the tests on simulated devices.
//!
//! - Direct: where a picture is ready in time, each is drawn whole for the camera and the moment it is
//!   shown at. Nothing is moved, stored or blended. If it takes too long at full size, pictures of
//!   something that moves have fewer pixels, down to 60 % along each side.
//! - The rest of this list is for slower devices, where the last picture bridges the time.
//! - Only the very first picture of something newly opened may be small. After that none has fewer
//!   pixels than [`View::least`], however slow the device is and however fast the view moves: the
//!   last picture, moved to the new camera, is better than a new one that is soft.
//! - After a large turn a small picture of the view itself fills what the last sharp one does not
//!   show. It only ever lies behind that one.
//! - A view that stays gets more samples until nothing is left to improve.
//! - A motion that repeats is drawn once for each moment of its period, then only shown.
//! - Any other motion is drawn live, as sharp as a still view. A slower device shows fewer
//!   pictures of it, not softer ones.
use crate::{
    cost::{Fit, Heat, Steady},
    phases::{Blend, Cycle, Phases, Task},
    reproject,
};
use std::collections::HashMap;

/// A view that has come to rest gets its best picture if that takes no longer than this (ms).
const BEST: f32 = 9_000.;
/// Pixels of the very first picture, before anything is known about the device.
const FIRST: f32 = 60_000.;
/// Direct: ms for a picture of something that moves; the smallest share of the pixels for that; and the
/// ms that this smallest one may take, to begin with it and to go on.
const IN_TIME: f32 = 33.;
const SMALLER: f32 = 0.36;
const DIRECT: [f32; 2] = [66., 78.];
/// A body that only breathes: ms between two pictures, and the share of the GPU's time for them. What is
/// left of that goes into more shaded points for a pixel. Fewer than fifteen a second look like jerks:
/// where they do not fit, the body stands still, and gets one picture as good as it can be.
const BREATH: f32 = 1_000. / 15.;
const CALM: f32 = 0.5;
/// Twice as many pictures where one of them takes at most this share of the time between two, for so many
/// ms on end. Above the second share it goes back, so that it does not change to and fro.
const EASY: [f32; 2] = [0.33, 0.45];
const EASY_AFTER: f64 = 3_000.;
/// Time between two frames of most displays.
const DISPLAY: f64 = 1_000. / 60.;
/// Whoever opens something new sees a small, smooth picture of it when a sharp one takes longer (ms).
const PATIENCE: f32 = 800.;
/// A view has to stay this long (ms) before better pictures are worth starting.
pub(crate) const SETTLE: f64 = 50.;
/// Moving things are drawn at most this often (ms).
const FRAME: f64 = 15.5;
/// A camera that has not moved for so long (ms) is at rest, even if the hand still holds it.
/// Labels follow the same rule.
pub const REST: f64 = 250.;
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
    /// The fewest pixels of any picture but the very first: about one for each point of the page.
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
    subject: u64,
    /// When to show it, or 0 for at once.
    due: f64,
    pub pixels: f32,
    /// Seconds on the view's clock.
    pub t: f64,
    /// 1 starts a picture, 2 and more add to `Planner::base`.
    pub sample: u32,
    /// Somebody waits for it. Otherwise it only improves what is there.
    pub urgent: bool,
    /// One moment of a period: only movement that repeats may be drawn.
    pub looped: bool,
    home: Home,
}
impl Draw {
    /// How many ms after the time it was planned for `now` is; 0 if it was for at once.
    pub fn late(&self, now: f64) -> f32 {
        if self.due > 0. { (now - self.due) as f32 } else { 0. }
    }
    /// A small picture that only fills what the last sharp one does not show.
    pub fn behind(&self) -> bool {
        self.home == Home::Behind
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Home {
    Live,
    /// Behind the sharp picture.
    Behind,
    Still(Task),
    Cycle(Task),
}

/// Which models of the body a picture is drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Models {
    Full,
    /// Few triangles: vessels have corners.
    Coarse,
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
    /// Size of the pictures of whatever moves, by itself or under a hand.
    play: Steady,
    /// The same for direct pictures, and whether they are.
    quick: Steady,
    direct: bool,
    /// The subject that has had its small first picture, and whether there has been a sharp one.
    opened: Option<u64>,
    good: bool,
    heat: Heat,
    /// Too slow to show anything moving.
    frozen: bool,
}
/// A device needs longer than this (ms) for a sharp picture: nothing here looks like motion, and it
/// shows the still. It moves again when that gets faster.
const FROZEN: f32 = 1_800.;
const THAWED: f32 = 1_200.;
/// From here on pictures made ahead of time are better, if there are any.
const LATE: f32 = 1_000.;

/// `T` is a finished picture. It is cheap to copy.
pub struct Planner<T> {
    view: Option<View>,
    /// When the view last changed, and when a hand last moved it.
    changed: f64,
    moved: f64,
    /// The subject that the size of moving pictures is for.
    sized: Option<u64>,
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
    /// What lies behind the sharp picture since the view has turned away from that one.
    behind: Option<T>,
    /// Neither the sharp picture nor the one behind it is near the camera of now.
    strays: bool,
    /// The last picture was one that lies behind. A fast turn is past it before it is there: without this
    /// one would follow the other, and never a sharp one.
    filled: bool,
    /// A sharp picture has been given up since the last one was finished.
    gave: bool,
    /// Start and duration of the last picture.
    live: (f64, f32),
    /// A motion goes in even steps: when the last picture of it is due, and the time to the next.
    beat: (f64, f64),
    /// When the last picture that had to wait was due. The last display frame, and ms between two.
    came: Option<f64>,
    framed: f64,
    gap: f64,
    /// ms from the beginning of a picture to its end that the GPU did not work: the way there and back.
    way: f32,
    /// Breathing has twice as many pictures, and since when it could.
    easy: bool,
    easy_since: Option<f64>,
    /// A device too slow for the breathing: the moment at which the body stands still.
    held: Option<f64>,
    /// The first small picture of something is on the stage: the next one is not to wait.
    soft: bool,
    /// It is finished, and will be shown at this time.
    coming: Option<(T, f64)>,
    /// The motion is drawn live now, not shown from the pictures of its period.
    is_live: bool,
    /// Sharp pictures take very long.
    late: bool,
    /// Another source has had the stage since.
    rested: bool,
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
        Self { view: None, changed: 0., moved: f64::MIN, sized: None, quiet: None, goal: None, rested_at: 0., costs: HashMap::new(), still: Phases::new(1), still_at: None, cycle: None, last: None, behind: None, strays: false, filled: false, gave: false, live: (0., 0.), beat: (0., 0.), soft: false, came: None, framed: 0., gap: DISPLAY, way: 0., easy: false, easy_since: None, held: None, coming: None, is_live: false, late: false, rested: false }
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
            // What it was too slow for may be over.
            self.late = false;
            self.costs.values_mut().for_each(|c| c.fit = Fit::default());
        }
        self.arrive(now);
        let old = self.view.replace(view);
        let same = old.is_some_and(|o| (o.key, o.kind, o.full) == (view.key, view.kind, view.full));
        if !same || old.is_some_and(|o| o.clock != view.clock) {
            // What is on the stage stays there until the new view, or the motion, has a picture.
            self.last = self.at(now, old.as_ref()).map(|b| b.picture.clone()).or(self.last.take());
        }
        if !same {
            self.still = Phases::new(1);
            (self.still_at, self.cycle) = (None, None);
            self.changed = now;
            self.goal = None;
            if view.hand && old.is_some_and(|o| o.camera != view.camera) {
                self.moved = now;
            }
        }
        if old.is_none_or(|o| o.subject != view.subject) {
            (self.behind, self.strays, self.filled, self.gave) = (None, false, false, false);
            self.quiet = None;
        }
        // A device that draws one kind of view in time needs no small first look at another kind.
        if let Some(o) = old.filter(|o| o.kind != view.kind)
            && !self.costs.contains_key(&view.kind)
            && self.costs.get(&o.kind).is_some_and(|c| c.good && !c.fit.learning() && c.fit.predict(o.kept.min(o.full)).is_some_and(|ms| ms <= IN_TIME))
        {
            self.costs.insert(view.kind, Cost { good: true, ..Cost::default() });
        }
        self.freeze();
        let v = &view;
        // Neighbouring moments of a stored loop had to be blended, which shows two bodies at once.
        let plan = v.cycle.filter(|_| !v.single).and_then(|c| c.plan(v.kept, v.memory)).map(|(n, kept)| (n, v.full * kept / v.kept.max(1.)));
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
        if let Some(t) = self.held {
            return Some((t, f64::INFINITY));
        }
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
        (self.behind, self.strays, self.filled, self.gave) = (None, false, false, false);
        self.coming = None;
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
                Home::Live | Home::Behind => true,
                Home::Still(_) => self.still_at == Some(draw.t) && self.still_time(v, now).is_some_and(|s| s.0 == draw.t),
                Home::Cycle(_) => self.runs(now),
            }
    }
    /// The next picture of a motion is there, and it is time for it.
    fn arrive(&mut self, now: f64) {
        if let Some((picture, due)) = self.coming.take_if(|c| c.1 <= now) {
            self.last = Some(picture);
            self.came = Some(due);
        }
    }
    /// The display shows a frame at `now`. A picture whose time falls together with a frame would come now
    /// before it and now after it. So the pace is moved, a little with each picture, until they are due in
    /// the middle between two frames.
    pub fn frame(&mut self, now: f64) {
        let gap = now - std::mem::replace(&mut self.framed, now);
        if (4. ..40.).contains(&gap) {
            self.gap += (gap - self.gap) * 0.1;
        }
        self.arrive(now);
        if let Some(due) = self.came.take() && now - due < 1.5 * self.gap {
            self.beat.0 += ((now - due - self.gap * 0.5) * 0.25).clamp(-2., 2.);
        }
    }
    /// The one place that decides on the models. Full ones whatever the size of the picture: at rest and
    /// breathing always, and under a hand where pictures are drawn directly with them. Elsewhere the
    /// coarse ones only for as long as the hand moves, and for the first quick look.
    pub fn level(&self, draw: &Draw) -> Models {
        let Some(v) = &self.view else { return Models::Full };
        let good = self.costs.get(&v.kind).is_some_and(|c| c.good);
        if draw.behind() || draw.urgent && (!good || v.hand && !self.direct()) { Models::Coarse } else { Models::Full }
    }
    /// Stops the breathing where it cannot be shown evenly, and lets it go on where it can: when it comes
    /// past the moment at which it was stopped, so that nothing jumps.
    fn breathe(&mut self, v: &View, now: f64) {
        let period = v.cycle.filter(|c| v.single && c.rate <= 6. && v.clock.runs(now)).map(|c| f64::from(c.period).max(0.1));
        let (Some(period), Some(cost)) = (period, self.costs.get(&v.kind)) else { return self.held = None };
        if !cost.good || cost.fit.learning() {
            return;
        }
        let ms = cost.fit.predict(v.kept.min(v.full)).unwrap_or(0.);
        // Not on a hot device, nor where the page asks to spare the battery.
        let calm = v.cycle.is_some_and(|c| c.rate >= 6.) && cost.heat.share() > 0.99;
        let share = ms / (BREATH * 0.5);
        let since = if calm && share <= EASY[usize::from(self.easy)] { Some(*self.easy_since.get_or_insert(now)) } else { None };
        self.easy_since = since;
        self.easy = since.is_some_and(|since| self.easy || now - since >= EASY_AFTER);
        let t = v.clock.time(now).rem_euclid(period);
        match self.held {
            None if !v.hand && ms > BREATH * CALM * 1.15 => self.held = Some(t),
            Some(at) if ms <= BREATH * CALM && (t - at).rem_euclid(period) < 0.1 => self.held = None,
            _ => {}
        }
    }
    /// The body stands still although its clock runs.
    pub fn held(&self) -> bool {
        self.held.is_some()
    }
    /// A finished picture waits for its time.
    pub fn waits(&self) -> bool {
        self.coming.is_some()
    }
    /// Every picture is drawn for the camera and the moment it is shown at: none is to be moved.
    pub fn direct(&self) -> bool {
        self.view.as_ref().is_some_and(|v| v.single && self.costs.get(&v.kind).is_some_and(|c| c.direct))
    }
    /// The picture behind the sharp one.
    pub fn behind(&self) -> Option<&T> {
        self.behind.as_ref()
    }
    /// Whether a hand has turned the view away from all pictures there are of it. Never for a camera
    /// that the script moves: its way is known, and a sharp picture is drawn for where it will be.
    pub fn strays(&mut self, yes: bool) {
        self.strays = yes;
    }
    /// Something else has been opened while `draw` was being drawn, and less than half of it is there.
    pub fn leaves(&self, draw: &Draw, done: f32) -> bool {
        done < 0.5 && self.view.is_some_and(|v| v.subject != draw.subject)
    }
    /// The view has turned away from the picture being drawn, of which the share `done` is there.
    /// Whether to give that one up. One that is half finished is worth its end, and there are never
    /// two in a row that are given up: a long turn needs a new sharp picture now and then.
    pub fn gives_up(&mut self, draw: &Draw, done: f32) -> bool {
        let yes = done < 0.5 && !self.gave && !draw.behind() && draw.sample == 1 && self.sharp(draw.pixels);
        self.gave |= yes;
        yes
    }
    /// How far a picture may be pulled out of shape to stand in for another camera.
    pub fn bears(&self) -> f32 {
        const SOON: f32 = 400.;
        let Some(v) = &self.view else { return reproject::PARALLAX };
        let next = self.takes(v.least);
        if self.frozen() {
            reproject::PARALLAX_COARSE
        } else if !v.hand && next > 0. && next < SOON {
            reproject::PARALLAX_BRIEF
        } else {
            reproject::PARALLAX
        }
    }
    /// The device needs very long for a sharp picture.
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
    /// So many pictures have been measured that one more changes little.
    pub fn sure(&self) -> bool {
        self.view.as_ref().and_then(|v| self.costs.get(&v.kind)).is_some_and(|c| !c.fit.learning())
    }
    /// A picture of so many pixels is one that the open view may stay with.
    pub fn sharp(&self, pixels: f32) -> bool {
        self.view.as_ref().is_some_and(|v| pixels >= v.least.min(v.full) * 0.99)
    }
    /// Expected ms of a picture of so many pixels, or 0.
    pub fn takes(&self, pixels: f32) -> f32 {
        let cost = self.view.as_ref().and_then(|v| self.costs.get(&v.kind));
        cost.and_then(|c| c.fit.predict(pixels)).unwrap_or(0.)
    }
    /// Expected ms of a picture of the open view: of its full size, and of the size that plays.
    pub fn expects(&self) -> Option<[f32; 2]> {
        let v = self.view.as_ref()?;
        let cost = self.costs.get(&v.kind).filter(|c| c.fit.tested(v.least))?;
        let moving = if cost.direct && v.single { cost.quick.size() } else { cost.play.size() };
        Some([v.full, v.full.min(moving)].map(|pixels| cost.fit.predict(pixels).unwrap_or(0.)))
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
        self.arrive(now);
        self.breathe(&v, now);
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
        let hurry = now - self.moved < REST;
        // More than one shaded point for a pixel is for still views, and for fast devices.
        let easy = fit.predict(v.full).is_some_and(|ms| ms <= v.live);
        let sharp = if easy { v.full } else { v.full.min(v.kept) };
        let long = !cost.good || !fit.learning() && fit.tested(v.least) && fit.predict(v.least.min(sharp)).is_some_and(|ms| ms > PATIENCE);
        // A loop that nobody touches has time for all pixels.
        let moves = v.hand || runs && v.cycle.is_none();
        let direct = cost.direct && v.single;
        let slowly = v.cycle.is_some_and(|c| c.rate <= 6.);
        let quick = if long && cost.opened != Some(v.subject) {
            FIRST.min(sharp)
        } else if direct && !moves {
            let time = if live && slowly { fit.reach(BREATH * CALM).unwrap_or(sharp) } else { sharp };
            time.clamp(sharp, v.full.max(sharp))
        } else if direct {
            let fresh = self.sized.replace(v.subject) != Some(v.subject);
            cost.quick.pixels(&fit, sharp, v.kept * SMALLER, IN_TIME, fresh, now)
        } else {
            let fresh = self.sized.replace(v.subject) != Some(v.subject);
            cost.play.pixels(&fit, sharp, v.least, 1_000. * SHARE / v.rate.max(1.), fresh, now)
        };
        // Leave the GPU some rest. Only a hand cannot wait for that.
        let pause = {
            let (start, ms) = self.live;
            let due = start + FRAME.max(f64::from(ms / share(&v, cost.heat))).min(1_500.);
            (!hurry && now < due).then_some(Next::Later(due - now))
        };
        let ahead = |pixels: f32| now + f64::from(fit.predict(pixels).unwrap_or(0.).min(1_500.));
        let draw = |pixels, t, sample, urgent, home| {
            Next::Draw(Draw { key: v.key, kind: v.kind, subject: v.subject, due: 0., pixels, t, sample, urgent, looped: matches!(home, Home::Cycle(_)), home })
        };

        // Not where it would take nearly as long as a sharp one.
        let pays = fit.predict(FIRST).zip(fit.predict(v.least)).is_none_or(|(small, sharp)| small < 0.8 * sharp);
        if self.strays && !direct && !self.filled && cost.good && pays && v.least > 2. * FIRST {
            self.live = (now, 0.);
            let t = still.map_or_else(|| v.clock.time(ahead(FIRST)), |s| s.0);
            return draw(FIRST, t, 1, true, Home::Behind);
        }

        if live {
            let ms = f64::from(fit.predict(quick).unwrap_or(0.)).min(1_500.);
            // It is there later than the GPU needs for it.
            let whole = ms + f64::from(self.way);
            let mut due = now + whole;
            if !v.hand {
                // Even steps of whole display frames. A slow loop needs no more than some a second.
                let most = v.cycle.map_or(0., |c| 6. * f64::from(BREATH) / f64::from(c.rate)) * if self.easy { 0.5 } else { 1. };
                let part = if direct && slowly { CALM * cost.heat.share() } else { share(&v, cost.heat) };
                let step = (ms / f64::from(part) / DISPLAY - 0.05).ceil().max((most / DISPLAY).round()).max(1.) * DISPLAY;
                let (last, old) = self.beat;
                // Fewer pictures at once; more only when there is clearly room for them.
                // The pace that the motion asks for is no matter of taste: back to it as soon as there is room.
                let clear = ms / f64::from(part) < 0.9 * most;
                let step = if step > old || step < old && (clear || step < old * 0.85 && step < old - 1.5 * DISPLAY) { step } else { old };
                if last + step - whole > now + 0.5 && last <= now + 2. * step {
                    return Next::Later((last + step - whole - now).min(step));
                }
                due = due.max(last + step);
                self.beat = (due, step);
            } else {
                self.beat = (due, 0.);
            }
            self.live = (now, 0.);
            let Next::Draw(d) = draw(quick, v.clock.time(due), 1, true, Home::Live) else { unreachable!() };
            return Next::Draw(Draw { due: if v.hand { 0. } else { due }, ..d });
        }
        let cycle = self.cycle.as_ref().filter(|_| kept);
        let most = cycle.map_or(v.full, |c| c.1);
        // Many moments share the time that one still picture could take.
        let count = cycle.map_or(1, |c| c.0.len()) as f32;
        let larger = |pixels: f32| {
            let sharp = sharp.min(most);
            if pixels == 0. {
                return Some(quick.min(most));
            }
            if pixels < v.least.min(sharp) * 0.99 {
                return Some(sharp);
            }
            let best = if fit.tested(v.least) { fit.reach(BEST / count.sqrt()).map_or(pixels, |w| w.min(most)) } else { pixels };
            (best > pixels * 1.02).then_some(best)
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
            // As many samples as fit into the time that the detail allows.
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
        // Nobody should look at the first small picture for longer than needed.
        let soft = self.still.quality().0 < v.least * 0.99;
        if !task.empty && settled < SETTLE && (runs || !soft) {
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
            Home::Live | Home::Behind => None,
            Home::Still(task) => self.still.picture(task.slot),
            Home::Cycle(task) => self.cycle.as_ref()?.0.picture(task.slot),
        }
    }
    /// A picture is finished. `ms`: its GPU time, unless something else is included.
    pub fn done(&mut self, draw: Draw, picture: T, ms: Option<f32>, now: f64) {
        let cost = self.costs.entry(draw.kind).or_default();
        if let Some(v) = self.view.as_ref().filter(|v| v.kind == draw.kind) {
            cost.opened = Some(draw.subject);
            cost.good |= draw.pixels >= v.least.min(v.full) * 0.99;
        }
        // It cannot have taken longer than the time since it began, whatever the GPU says.
        let took = (now - self.live.0).max(0.1) as f32;
        if let Some(ms) = ms.map(|ms| ms.min(took)) {
            // Slowly, and never long: a single picture can be held up by chance.
            self.way += ((took - ms).min(40.) - self.way) * 0.15;
            cost.fit.observe(draw.pixels, ms);
            cost.heat.observe(&cost.fit, ms, now);
            if let Some(v) = self.view.as_ref().filter(|v| v.kind == draw.kind && cost.fit.tested(v.least)) {
                let sharp = cost.fit.predict(v.least).unwrap_or(0.);
                self.late = sharp > LATE;
                cost.frozen = !cost.fit.learning() && sharp > if cost.frozen { THAWED } else { FROZEN };
            }
            if let Some(v) = self.view.as_ref().filter(|v| v.kind == draw.kind && v.single)
                && cost.good
            {
                // Pictures that are far too small say little about this.
                cost.direct = cost.fit.predict(v.kept * SMALLER).is_some_and(|ms| ms <= DIRECT[usize::from(cost.direct)]);
            }
            self.freeze();
        }
        self.live.1 = ms.map_or(0., |ms| ms.min(took));
        self.arrive(now);
        let same = self.view.is_some_and(|v| v.subject == draw.subject);
        if !draw.behind() && self.sharp(draw.pixels) && same {
            // It is newer than the one behind the picture before it.
            (self.behind, self.strays, self.filled, self.gave) = (None, false, false, false);
        }
        let current = self.view.is_some_and(|v| v.key == draw.key);
        let soft = if draw.behind() { self.soft } else { std::mem::replace(&mut self.soft, draw.pixels <= FIRST * 1.01) };
        match draw.home {
            Home::Behind => (self.behind, self.strays, self.filled) = (same.then_some(picture), false, true),
            // Each is also the newest there is: the motion may begin before it has one of its own.
            Home::Still(task) if current && self.still_at == Some(draw.t) => {
                self.last = Some(picture.clone());
                self.still.store(task, picture);
            }
            Home::Cycle(task) if current && self.cycle.is_some() => {
                self.last = Some(picture.clone());
                let least = self.view.map_or(0., |v| v.least.min(v.full) * 0.99);
                let phases = &mut self.cycle.as_mut().unwrap().0;
                phases.store(task, picture);
                // The first small picture is one moment of the motion. It would come back every time.
                if draw.pixels >= least {
                    phases.drop_below(least);
                }
            }
            // Planned for a much slower device: nobody has to wait for that.
            Home::Live if soft || draw.due > now + self.beat.1.max(50.) => {
                self.beat.0 = now;
                self.coming = None;
                self.last = Some(picture);
            }
            Home::Live if draw.due > now + 1. => {
                if let Some((before, _)) = self.coming.take() {
                    self.last = Some(before);
                }
                self.coming = Some((picture, draw.due));
            }
            // Late, but still the newest there is.
            _ => {
                self.coming = None;
                self.last = Some(picture);
            }
        }
    }
    /// What to show now.
    pub fn now(&self, now: f64) -> Option<Blend<'_, T>> {
        self.at(now, self.view.as_ref()).or(self.coming.as_ref().filter(|c| c.1 <= now).map(|c| &c.0).or(self.last.as_ref()).map(|picture| Blend { picture, next: None }))
    }
    fn at(&self, now: f64, view: Option<&View>) -> Option<Blend<'_, T>> {
        let v = view?;
        if self.still_time(v, now).is_none() {
            return self.cycle.as_ref().filter(|_| !self.is_live)?.0.at(Self::phase(v, now));
        }
        // The last picture stays until the one of this moment is there.
        self.still.at(0.).filter(|_| self.still_time(v, now).map(|s| s.0) == self.still_at)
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
            if sharp.is_none() {
                println!("{name}: {:?}", after.iter().map(|d| (d.0 - release, d.1 - release, d.2.pixels, d.2.samples)).collect::<Vec<_>>());
            }
            let response = sim.log.response.iter().copied().fold(0., f64::max);
            println!(
                "{name:>13}: input to moved picture {response:.0} ms at most, {shown} new pictures in a 2 s drag ({:.0} kpx), longest slice {:.1} ms, release to full size {} ms, to 8 samples {} ms",
                drag.last().map_or(0., |d| d.2.pixels) / 1e3,
                sim.log.longest_slice,
                one.map_or("-".into(), |v| format!("{v:.0}")),
                sharp.map_or("-".into(), |v| format!("{v:.0}")),
            );
            assert!(response <= 16.8 && sim.log.longest_slice <= 4.01);
            let Device(a, b, _) = device;
            // Sharp pictures keep coming, as many as the device can do.
            let full = a + b * FULL * 1e-6;
            let sharp_one = a + b * FULL * 0.5e-6;
            assert!(drag.iter().all(|d| d.2.pixels >= FULL * 0.499), "{name}: a soft picture");
            assert!(shown as f32 >= ((2_000f32 / 17.).min(2_000. / (sharp_one * 1.4)) * 0.6).floor(), "{name}: only {shown} pictures");
            // The one that was under way is finished first.
            assert!(sharp.unwrap() < f64::from(full * 10.) * 1.15 + 700., "{name}: sharp after {sharp:?} ms");
            assert!(after.windows(2).all(|w| w[1].2.pixels >= w[0].2.pixels * 0.999), "{name}: a picture at rest got worse");
            assert_eq!(sim.planner.next(sim.now), Next::Nothing, "{name}: it draws on for ever");
        }
    }

    /// Another step is chosen while the first picture of the guide is being drawn: that one says
    /// nothing about the new step, which needs a quick picture of its own.
    #[test]
    fn every_new_subject_begins_with_a_small_picture_until_one_was_sharp() {
        let mut p = Planner::<u32>::new();
        let of = |subject: u64| View { subject, hand: false, ..view(subject) };
        p.show(of(1), 1_000., None);
        let Next::Draw(one) = p.next(1_000.) else { panic!("nothing to draw") };
        assert!(one.pixels <= 60_000., "{}", one.pixels);
        assert!(!p.show(of(2), 1_100., Some(&one)), "a picture that somebody waits for is finished");
        p.done(one, 1, None, 5_000.);
        let Next::Draw(two) = p.next(5_100.) else { panic!("nothing to draw") };
        assert!(two.key == 2 && two.pixels <= 60_000., "{two:?}");
        p.done(two, 2, None, 9_000.);
        let Next::Draw(sharp) = p.next(9_100.) else { panic!("nothing to draw") };
        assert!(sharp.pixels >= FULL * 0.5, "{sharp:?}");
        // From then on none is small.
        p.done(sharp, 3, None, 20_000.);
        p.show(of(3), 30_000., None);
        let Next::Draw(next) = p.next(30_000.) else { panic!("nothing to draw") };
        assert!(next.pixels >= FULL * 0.5, "{next:?}");
    }

    /// A turn of 60° a second for six seconds, on devices of any speed. The page tells how far the
    /// view has turned away, as the worker does.
    #[test]
    fn a_long_turn_gets_soft_filling_at_once_and_a_new_sharp_picture_regularly() {
        for whole in [60f32, 150., 300., 600., 1_200.] {
            let [a, b] = [whole * 0.3, whole * 0.7 / FULL];
            let angle = |now: f64| ((now - 10_000.).clamp(0., 6_000.) * 0.06) as f32;
            let mut p = Planner::<(f32, f32)>::new();
            let (mut now, mut key, mut run) = (1_000f64, 1u64, None::<(Draw, f32, f64)>);
            p.show(View { hand: false, ..view(key) }, now, None);
            let (mut sharp, mut soft, mut given, mut wait, mut worst) = (vec![], 0, 0, 0f64, 0f64);
            while now < 20_000. {
                if (10_000. ..16_000.).contains(&now) {
                    key += 1;
                    p.show(View { hand: true, ..view(key) }, now, run.as_ref().map(|r| &r.0));
                } else if now >= 16_000. && key < 1_000_000 {
                    key = 1_000_000;
                    p.show(View { hand: false, ..view(key) }, now, run.as_ref().map(|r| &r.0));
                }
                let far = |at: Option<f32>| at.is_none_or(|at| (angle(now) - at).abs() > 8.);
                if let Some((draw, at, end)) = run {
                    let time = f64::from(a + b * draw.pixels);
                    if end <= now {
                        p.done(draw, (at, draw.pixels), Some(time as f32), now);
                        if draw.behind() { soft += 1 } else { sharp.push(now) }
                        run = None;
                    } else if far(Some(at)) && p.gives_up(&draw, 1. - ((end - now) / time) as f32) {
                        given += 1;
                        run = None;
                    }
                }
                let (front, back) = (p.now(now).map(|b| b.picture.0), p.behind().map(|b| b.0));
                let strays = front.is_some() && far(front) && far(back);
                p.strays(strays);
                wait = if strays { wait + 16. } else { 0. };
                worst = worst.max(wait);
                // The front picture is never a soft one, once there has been a sharp one.
                assert!(now < 9_000. || p.now(now).unwrap().picture.1 >= FULL * 0.499, "{whole}: soft in front at {now}");
                if run.is_none() && let Next::Draw(draw) = p.next(now) {
                    run = Some((draw, angle(now), now + f64::from(a + b * draw.pixels)));
                }
                now += 16.;
            }
            let gap = sharp.iter().filter(|t| (10_000. ..16_500.).contains(*t)).fold((10_000f64, 0f64), |(last, gap), t| (*t, gap.max(t - last))).1;
            println!("{whole:>6} ms: {soft} soft pictures, {given} given up, at most {worst:.0} ms with none within 8° of the view, {gap:.0} ms between sharp ones");
            let whole = f64::from(whole);
            assert!(gap <= 3.6 * whole + 100., "{whole}: {gap} ms without a new sharp picture");
            // A quick device needs none.
            assert!(if whole < 100. { soft == 0 } else { whole < 200. || soft > 0 }, "{whole}: {soft} soft pictures");
        }
    }

    /// What the film of the knee showed: the step began to play, and the first small picture came back.
    #[test]
    fn a_motion_that_begins_or_stops_never_brings_back_an_older_picture() {
        for cycle in [None, Some(Cycle { period: 8., rate: 24. })] {
            let of = |clock| View { clock, cycle, hand: false, ..view(5) };
            let clock = Clock { t: 0., at: 1_000., playing: false, end: None };
            let mut p = Planner::<(u32, f32)>::new();
            let (mut now, mut count) = (1_000., 0);
            let mut draw = |p: &mut Planner<(u32, f32)>, now: &mut f64| loop {
                match p.next(*now) {
                    Next::Later(ms) => *now += ms.max(1.),
                    Next::Nothing => panic!("nothing to draw"),
                    Next::Draw(d) => {
                        *now += 300.;
                        count += 1;
                        p.done(d, (count, d.pixels), Some(300.), *now);
                        break;
                    }
                }
            };
            p.show(of(clock), now, None);
            for _ in 0..2 {
                draw(&mut p, &mut now);
            }
            let sharp = *p.now(now).unwrap().picture;
            assert!(sharp.1 >= FULL * 0.5, "{sharp:?}");
            p.show(of(Clock { at: now, playing: true, ..clock }), now, None);
            assert_eq!(*p.now(now).unwrap().picture, sharp, "it begins to play");
            for _ in 0..4 {
                draw(&mut p, &mut now);
                let shown = p.now(now).unwrap().picture;
                assert!(shown.1 >= FULL * 0.5 && shown.0 >= sharp.0, "{shown:?}");
            }
            let before = *p.now(now).unwrap().picture;
            let t = p.view().unwrap().clock.time(now);
            p.show(of(Clock { t, at: now, playing: false, end: None }), now, None);
            assert_eq!(*p.now(now).unwrap().picture, before, "it stops");
        }
    }

    /// Something else is opened: a picture that has hardly begun gives way at once.
    #[test]
    fn a_picture_of_the_step_before_is_left_unless_it_is_half_done() {
        let mut p = Planner::<u32>::new();
        p.show(View { subject: 1, ..view(1) }, 1_000., None);
        let Next::Draw(draw) = p.next(1_000.) else { panic!("nothing to draw") };
        assert!(!p.leaves(&draw, 0.1));
        p.show(View { subject: 2, ..view(2) }, 1_100., Some(&draw));
        assert!(p.leaves(&draw, 0.1) && !p.leaves(&draw, 0.6));
    }

    /// Vessels had five sides in every picture that was not at full size.
    #[test]
    fn a_body_that_nobody_moves_is_never_drawn_from_coarse_models() {
        for (name, device) in DEVICES {
            let mut sim = Sim::new(device);
            let v = View { single: true, ..playing(3, Some(Cycle { period: 4., rate: 6. })) };
            let mut first = true;
            sim.run(20_000., |_| std::mem::take(&mut first).then_some(v));
            let level = |sim: &mut Sim, hand: bool| {
                let key = v.key + u64::from(hand);
                sim.planner.show(View { hand, key, camera: key, ..v }, sim.now, None);
                loop {
                    match sim.planner.next(sim.now) {
                        Next::Draw(d) => return sim.planner.level(&d),
                        Next::Later(ms) => sim.now += ms.max(0.1),
                        Next::Nothing => return Models::Full,
                    }
                }
            };
            sim.running = None;
            assert_eq!(level(&mut sim, false), Models::Full, "{name}");
            let direct = sim.planner.direct();
            assert_eq!(level(&mut sim, true) == Models::Full, direct, "{name}, under a hand");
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
            assert!(live > if *name == "old phone" { 8 } else { 50 }, "{name}: {live} pictures in 3 s");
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
        let mut sim = Sim::new(Device(1_500., 1_200., steady));
        let mut first = true;
        sim.run(60_000., |now| std::mem::take(&mut first).then(|| guide(now)));
        let shown = sim.planner.now(sim.now).unwrap().picture;
        assert_eq!((shown.t, shown.pixels, shown.samples), (6.5, FULL, 8));
        assert_eq!(sim.planner.next(sim.now), Next::Nothing);
        // The next step is known to be too slow from the start.
        sim.show(View { key: 10, still: Some(2.), ..guide(sim.now) });
        sim.run(sim.now + 6_000., |_| None);
        assert_eq!(sim.planner.now(sim.now).unwrap().picture.t, 2.);
        // A fast device plays it.
        let mut sim = Sim::new(Device(2., 6., steady));
        let mut first = true;
        sim.run(5_000., |now| std::mem::take(&mut first).then(|| guide(now)));
        assert!((sim.planner.now(sim.now).unwrap().picture.t - 4.).abs() < 0.05);
    }

    /// A body or a guide that moves is drawn anew for every moment, on every device. Stored moments
    /// had to be blended, and were for other times than those they were shown at.
    #[test]
    fn moments_of_a_body_are_not_kept() {
        for (name, device) in DEVICES {
            let mut sim = Sim::new(device);
            let mut first = true;
            sim.run(6_000., |_| std::mem::take(&mut first).then(|| View { single: true, ..playing(7, Some(HEART)) }));
            assert!(sim.planner.now(sim.now).is_none_or(|b| b.next.is_none()), "{name}");
            assert!(sim.log.drawn.iter().all(|d| d.2.samples == 1), "{name}: samples of a moment");
        }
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
        let mut sim = Sim::new(DEVICES[2].1);
        let mut first = true;
        sim.run(3_000., |_| std::mem::take(&mut first).then(|| playing(1, None)));
        let (calm, size) = (sim.log.busy_ms / 2_000., sim.log.drawn.last().unwrap().2.pixels);
        sim.show(View { busy: true, ..playing(1, None) });
        let before = sim.log.busy_ms;
        sim.run(5_000., |_| None);
        // Even steps are whole display frames, so not every share is possible.
        assert!((sim.log.busy_ms - before) / 2_000. < calm * 0.85);
        assert_eq!(sim.log.drawn.last().unwrap().2.pixels, size, "fewer pictures, not softer ones");
    }

    /// A sharp picture once stood finished for 33 s before it came on the stage. The software GPU had given no
    /// display frame; the order here is right, and this keeps it so.
    #[test]
    fn a_finished_picture_is_shown_at_its_time_whatever_comes_after_it() {
        let mut p = Planner::new();
        let view = View { single: true, ..playing(1, None) };
        p.show(view, 1_000., None);
        let mut now = 1_000.;
        for i in 0..200 {
            match p.next(now) {
                Next::Draw(d) => {
                    let done = now + 9.;
                    p.done(d, Picture { key: d.key, t: d.t, pixels: d.pixels, samples: i }, Some(9.), done);
                    let shown = done.max(if d.due > 0. { d.due } else { done });
                    // The next one is begun already.
                    let _ = p.next(done + 0.1);
                    assert_eq!(p.now(shown + 0.1).unwrap().picture.samples, i, "picture {i}");
                    now = shown + 0.2;
                }
                Next::Later(ms) => now += ms.max(0.1),
                Next::Nothing => now += 5.,
            }
        }
    }
}
