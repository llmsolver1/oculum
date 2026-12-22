//! The live pictures of the stage: what is drawn is decided by `plan`, how by one of the three
//! renderers, and `screen` shows the result, moved to the camera of now with every display frame.
use super::{
    gpu, guides,
    jobs::Id,
    march::{self, March},
    phases::Blend,
    plan::{Draw, Next, Planner, View},
    reproject::{self, Eye},
    screen::{Layer, Picture, Screen},
    source::PictureSource,
    stage,
    wire::*,
    worker::{Did, Fault, Slice, tell, wall},
};
use js_sys::Uint16Array;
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
    fading: Option<(Rc<Picture>, f64)>,
    /// Since when the stage waits for a picture of the open subject.
    waiting: f64,
    /// When the page last said something.
    heard: f64,
    /// Mesh packs that the last picture could use.
    meshes: u64,
    /// Labels were last looked up for this view, at this time.
    looked: (u64, f64),
    /// The last view whose picture the page knows of.
    told: Id,
    /// This view failed. It waits for another one, or for Retry.
    blocked: Option<Id>,
    /// The film has had the stage since.
    off: bool,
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
        told: 0,
        blocked: None,
        off: false,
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
    LIVE.with_borrow_mut(|l| (l.show, l.draw, l.running, l.fading) = (None, None, None, None));
}
pub(super) fn retry() {
    LIVE.with_borrow_mut(|l| l.blocked = None);
}
/// Everything on the lost device goes; what the stage should show stays.
pub(super) fn forget_device() {
    LIVE.with_borrow_mut(|l| {
        l.planner.forget_pictures();
        (l.screen, l.draw, l.running, l.shown, l.fading) = (None, None, None, None, None);
    });
    super::screen::forget_spares();
}

impl Live {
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
            (self.show, self.draw, self.running, self.off) = (None, None, None, true);
            return;
        }
        if std::mem::take(&mut self.off) {
            // Its last pictures show another moment, perhaps from another side.
            self.planner.hide();
        }
        if self.planner.show(view(show), now, self.draw.as_ref()) {
            (self.draw, self.running) = (None, None);
        }
        if self.show.as_ref().is_none_or(|old| old.subject != show.subject) {
            self.waiting = now;
        }
        self.show = Some(show.clone());
    }
    fn ready(&self, now: f64) -> bool {
        let subject = self.show.as_ref().map(|s| s.subject);
        self.planner.now(now).is_some_and(|b| Some(b.picture.subject) == subject)
    }
    fn paint(&mut self, _opacity: f32, now: f64) -> bool {
        let Ok(Some((dev, queue))) = gpu::device() else { return false };
        self.draw_stage(&dev, &queue, now).unwrap_or_else(|_| {
            // Not from here: this runs inside a borrow.
            wasm_bindgen_futures::spawn_local(async { super::worker::device_lost() });
            false
        })
    }
}

fn view(show: &Show) -> View {
    let mut hash = DefaultHasher::new();
    serde_json::to_string(&show.scene).unwrap_or_default().hash(&mut hash);
    (show.size, show.handheld, show.labels).hash(&mut hash);
    let kept = (show.size[0] * show.size[1]) as f32;
    let mut place = DefaultHasher::new();
    if let Some(eye) = camera(show, show.clock.at) {
        eye.matrix.0.iter().flatten().for_each(|v| v.to_bits().hash(&mut place));
    }
    show.space.hash(&mut place);
    let mut kind = DefaultHasher::new();
    let (full, single, live, samples) = match &show.scene {
        Scene::Body(job) => {
            (&job.colors, gpu::resident()).hash(&mut hash);
            0u8.hash(&mut kind);
            // Four shaded points per pixel, as far as the device class allows.
            let most = 1e6 * super::quality::budget_ceiling(show.handheld);
            ((kept * 4.).min(most.max(kept)), true, 10., 4)
        }
        Scene::March { shader, params } => {
            (1u8, shader, params[0][2].to_bits()).hash(&mut kind);
            (kept, false, 60., 8)
        }
        Scene::Guide { guide, .. } => {
            (2u8, guide).hash(&mut kind);
            // The quick picture, then the samples of its canvas.
            (kept, true, 10., 1 + oculum_scene::gpu::Canvas::SAMPLES)
        }
    };
    View {
        key: hash.finish(),
        camera: place.finish(),
        kind: kind.finish() as u32,
        full,
        kept,
        clock: show.clock,
        cycle: show.cycle,
        still: show.still,
        live,
        single,
        busy: show.busy,
        samples,
        memory: if show.handheld { MEMORY_HANDHELD } else { MEMORY },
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
            gpu::Ready::Wait => Some(Did::Wait(Phase::Preparing)),
            gpu::Ready::Empty => Some(Did::Nothing),
        },
        Scene::March { shader, .. } => march::pipeline(&dev, *shader).map_err(failed)?.is_none().then_some(Did::Wait(Phase::Preparing)),
        Scene::Guide { guide, .. } => guides::ready(&dev, &queue, *guide, show.handheld).await.map_err(failed)?,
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
            let draw = match next {
                Next::Draw(draw) => draw,
                Next::Later(ms) => return Ok(Did::Later(ms)),
                Next::Nothing => return Ok(Did::Nothing),
            };
            Running { painting: begin(&dev, &show, &draw), draw, show: show.clone(), ms: 0. }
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
        draw.sample == 1 && (key != draw.key || (show.clock.playing && wall() - at > every))
    });
    match &show.scene {
        Scene::Body(job) => {
            let known = LIVE.with_borrow(|l| l.looked.0 == draw.key);
            Painting::Body(Box::new(gpu::Painting::new(job, size, share.max(1.).sqrt(), draw.t, shift, !draw.urgent || share >= 1., !known, show.cycle.filter(|_| draw.looped).map(|c| c.period))))
        }
        Scene::March { shader, params } => {
            let mut params = *params;
            super::zoom::at_time(&mut params, draw.t);
            Painting::March(March::new(dev, *shader, &params, size, shift, show.labels && look))
        }
        Scene::Guide { guide, pose } => {
            let base = LIVE.with_borrow(|l| l.planner.base(draw).and_then(|p| p.canvas()));
            Painting::Guide(Box::new(guides::Drawing::new(dev, *guide, pose, draw.t, size, base, show.handheld, show.labels, look)))
        }
    }
}

async fn finish(dev: &Device, queue: &Queue, run: Running) -> Result<(), (Id, Fault)> {
    let Running { draw, show, mut painting, ms } = run;
    let timed = painting.timed();
    let news = LIVE.with_borrow_mut(|l| {
        let base = l.planner.base(&draw).cloned();
        let about = |p: &mut Picture| (p.space, p.subject, p.joins) = (show.space, show.subject, show.joins);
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
                if l.planner.view().is_some_and(|v| v.samples <= draw.sample) {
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
        l.planner.done(draw, picture, timed.then_some(ms), wall());
        l.draw = None;
        super::worker::worked();
        Some(l.told != show.id)
    });
    if draw.urgent {
        stage::measured(LIVE.with_borrow(|l| l.planner.late()));
    }
    stage::repaint();
    let failed = |fault| (show.id, fault);
    let (mut anchors, mut grid) = (None, None);
    match &mut painting {
        Painting::Body(p) => grid = p.ids().await.map_err(failed)?,
        Painting::March(p) => anchors = p.labels().await.map_err(failed)?,
        Painting::Guide(p) => (anchors, grid) = p.labels(),
    }
    if grid.is_some() || anchors.is_some() && !matches!(show.scene, Scene::Guide { .. }) {
        LIVE.with_borrow_mut(|l| l.looked = (draw.key, wall()));
    }
    if news == Some(true) || grid.is_some() || anchors.is_some() {
        LIVE.with_borrow_mut(|l| l.told = show.id);
        let mut parts: Vec<JsValue> = Vec::new();
        let ids = grid.map(|(ids, size)| {
            parts.push(Uint16Array::from(ids.as_slice()).buffer().into());
            size
        });
        let news = News { t: draw.t, ids, anchors, pixels: draw.pixels, samples: draw.sample, gpu_ms: timed.then_some(ms) };
        tell(&FromWorker::Shown { id: show.id, news }, &parts);
    }
    Ok(())
}

/// View `id` cannot be drawn. It is not tried again before Retry.
pub(super) fn block(id: Id) {
    LIVE.with_borrow_mut(|l| {
        l.blocked = Some(id);
        (l.draw, l.running) = (None, None);
    });
}
/// The open view, while it has no picture of its own.
pub(super) fn waits() -> Option<Id> {
    LIVE.with_borrow(|l| {
        let show = l.show.as_ref()?;
        l.shown.as_ref().is_none_or(|p| p.subject != show.subject).then_some(show.id)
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
        let Live { screen: Some(screen), planner, show: Some(show), shown, fading, waiting, .. } = self else { return Ok(false) };
        let Some(blend) = planner.now(now) else { return Ok(false) };
        let picture = blend.picture;
        if let Some(old) = shown.as_ref().filter(|old| !Rc::ptr_eq(old, picture)) {
            // A picture of something else fades in over the last one.
            if old.subject != picture.subject && !picture.joins && !show.calm {
                *fading = Some((old.clone(), now));
            }
        }
        *shown = Some(picture.clone());
        let camera = camera(show, now);
        let stage = show.size.map(|v| v as f32);
        let change = |p: &Picture| camera.as_ref().filter(|_| p.space.is_some() && p.space == show.space).and_then(|now| p.camera.to(now, stage));
        let mut layers = Vec::with_capacity(2);
        let mut opacity = 1.;
        if let Some((old, since)) = &*fading {
            let t = (now - since) / FADE;
            if t < 1. {
                opacity = smooth(t) as f32;
                layers.push(Layer { blend: Blend { picture: old, next: None }, change: change(old), opacity: 1., brightness: 1. });
            }
        }
        let fades = !layers.is_empty();
        let strange = picture.subject != show.subject;
        let dim = if strange { smooth((now - *waiting - DIM_AFTER) / 300.) } else { 0. };
        let dims = strange && dim < 1.;
        let (change, runs) = (change(picture), planner.runs(now) && planner.has_own(now));
        layers.push(Layer { blend, change, opacity, brightness: (1. - DIM * dim) as f32 });
        screen.show(dev, queue, show.size, &layers)?;
        if !fades {
            *fading = None;
        }
        Ok(fades || dims || runs)
    }
}
