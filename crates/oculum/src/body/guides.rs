//! Mesh guides in the render worker: fetch a scene, upload it piece by piece, draw its moments
//! with `oculum_scene::gpu`.
use super::{
    gpu,
    reproject::Eye,
    screen::Picture,
    tiles::{Load, Pieces},
    wire::*,
    worker::{Did, Fault, Flight, Slice, part, step_ms, wake, wake_in, wall},
};
use super::preparer::{self, News, Ready};
use js_sys::Uint8Array;
use oculum_scene::{
    Frame, Script,
    held::{Held, Moves},
    gpu::{Canvas, IdMap, Job, Look as Drawn, Quality, Renderer, SceneGpu, Slice as Cut, View},
};
use oculum_stage::{
    detail::Level,
    guide::{NEAR, eye},
    report::Tests,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
use wgpu::*;

/// Geometry goes to the GPU in pieces of this size, for so many ms in one display frame.
const FEED: usize = 1 << 16;
const FEED_MS: f64 = 3.;
/// The next display frame.
const SOON: f64 = 14.;
/// Canvases that wait for the next picture of their size.
const SPARE: usize = 3;

enum Model {
    Missing,
    /// The share that has arrived, if the size is known.
    Loading(Option<f32>),
    Here(Rc<Ready>),
    Failed(String),
}
struct Guide {
    url: String,
    script: Result<Rc<Script>, String>,
    /// The script as it came.
    text: String,
    model: Model,
    /// On the current device.
    gpu: Option<Rc<RefCell<SceneGpu>>>,
    /// The level whose shaders are ready.
    level: Option<Level>,
}
/// What is prepared while a step of a guide is shown.
struct Plan {
    /// Guide, step and level it is for.
    of: (u32, usize, Level),
    /// Every other step with its looks and those of the way there.
    steps: Vec<(usize, Vec<Drawn>)>,
    /// The steps that the page knows to be ready, a bit for each.
    told: u64,
}

/// Where the labels of the last searched picture are, fixed to the joints that carry them.
struct Look {
    of: (u32, u32),
    anchors: Vec<(u32, u32, Held)>,
}

thread_local! {
    static GUIDES: RefCell<HashMap<u32, Guide>> = RefCell::default();
    static RENDERER: RefCell<Option<Rc<Renderer>>> = const { RefCell::new(None) };
    static SPARES: RefCell<Vec<Canvas>> = const { RefCell::new(Vec::new()) };
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
    static PIECES: RefCell<Pieces> = RefCell::default();
    /// A picture has been drawn with every pipeline. Drivers finish compiling at the first draw.
    static USED: Cell<bool> = const { Cell::new(false) };
    /// Bytes of the scene that is being downloaded.
    static SIZE: Cell<u32> = const { Cell::new(0) };
    static PLAN: RefCell<Option<Plan>> = const { RefCell::new(None) };
    /// The noise of the surfaces, once the preparer has made it. A new device needs it again.
    static NOISE: RefCell<Option<Uint8Array>> = const { RefCell::new(None) };
    /// Size and quality that the targets of the renderer were last made for.
    static MADE: Cell<Option<([u32; 2], u32, u32, oculum_scene::gpu::Counts)>> = const { Cell::new(None) };
}

/// A picture being drawn.
pub(super) struct Drawing {
    guide: u32,
    pose: Pose,
    t: f64,
    view: View,
    frame: Option<Frame>,
    job: Option<Job>,
    /// The renderer keeps the picture, its depths and the average of its samples here.
    canvas: Canvas,
    map: Option<IdMap>,
    labels: bool,
    /// Search the picture for labels. Otherwise the known ones follow their joints.
    look: bool,
    timed: bool,
    /// It had to wait for a shader.
    waited: bool,
    /// How fast the device seems to be while something in this picture is new. That is forgotten with
    /// the picture: a first use can take a hundred times as long.
    trial: Option<Pieces>,
    flight: Flight<Vec<Load>>,
    /// CPU time spent on planning and writing commands, in ms.
    cpu: f64,
    /// GPU time of the finished picture, and of each of its passes, as the GPU noted it.
    times: Option<(f32, Vec<(&'static str, f32)>)>,
}

pub(super) fn add(key: u32, url: String, script: &str) {
    GUIDES.with_borrow_mut(|g| {
        g.entry(key).or_insert_with(|| Guide {
            url,
            script: Script::parse(script).map(Rc::new),
            text: script.into(),
            model: Model::Missing,
            gpu: None,
            level: None,
        });
    });
}
pub(super) fn knows(key: u32) -> bool {
    GUIDES.with_borrow(|g| g.contains_key(&key))
}
/// Everything made by the lost device goes. The scene itself is kept.
pub(super) fn forget_device() {
    RENDERER.set(None);
    PLAN.set(None);
    SPARES.take();
    USED.set(false);
    MADE.set(None);
    GUIDES.with_borrow_mut(|g| g.values_mut().for_each(|g| (g.gpu, g.level) = (None, None)));
}

pub(super) fn quality(handheld: bool, level: Level) -> Quality {
    match level {
        _ if gpu::software() => Quality::PHONE,
        // `Quality::LIGHT` without its smaller size costs more than `DESKTOP`: its surface shaders do
        // the work of the diffusion pass. And what looks soft is no saving.
        Level::Light => Quality::PHONE,
        Level::Medium if handheld => Quality::PHONE,
        Level::Medium => Quality { shadow: Quality::DESKTOP.shadow, ..Quality::PHONE },
        Level::High => Quality::DESKTOP,
    }
}
/// Times of the open step between which nothing in its picture changes.
pub(super) fn pauses(key: u32, step: u32) -> Vec<[f64; 2]> {
    let script = GUIDES.with_borrow(|g| g.get(&key).and_then(|g| g.script.clone().ok()));
    script.map_or(vec![], |s| s.pauses(step as usize, 0.3)).into_iter().map(|p| p.map(f64::from)).collect()
}
/// Compiles the shaders of another level beside the pictures of the present one. True when they
/// are ready, or when there is nothing to compile them for.
pub(super) fn prepare(dev: &Device, queue: &Queue, key: u32, step: usize, handheld: bool, level: Level) -> bool {
    let scene = GUIDES.with_borrow(|g| match g.get(&key).map(|g| &g.model) {
        Some(Model::Here(scene)) => Some(scene.clone()),
        _ => None,
    });
    let (Some(scene), Some(renderer)) = (scene, RENDERER.with_borrow(Clone::clone)) else { return true };
    renderer.poll(dev, queue);
    let [done, all] = renderer.prepare(dev, scene.facts.looks(step), &quality(handheld, level));
    renderer.error().is_some() || done == all
}

/// Gets everything a picture of this step needs, one short piece for each display frame. `None`: it is
/// all here. Nothing here waits for the GPU, so another view can be drawn between two pieces.
/// `shown`: the guide on the stage, which stays.
/// `from`: the step that is left for it.
#[allow(clippy::too_many_arguments)]
pub(super) fn ready(dev: &Device, queue: &Queue, key: u32, from: Option<usize>, step: usize, handheld: bool, level: Level, shown: Option<u32>) -> Result<Option<Did>, Fault> {
    let scene = match GUIDES.with_borrow_mut(|guides| {
        // One scene at a time, and the one on the stage: they are large.
        for (_, other) in guides.iter_mut().filter(|(k, _)| **k != key && Some(**k) != shown) {
            (other.model, other.gpu, other.level) = (Model::Missing, None, None);
        }
        let Some(guide) = guides.get_mut(&key) else {
            return Err(Fault::View("This guide is unknown to the renderer.".into()));
        };
        if let Err(message) = &guide.script {
            return Err(Fault::View(message.clone()));
        }
        match &guide.model {
            Model::Here(scene) => Ok(Ok(scene.clone())),
            Model::Loading(share) => Ok(Err(*share)),
            Model::Failed(message) => {
                let message = message.clone();
                guide.model = Model::Missing;
                Err(Fault::View(message))
            }
            Model::Missing => {
                guide.model = Model::Loading(None);
                let (url, script) = (guide.url.clone(), guide.text.clone());
                load(key, url, script);
                Ok(Err(None))
            }
        }
    })? {
        Ok(here) => here,
        Err(share) => {
            if let Some(share) = share {
                part(Part::Download(share, SIZE.get()));
            }
            return Ok(Some(Did::Wait(share.map_or(Phase::Preparing, Phase::Loading))));
        }
    };
    let quality = quality(handheld, level);
    let looks = looks(key, &scene, from, step);
    let known = GUIDES.with_borrow(|g| g.get(&key).is_some_and(|g| g.level == Some(level)));
    // The stage asks with every picture. A step that is left for another one has its own way to wait.
    if known && (shown == Some(key) && from.is_none() || RENDERER.with_borrow(|r| r.as_ref().is_some_and(|r| r.can(&looks, &quality)))) {
        return Ok(None);
    }
    let renderer = renderer(dev, queue);
    if let Some(message) = renderer.error() {
        return Err(Fault::Device(format!("a guide shader did not compile: {message}")));
    }
    // The shaders of this step compile while its shapes go up.
    let [done, all] = renderer.prepare(dev, &looks, &quality);
    let gpu = GUIDES.with_borrow_mut(|g| {
        let slot = &mut g.get_mut(&key).expect("checked above").gpu;
        slot.get_or_insert_with(|| Rc::new(RefCell::new(renderer.take(dev, queue, &scene.facts)))).clone()
    });
    if !gpu.borrow().ready() {
        let share = feed(queue, &mut gpu.borrow_mut(), &scene);
        part(Part::Upload(share));
        wake_in(SOON);
        return Ok(Some(Did::Wait(Phase::Preparing)));
    }
    if done < all || !renderer.stocked() {
        renderer.poll(dev, queue);
        part(Part::Shaders(done as u32, all as u32));
        wake_in(SOON);
        return Ok(Some(Did::Wait(Phase::Preparing)));
    }
    GUIDES.with_borrow_mut(|g| g.get_mut(&key).expect("checked above").level = Some(level));
    Ok(None)
}
/// What the models of guides take on the GPU.
pub(super) fn bytes() -> usize {
    GUIDES.with_borrow(|g| g.values().filter(|g| g.gpu.is_some()).filter_map(|g| match &g.model {
        Model::Here(scene) => Some(scene.facts.sizes.iter().sum::<usize>()),
        _ => None,
    }).sum())
}
/// The browser is compiling a pipeline for guides.
pub(super) fn compiling() -> bool {
    RENDERER.with_borrow(|r| r.as_ref().is_some_and(|r| r.compiling()))
}
/// Uploads for some ms. Returns the share that is there.
fn feed(queue: &Queue, gpu: &mut SceneGpu, scene: &Ready) -> f32 {
    thread_local! { static PIECE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) }; }
    let begun = wall();
    PIECE.with_borrow_mut(|piece| {
        let mut share = 1.;
        while let Some((indices, range)) = gpu.wants(FEED) {
            piece.resize(range.len(), 0);
            scene.data[usize::from(indices)].subarray(range.start as u32, range.end as u32).copy_to(piece);
            share = gpu.put(queue, piece);
            if wall() - begun > FEED_MS {
                break;
            }
        }
        share
    })
}
fn renderer(dev: &Device, queue: &Queue) -> Rc<Renderer> {
    let renderer = RENDERER.with_borrow_mut(|r| {
        r.get_or_insert_with(|| {
            let renderer = Renderer::new(dev, queue);
            renderer.wait_for_noise();
            renderer.clock(wall, oculum_stage::flight::patience_to_compile(gpu::software()));
            Rc::new(renderer)
        })
        .clone()
    });
    if renderer.needs_noise() && let Some(noise) = NOISE.with_borrow(Clone::clone) {
        renderer.give_noise(noise.to_vec());
    }
    renderer
}
/// What a step needs, and the way to it from another one.
fn looks(key: u32, scene: &Ready, from: Option<usize>, step: usize) -> Vec<Drawn> {
    let mut looks = scene.facts.looks(step).to_vec();
    let script = GUIDES.with_borrow(|g| g.get(&key).and_then(|g| g.script.clone().ok()));
    if let (Some(script), Some(from)) = (script, from) {
        looks.extend(scene.facts.way(&script, from, step));
    }
    looks
}
/// While a step is shown the others are prepared: the next one first, then the one after it, the one
/// before, and the rest. A phone or tablet prepares only the two beside it.
fn plan(renderer: &Renderer, (key, step, level): (u32, usize, Level), handheld: bool) {
    if PLAN.with_borrow(|p| p.as_ref().is_some_and(|p| p.of == (key, step, level))) {
        return;
    }
    let Some((scene, count)) = GUIDES.with_borrow(|g| match g.get(&key).map(|g| (&g.model, &g.script)) {
        Some((Model::Here(scene), Ok(script))) => Some((scene.clone(), script.steps.len())),
        _ => None,
    }) else {
        return;
    };
    let order = oculum_stage::guide::order(step, count, handheld);
    let steps: Vec<_> = order.iter().map(|&to| (to, looks(key, &scene, Some(step), to))).collect();
    // The way on from the next step is needed as soon as that one is open.
    let mut all: Vec<Drawn> = vec![];
    for (i, (to, looks_of)) in steps.iter().enumerate() {
        all.extend(looks_of);
        if i == 0 && *to + 1 < count {
            all.extend(looks(key, &scene, Some(*to), *to + 1));
        }
    }
    renderer.expect(&all, &quality(handheld, level));
    PLAN.set(Some(Plan { of: (key, step, level), steps, told: 0 }));
}
/// Tells the page which steps can be opened at once.
fn tell_steps(renderer: &Renderer, handheld: bool) {
    let news = PLAN.with_borrow_mut(|plan| {
        let plan = plan.as_mut()?;
        let (key, step, level) = plan.of;
        let quality = quality(handheld, level);
        let ready = plan.steps.iter().filter(|(to, looks)| *to < 64 && renderer.can(looks, &quality)).fold(0u64, |mask, (to, _)| mask | 1 << to);
        (std::mem::replace(&mut plan.told, ready) != ready).then_some((key, step, ready))
    });
    if let Some((key, from, ready)) = news {
        super::worker::tell(&FromWorker::Steps { key, from, ready }, &[]);
    }
}
/// While the stage has little to do: the shaders that all guides share, and those that the other steps
/// of the open guide need, are compiled one by one. Returns when to go on, in ms.
pub(super) fn ahead(dev: &Device, queue: &Queue) -> Option<f64> {
    if gpu::software() {
        return None;
    }
    let Some(known) = RENDERER.with_borrow(Clone::clone) else {
        let Some((handheld, level)) = super::live::settled() else { return Some(1_000.) };
        renderer(dev, queue).expect(&[], &quality(handheld, level));
        return Some(50.);
    };
    if known.error().is_some() {
        return None;
    }
    let open = super::live::open_guide();
    match open {
        // Nothing beside a picture that the reader turns.
        Some(open) if open.hand => return Some(250.),
        Some(open) if GUIDES.with_borrow(|g| g.get(&open.guide).is_some_and(|g| g.level == Some(open.level))) => {
            plan(&known, (open.guide, open.step, open.level), open.handheld);
            tell_steps(&known, open.handheld);
        }
        Some(_) => {}
        // The guide has been left.
        None => {
            if PLAN.take().is_some() {
                known.expect(&[], &quality(false, Level::default()));
            }
        }
    }
    if known.ready() {
        return None;
    }
    if known.needs_noise() {
        if NOISE.with_borrow(Option::is_some) {
            renderer(dev, queue);
        } else if preparer::idle() {
            preparer::start("", "", true, |news| {
                if let News::Noise(bytes) = news {
                    preparer::stop();
                    NOISE.set(Some(bytes));
                    wake();
                }
            });
        }
    }
    known.poll(dev, queue);
    Some(30.)
}

/// Where the guide is seen from at `t` seconds into the step.
pub(super) fn camera(key: u32, pose: &Pose, t: f64, aspect: f32) -> Option<Eye> {
    let script = GUIDES.with_borrow(|g| g.get(&key).and_then(|g| g.script.clone().ok()))?;
    Some(oculum_stage::guide::camera(&script, pose, t, aspect))
}

/// The canvas of a picture that is no longer shown.
pub(super) fn give_back(canvas: Canvas) {
    SPARES.with_borrow_mut(|s| {
        s.push(canvas);
        if s.len() > SPARE {
            s.remove(0);
        }
    });
}

impl Drawing {
    /// `base`: the picture to add one more sample to.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(dev: &Device, guide: u32, pose: &Pose, t: f64, size: [u32; 2], base: Option<Canvas>, quality: Quality, labels: bool, look: bool) -> Self {
        let [triangles, pixels] = PIECES.with_borrow(|p| p.limits(step_ms(), size[0] * size[1]));
        let view = View {
            highlight: pose.highlight,
            quality,
            refine: base.is_some(),
            ids: look,
            slice: Some(Cut { triangles, pixels }),
            ..Default::default()
        };
        // Everything that is made for this picture would count as drawing.
        let made = (size, quality.samples, quality.shadow, quality.counts);
        let same = MADE.replace(Some(made)) == Some(made);
        let canvas = base.unwrap_or_else(|| {
            let spare = SPARES.with_borrow_mut(|s| s.iter().position(|c| c.size() == size).map(|i| s.remove(i)));
            spare.unwrap_or_else(|| Canvas::new(dev, size[0], size[1]))
        });
        Self { guide, pose: *pose, t, view, frame: None, job: None, canvas, map: None, labels, look, timed: USED.get() && same, waited: false, trial: (!USED.get() || !same).then(|| PIECES.with_borrow(|p| *p)), flight: Flight::default(), cpu: 0., times: None }
    }
    fn aspect(&self) -> f32 {
        let [w, h] = self.canvas.size();
        w as f32 / h as f32
    }
    pub(super) async fn step(&mut self, dev: &Device, queue: &Queue) -> Result<Slice, Fault> {
        let lost = || Fault::View("The guide is no longer loaded.".into());
        let (script, scene, gpu) = GUIDES
            .with_borrow(|g| {
                let g = g.get(&self.guide)?;
                let Model::Here(scene) = &g.model else { return None };
                Some((g.script.clone().ok()?, scene.clone(), g.gpu.clone()?))
            })
            .ok_or_else(lost)?;
        let renderer = RENDERER.with_borrow(Clone::clone).ok_or_else(lost)?;
        let pose = &self.pose;
        let started = wall();
        let frame = self.frame.get_or_insert_with(|| script.frame(&scene.facts.scene, pose.step as usize, self.t as f32, pose.from()));
        if self.job.is_none() {
            self.view.camera = self.pose.camera(frame.camera);
            self.job = renderer.begin(dev, &gpu.borrow(), frame, &self.view, &self.canvas);
            if self.job.is_none() {
                if let Some(message) = renderer.error() {
                    return Err(Fault::Device(format!("a guide shader did not compile: {message}")));
                }
                renderer.poll(dev, queue);
                self.waited = true;
                part(Part::Shaders(0, 0));
                self.trial = Some(PIECES.with_borrow(|p| *p));
                wake_in(12.);
                return Ok(Slice::Wait(Phase::Preparing));
            }
        }
        let job = self.job.as_mut().unwrap();
        while self.flight.has_room() && !job.progress().finished() {
            let sent = wall();
            let next = job.pieces().map(|p| Load { pass: p.pass, triangles: p.triangles, pixels: p.pixels * p.samples.max(1) });
            let mut loads: Vec<Load> = next.take(64).collect();
            let pieces = self.trial.unwrap_or_else(|| PIECES.with_borrow(|p| *p));
            loads.truncate(pieces.batch(loads.iter().copied(), step_ms()));
            for _ in 0..loads.len() {
                if job.step(dev, queue).stopped {
                    // Another picture was begun on the same renderer: start over.
                    (self.job, self.flight) = (None, Flight::default());
                    return Ok(Slice::More(0., 0.));
                }
            }
            self.flight.sent(queue, sent, loads);
        }
        self.cpu += wall() - started;
        let Some((ms, loads)) = self.flight.land().await? else { return Ok(Slice::Done(0.)) };
        match &mut self.trial {
            Some(trial) => trial.observe(&loads, ms),
            None => PIECES.with_borrow_mut(|p| p.observe(&loads, ms)),
        }
        let progress = job.progress();
        if !progress.finished() || !self.flight.is_empty() {
            return Ok(Slice::More(ms, progress.done as f32 / progress.total.max(1) as f32));
        }
        // What the GPU noted for each pass leaves out waiting. It is here within a moment.
        if let Some(read) = job.take_times() {
            for _ in 0..20 {
                match read.get() {
                    Some(Ok(times)) if times.len() == progress.total as usize => {
                        let all = times.iter().map(|t| t.1).sum::<f32>();
                        self.times = (all > 0. && all.is_finite()).then_some((all, times));
                    }
                    None => {
                        crate::web::sleep(0).await;
                        continue;
                    }
                    _ => {}
                }
                break;
            }
        }
        if let Some(read) = job.take_ids() {
            // The copy was asked for before the wait above, so it is nearly always here.
            let since = wall();
            self.map = Some(loop {
                match read.get() {
                    Some(map) => break map.map_err(Fault::Device)?,
                    None if wall() - since > 5_000. => return Err(Fault::Device("the GPU returned no labels".into())),
                    None => crate::web::sleep(1).await,
                }
            });
        }
        USED.set(true);
        if self.look
            && let Some(map) = &self.map
        {
            let aspect = self.aspect();
            let of = (self.guide, self.pose.step);
            let frame = self.frame.as_ref().unwrap();
            LOOK.with_borrow_mut(|look| {
                let before = look.take().filter(|l| l.of == of).map(|l| l.anchors).unwrap_or_default();
                let moves = Moves::new(&scene.facts.scene, frame);
                let camera = &self.view.camera;
                let anchors = map
                    .spots(&[])
                    .iter()
                    .filter_map(|s| {
                        // A label stays on its place on the structure for as long as that can be seen.
                        let old = before.iter().find(|a| a.0 == s.label).map(|a| a.2);
                        let sees = |h: &Held| {
                            let place = moves.place(h).and_then(|p| oculum_scene::gpu::ids::project(camera, aspect, p));
                            place.is_some_and(|(at, depth)| map.shows(s.label, at, depth))
                        };
                        let new = || {
                            // The vertices stay outside the memory of the program: only those of this part are read.
                            let range = scene.facts.scene.parts.get(s.part)?.bytes();
                            let vertices = scene.data[0].subarray(range.start as u32, range.end as u32).to_vec();
                            moves.hold(&scene.facts.scene, &vertices, s.part, oculum_scene::gpu::ids::unproject(camera, aspect, s.anchor, s.depth))
                        };
                        Some((s.label, s.pixels, old.filter(sees).or_else(new)?))
                    })
                    .collect();
                *look = Some(Look { of, anchors });
            });
        }
        Ok(Slice::Done(ms))
    }
    /// The finished picture.
    pub(super) fn picture(&self) -> Picture {
        let [depth, color] = [self.canvas.depth(), self.canvas.color()].map(|t| t.create_view(&Default::default()));
        Picture::of_canvas(self.canvas.clone(), color, depth, eye(&self.view.camera, self.aspect()), NEAR)
    }
    /// This was the last sample: the average is not needed any more.
    pub(super) fn settle(&self) {
        self.canvas.settle();
    }
    pub(super) fn timed(&self) -> bool {
        self.timed && !self.waited
    }
    /// The whole picture's GPU time, if the device notes times.
    pub(super) fn gpu_ms(&self) -> Option<f32> {
        self.times.as_ref().map(|t| t.0)
    }
    /// Where the labelled structures are now, and after a new search what is under each point.
    #[allow(clippy::type_complexity)]
    pub(super) fn labels(&mut self) -> (Option<Vec<Seen>>, Option<(Vec<u16>, [u32; 2])>) {
        let grid = self.map.take().filter(|_| self.look).map(|map| (map.ids.iter().map(|id| (id >> 16) as u16).collect(), [map.width, map.height]));
        if !self.labels {
            return (None, grid);
        }
        let aspect = self.aspect();
        let frame = self.frame.as_ref().expect("finished");
        let scene = GUIDES.with_borrow(|g| match &g.get(&self.guide)?.model {
            Model::Here(scene) => Some(scene.clone()),
            _ => None,
        });
        let anchors = LOOK.with_borrow(|look| {
            let look = look.as_ref().filter(|l| l.of == (self.guide, self.pose.step))?;
            let moves = Moves::new(&scene.as_ref()?.facts.scene, frame);
            // Each point moves with its tissue, and goes when that fades or is cut away.
            Some(
                look.anchors
                    .iter()
                    .filter_map(|(id, area, held)| {
                        let (id, area, point) = (*id, *area, moves.place(held)?);
                        let (at, _) = oculum_scene::gpu::ids::project(&self.view.camera, aspect, point)?;
                        at.iter().all(|v| (0. ..=1.).contains(v)).then(|| Seen { id, at, point: point.arr(), area })
                    })
                    .collect(),
            )
        });
        (anchors, grid)
    }
}

/* ------------------------------------ measuring ---------------------------------- */

/// GPU time of a picture, of each of its passes, and the CPU time to plan and write it.
type Cost = (f32, Vec<(&'static str, f32)>, f32);
/// Draws one picture as the stage does, aside from it.
async fn picture(dev: &Device, queue: &Queue, key: u32, pose: &Pose, t: f64, size: [u32; 2], quality: Quality) -> Result<Cost, Fault> {
    let mut drawing = Drawing::new(dev, key, pose, t, size, None, quality, false, false);
    let mut all = 0.;
    loop {
        match drawing.step(dev, queue).await? {
            Slice::Wait(_) => crate::web::sleep(12).await,
            Slice::More(ms, _) => all += ms,
            Slice::Done(ms) => {
                all += ms;
                break;
            }
        }
    }
    give_back(drawing.canvas.clone());
    let (gpu, passes) = drawing.times.take().unwrap_or((all, vec![]));
    Ok((gpu, passes, drawing.cpu as f32))
}
/// The middle one of `count` runs.
#[allow(clippy::too_many_arguments)]
async fn middle(dev: &Device, queue: &Queue, key: u32, pose: &Pose, t: f64, size: [u32; 2], quality: Quality, count: usize) -> Result<Cost, Fault> {
    let mut runs = vec![];
    for _ in 0..count {
        runs.push(picture(dev, queue, key, pose, t, size, quality).await?);
    }
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(runs.swap_remove(count / 2))
}
/// A picture that takes longer than this (ms) is tested only once.
const PATIENCE: f32 = 1_500.;
/// The tests of the performance report, with the open guide. They take some seconds.
#[allow(clippy::too_many_arguments)]
pub(super) async fn measure(dev: &Device, queue: &Queue, key: u32, pose: &Pose, t: f64, size: [u32; 2], handheld: bool, level: Level) -> Result<Tests, Fault> {
    let quality = quality(handheld, level);
    let run = |size, quality, count| middle(dev, queue, key, pose, t, size, quality, count);
    let _ = run(size, quality, 1).await?;
    let (once, passes, cpu) = run(size, quality, 1).await?;
    if once > PATIENCE {
        // The rest would take minutes.
        return Ok(Tests { whole: once, cpu, passes: sums(passes), ..Default::default() });
    }
    let (whole, passes, cpu) = run(size, quality, 5).await?;
    let half = size.map(|v| ((v as f32 * 0.5f32.sqrt()).round() as u32).max(1));
    let (half, ..) = run(half, quality, 5).await?;
    crate::web::sleep(1_000).await;
    let (cold, ..) = run(size, quality, 1).await?;
    let until = wall() + 1_000.;
    let mut warm = whole;
    while wall() < until {
        warm = run(size, quality, 1).await?.0;
    }
    // Its shaders are compiled only for this.
    let mut plain = quality;
    plain.counts.pattern = false;
    let _ = run(size, plain, 1).await?;
    let (plain, ..) = run(size, plain, 5).await?;
    Ok(Tests { whole, half, plain: Some(plain), cold, warm, cpu, passes: sums(passes), ..Default::default() })
}
/// ms of each pass, whatever pieces it was cut into.
fn sums(pieces: Vec<(&'static str, f32)>) -> Vec<(String, f32)> {
    let mut out: Vec<(String, f32)> = vec![];
    for (name, ms) in pieces {
        match out.iter_mut().find(|s| s.0 == name) {
            Some(sum) => sum.1 += ms,
            None => out.push((name.into(), ms)),
        }
    }
    out
}

/* ----------------------------------- loading ----------------------------------- */

fn load(key: u32, url: String, script: String) {
    let noise = NOISE.with_borrow(Option::is_none);
    let name = url.clone();
    // Whatever is still being made ready is not wanted any more.
    preparer::start(&url, &script, noise, move |news| {
        let model = match news {
            News::Noise(bytes) => return NOISE.set(Some(bytes)),
            News::Share(share, size) => {
                SIZE.set(size);
                Model::Loading(Some(share))
            }
            News::Here(ready) => Model::Here(Rc::from(ready)),
            News::Failed(reason) => {
                web_sys::console::warn_1(&format!("{name}: {reason}").into());
                Model::Failed("The 3D model could not be downloaded.".into())
            }
        };
        GUIDES.with_borrow_mut(|g| {
            // Another guide may have taken its place meanwhile.
            if let Some(guide) = g.get_mut(&key).filter(|g| matches!(g.model, Model::Loading(_))) {
                guide.model = model;
            }
        });
        wake();
    });
}
