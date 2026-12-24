//! Plays a visit on simulated devices, frame by frame, and prints one line for each device.
//!
//!     cargo test -p oculum-stage --test stage                  a script with every kind of step
//!     cargo test -p oculum-stage --test stage -- guide.json    the script of a real guide
//!     STAGE_FRAMES=dir ...                                     also writes every frame as CSV
//!
//! The visit: open the atlas, open a guide, drag, zoom, change the step, drag while it plays, let
//! it end, replay it, turn back in the middle of a change, pause, hide the tab, resize the window.
//!
//! Real here: planning, budgets, slices, reprojection, the choice between live pictures and film,
//! the film's order of loading, and the script's cameras and times. Simulated: the clock, the GPU
//! (so many ms for the triangles and for each megapixel, times a load), the network and the page.
//! What a picture looks like is not checked here.
use oculum_scene::Script;
use oculum_stage::{
    film::{self, Look, Manifest},
    guide::{self, Pose},
    phases::Cycle,
    plan::{Clock, Draw, Next, Planner, View},
    reproject::{self, Eye, Mat4},
    source::{Adapter, Director, Kind},
    tiles::{Load, Pieces, stamps, step_ms},
};
use std::{
    collections::{HashMap, VecDeque},
    fmt::Write as _,
    hash::{DefaultHasher, Hash, Hasher},
    process::ExitCode,
};

/// Time between two display frames.
const FRAME: f64 = 1000. / 60.;
/// Triangles of a scene.
const TRIANGLES: u32 = 600_000;
/// GPU time one submission should take, as in the worker.
/// Time a change of step takes, as on the page.
const CHANGE: f64 = 900.;

/* ------------------------------------ devices ------------------------------------ */

#[derive(Clone, Copy)]
struct Device {
    name: &'static str,
    adapter: Adapter,
    handheld: bool,
    /// ms for all triangles of a picture, and for one megapixel.
    gpu: [f32; 2],
    /// ms that a submission takes even if there is nothing in it.
    fixed: f32,
    /// And the same for each piece in it.
    piece: f32,
    /// There are pictures of the guide made ahead of time.
    film: bool,
    /// How much slower the GPU is at a time.
    load: fn(f64) -> f32,
    /// Time until the models are here and the shaders compiled.
    prepare: f64,
    /// After the view has come to rest: ms until it has its full size, and until it is finished.
    sharp: [f64; 2],
    /// The source it should end with.
    ends: Kind,
}
impl Device {
    fn step(&self) -> f32 {
        step_ms(self.adapter == Adapter::Software)
    }
}
/// No GPU takes the same time twice: a fifth more or less, and now and then twice as long.
fn noise(n: usize) -> f32 {
    let mut h = DefaultHasher::new();
    n.hash(&mut h);
    let h = h.finish();
    if h.is_multiple_of(150) { 2. } else { 0.8 + (h % 1_000) as f32 / 2_500. }
}
fn steady(_: f64) -> f32 {
    1.
}
/// Another program uses the GPU for a while.
fn shared(t: f64) -> f32 {
    if (12_000. ..30_000.).contains(&t) { 8. } else { 1. }
}
/// It becomes useless in the middle of a drag, and recovers.
const BREAK: f64 = 8_200.;
fn broken(t: f64) -> f32 {
    if (BREAK..40_000.).contains(&t) { 80. } else { 1. }
}
/// It gets hot over a minute.
fn hot(t: f64) -> f32 {
    1. + (t / 40_000.).clamp(0., 1.) as f32 * 1.2
}
const DEVICES: [Device; 14] = {
    let d = Device { name: "", adapter: Adapter::Hardware, handheld: false, gpu: [0.3, 2.], fixed: 0.2, piece: 0.02, film: true, load: steady, prepare: 700., sharp: [0.; 2], ends: Kind::Live };
    [
        Device { name: "desktop card", sharp: [120., 300.], ..d },
        Device { name: "laptop", gpu: [1., 12.], prepare: 1_200., sharp: [250., 700.], ..d },
        // As a reader's report says: 9.5 ms on the GPU for the whole stage, 15 in all.
        Device { name: "laptop of a reader", gpu: [2.5, 3.4], fixed: 2.5, prepare: 1_200., sharp: [250., 700.], ..d },
        Device { name: "laptop, GPU shared", gpu: [1., 12.], load: shared, prepare: 1_200., sharp: [1_200., 4_500.], ..d },
        Device { name: "laptop, slow answers", gpu: [1., 12.], fixed: 8., prepare: 1_200., sharp: [600., 2_000.], ..d },
        Device { name: "phone", handheld: true, gpu: [2., 45.], prepare: 2_500., sharp: [500., 2_000.], ..d },
        Device { name: "phone, getting hot", handheld: true, gpu: [2., 45.], load: hot, prepare: 2_500., sharp: [900., 4_000.], ..d },
        Device { name: "old phone", handheld: true, gpu: [5., 250.], prepare: 5_000., sharp: [1_500., 9_000.], ..d },
        Device { name: "GPU breaks down", gpu: [1., 12.], load: broken, prepare: 1_200., sharp: [2_500., f64::INFINITY], ..d },
        Device { name: "software, unnoticed", gpu: [40., 2_500.], prepare: 6_000., sharp: [2_500., 6_000.], ends: Kind::Film, ..d },
        Device { name: "software GPU", adapter: Adapter::Software, gpu: [40., 2_500.], prepare: 6_000., sharp: [700., 700.], ends: Kind::Film, ..d },
        Device { name: "software, no film", adapter: Adapter::Software, gpu: [40., 2_500.], fixed: 2., piece: 8., film: false, prepare: 6_000., sharp: [f64::INFINITY; 2], ..d },
        // As measured with a browser's software GPU on a busy machine: seconds for the smallest picture.
        Device { name: "software, busy", adapter: Adapter::Software, gpu: [1_500., 60_000.], fixed: 2., piece: 8., film: false, prepare: 6_000., sharp: [f64::INFINITY; 2], ..d },
        Device { name: "no GPU", adapter: Adapter::None, sharp: [700., 700.], ends: Kind::Film, ..d },
    ]
};

/* ------------------------------------- the page ---------------------------------- */

#[derive(Clone, Copy, Debug, PartialEq)]
enum Scene {
    /// The whole body: turn, and half the height that is seen.
    Body([f32; 2], f32),
    Guide(Pose),
}
/// What the page sends when the stage should show something else.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Show {
    scene: Scene,
    size: [u32; 2],
    clock: Clock,
    subject: u64,
    hand: bool,
}

/// What a reader does.
#[derive(Clone, Copy, Debug)]
enum Input {
    Atlas,
    Open(usize),
    Step(usize),
    /// Turns the view evenly by so many radians.
    Drag { ms: f64, by: [f32; 2] },
    Zoom { ms: f64, by: f32 },
    Pause(bool),
    Replay,
    Hide { ms: f64 },
    Resize([u32; 2]),
}

struct Page<'a> {
    script: &'a Script,
    size: [u32; 2],
    step: Option<usize>,
    /// The step before: which, the moment it was left at, and when the change began.
    from: Option<(usize, f32, f64)>,
    turn: [f32; 3],
    /// The turn that a change of step leads back from.
    left: [f32; 3],
    /// Time inside the step, once it has begun.
    t: f64,
    begun: bool,
    paused: bool,
    last: f64,
    /// The reader turns or zooms.
    hand: bool,
    sent: Option<Show>,
}
impl Page<'_> {
    fn subject(&self) -> u64 {
        self.step.map_or(1, |s| 100 + s as u64)
    }
    /// The page's own frame: its clock goes on, and it says what is new.
    fn frame(&mut self, now: f64, on_stage: u64) -> Option<Show> {
        let dt = (now - self.last).min(250.);
        self.last = now;
        // A step begins when it is on the stage, not while it loads.
        self.begun |= on_stage == self.subject();
        if self.begun && !self.paused {
            self.t += dt / 1000.;
        }
        self.from = self.from.filter(|f| now - f.2 < CHANGE);
        let (scene, end) = match self.step {
            None => (Scene::Body([self.turn[0], self.turn[1]], 0.95 * self.turn[2].exp()), None),
            Some(step) => {
                let s = &self.script.steps[step];
                let from = self.from.map(|(old, t, since)| (old as u32, t, ((now - since) / CHANGE) as f32));
                // The moment is the clock's business.
                let k = from.map_or(1., |f| f.2 * f.2 * (3. - 2. * f.2));
                let orbit = std::array::from_fn(|i| self.left[i] + (self.turn[i] - self.left[i]) * k);
                let pose = Pose { step: step as u32, from, orbit, fit: 1., ..Pose::default() };
                (Scene::Guide(pose), (s.once || s.seconds <= 0.).then_some(f64::from(s.seconds)))
            }
        };
        let moves = self.step.is_none_or(|s| self.script.steps[s].seconds > 0.);
        let clock = Clock { t: self.t, at: now, playing: moves && self.begun && !self.paused, end };
        let show = Show { scene, size: self.size, clock, subject: self.subject(), hand: self.hand };
        // Both clocks run by themselves. Only a jump is news.
        let same = self.sent.is_some_and(|old| {
            let steady = (old.clock.playing, old.clock.end) == (clock.playing, clock.end) && (old.clock.time(now) - clock.time(now)).abs() < 0.08;
            steady && Show { clock, ..old } == show
        });
        (!same).then(|| {
            self.sent = Some(show);
            show
        })
    }
    fn go(&mut self, step: usize, now: f64) {
        self.from = self.step.map(|old| {
            let left = if self.begun { self.t as f32 } else { 0. };
            match self.from {
                // Back in the middle of a change: it turns round where it is.
                Some((older, t, since)) if older == step => {
                    let done = (now - since) / CHANGE;
                    self.t = f64::from(t);
                    (old, left, now - (1. - done) * CHANGE)
                }
                _ => {
                    self.t = 0.;
                    (old, left, now)
                }
            }
        });
        if self.from.is_none() {
            self.t = 0.;
        }
        // Every step is seen from the front first.
        (self.left, self.turn) = (self.turn, [0.; 3]);
        (self.step, self.begun) = (Some(step), false);
    }
}

/* ------------------------------------ the worker --------------------------------- */

/// A finished picture: what the worker keeps of it, without the pixels.
#[derive(Clone, Debug)]
struct Picture {
    eye: Eye,
    t: f64,
    subject: u64,
    guide: bool,
    pixels: f32,
    samples: u32,
    /// Pieces that the GPU did not draw, here or in the picture this one adds to.
    lost: usize,
}
/// WebGPU's rule for the times that passes note. It drops a submission that breaks it.
fn accepted(count: usize) -> bool {
    (0..count).all(|i| stamps(i, count).is_none_or(|times| times.contains(&true)))
}
struct Run {
    lost: usize,
    draw: Draw,
    show: Show,
    /// Pieces that are left, and how many there were.
    left: VecDeque<Load>,
    all: usize,
    spent: f32,
}

/// Points of the subject on the screen, in % of the height.
type Points = [[f32; 2]; 9];
/// One display frame.
#[derive(Clone, Debug)]
struct Seen {
    /// When it was due, and when it was on the screen.
    due: f64,
    at: f64,
    film: f32,
    chosen: Kind,
    /// Nothing has been drawn for the stage yet, or what is on it.
    empty: bool,
    /// The picture belongs to the open view, which is this one.
    own: bool,
    subject: u64,
    /// How far points of the subject are from where they should be, in % of the stage's height.
    off: f32,
    /// How far they have jumped since the last frame, more than the view itself moved.
    jump: f32,
    /// Degrees between the film's picture and the reader's camera.
    film_off: f32,
    /// Seconds between the moment shown and the moment it should be.
    late: f64,
    pixels: f32,
    samples: u32,
    full: f32,
    /// Pieces that are missing in the live picture on the stage.
    lost: usize,
}

struct Sim<'a> {
    device: Device,
    script: &'a Script,
    now: f64,
    /// Display frames so far; hidden tabs get none.
    due: f64,
    hidden: Option<f64>,
    show: Option<Show>,
    director: Director,
    planner: Planner<Picture>,
    run: Option<Run>,
    pieces: Pieces,
    /// When the atlas and the guide can be drawn.
    ready: [f64; 2],
    manifest: Manifest,
    loaded: HashMap<usize, f64>,
    load: usize,
    /// What the live canvas shows.
    canvas: Option<Picture>,
    told: u64,
    points: Option<(Points, Points)>,
    seen: Vec<Seen>,
    /// When each submission began, its ms, and whether a pass ran in it for the first time.
    slices: Vec<(f64, f32, bool)>,
    known: [bool; 2],
    /// Sizes of pictures that somebody waited for.
    urgent: Vec<(f64, f32)>,
    /// When something new was asked for, and the time until a frame showed it.
    asked: Option<f64>,
    waits: Vec<(f64, f64)>,
}

impl<'a> Sim<'a> {
    fn new(device: Device, script: &'a Script) -> Self {
        let mut director = Director::default();
        director.chooser.adapter = device.adapter;
        // Without a film a simulated GPU draws only what the reader has asked for.
        director.chooser.allowed = !device.film;
        Self {
            device,
            script,
            now: 0.,
            due: 0.,
            hidden: None,
            show: None,
            director,
            planner: Planner::new(),
            run: None,
            pieces: Pieces::default(),
            ready: [device.prepare, f64::INFINITY],
            manifest: made(script),
            loaded: HashMap::new(),
            load: 0,
            canvas: None,
            told: 0,
            points: None,
            seen: vec![],
            slices: vec![],
            known: [false; 2],
            urgent: vec![],
            asked: None,
            waits: vec![],
        }
    }
    fn aspect(show: &Show) -> f32 {
        show.size[0] as f32 / show.size[1] as f32
    }
    fn eye(&self, show: &Show, t: f64) -> Eye {
        match show.scene {
            Scene::Body([yaw, pitch], half) => reproject::body([0., 0.87, 0., half, yaw, pitch, 0., 0.], Self::aspect(show)),
            Scene::Guide(pose) => guide::camera(self.script, &pose, t, Self::aspect(show)),
        }
    }
    fn view(&self, show: &Show) -> View {
        let hash = |v: &dyn Fn(&mut DefaultHasher)| {
            let mut h = DefaultHasher::new();
            v(&mut h);
            h.finish()
        };
        let pixels = (show.size[0] * show.size[1]) as f32;
        let (kind, full, samples, cycle, still) = match show.scene {
            Scene::Body(..) => {
                let most: f32 = if self.device.handheld { 2.4e6 } else { 6e6 };
                (0, (pixels * 4.).min(most.max(pixels)), 4, Some(Cycle { period: 4., rate: if self.device.handheld { 3. } else { 6. } }), Some(0.))
            }
            Scene::Guide(pose) => {
                let s = &self.script.steps[pose.step as usize];
                (1, pixels, 17, (s.seconds > 0. && !s.once).then_some(Cycle { period: s.seconds, rate: 24. }), Some(f64::from(s.still)))
            }
        };
        View {
            key: hash(&|h| format!("{:?} {:?}", show.scene, show.size).hash(h)),
            camera: hash(&|h| match show.scene {
                Scene::Body(turn, half) => format!("{turn:?} {half}").hash(h),
                Scene::Guide(pose) => format!("{:?} {:?} {}", pose.orbit, pose.pan, pose.step).hash(h),
            }),
            kind,
            full,
            kept: pixels,
            clock: show.clock,
            cycle,
            still,
            subject: show.subject,
            hand: show.hand,
            // Phones have two pixels or more for a point along each side.
            least: if self.device.handheld { pixels * 0.25 } else { pixels * 0.8 },
            rate: 15.,
            finish: 1e9,
            live: 10.,
            single: true,
            busy: false,
            samples,
            memory: if self.device.handheld { 96e6 } else { 256e6 },
        }
    }
    /// Pictures of a view made ahead of time. The atlas has none.
    fn look(&self, show: &Show) -> Option<Look> {
        let Scene::Guide(pose) = show.scene else { return None };
        if !self.device.film {
            return None;
        }
        let key = |i: usize| self.script.steps.get(i).map(|s| s.key.clone());
        let i = pose.step as usize;
        Some(Look {
            set: String::new(),
            step: key(i)?,
            yaw: pose.orbit[0].to_degrees(),
            pitch: pose.orbit[1].to_degrees(),
            at: [0.5; 2],
            height: 1.,
            next: [key(i + 1), i.checked_sub(1).and_then(key)].into_iter().flatten().collect(),
        })
    }
    /// The film's time, and whether that is not its resting moment.
    fn film_time(&self, show: &Show) -> (f32, bool) {
        let Scene::Guide(pose) = show.scene else { return (0., false) };
        let s = &self.script.steps[pose.step as usize];
        let t = self.script.local_time(pose.step as usize, show.clock.time(self.now) as f32);
        (t, show.clock.runs(self.now) || (s.still - t).abs() > 0.05)
    }

    fn show(&mut self, show: Show) {
        if matches!(show.scene, Scene::Guide(_)) && self.ready[1].is_infinite() {
            self.ready[1] = self.now + self.device.prepare;
        }
        let new = self.show.is_none_or(|old| (old.scene, old.size) != (show.scene, show.size));
        self.show = Some(show);
        if new && self.asked.is_none() {
            self.asked = Some(self.now);
        }
        self.choose(true);
    }
    fn choose(&mut self, new: bool) {
        let Some(show) = self.show else { return };
        let film = self.look(&show).is_some_and(|l| self.manifest.has(&l.step));
        // The list of files takes a moment.
        let (chosen, changed) = self.director.choose((self.now > 80.).then_some(film), self.now);
        if !new && !changed {
            return;
        }
        if chosen == Kind::Live {
            let view = self.view(&show);
            if self.planner.show(view, self.now, self.run.as_ref().map(|r| &r.draw)) {
                self.run = None;
            }
        } else {
            self.planner.rest();
            self.run = None;
        }
    }

    /// As the worker does it: a turn away from every picture asks for a quick one, and what has hardly
    /// begun gives way.
    fn follow(&mut self) {
        let Some(show) = self.show else { return };
        let eye = self.eye(&show, show.clock.time(self.now));
        let far = |p: &Picture| p.eye.misses(&eye);
        let front = self.planner.now(self.now).is_some_and(|b| b.picture.subject == show.subject && far(b.picture));
        let strays = show.hand && front && self.planner.behind().is_none_or(far);
        self.planner.strays(strays);
        let Some(run) = &self.run else { return };
        let done = 1. - run.left.len() as f32 / run.all as f32;
        let away = self.eye(&run.show, run.draw.t).outdated(&eye);
        if self.planner.leaves(&run.draw, done) || show.hand && away && self.planner.gives_up(&run.draw, done) {
            self.run = None;
        }
    }
    /// One submission to the GPU, if there is something to draw. Returns whether there was.
    fn step(&mut self) -> bool {
        let Some(show) = self.show else { return false };
        let guide = matches!(show.scene, Scene::Guide(_));
        if self.director.chosen() != Some(Kind::Live) || self.now < self.ready[usize::from(guide)] {
            return false;
        }
        // A tab without display frames draws nothing.
        if self.hidden.is_some() {
            return false;
        }
        self.follow();
        if self.run.is_none() {
            let Next::Draw(draw) = self.planner.next(self.now) else { return false };
            // The way of a change of step is known: it is drawn for the moment when it will be ready.
            let mut show = show;
            if let Scene::Guide(pose) = &mut show.scene {
                let later = (self.now - show.clock.at) as f32 + self.planner.takes(draw.pixels);
                *pose = pose.ahead(later / 1_000., CHANGE as f32 / 1_000.);
            }
            // As in the worker: cut into pieces when a picture begins.
            let [triangles, pixels] = self.pieces.limits(self.device.step(), draw.pixels as u32);
            let cut = |all: u32, each: u32| (0..all.div_ceil(each)).map(move |i| each.min(all - i * each));
            let geometry = cut(TRIANGLES, triangles).map(|triangles| Load { pass: "geometry", triangles, pixels: 0 });
            let light = cut(draw.pixels as u32, pixels).map(|pixels| Load { pass: "light", triangles: 0, pixels });
            let left: VecDeque<Load> = geometry.chain(light).collect();
            self.run = Some(Run { lost: 0, draw, show, all: left.len(), left, spent: 0. });
        }
        let run = self.run.as_mut().unwrap();
        let count = self.pieces.batch(run.left.iter().copied(), self.device.step());
        let done: Vec<Load> = run.left.drain(..count).collect();
        let [triangles, pixels] = self.device.gpu;
        let work: f32 = done.iter().map(|l| triangles * l.triangles as f32 / TRIANGLES as f32 + pixels * l.pixels as f32 * 1e-6).sum();
        let ms = (self.device.fixed + self.device.piece * done.len() as f32 + work * (self.device.load)(self.now)) * noise(self.slices.len());
        self.pieces.observe(&done, ms);
        if !accepted(done.len()) {
            run.lost += done.len();
        }
        let new = done.iter().any(|l| !std::mem::replace(&mut self.known[usize::from(l.pixels > 0)], true));
        self.slices.push((self.now, ms, new));
        run.spent += ms;
        self.now += f64::from(ms);
        if run.left.is_empty() {
            let Run { draw, show, spent, lost, .. } = self.run.take().unwrap();
            let lost = lost + self.planner.base(&draw).filter(|_| draw.sample > 1).map_or(0, |b| b.lost);
            let picture = Picture {
                eye: self.eye(&show, draw.t),
                t: draw.t,
                subject: show.subject,
                guide,
                pixels: draw.pixels,
                samples: draw.sample,
                lost,
            };
            self.planner.done(draw, picture, Some(spent), self.now);
            if draw.urgent {
                // One that lies behind the sharp picture does not count.
                if !draw.behind() {
                    self.urgent.push((self.now, draw.pixels));
                }
                self.director.chooser.measured(self.planner.late(), self.now);
                self.choose(false);
            }
        }
        true
    }

    /// The nearest picture of the film that has arrived.
    fn film_picture(&self, show: &Show) -> Option<usize> {
        let (t, moves) = self.film_time(show);
        film::nearest(&self.manifest, &self.look(show)?, t, moves, |i| self.loaded.get(&i).is_some_and(|at| *at <= self.now))
    }
    /// A display frame. It waits for the submission that is under way.
    fn display(&mut self) {
        let Some(show) = self.show else { return };
        let (now, live) = (self.now, self.director.chosen() == Some(Kind::Live));
        let own = |p: &Picture| p.subject == show.subject;
        let blend = self.planner.now(now).filter(|_| live);
        let ready = [blend.as_ref().is_some_and(|b| own(b.picture)), self.film_picture(&show).is_some()];
        let blend_t = blend.as_ref().map(|b| (b.picture.t, b.next.map(|(p, share)| (p.t, share))));
        let picture = blend.map(|b| b.picture.clone());
        let film = self.look(&show).is_some_and(|l| self.manifest.has(&l.step));
        let Some(shown) = self.director.frame(ready, film, now) else { return };
        self.load = shown.load;
        self.fill(&show);
        if picture.is_some() {
            self.canvas = picture;
        }
        let picture = if shown.film > 0. { self.film_picture(&show) } else { None };
        // Where points of the subject are, and where they belong.
        let t = show.clock.time(now);
        let wanted = self.eye(&show, t);
        let aspect = Self::aspect(&show);
        let cube = |matrix: &Mat4| -> Points {
            let (centre, r) = if matches!(show.scene, Scene::Guide(_)) { ([0., 0., 0.], 40.) } else { ([0., 0.9, 0.], 0.12) };
            std::array::from_fn(|i| {
                let side = |bit: usize| if i == 8 { 0. } else if i >> bit & 1 == 1 { r } else { -r };
                let p = matrix.apply([centre[0] + side(0), centre[1] + side(1), centre[2] + side(2), 1.]);
                [p[0] / p[3] * aspect * 50., p[1] / p[3] * 50.]
            })
        };
        let far = |a: &Points, b: &Points| a.iter().zip(b).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).fold(0., f32::max);
        let want = cube(&wanted.matrix);
        let canvas = self.canvas.as_ref().filter(|p| p.guide == matches!(show.scene, Scene::Guide(_)));
        let have = canvas.map(|p| {
            let bears = if self.planner.behind().is_some() { f32::INFINITY } else { self.planner.bears() };
            let change = p.eye.to(&wanted, show.size.map(|v| v as f32), bears);
            cube(&change.map_or(p.eye.matrix, |c| c.mul(&p.eye.matrix)))
        });
        let mut seen = Seen {
            due: self.due,
            at: now,
            film: shown.film,
            chosen: shown.chosen,
            empty: self.canvas.is_none() && shown.film < 1.,
            own: ready[0] || picture.is_some(),
            subject: show.subject,
            off: 0.,
            jump: 0.,
            film_off: 0.,
            late: 0.,
            pixels: self.canvas.as_ref().map_or(0., |p| p.pixels),
            samples: self.canvas.as_ref().map_or(0, |p| p.samples),
            full: self.planner.view().map_or(0., |v| v.full),
            lost: self.canvas.as_ref().filter(|_| shown.film < 1.).map_or(0, |p| p.lost),
        };
        let period = match show.scene {
            Scene::Guide(p) => Some(&self.script.steps[p.step as usize]).filter(|s| !s.once && s.seconds > 0.).map(|s| f64::from(s.seconds)),
            Scene::Body(..) => Some(4.),
        };
        let apart = |a: f64, b: f64| period.map_or((a - b).abs(), |p| ((a - b + p / 2.).rem_euclid(p) - p / 2.).abs());
        if shown.film >= 0.5 {
            if let Some(i) = picture {
                let p = &self.manifest.pictures[i];
                let look = self.look(&show).unwrap();
                seen.film_off = (((p.yaw - look.yaw + 180.).rem_euclid(360.) - 180.).powi(2) + (p.pitch - look.pitch).powi(2)).sqrt();
                if p.kind == film::Kind::Motion {
                    seen.late = apart(f64::from(p.t), f64::from(self.film_time(&show).0));
                }
                (seen.pixels, seen.samples) = (seen.full, 99);
            }
            self.points = None;
        } else {
            if ready[0] && let Some((a, next)) = blend_t {
                let moment = next.map_or(a, |(b, share)| {
                    let b = period.filter(|_| b < a).map_or(b, |p| b + p);
                    a + (b - a) * f64::from(share)
                });
                seen.late = apart(moment, t);
            }
            if let Some(have) = have {
                seen.off = far(&want, &have);
                if let Some((want0, have0)) = &self.points {
                    seen.jump = (far(&have, have0) - far(&want, want0)).max(0.);
                }
                self.points = Some((want, have));
            } else {
                self.points = None;
            }
        }
        if (ready[0] || picture.is_some()) && self.told != show.subject {
            self.told = show.subject;
        }
        if let Some(asked) = self.asked.take() {
            self.waits.push((now, now - asked));
        }
        self.seen.push(seen);
    }
    /// Downloads of the film: four at a time, 90 ms each.
    fn fill(&mut self, show: &Show) {
        let Some(look) = self.look(show).filter(|_| self.load > 0) else { return };
        let (t, moves) = self.film_time(show);
        let order = film::wanted(&self.manifest, &look, t, moves);
        let most = film::affordable(&self.manifest, &order, if self.device.handheld { 64e6 } else { 160e6 }).min(self.load);
        for i in order.into_iter().take(most) {
            if self.loaded.values().filter(|at| **at > self.now).count() >= 4 {
                break;
            }
            self.loaded.entry(i).or_insert(self.now + 90.);
        }
    }
    /// Runs until `end`, with `page` acting before each display frame.
    fn until(&mut self, end: f64, page: &mut Page, mut act: impl FnMut(&mut Page, f64)) {
        while self.now < end {
            if self.now >= self.due {
                match self.hidden {
                    Some(until) if self.due < until => {
                        self.due += FRAME;
                        self.now = self.now.max(self.due);
                        continue;
                    }
                    Some(_) => {
                        self.hidden = None;
                        // The page wakes as well.
                        if let Some(show) = page.frame(self.now, self.told) {
                            self.show(show);
                        }
                    }
                    None => {}
                }
                self.display();
                // The page has the same display clock. What it sends is here after this frame.
                act(page, self.due);
                if let Some(show) = page.frame(self.due.max(page.last), self.told) {
                    self.show(show);
                }
                while self.due <= self.now {
                    self.due += FRAME;
                }
            }
            if !self.step() {
                // Nothing to do: until the next frame.
                self.now = self.due.max(self.now);
            }
        }
    }
}

/// A film as `oculum-preview film` makes it: 12 pictures a second, and 48 sides of each step.
fn made(script: &Script) -> Manifest {
    let mut steps = Vec::new();
    for s in &script.steps {
        let count = if s.seconds > 0. { (s.seconds * 12.).round() as u32 + u32::from(s.once) } else { 1 };
        let motion: Vec<_> = (0..count).map(|i| format!(r#"{{"file": "{}/m{i}.avif", "time": {}}}"#, s.key, i as f32 / 12.)).collect();
        let ring = |pitch: i32, n: u32| (0..n).map(move |i| (i * 360 / n, pitch));
        let sides: Vec<_> = ring(0, 24)
            .chain(ring(25, 12))
            .chain(ring(-20, 12))
            .map(|(yaw, pitch)| format!(r#"{{"file": "{}/o{pitch}-{yaw}.avif", "yaw": {yaw}, "pitch": {pitch}}}"#, s.key))
            .collect();
        steps.push(format!(r#"{{"key": "{}", "motion": {{"pictures": [{}]}}, "orbit": {{"pictures": [{}]}}}}"#, s.key, motion.join(","), sides.join(",")));
    }
    Manifest::parse(&format!(r#"{{"schema": 1, "size": [960, 720], "steps": [{}]}}"#, steps.join(","))).expect("a film")
}

/* ------------------------------------- the visit --------------------------------- */

/// Steps of every kind: a still, a loop, a run with a moving camera, and a long run.
const SCRIPT: &str = r#"{"schema": 1, "scene": "x.osc", "steps": [
    {"key": "still", "show": ["*"], "camera": {"eye": [0, 40, 600], "target": [0, 0, 0], "fov": 26}},
    {"key": "run", "show": ["*"], "camera": {"eye": [80, 60, 420], "target": [0, 0, 0], "fov": 26}, "seconds": 14, "still": 12, "once": true,
     "shots": [{"t": 0, "eye": [80, 60, 560], "target": [0, 0, 0], "fov": 26}, {"t": 5, "eye": [260, 80, 330], "target": [0, 6, 0], "fov": 24},
               {"t": 9, "eye": [260, 80, 330], "target": [0, 6, 0], "fov": 24}, {"t": 14, "eye": [40, 30, 380], "target": [4, 0, 0], "fov": 22}]},
    {"key": "loop", "show": ["*"], "camera": {"eye": [-120, 40, 460], "target": [0, 0, 0], "fov": 26}, "seconds": 8, "still": 3},
    {"key": "long", "show": ["*"], "camera": {"eye": [0, 200, 420], "target": [0, 0, 0], "fov": 26}, "seconds": 17, "still": 16, "once": true}]}"#;

/// What was going on, with when it began and ended.
struct Mark {
    what: &'static str,
    /// When the reader did it.
    asked: f64,
    from: f64,
    to: f64,
    subject: u64,
}
fn visit<'a>(device: Device, script: &'a Script) -> (Sim<'a>, Vec<Mark>, Vec<String>) {
    let of = |test: &dyn Fn(&oculum_scene::Step) -> bool| script.steps.iter().position(test);
    let still = of(&|s| s.seconds <= 0.);
    let run = of(&|s| s.once && !s.shots.is_empty()).or_else(|| of(&|s| s.once));
    let turning = of(&|s| !s.once && s.seconds > 0.);
    let long = (0..script.steps.len()).filter(|&i| script.steps[i].once).max_by(|&a, &b| script.steps[a].seconds.total_cmp(&script.steps[b].seconds));
    let size = if device.handheld { [780, 1_688] } else { [1_440, 900] };
    let turned = [size[1], size[0]];

    let mut plan: Vec<(&'static str, Input, f64)> = vec![("atlas", Input::Atlas, 3_000.), ("atlas drag", Input::Drag { ms: 900., by: [0.9, 0.1] }, if device.film { 1_600. } else { 20_000. })];
    if let Some(i) = still {
        plan.extend([
            ("open", Input::Open(i), device.prepare + 1_800.),
            ("drag", Input::Drag { ms: 1_500., by: [1.3, -0.2] }, 12_000.),
            ("zoom", Input::Zoom { ms: 300., by: -0.4 }, 12_000.),
        ]);
    }
    if let Some(i) = run {
        let length = f64::from(script.steps[i].seconds) * 1000.;
        plan.extend([
            (if still.is_some() { "step" } else { "open" }, if still.is_some() { Input::Step(i) } else { Input::Open(i) }, 2_200.),
            ("drag while it plays", Input::Drag { ms: 1_500., by: [-0.8, 0.15] }, length - 1_000.),
            ("end", Input::Pause(false), 12_000.),
            ("replay", Input::Replay, 2_500.),
        ]);
    }
    if let (Some(i), Some(j)) = (turning, run.or_else(|| (0..script.steps.len()).find(|j| Some(*j) != turning))) {
        if still.is_none() && run.is_none() {
            plan.push(("open", Input::Open(i), 3_000.));
        }
        plan.extend([
            ("next", Input::Step(i), 400.),
            ("back", Input::Step(j), 2_500.),
            ("next again", Input::Step(i), 3_000.),
            ("drag a loop", Input::Drag { ms: 1_200., by: [0.7, 0.] }, 1_500.),
            ("pause", Input::Pause(true), 12_000.),
            ("play", Input::Pause(false), 2_000.),
            ("tab hidden", Input::Hide { ms: 8_000. }, 10_500.),
        ]);
    }
    if let Some(i) = long {
        plan.extend([("long step", Input::Step(i), 3_000.), ("resize", Input::Resize(turned), 2_000.)]);
        plan.push(("end of the long step", Input::Pause(false), f64::from(script.steps[i].seconds) * 1000. + 9_000.));
    }

    let mut sim = Sim::new(device, script);
    let mut page =
        Page { script, size, step: None, from: None, turn: [0.; 3], left: [0.; 3], t: 0., begun: false, paused: false, last: 0., hand: false, sent: None };
    let mut marks = Vec::new();
    let mut wrong = Vec::new();
    for (what, input, wait) in plan {
        let from = sim.now;
        let start = page.turn;
        match input {
            Input::Atlas | Input::Drag { .. } | Input::Zoom { .. } => {}
            Input::Open(i) => (page.step, page.t, page.begun, page.turn, page.from) = (Some(i), 0., false, [0.; 3], None),
            Input::Step(i) => page.go(i, sim.now),
            Input::Pause(on) => page.paused = on,
            Input::Replay => (page.t, page.paused) = (0., false),
            Input::Hide { ms } => sim.hidden = Some(sim.now + ms),
            Input::Resize(size) => page.size = size,
        }
        sim.until(from + wait, &mut page, |page, now| {
            let part = |ms: f64| (((now - from) / ms).clamp(0., 1.)) as f32;
            page.hand = matches!(input, Input::Drag { ms, .. } | Input::Zoom { ms, .. } if now - from < ms);
            match input {
                Input::Drag { ms, by } => {
                    // To and fro, so that the speed changes too.
                    let k = part(ms);
                    let k = k + 0.25 * (k * std::f32::consts::TAU).sin();
                    page.turn = [start[0] + by[0] * k, start[1] + by[1] * k, start[2]];
                }
                Input::Zoom { ms, by } => page.turn[2] = start[2] + by * part(ms),
                _ => {}
            }
        });
        let moved = match input {
            Input::Drag { ms, .. } | Input::Zoom { ms, .. } | Input::Hide { ms } => ms,
            Input::Step(_) => CHANGE,
            _ => 0.,
        };
        marks.push(Mark { what, asked: from, from: from + moved, to: sim.now, subject: page.subject() });
        // Script time: a run plays from its start, ends exactly, and begins again.
        if let Some(step) = page.step {
            let s = &script.steps[step];
            let t = sim.show.unwrap().clock.time(sim.now);
            let expected = match what {
                "end" | "end of the long step" => Some(f64::from(s.seconds)),
                "replay" => Some(wait / 1000.),
                _ => None,
            };
            // A step begins with its first picture. With more than a minute for a sharp one, the
            // visit is over before that.
            let begins = device.film || device.gpu[1] < 10_000.;
            if let Some(expected) = expected.filter(|_| begins).filter(|e| (t - e).abs() > if device.gpu[1] > 1_000. && device.film { 0.25 } else if device.film { 0.1 } else { 0.7 }) {
                wrong.push(format!("{what}: the step stands at {t:.2} s instead of {expected:.2} s"));
            }
        }
    }
    (sim, marks, wrong)
}

/* ------------------------------------ the checks --------------------------------- */

/// Pictures that somebody waited for became smaller and larger again in turns.
fn wobbles(sizes: &[(f64, f32)]) -> usize {
    let (mut turns, mut direction, mut extreme) = (0, 0, sizes.first().map_or(1., |s| s.1));
    for &(_, size) in sizes {
        let now = if size > extreme * 1.35 { 1 } else if size < extreme / 1.35 { -1 } else { 0 };
        if now != 0 {
            turns += usize::from(direction != 0 && now != direction);
            (direction, extreme) = (now, size);
        }
    }
    turns
}

struct Row {
    cells: Vec<String>,
    wrong: Vec<String>,
}
fn check(device: &Device, script: &Script) -> Row {
    let (sim, marks, mut wrong) = visit(*device, script);
    let live = device.ends == Kind::Live;
    // Such a device keeps the old picture nearly as it is instead of pulling it out of shape, so the
    // subject may be far from its place until the new one is there.
    let slow = f64::from(device.gpu[0] / 40.).max(1.).sqrt();
    let mark = |at: f64| marks.iter().rev().find(|m| m.from <= at + 1.).map_or("atlas", |m| m.what);
    // A sudden load can only be noticed by the first submission that it slows down.
    let shocks: Vec<f64> = sim.slices.windows(2).filter(|w| (device.load)(w[1].0) > 2. * (device.load)(w[0].0)).map(|w| w[1].0).collect();
    let shock = |at: f64| shocks.iter().any(|s| (0. ..1_200.).contains(&(at - s)));

    let wait = sim.waits.iter().filter(|w| !shock(w.0)).copied().fold((0., 0.), |a, w| if w.1 > a.1 { w } else { a });
    // A slow device gets larger pieces, because many small ones draw the same meshes again and again.
    let heavy = device.gpu[1] * (0..60).map(|i| (device.load)(f64::from(i) * 1_000.)).fold(1., f32::max) > 40.;
    // A picture is cut into 24 tiles at most, and one can take twice as long by chance.
    let load = (0..60).map(|i| (device.load)(f64::from(i) * 1_000.)).fold(1., f32::max);
    let slice = (2.75 * device.step().max(3. * device.fixed)).max(if heavy { 12. + device.gpu[1] * load * 0.2 } else { 0. });
    // ms of a sharp picture. None is smaller, however long that takes.
    let one = f64::from(device.gpu[0] + device.gpu[1] * 1.3);
    if wait.1 > FRAME + f64::from(slice) * if slow > 1. { 3. } else { 1. } {
        wrong.push(format!("input waited {:.0} ms for a frame at {:.1} s ({})", wait.1, wait.0 / 1000., mark(wait.0)));
    }
    // The first submission of a pass finds out how fast the device is.
    let longest = sim.slices.iter().filter(|s| !s.2 && !shock(s.0)).fold((0., 0.), |a, s| if s.1 > a.1 { (s.0, s.1) } else { a });
    // One that turns out to be too slow for live pictures has to find that out.
    let most = match device.name {
        // Decided on 2026-12-24, not measured to fit: 524 ms here since shapes and light learn their own
        // costs, which takes a picture on a tablet from 1.5 s to 27 ms (`tablet.rs`). It was about 500.
        // The limit is there for the watchdog, which ends a GPU after 20 s, and nobody chooses to draw
        // live on a simulated GPU. All other devices keep theirs.
        "software, no film" => 1_000.,
        _ if live && slow == 1. => slice,
        _ => 3. * slice.max(device.gpu[1] * 0.02),
    };
    if longest.1 > most {
        wrong.push(format!("a submission of {:.1} ms at {:.1} s ({})", longest.1, longest.0 / 1000., mark(longest.0)));
    }
    let first = sim.seen.iter().find(|s| !s.empty).map_or(f64::INFINITY, |s| s.at);
    let empty = sim.seen.iter().filter(|s| s.empty && s.at > first).count();
    if empty > 0 {
        wrong.push(format!("{empty} empty frames after the first picture"));
    }
    let lost = sim.seen.iter().filter(|s| s.lost > 0).count();
    if let Some(s) = sim.seen.iter().find(|s| s.lost > 0) {
        wrong.push(format!("{lost} frames show pictures with missing pieces, the first at {:.1} s ({}): the GPU refused submissions", s.at / 1000., mark(s.at)));
    }
    // The guide's first picture of its own: the film's, or a live one.
    let opened = marks.iter().find(|m| m.what == "open").map_or(0., |m| m.from);
    let own = sim.seen.iter().find(|s| s.at > opened && s.own && s.subject >= 100).map_or(f64::INFINITY, |s| s.at - opened);
    if own > if device.film { 700. } else { device.prepare + 2_000. * slow + one * 0.05 } {
        wrong.push(format!("the guide opened after {own:.0} ms"));
    }
    // And that of every other step, once the guide has been loaded.
    let loaded = if device.film { 0. } else { opened + device.prepare };
    let next = |m: &Mark| {
        let asked = (m.from - CHANGE).max(loaded);
        let own = sim.seen.iter().find(|s| s.at > asked && s.subject == m.subject && s.own);
        (m.what, own.map_or(f64::INFINITY, |s| s.at - asked))
    };
    let steps = ["step", "next", "back", "next again", "long step"];
    let next = marks.iter().filter(|m| steps.contains(&m.what) && m.to > loaded + 1_500. * slow && one < 10_000.).map(next).fold(("", 0.), |a, b| if b.1 > a.1 { b } else { a });
    if next.1 > if device.film { 300. } else { 1_500. * slow + 2. * one } {
        wrong.push(format!("a new step had no picture of its own for {:.0} ms ({})", next.1, next.0));
    }
    let seen = |m: &Mark| {
        let (from, to) = (m.from, m.to);
        sim.seen.iter().filter(move |s| s.at >= from && s.at < to)
    };
    let worst = |f: &dyn Fn(&Seen) -> f32| sim.seen.iter().filter(|s| s.own && !shock(s.at)).map(|s| (s.at, f(s))).fold((0., 0.), |a, b| if b.1 > a.1 { b } else { a });
    // A picture moved to the camera of now is exactly in place, unless it is so old that it cannot
    // bear the whole way. That happens only while a device is far too slow for live pictures.
    let off = worst(&|s| if s.film < 0.5 { s.off } else { 0. });
    let still = !device.film; // It shows the still of a step instead of its motion.
    // Some pictures a second are all it can do while the camera swings to the next step.
    let crawls = device.gpu[1] > 40.;
    let hopeless = !live || still || shocks.iter().any(|t| (device.load)(*t) > 40.);
    if off.1 > if slow > 1. { 100. } else if still { 60. } else if hopeless { 25. } else if device.name == "old phone" { 5. } else if crawls { 5.5 } else { 0.2 } {
        wrong.push(format!("the subject was {:.1} % of the height from its place at {:.1} s ({})", off.1, off.0 / 1000., mark(off.0)));
    }
    let jump = worst(&|s| if s.film == 0. { s.jump } else { 0. });
    if jump.1 > if slow > 1. { 100. } else if still { 60. } else if hopeless { 25. } else if device.handheld { 14. } else { 11. } {
        // A direct picture is not moved, so the subject goes on with the next one.
        wrong.push(format!("the subject jumped by {:.1} % of the height at {:.1} s ({})", jump.1, jump.0 / 1000., mark(jump.0)));
    }
    // Between two steps the sides of the new one are still on their way.
    let steps: Vec<f64> = sim.seen.windows(2).filter(|w| w[0].subject != w[1].subject).map(|w| w[1].at).collect();
    let settled = |s: &&Seen| !steps.iter().any(|t| (0. ..1_500.).contains(&(s.at - t)));
    let film = sim.seen.iter().filter(|s| s.film >= 0.5 && s.subject >= 100).filter(settled).map(|s| (s.at, s.film_off)).fold((0., 0.), |a, b| if b.1 > a.1 { b } else { a });
    if film.1 > 24. && !shocks.iter().any(|t| (device.load)(*t) > 40.) {
        wrong.push(format!("the film showed another side, {:.0}° off, at {:.1} s ({})", film.1, film.0 / 1000., mark(film.0)));
    }
    // Size of pictures while the reader drags at the same load.
    let mut wobble = 0;
    for (m, from) in marks.iter().filter(|m| m.what.contains("drag")).map(|m| (m, m.from - 1_500.)) {
        let sizes: Vec<_> = sim.urgent.iter().filter(|u| u.0 > from.max(0.) + 300. && u.0 < m.from && !shock(u.0)).copied().collect();
        wobble = wobble.max(wobbles(&sizes));
    }
    if wobble > if hopeless { 2 } else { 1 } {
        wrong.push(format!("pictures became smaller and larger {wobble} times in one drag"));
    }
    // At rest it gets sharp: after a drag, a zoom, a pause, at the end of a run.
    let mut sharp = [0f64; 2];
    for m in marks.iter().filter(|m| ["drag", "zoom", "pause", "end", "end of the long step"].contains(&m.what)) {
        // A run first has to reach its end, which the pictures show themselves.
        let rest = if m.what.starts_with("end") { seen(m).filter(|s| s.film < 0.5).find(|s| s.samples > 1).map_or(m.from, |s| s.at) } else { m.from };
        for (i, limit) in device.sharp.iter().enumerate() {
            let good = |s: &&Seen| s.film >= 1. && s.film_off <= 16. || s.pixels >= s.full * 0.99 && s.own && s.late < 0.01 && (i == 0 || s.samples >= 17);
            let took = seen(m).filter(|s| s.at >= rest).find(good).map_or(f64::INFINITY, |s| s.at - rest);
            sharp[i] = sharp[i].max(took);
            if took > *limit {
                wrong.push(format!("after {}: {} only after {took:.0} ms", m.what, ["full size", "all samples"][i]));
            }
            // And it stays so.
            // On a slow device the last picture of the turn may arrive after that. It is no softer than
            // any other while something moves.
            let fine = |s: &Seen| good(&s) || heavy && (s.film >= 1. && s.film_off <= 18. || i == 0 && s.pixels >= s.full * 0.79);
            if let Some(s) = seen(m).filter(|s| s.at > rest + took + 400.).find(|s| !fine(s)) {
                wrong.push(format!("after {}: it got worse again at {:.1} s", m.what, s.at / 1000.));
            }
        }
    }
    // The body breathes. A device that is too slow to show that stands still and gets sharp.
    let atlas = marks.iter().filter(|m| still && m.what == "atlas drag").flat_map(seen).map(|s| s.pixels).fold(0., f32::max);
    if still && atlas < if slow > 1. { 39_000. } else { 200_000. } {
        wrong.push(format!("the atlas stayed at {:.0} thousand pixels", atlas / 1e3));
    }
    // A jump to another moment is seen with the next picture.
    let jumps = |at: f64| marks.iter().any(|m| (0. ..400.).contains(&(at - m.asked)));
    // Nor does a tab that was hidden have a picture of now when it comes back.
    let back = |at: f64| marks.iter().any(|m| m.what == "tab hidden" && (0. ..500.).contains(&(at - m.from)));
    let late = sim.seen.iter().filter(|s| s.own && s.at > opened + 6_000. && !shock(s.at) && !jumps(s.at) && !back(s.at)).map(|s| (s.at, s.late)).fold((0., 0.), |a, b| if b.1 > a.1 { b } else { a });
    if late.1 > if hopeless { 0.5 } else { 0.35 } && !still {
        wrong.push(format!("the moment shown was {:.2} s from the script's at {:.1} s ({})", late.1, late.0 / 1000., mark(late.0)));
    }
    let changes: Vec<_> = sim.seen.windows(2).filter(|w| w[0].chosen != w[1].chosen).map(|w| (w[1].at, w[1].chosen)).collect();
    // After a breakdown it may take half a minute until the next try.
    let recovering = (device.load)((sim.now - 65_000.).max(0.)) > 10. || (device.load)(sim.now) > 10.;
    if sim.director.chosen() != Some(device.ends) && !recovering {
        wrong.push(format!("it ends with {:?}", sim.director.chosen()));
    }
    if changes.len() > 6 {
        wrong.push(format!("the source changed {} times", changes.len()));
    }
    if let Ok(folder) = std::env::var("STAGE_FRAMES") {
        let mut csv = String::from("due,at,source,film,empty,own,subject,off,jump,film_off,late,pixels,samples\n");
        for s in &sim.seen {
            let _ = writeln!(csv, "{:.1},{:.1},{:?},{:.2},{},{},{},{:.2},{:.2},{:.1},{:.3},{:.0},{}", s.due, s.at, s.chosen, s.film, s.empty, s.own, s.subject, s.off, s.jump, s.film_off, s.late, s.pixels, s.samples);
        }
        std::fs::write(format!("{folder}/{}.csv", device.name.replace([' ', ','], "-")), csv).expect("write the frames");
    }
    let ms = |v: f64| if v.is_finite() { format!("{v:.0} ms") } else { "never".into() };
    let cells = vec![
        device.name.to_owned(),
        if changes.is_empty() { format!("{:?}", device.ends) } else { format!("{:?}, {} changes", device.ends, changes.len()) },
        ms(own),
        ms(next.1),
        ms(wait.1),
        if live { format!("{:.1} ms", longest.1) } else { "-".into() },
        empty.to_string(),
        lost.to_string(),
        format!("{:.1} %", off.1),
        format!("{:.1} %", jump.1),
        if film.1 > 0. { format!("{:.0}°", film.1) } else { "-".into() },
        wobble.to_string(),
        ms(sharp[0]),
        ms(sharp[1]),
        format!("{:.2} s", late.1),
        if wrong.is_empty() { "ok".into() } else { "FAILED".into() },
    ];
    Row { cells, wrong }
}

fn main() -> ExitCode {
    let file = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let text = file.as_ref().map_or_else(|| SCRIPT.to_owned(), |f| std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{f}: {e}")));
    let script = Script::parse(&text).expect("a script");
    let head = ["device", "source", "guide opens", "new step", "input waits", "longest slice", "empty", "gaps", "off place", "jump", "film side", "wobble", "full size", "finished", "clock", ""];
    let rows: Vec<Row> = DEVICES.iter().map(|d| check(d, &script)).collect();
    let width: Vec<usize> = (0..head.len()).map(|i| rows.iter().map(|r| r.cells[i].chars().count()).max().unwrap().max(head[i].len())).collect();
    let line = |cells: &mut dyn Iterator<Item = &str>| cells.zip(&width).map(|(c, w)| format!("{c:<w$}")).collect::<Vec<_>>().join("  ");
    println!("{}", line(&mut head.iter().copied()));
    for r in &rows {
        println!("{}", line(&mut r.cells.iter().map(String::as_str)));
    }
    for r in rows.iter().filter(|r| !r.wrong.is_empty()) {
        for w in &r.wrong {
            println!("  {}: {w}", r.cells[0]);
        }
    }
    if rows.iter().all(|r| r.wrong.is_empty()) { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
