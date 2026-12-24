//! The live pictures of the stage: what is drawn is decided by `plan`, how by one of the three
//! renderers, and `screen` shows the result, moved to the camera of now with every display frame.
use super::{
    gpu, guides,
    jobs::Id,
    march::{self, March},
    phases::Blend,
    plan::{Draw, Models, Next, Planner, View},
    reproject::{self, Eye},
    screen::{Layer, Picture, Screen},
    source::PictureSource,
    stage,
    wire::*,
    worker::{Did, Fault, Slice, tell, wall},
};
use js_sys::Uint16Array;
use oculum_stage::detail::{Auto, Level};
use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};
use wasm_bindgen::JsValue;
use web_sys::OffscreenCanvas;
use wgpu::*;

/// Time a new subject takes to fade in, in ms.
const FADE: f64 = 240.;
/// The same for the first picture after a pause in a motion: the one before it has more samples.
const RESUME: f64 = 140.;
/// A slow device replaces a picture that has been moved for a while. This hides the small jump.
const REPLACE: f64 = 70.;
/// The last picture darkens after this long without one of the new subject.
const DIM_AFTER: f64 = 250.;
const DIM: f64 = 0.35;
/// Labels of a playing view are looked up this often.
const LOOK: f64 = 250.;
/// Bytes for the pictures of one period.
const MEMORY: f32 = 256e6;
const MEMORY_HANDHELD: f32 = 96e6;

/// A picture that is being drawn, by its renderer.
pub(super) enum Painting {
    Body(Box<gpu::Painting>),
    March(March),
    Guide(Box<guides::Drawing>),
}

impl Painting {
    /// Its time says something about the device: no pipeline is used for the first time.
    fn timed(&self) -> bool {
        match self {
            Painting::Body(p) => p.timed(),
            Painting::March(p) => p.timed(),
            Painting::Guide(p) => p.timed(),
        }
    }
}

struct Running {
    draw: Draw,
    show: Rc<Show>,
    painting: Painting,
    ms: f32,
    begun: f64,
    /// The share of it that is there.
    share: f32,
}

pub(super) struct Live {
    canvas: Option<OffscreenCanvas>,
    screen: Option<Screen>,
    planner: Planner<Rc<Picture>>,
    show: Option<Rc<Show>>,
    /// The picture that is being drawn, and what has been done of it between two slices.
    draw: Option<Draw>,
    running: Option<Running>,
    /// The picture on the stage, and one that is fading out below it.
    shown: Option<Rc<Picture>>,
    /// Since when, and for how long.
    /// The picture before, what lay behind it, since when, and for how long.
    fading: Option<(Rc<Picture>, Option<Rc<Picture>>, f64, f64)>,
    /// What lies behind the picture on the stage.
    under: Option<Rc<Picture>>,
    /// Since when the stage waits for a picture of the open subject.
    waiting: f64,
    /// When the page last said something.
    heard: f64,
    /// Mesh packs that the last picture could use.
    meshes: u64,
    /// Labels were last looked up for this view, at this time.
    looked: (u64, f64),
    /// The last view whose picture the page knows of, and whether that was a sharp one.
    told: (Id, bool),
    /// This view failed. It waits for another one, or for Retry.
    blocked: Option<Id>,
    /// The detail that suits the device, and one whose shaders are still being compiled.
    auto: Option<Auto>,
    next: Option<oculum_stage::detail::Detail>,
    /// The last pictures of something that moves: when, and pixels.
    moving: std::collections::VecDeque<(f64, f32)>,
    played: Option<[f32; 3]>,
    last: [f32; 2],
    /// The last pictures that came on the stage, and since when the one there is.
    history: std::collections::VecDeque<Past>,
    since: f64,
    /// The moment of each picture that is kept, and whether it belongs to a loop.
    moments: Vec<(std::rc::Weak<Picture>, f64, bool)>,
    /// What the page was last told about the stage.
    announced: Stage,
    /// Display frames lately: all, with a moved picture, with more than one picture.
    frames: [u32; 3],
    /// New pictures of a motion lately, and those that were not in step with the time. The last one:
    /// its moment, and when it was shown.
    steps: [u32; 2],
    moment: (f64, f64),
    /// Under the hand lately: display frames, those with a new picture, and ms from the page's message to it.
    hand: [u32; 2],
    lag: std::collections::VecDeque<f32>,
}

thread_local! {
    static LIVE: RefCell<Live> = RefCell::new(Live {
        canvas: None,
        screen: None,
        planner: Planner::new(),
        show: None,
        draw: None,
        running: None,
        shown: None,
        fading: None,
        waiting: 0.,
        heard: 0.,
        meshes: 0,
        looked: (0, 0.),
        told: (0, false),
        blocked: None,
        auto: None,
        next: None,
        moving: Default::default(),
        played: None,
        last: [0.; 2],
        history: Default::default(),
        under: None,
        frames: [0; 3],
        steps: [0; 2],
        moment: (0., 0.),
        hand: [0; 2],
        lag: Default::default(),
        since: 0.,
        moments: Vec::new(),
        announced: Stage::default(),
    });
}
pub(super) fn with<T>(f: impl FnOnce(&mut Live) -> T) -> T {
    LIVE.with_borrow_mut(f)
}

pub(super) fn canvas(canvas: OffscreenCanvas) {
    LIVE.with_borrow_mut(|l| {
        l.canvas = Some(canvas);
        l.screen = None;
    });
}
pub(super) fn hide() {
    // The pictures are kept for the way back.
    LIVE.with_borrow_mut(|l| (l.show, l.draw, l.running, l.fading, l.under) = (None, None, None, None, None));
}
pub(super) fn retry() {
    LIVE.with_borrow_mut(|l| l.blocked = None);
}
/// Everything on the lost device goes; what the stage should show stays.
pub(super) fn forget_device() {
    LIVE.with_borrow_mut(|l| {
        l.planner.forget_pictures();
        (l.screen, l.draw, l.running, l.shown, l.fading) = (None, None, None, None, None);
        l.under = None;
    });
    super::screen::forget_spares();
}

impl Live {
    /// Tells the planner how far the view has turned away from the pictures there are of it, and gives
    /// up a picture that is hardly begun and already shows another side.
    fn follow(&mut self) {
        let now = wall();
        let Some(show) = self.show.clone() else { return };
        if self.running.as_ref().is_some_and(|run| self.planner.leaves(&run.draw, run.share)) {
            (self.draw, self.running) = (None, None);
        }
        let Some(eye) = camera(&show, now) else { return self.planner.strays(false) };
        let far = |p: &Rc<Picture>| p.camera.misses(&eye);
        let ours = |p: &Rc<Picture>| p.space.is_some() && p.space == show.space && p.subject == show.subject;
        let front = self.planner.now(now).map(|b| b.picture.clone()).filter(ours);
        let strays = !self.planner.direct() && show.hand && front.is_some_and(|p| far(&p)) && self.planner.behind().is_none_or(far);
        self.planner.strays(strays);
        if let Some(run) = &self.running
            && show.hand
            && !self.planner.direct()
            && run.show.subject == show.subject
            && camera(&run.show, run.begun).is_some_and(|from| from.outdated(&eye))
            && self.planner.gives_up(&run.draw, run.share)
        {
            (self.draw, self.running) = (None, None);
        }
    }
    fn arrived(&mut self, show: &Show) {
        let meshes = gpu::resident();
        if std::mem::replace(&mut self.meshes, meshes) != meshes
            && self.planner.show(view(show), wall(), self.draw.as_ref())
        {
            (self.draw, self.running) = (None, None);
        }
    }
}

impl PictureSource<Show> for Live {
    fn show(&mut self, show: &Rc<Show>, active: bool, now: f64) {
        self.heard = now;
        if !active {
            (self.show, self.draw, self.running) = (None, None, None);
            self.planner.rest();
            return;
        }
        if self.planner.show(view(show), now, self.draw.as_ref()) {
            (self.draw, self.running) = (None, None);
        }
        if self.show.as_ref().is_none_or(|old| old.subject != show.subject) {
            self.waiting = now;
        }
        self.show = Some(show.clone());
        self.announce(now);
    }
    fn ready(&self, now: f64) -> bool {
        let subject = self.show.as_ref().map(|s| s.subject);
        self.planner.now(now).is_some_and(|b| Some(b.picture.subject) == subject)
    }
    fn paint(&mut self, _opacity: f32, now: f64) -> bool {
        let Ok(Some((dev, queue))) = gpu::device() else { return false };
        let more = self.draw_stage(&dev, &queue, now);
        // The next display frame, so that names can be there together with it.
        self.announce(now + 1000. / 60.);
        more.unwrap_or_else(|_| {
            // Not from here: this runs inside a borrow.
            wasm_bindgen_futures::spawn_local(async { super::worker::device_lost() });
            false
        })
    }
}

fn view(show: &Show) -> View {
    let mut hash = DefaultHasher::new();
    serde_json::to_string(&show.scene).unwrap_or_default().hash(&mut hash);
    (show.size, show.handheld, show.labels, show.detail.0.to_bits()).hash(&mut hash);
    let kept = (show.size[0] * show.size[1]) as f32;
    let mut place = DefaultHasher::new();
    match &show.scene {
        // The script moves the camera as well. This is about the reader's part.
        Scene::Guide { pose, .. } => {
            let own = pose.orbit.iter().chain(&pose.pan).chain([&pose.fit]);
            own.for_each(|v| v.to_bits().hash(&mut place));
            pose.step.hash(&mut place);
        }
        _ => {
            if let Some(eye) = camera(show, show.clock.at) {
                eye.matrix.0.iter().flatten().for_each(|v| v.to_bits().hash(&mut place));
            }
        }
    }
    show.space.hash(&mut place);
    let mut kind = DefaultHasher::new();
    let (full, single, live, samples) = match &show.scene {
        Scene::Body(job) => {
            (job.choice.version, gpu::resident()).hash(&mut hash);
            0u8.hash(&mut kind);
            // Four shaded points per pixel, as far as the detail and the device class allow.
            let most = 1e6 * super::quality::budget_ceiling(show.handheld) * (show.detail.0 * 2.).min(1.);
            // Four samples at every edge do what four points for each pixel did, without the memory.
            let points = if gpu::edges() { 1. } else { 4. };
            ((kept * points).min(most.max(kept)), true, 10., 4)
        }
        Scene::March { shader, params } => {
            (1u8, shader, params[0][2].to_bits()).hash(&mut kind);
            (kept, false, 60., show.detail.samples(8))
        }
        Scene::Guide { guide, .. } => {
            // Another level of detail is not another kind: its times are close enough to begin with.
            (2u8, guide).hash(&mut kind);
            // The quick picture, then the samples of its canvas.
            (kept, true, 10., show.detail.samples(1 + oculum_scene::gpu::Canvas::SAMPLES))
        }
    };
    View {
        key: hash.finish(),
        camera: place.finish(),
        kind: kind.finish() as u32,
        full,
        kept,
        clock: show.clock,
        // The body breathes slowly: 15 pictures a second show it, and half of them on a battery.
        cycle: show.cycle.map(|c| super::phases::Cycle { rate: if show.thrift && matches!(show.scene, Scene::Body(_)) { c.rate * 0.5 } else { c.rate }, ..c }),
        still: show.still,
        subject: show.subject,
        hand: show.hand,
        least: kept.min((show.points[0] * show.points[1]) as f32 * 0.8),
        rate: show.detail.rate(),
        finish: show.detail.finish(),
        live,
        single,
        busy: show.busy,
        samples,
        memory: if show.handheld { MEMORY_HANDHELD } else { MEMORY },
    }
}

impl Live {
    /// Tells the page which moment and which camera the stage shows at `at`, when that is new.
    fn announce(&mut self, at: f64) {
        let Some(show) = self.show.as_ref().filter(|s| s.labels) else { return };
        let Some(blend) = self.planner.now(at) else { return };
        let picture = blend.picture;
        let of = |p: &Rc<Picture>| self.moments.iter().find(|m| std::ptr::eq(m.0.as_ptr(), Rc::as_ptr(p))).map(|m| (m.1, m.2));
        let Some((t, looped)) = of(picture).filter(|_| picture.subject == show.subject) else { return };
        let next = blend.next.and_then(|(next, share)| Some((of(next)?.0, share)));
        let t = Stage::moment(t, next, show.cycle.map_or(1., |c| f64::from(c.period)));
        // As in `draw_stage`: with something behind it, it is moved the whole way.
        let whole = self.planner.behind().is_some_and(|b| b.subject == picture.subject);
        let limit = if whole { f32::INFINITY } else { self.planner.bears() };
        let now = camera(show, at).filter(|_| !self.planner.direct() && picture.space.is_some() && picture.space == show.space);
        let change = now.and_then(|now| picture.camera.to(&now, show.size.map(|v| v as f32), limit));
        let eye = change.map_or(picture.camera.matrix, |c| c.mul(&picture.camera.matrix)).0;
        let still = matches!(&show.scene, Scene::Body(job) if job.view[23] < 0.5 && !job.choice.walk);
        let stage = Stage { id: show.id, t, moves: if still { 0 } else if looped { 2 } else { 1 }, eye };
        if std::mem::replace(&mut self.announced, stage) != stage {
            tell(&FromWorker::Stage(stage), &[]);
        }
    }
}

/// The camera of `show` at `now`.
fn camera(show: &Show, now: f64) -> Option<Eye> {
    let aspect = show.size[0] as f32 / show.size[1].max(1) as f32;
    Some(match &show.scene {
        Scene::Body(job) => {
            let v = &job.view;
            reproject::body([v[0], v[1], v[2], v[3], v[4], v[5], v[12], v[13]], v[6])
        }
        Scene::March { params, .. } => reproject::march(params),
        Scene::Guide { guide, pose } => return guides::camera(*guide, pose, show.clock.time(now), aspect),
    })
}

/* ------------------------------------ drawing ----------------------------------- */

/// Finds the detail that suits the device, while nothing is drawn, and tells the page.
fn suit(dev: &Device, queue: &Queue, show: &Show) {
    let guide = if let Scene::Guide { guide, pose } = &show.scene { Some((*guide, pose.step as usize)) } else { None };
    let now = wall();
    let news = LIVE.with_borrow_mut(|l| {
        let [ms, _] = l.planner.expects()?;
        // Never during a step, and not for a size or a level that is only on its way.
        let rests = !l.planner.runs(now) && !show.hand && l.next.is_none();
        // Only the shaders of guides know levels.
        if guide.is_some() {
            let auto = l.auto.get_or_insert_with(|| Auto::new(Some(show.detail)));
            if rests && l.planner.sure() && auto.detail() == show.detail && auto.judge(ms, now) {
                l.next = Some(auto.detail());
            }
        }
        let next = l.next?;
        // Another level needs other shaders. They are compiled first.
        if guide.is_some_and(|(guide, step)| !guides::prepare(dev, queue, guide, step, show.handheld, next.level())) {
            super::worker::wake_in(60.);
            return None;
        }
        l.next = None;
        Some(next)
    });
    if let Some(detail) = news {
        tell(&FromWorker::Suits(detail), &[]);
    }
}
/// The stage has shown a sharp picture for a while: the quality that guides would have here.
pub(super) fn settled() -> Option<(bool, Level)> {
    LIVE.with_borrow(|l| {
        let show = l.show.as_ref()?;
        (l.told == (show.id, true) && !show.hand && !show.busy && wall() - l.waiting > 5_000.).then(|| (show.handheld, show.detail.level()))
    })
}
/// The step of a guide that is on the stage.
pub(super) struct Open {
    pub guide: u32,
    pub step: usize,
    pub level: Level,
    pub handheld: bool,
    pub hand: bool,
}
pub(super) fn open_guide() -> Option<Open> {
    LIVE.with_borrow(|l| {
        let show = l.show.as_ref()?;
        let Scene::Guide { guide, pose } = &show.scene else { return None };
        Some(Open { guide: *guide, step: pose.step as usize, level: show.detail.level(), handheld: show.handheld, hand: show.hand })
    })
}
/// The guide on the stage.
pub(super) fn guide() -> Option<u32> {
    LIVE.with_borrow(|l| match &l.show.as_ref()?.scene {
        Scene::Guide { guide, .. } => Some(*guide),
        _ => None,
    })
}
/// The level that guides are drawn at now.
pub(super) fn level() -> Level {
    LIVE.with_borrow(|l| l.show.as_ref().map_or_else(Level::default, |s| s.detail.level()))
}

fn middle_and_most(list: &std::collections::VecDeque<f32>) -> Option<[f32; 2]> {
    let mut all: Vec<f32> = list.iter().copied().collect();
    all.sort_by(f32::total_cmp);
    Some([*all.get(all.len() / 2)?, *all.last()?])
}
fn named(scene: &Scene) -> String {
    match scene {
        // Which system it is the page knows. The number of its structures tells them apart here.
        Scene::Body(job) => format!("atlas, {} structures", job.choice.colors.iter().take(job.choice.colors.len() / 2).filter(|c| **c != 0).count()),
        Scene::March { .. } => "explore scene".into(),
        Scene::Guide { pose, .. } => format!("guide, step {}", pose.step + 1),
    }
}
/// What the performance report says about this view, with its tests if it is a guide.
pub(super) async fn facts() -> Facts {
    let show = LIVE.with_borrow(|l| l.show.clone());
    let mut facts = LIVE.with_borrow(|l| Facts { line: l.planner.line(), picture: l.last, playing: l.played, history: l.history.iter().cloned().collect(), direct: l.planner.direct(), expects: l.planner.expects(), frames: l.frames, steps: l.steps, hand: l.hand, lag: middle_and_most(&l.lag), ..Default::default() });
    let Some(show) = show else { return facts };
    (facts.stage, facts.points, facts.detail) = (show.size, show.points, show.detail.0);
    facts.level = format!("{:?}", show.detail.level()).to_lowercase();
    facts.scene = named(&show.scene);
    let Ok(Some((dev, queue))) = gpu::device() else { return facts };
    let Scene::Guide { guide, pose } = &show.scene else { return facts };
    if let Ok(None) = guides::ready(&dev, &queue, *guide, None, pose.step as usize, show.handheld, show.detail.level(), Some(*guide)) {
        let t = show.clock.time(wall());
        if let Ok(mut tests) = guides::measure(&dev, &queue, *guide, pose, t, show.size, show.handheld, show.detail.level()).await
            && let Ok((way, copy)) = super::worker::basics(&dev, &queue).await
        {
            (tests.way, tests.copy) = (way, copy);
            facts.tests = Some(tests);
        }
    }
    facts
}

/// One slice of the most useful picture.
pub(super) async fn step() -> Result<Did, (Id, Fault)> {
    let Some(show) = LIVE.with_borrow(|l| l.show.clone().filter(|s| l.blocked != Some(s.id))) else { return Ok(Did::Nothing) };
    let failed = |fault| (show.id, fault);
    if !stage::is_live() {
        return Ok(Did::Nothing);
    }
    if stage::hidden() {
        return Ok(Did::Later(250.));
    }
    let Some((dev, queue)) = gpu::device().map_err(failed)? else { return Ok(Did::Wait(Phase::Preparing)) };
    LIVE.with_borrow_mut(Live::follow);
    if LIVE.with_borrow(|l| l.screen.is_none()) {
        let Some(canvas) = LIVE.with_borrow(|l| l.canvas.clone()) else { return Ok(Did::Nothing) };
        let screen = Screen::new(&dev, canvas).await.map_err(|e| failed(Fault::Device(e)))?;
        LIVE.with_borrow_mut(|l| l.screen = Some(screen));
        return Ok(Did::Worked(Phase::Preparing));
    }
    // What the renderer needs for this view.
    let did = match &show.scene {
        Scene::Body(job) => match gpu::prepare(job, !show.busy).map_err(failed)? {
            gpu::Ready::Yes => {
                // Meshes that have arrived since the last picture belong into the next.
                LIVE.with_borrow_mut(|l| l.arrived(&show));
                None
            }
            gpu::Ready::Wait => {
                super::worker::part(Part::Shaders(0, 0));
                Some(Did::Wait(Phase::Preparing))
            }
            gpu::Ready::Empty => Some(Did::Nothing),
        },
        Scene::March { shader, .. } => march::pipeline(&dev, *shader).map_err(failed)?.is_none().then(|| {
            super::worker::part(Part::Shaders(0, 0));
            Did::Wait(Phase::Preparing)
        }),
        Scene::Guide { guide, pose } => {
            let did = guides::ready(&dev, &queue, *guide, None, pose.step as usize, show.handheld, show.detail.level(), Some(*guide)).map_err(failed)?;
            LIVE.with_borrow_mut(|l| {
                if did.is_none() && l.planner.asks_for_pauses() && let Scene::Guide { guide, pose } = &show.scene {
                    l.planner.quiet(guides::pauses(*guide, pose.step));
                }
            });
            did
        }
    };
    if let Some(did) = did {
        return Ok(did);
    }
    let running = LIVE.with_borrow_mut(|l| l.running.take());
    let mut run = match running {
        Some(run) => run,
        None => {
            let next = LIVE.with_borrow_mut(|l| {
                if wall() - l.heard > 300. {
                    l.planner.calm();
                }
                let next = l.planner.next(wall());
                if let Next::Draw(draw) = next {
                    l.draw = Some(draw);
                }
                next
            });
            if !matches!(next, Next::Draw(_)) {
                suit(&dev, &queue, &show);
            }
            let draw = match next {
                Next::Draw(draw) => draw,
                Next::Later(ms) => return Ok(Did::Later(ms)),
                Next::Nothing => return Ok(Did::Nothing),
            };
            Running { painting: begin(&dev, &show, &draw), draw, show: show.clone(), ms: 0., begun: wall(), share: 0. }
        }
    };
    let failed = |fault| (run.show.id, fault);
    super::worker::first_use(!run.painting.timed());
    let slice = match &mut run.painting {
        Painting::Body(p) => p.step(&dev, &queue).await,
        Painting::March(p) => p.step(&dev, &queue).await,
        Painting::Guide(p) => p.step(&dev, &queue).await,
    }
    .map_err(failed)?;
    // The view can have changed while the GPU was busy.
    let wanted = LIVE.with_borrow(|l| l.draw == Some(run.draw));
    if !wanted {
        return Ok(Did::Worked(Phase::Preparing));
    }
    let (ms, share) = match slice {
        Slice::Wait(phase) => {
            LIVE.with_borrow_mut(|l| l.running = Some(run));
            return Ok(Did::Wait(phase));
        }
        Slice::More(ms, share) => (ms, Some(share)),
        Slice::Done(ms) => (ms, None),
    };
    run.ms += ms;
    if let Some(share) = share {
        run.share = share;
        LIVE.with_borrow_mut(|l| l.running = Some(run));
        return Ok(Did::Worked(Phase::Drawing(share)));
    }
    finish(&dev, &queue, run).await?;
    Ok(Did::Worked(Phase::Drawing(1.)))
}

fn begin(dev: &Device, show: &Show, draw: &Draw) -> Painting {
    let stage = show.size;
    let share = draw.pixels / (stage[0] * stage[1]).max(1) as f32;
    let side = share.min(1.).sqrt();
    let size = stage.map(|v| ((v as f32 * side).round() as u32).clamp(1, super::quality::MAX_SIDE));
    let shift = reproject::jitter(draw.sample);
    let look = LIVE.with_borrow(|l| {
        let (key, at) = l.looked;
        // Without names this is only for taps.
        let every = if show.labels { LOOK } else { 2. * LOOK };
        draw.sample == 1 && !draw.behind() && (key != draw.key || (show.clock.playing && wall() - at > every))
    });
    match &show.scene {
        Scene::Body(job) => {
            let known = LIVE.with_borrow(|l| l.looked.0 == draw.key);
            // Not by the size of the picture: small vessels need their shape in every one.
            let full = LIVE.with_borrow(|l| l.planner.level(draw)) == Models::Full;
            Painting::Body(Box::new(gpu::Painting::new(job, size, share.max(1.).sqrt(), draw.t, shift, full, !known, show.cycle.filter(|_| draw.looped).map(|c| c.period))))
        }
        Scene::March { shader, params } => {
            let mut params = *params;
            super::zoom::at_time(&mut params, draw.t);
            Painting::March(March::new(dev, *shader, &params, size, shift, show.labels && look))
        }
        Scene::Guide { guide, pose } => {
            let (base, takes) = LIVE.with_borrow(|l| (l.planner.base(draw).and_then(|p| p.canvas()), l.planner.takes(draw.pixels)));
            let later = (wall() - show.clock.at) as f32 + takes;
            let pose = &pose.ahead(later / 1_000., super::zoom::STEP_S);
            Painting::Guide(Box::new(guides::Drawing::new(dev, *guide, pose, draw.t, size, base, guides::quality(show.handheld, show.detail.level()), show.labels, look)))
        }
    }
}

async fn finish(dev: &Device, queue: &Queue, run: Running) -> Result<(), (Id, Fault)> {
    let Running { draw, show, mut painting, ms, begun, .. } = run;
    // Coarse models say nothing about the time of full ones.
    let timed = painting.timed() && LIVE.with_borrow(|l| l.planner.level(&draw)) == Models::Full;
    let ms = match &painting {
        Painting::Guide(p) => p.gpu_ms().unwrap_or(ms),
        _ => ms,
    };
    let news = LIVE.with_borrow_mut(|l| {
        let base = l.planner.base(&draw).cloned();
        let about = |p: &mut Picture| (p.space, p.subject, p.joins, p.t, p.asked) = (show.space, show.subject, show.joins, draw.t, if show.hand { show.clock.at } else { 0. });
        let keep = |painted| {
            let mut enc = dev.create_command_encoder(&Default::default());
            let picture = l.screen.as_ref()?.keep(dev, &mut enc, painted, base.as_ref(), draw.sample, about);
            queue.submit([enc.finish()]);
            Some(picture)
        };
        let picture = match &painting {
            Painting::Body(p) => keep(p.painted())?,
            Painting::March(p) => keep(p.painted())?,
            Painting::Guide(p) => {
                if l.planner.samples() <= draw.sample {
                    p.settle();
                }
                // More samples went into the canvas that the picture already has.
                base.filter(|b| draw.sample > 1 && b.canvas().is_some()).unwrap_or_else(|| {
                    let mut picture = p.picture();
                    about(&mut picture);
                    Rc::new(picture)
                })
            }
        };
        let now = wall();
        l.moments.retain(|m| m.0.strong_count() > 0 && !std::ptr::eq(m.0.as_ptr(), Rc::as_ptr(&picture)));
        l.moments.push((Rc::downgrade(&picture), draw.t, draw.looped));
        l.planner.done(draw, picture, timed.then_some(ms), now);
        if !draw.behind() {
            l.last = [draw.pixels / 1e3, draw.sample as f32];
        }
        let moves = if draw.behind() { "behind" } else if show.hand { "turned" } else if show.clock.runs(now) { "plays" } else { "rests" };
        oculum_stage::report::keep(&mut l.history, Past { at: now as u64 % 10_000_000, kpx: draw.pixels / 1e3, sample: draw.sample, ms, wall: (now - begun) as f32, counted: timed, moves: moves.into(), view: named(&show.scene), t: draw.t * 1e3, late: draw.late(now) });
        if show.clock.runs(now) && draw.sample == 1 && !draw.behind() {
            l.moving.push_back((now, draw.pixels));
            while l.moving.front().is_some_and(|m| m.0 < now - 2_000.) {
                l.moving.pop_front();
            }
            let count = l.moving.len() as f32;
            if count > 8. && now - l.moving[0].0 > 1_000. {
                let seconds = ((now - l.moving[0].0) / 1_000.) as f32;
                let pixels = l.moving.iter().map(|m| m.1).sum::<f32>() / count;
                l.played = Some([(count - 1.) / seconds, pixels / 1e3, l.planner.usage(now)]);
            }
        }
        l.draw = None;
        super::worker::worked();
        // The page need not know of one that only fills gaps.
        Some(!draw.behind() && l.told != (show.id, l.planner.sharp(draw.pixels)) && !(l.told.0 == show.id && l.told.1))
    });
    if draw.urgent {
        stage::measured(LIVE.with_borrow(|l| l.planner.late()));
    }
    stage::repaint();
    let failed = |fault| (show.id, fault);
    let (mut anchors, mut grid) = (None, None);
    match &mut painting {
        Painting::Body(p) => {
            if let Some((ids, size, points)) = p.ids(show.subject).await.map_err(failed)? {
                (anchors, grid) = (Some(points), Some((ids, size)));
            }
        }
        Painting::March(p) => anchors = p.labels().await.map_err(failed)?,
        Painting::Guide(p) => (anchors, grid) = p.labels(),
    }
    if grid.is_some() || anchors.is_some() && !matches!(show.scene, Scene::Guide { .. }) {
        LIVE.with_borrow_mut(|l| l.looked = (draw.key, wall()));
    }
    if news == Some(true) || grid.is_some() || anchors.is_some() {
        let sharp = LIVE.with_borrow_mut(|l| {
            let sharp = l.planner.sharp(draw.pixels);
            l.told = (show.id, sharp || l.told == (show.id, true));
            sharp
        });
        let mut parts: Vec<JsValue> = Vec::new();
        let ids = grid.map(|(ids, size)| {
            parts.push(Uint16Array::from(ids.as_slice()).buffer().into());
            size
        });
        let news = News { t: draw.t, ids, anchors, pixels: draw.pixels, sharp, samples: draw.sample, gpu_ms: timed.then_some(ms) };
        tell(&FromWorker::Shown { id: show.id, news }, &parts);
    }
    // After the points of this picture.
    LIVE.with_borrow_mut(|l| l.announce(wall()));
    Ok(())
}

/// View `id` cannot be drawn. It is not tried again before Retry.
pub(super) fn block(id: Id) {
    LIVE.with_borrow_mut(|l| {
        l.blocked = Some(id);
        (l.draw, l.running) = (None, None);
    });
}
pub(super) fn is_guide() -> bool {
    LIVE.with_borrow(|l| l.show.as_ref().is_some_and(|s| matches!(s.scene, Scene::Guide { .. })))
}
/// The open view, while it has no picture of its own.
pub(super) fn waits() -> Option<Id> {
    LIVE.with_borrow(|l| {
        let show = l.show.as_ref()?;
        l.shown.as_ref().is_none_or(|p| p.subject != show.subject || !l.planner.sharp((p.size[0] * p.size[1]) as f32)).then_some(show.id)
    })
}

/* ------------------------------------ showing ----------------------------------- */

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
impl Live {
    /// Returns whether the next display frame will look different by itself.
    fn draw_stage(&mut self, dev: &Device, queue: &Queue, now: f64) -> Result<bool, Fault> {
        let Live { screen: Some(screen), planner, show: Some(show), shown, fading, waiting, since, under, frames, steps, moment, hand, lag, .. } = self else { return Ok(false) };
        planner.frame(now);
        let Some(blend) = planner.now(now) else { return Ok(false) };
        let picture = blend.picture;
        if let Some(old) = shown.as_ref().filter(|old| !Rc::ptr_eq(old, picture)) {
            // A picture of something else fades in over the last one.
            if old.subject != picture.subject && !picture.joins && !show.calm {
                *fading = Some((old.clone(), under.take(), now, FADE));
            } else if old.subject == picture.subject && old.refined() && !picture.refined() && show.clock.runs(now) && !show.hand && !planner.direct() {
                *fading = Some((old.clone(), under.take(), now, RESUME));
            } else if old.subject == picture.subject && show.hand && now - *since > 100. && !show.calm && !planner.direct() {
                *fading = Some((old.clone(), under.take(), now, REPLACE));
            }
            *since = now;
        }
        if shown.as_ref().is_none_or(|old| !Rc::ptr_eq(old, picture)) {
            // A motion is even when its moments are as far apart as the times they are shown at.
            let (t, at) = std::mem::replace(moment, (picture.t, now));
            if show.clock.runs(now) && now - at < 1_000. && shown.as_ref().is_some_and(|old| old.subject == picture.subject) {
                if let Some(uneven) = oculum_stage::report::uneven((picture.t - t) * 1e3, now - at) {
                    steps[0] += 1;
                    steps[1] += u32::from(uneven);
                }
            }
        }
        if show.hand {
            hand[0] += 1;
            if picture.asked > 0. && shown.as_ref().is_none_or(|old| !Rc::ptr_eq(old, picture)) {
                hand[1] += 1;
                lag.push_back((now - picture.asked) as f32);
                if lag.len() > 100 {
                    lag.pop_front();
                }
            }
        }
        *shown = Some(picture.clone());
        let (camera, bears, direct) = (camera(show, now), planner.bears(), planner.direct());
        let stage = show.size.map(|v| v as f32);
        // With something behind it a picture is moved the whole way: it belongs exactly there, and what
        // it does not show is left out.
        let change = |p: &Picture, over: bool| {
            if direct {
                return None;
            }
            let now = camera.as_ref().filter(|_| p.space.is_some() && p.space == show.space)?;
            p.camera.to(now, stage, if over { f32::INFINITY } else { bears })
        };
        let layer = |p: &Picture, over: bool| {
            let change = change(p, over);
            (change, over.then(|| change.map_or(1., |c| p.camera.zoom(&c))))
        };
        *under = planner.behind().filter(|b| b.subject == picture.subject && b.subject == show.subject).cloned();
        let mut layers = Vec::with_capacity(4);
        let mut opacity = 1.;
        if let Some((old, below, since, time)) = &*fading {
            let t = (now - since) / time;
            if t < 1. {
                opacity = smooth(t) as f32;
                for (p, over) in below.iter().map(|b| (b, false)).chain([(old, below.is_some())]) {
                    let (change, over) = layer(p, over);
                    layers.push(Layer { blend: Blend { picture: p, next: None }, change, opacity: 1., brightness: 1., over });
                }
            }
        }
        let fades = !layers.is_empty();
        let strange = picture.subject != show.subject;
        // The same body from the same side is as good as before until the new selection is there.
        let stays = picture.space.is_some() && picture.space == show.space && change(picture, false).is_none();
        let dim = if strange && !stays { smooth((now - *waiting - DIM_AFTER) / 300.) } else { 0. };
        let dims = strange && !stays && dim < 1.;
        let runs = planner.runs(now) && planner.has_own(now) || planner.waits();
        if let Some(below) = under.as_ref() {
            let (change, over) = layer(below, false);
            layers.push(Layer { blend: Blend { picture: below, next: None }, change, opacity, brightness: 1., over });
        }
        let (change, over) = layer(picture, under.is_some());
        layers.push(Layer { blend, change, opacity, brightness: (1. - DIM * dim) as f32, over });
        frames[0] += 1;
        frames[1] += u32::from(layers.iter().any(|l| l.change.is_some()));
        frames[2] += u32::from(layers.len() > 1);
        if frames[0] > 600 {
            *frames = frames.map(|v| v / 2);
            *steps = steps.map(|v| v / 2);
        }
        screen.show(dev, queue, show.size, &layers)?;
        if !fades {
            *fading = None;
        }
        Ok(fades || dims || runs)
    }
}
