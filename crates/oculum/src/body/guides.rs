//! Mesh guides in the render worker: fetch a scene, upload it piece by piece, draw its moments
//! with `oculum_scene::gpu`.
use super::{
    gpu,
    reproject::{Eye, Lens},
    screen::Picture,
    tiles::Pieces,
    wire::*,
    worker::{Did, Fault, STEP_MS, Slice, settle, wake, wake_in, wall},
};
use oculum_scene::{
    Camera, Frame, Scene, Script,
    gpu::{Anchor, Canvas, IdMap, Job, Quality, Renderer, SceneGpu, Slice as Cut, Spot, View, ids::basis},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io::Write,
    rc::Rc,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use wgpu::*;

/// Geometry sent to the GPU in one step.
const FEED: usize = 1 << 20;
/// Distance in mm that `Mat4` depths count from.
const NEAR: f32 = 2.;
/// Canvases that wait for the next picture of their size.
const SPARE: usize = 3;
/// Largest scene accepted, inflated.
const MAX_BYTES: usize = 96 << 20;

enum Model {
    Missing,
    /// The share that has arrived, if the size is known.
    Loading(Option<f32>),
    Here(Rc<Scene>),
    Failed(String),
}
struct Guide {
    url: String,
    script: Result<Rc<Script>, String>,
    model: Model,
    /// On the current device.
    gpu: Option<Rc<RefCell<SceneGpu>>>,
}

/// Where the labels of the last searched picture are, fixed to the joints that carry them.
struct Look {
    of: (u32, u32),
    spots: Vec<Spot>,
    anchors: Vec<(u32, u32, Anchor)>,
}

thread_local! {
    static GUIDES: RefCell<HashMap<u32, Guide>> = RefCell::default();
    static RENDERER: RefCell<Option<Rc<Renderer>>> = const { RefCell::new(None) };
    static SPARES: RefCell<Vec<Canvas>> = const { RefCell::new(Vec::new()) };
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
    static PIECES: Cell<Pieces> = Cell::default();
    /// A picture has been drawn with every pipeline. Drivers finish compiling at the first draw.
    static USED: Cell<bool> = const { Cell::new(false) };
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
}

pub(super) fn add(key: u32, url: String, script: &str) {
    GUIDES.with_borrow_mut(|g| {
        g.entry(key).or_insert_with(|| Guide {
            url,
            script: Script::parse(script).map(Rc::new),
            model: Model::Missing,
            gpu: None,
        });
    });
}
pub(super) fn knows(key: u32) -> bool {
    GUIDES.with_borrow(|g| g.contains_key(&key))
}
/// Everything made by the lost device goes. The scene itself is kept.
pub(super) fn forget_device() {
    RENDERER.set(None);
    SPARES.take();
    USED.set(false);
    GUIDES.with_borrow_mut(|g| g.values_mut().for_each(|g| g.gpu = None));
}

fn quality(handheld: bool) -> Quality {
    if handheld || gpu::software() { Quality::PHONE } else { Quality::DESKTOP }
}

/// Gets everything a picture of this guide needs, one piece at a time. `None`: it is all here.
pub(super) async fn ready(dev: &Device, queue: &Queue, key: u32, handheld: bool) -> Result<Option<Did>, Fault> {
    let scene = match GUIDES.with_borrow_mut(|guides| {
        // One scene at a time: they are large.
        for (_, other) in guides.iter_mut().filter(|(k, _)| **k != key) {
            (other.model, other.gpu) = (Model::Missing, None);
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
                load(key, guide.url.clone());
                Ok(Err(None))
            }
        }
    })? {
        Ok(here) => here,
        Err(share) => return Ok(Some(Did::Wait(share.map_or(Phase::Preparing, Phase::Loading)))),
    };
    let renderer = RENDERER.with_borrow_mut(|r| r.get_or_insert_with(|| Rc::new(Renderer::new(dev, queue))).clone());
    if let Some(message) = renderer.error() {
        return Err(Fault::Device(format!("a guide shader did not compile: {message}")));
    }
    let gpu = GUIDES.with_borrow_mut(|g| {
        let slot = &mut g.get_mut(&key).expect("checked above").gpu;
        // This also starts compiling the shaders the scene needs.
        slot.get_or_insert_with(|| Rc::new(RefCell::new(renderer.upload(dev, queue, &scene, &quality(handheld))))).clone()
    });
    if !gpu.borrow().ready() {
        let started = wall();
        gpu.borrow_mut().feed(queue, &scene, FEED);
        settle(queue, started).await?;
        return Ok(Some(Did::Worked(Phase::Preparing)));
    }
    if !renderer.ready() {
        let before = renderer.remaining();
        renderer.poll(dev, queue);
        if renderer.remaining() < before {
            settle(queue, wall()).await?;
            return Ok(Some(Did::Worked(Phase::Preparing)));
        }
        return Ok(Some(compiling()));
    }
    Ok(None)
}
/// The renderer has no signal for a finished pipeline, so look again soon.
fn compiling() -> Did {
    wake_in(12.);
    Did::Wait(Phase::Preparing)
}

fn from(pose: &Pose) -> Option<(usize, f32, f32)> {
    pose.from.map(|(step, t, progress)| (step as usize, t, progress))
}
fn eye(camera: &Camera, aspect: f32) -> Eye {
    let [right, up, back] = basis(camera).map(|v| v.arr());
    let half = (camera.fov.to_radians() * 0.5).tan();
    let distance = (camera.eye - camera.target).len();
    Lens { eye: camera.eye.arr(), right, up, forward: back.map(|v| -v), scale: [1. / (half * aspect), 1. / half], shift: [0.; 2], near: NEAR, distance }.eye()
}
/// Where the guide is seen from at `t` seconds into the step.
pub(super) fn camera(key: u32, pose: &Pose, t: f64, aspect: f32) -> Option<Eye> {
    thread_local! { static NOTHING: Scene = Scene::new(""); }
    let script = GUIDES.with_borrow(|g| g.get(&key).and_then(|g| g.script.clone().ok()))?;
    // Without parts and joints only the camera is left to work out.
    let frame = NOTHING.with(|scene| script.frame(scene, pose.step as usize, t as f32, from(pose)));
    Some(eye(&pose.camera(frame.camera), aspect))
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
    pub(super) fn new(dev: &Device, guide: u32, pose: &Pose, t: f64, size: [u32; 2], base: Option<Canvas>, handheld: bool, labels: bool, look: bool) -> Self {
        let [triangles, pixels] = PIECES.get().limits();
        let view = View {
            highlight: pose.highlight,
            quality: quality(handheld),
            refine: base.is_some(),
            ids: look,
            slice: Some(Cut { triangles, pixels }),
            ..Default::default()
        };
        let canvas = base.unwrap_or_else(|| {
            let spare = SPARES.with_borrow_mut(|s| s.iter().position(|c| c.size() == size).map(|i| s.remove(i)));
            spare.unwrap_or_else(|| Canvas::new(dev, size[0], size[1]))
        });
        Self { guide, pose: *pose, t, view, frame: None, job: None, canvas, map: None, labels, look, timed: USED.get() }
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
        let frame = self.frame.get_or_insert_with(|| script.frame(&scene, pose.step as usize, self.t as f32, from(pose)));
        if self.job.is_none() {
            self.view.camera = self.pose.camera(frame.camera);
            self.job = renderer.begin(dev, &gpu.borrow(), frame, &self.view, &self.canvas);
            if self.job.is_none() {
                if let Some(message) = renderer.error() {
                    return Err(Fault::Device(format!("a guide shader did not compile: {message}")));
                }
                renderer.poll(dev, queue);
                wake_in(12.);
                return Ok(Slice::Wait(Phase::Preparing));
            }
        }
        let job = self.job.as_mut().unwrap();
        let started = wall();
        let mut progress = job.progress();
        for _ in 0..PIECES.get().batch() {
            progress = job.step(dev, queue);
            if progress.finished() || progress.stopped {
                break;
            }
        }
        let ms = settle(queue, started).await?;
        if self.timed {
            let mut pieces = PIECES.get();
            pieces.observe(ms, STEP_MS);
            PIECES.set(pieces);
        }
        if progress.stopped {
            // Another picture was begun on the same renderer: start over.
            self.job = None;
            return Ok(Slice::More(ms, 0.));
        }
        if !progress.finished() {
            return Ok(Slice::More(ms, progress.done as f32 / progress.total.max(1) as f32));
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
                let before = look.take().filter(|l| l.of == of).map(|l| l.spots).unwrap_or_default();
                let spots = map.spots(&before);
                let gpu = gpu.borrow();
                let anchors = spots
                    .iter()
                    .map(|s| (s.label, s.pixels, Anchor::new(s, &self.view.camera, aspect, gpu.main_joint(s.part), &frame.joints)))
                    .collect();
                *look = Some(Look { of, spots, anchors });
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
        self.timed
    }
    /// Where the labelled structures are now, and after a new search what is under each point.
    #[allow(clippy::type_complexity)]
    pub(super) fn labels(&mut self) -> (Option<Vec<Seen>>, Option<(Vec<u16>, [u32; 2])>) {
        if !self.labels {
            return (None, None);
        }
        let grid = self.map.take().filter(|_| self.look).map(|map| (map.ids.iter().map(|id| (id >> 16) as u16).collect(), [map.width, map.height]));
        let aspect = self.aspect();
        let frame = self.frame.as_ref().expect("finished");
        let anchors = LOOK.with_borrow(|look| {
            let look = look.as_ref().filter(|l| l.of == (self.guide, self.pose.step))?;
            // Each point moves with the joint that carries it.
            Some(
                look.anchors
                    .iter()
                    .filter_map(|&(id, area, anchor)| {
                        let point = frame.joints[anchor.joint].apply(anchor.rest);
                        let (at, _) = oculum_scene::gpu::ids::project(&self.view.camera, aspect, point)?;
                        at.iter().all(|v| (0. ..=1.).contains(v)).then(|| Seen { id, at, point: point.arr(), area })
                    })
                    .collect(),
            )
        });
        (anchors, grid)
    }
}

/* ----------------------------------- loading ----------------------------------- */

fn load(key: u32, url: String) {
    spawn_local(async move {
        let mut reason = String::new();
        let mut scene = None;
        for (attempt, delay) in [0, 350, 1000].into_iter().enumerate() {
            if delay > 0 {
                crate::web::sleep(delay).await;
            }
            let path = if attempt == 0 { url.clone() } else { format!("{url}?attempt={attempt}") };
            match fetch(key, &path).await {
                Ok(found) => {
                    scene = Some(found);
                    break;
                }
                Err(error) => reason = error,
            }
        }
        GUIDES.with_borrow_mut(|g| {
            // Another guide may have taken its place meanwhile.
            if let Some(guide) = g.get_mut(&key).filter(|g| matches!(g.model, Model::Loading(_))) {
                guide.model = match scene {
                    Some(scene) => Model::Here(Rc::new(scene)),
                    None => {
                        web_sys::console::warn_1(&format!("{url}: {reason}").into());
                        Model::Failed("The 3D model could not be downloaded.".into())
                    }
                };
            }
        });
        wake();
    });
}

/// Inflates while it downloads, so a large scene is never one long task.
async fn fetch(key: u32, url: &str) -> Result<Scene, String> {
    let response = crate::web::asset_response(url, 180_000).await.ok_or("network failure")?;
    if response.status() != 200 {
        return Err(format!("HTTP {}", response.status()));
    }
    let size: Option<f64> = response.headers().get("content-length").ok().flatten().and_then(|v| v.parse().ok());
    let reader: web_sys::ReadableStreamDefaultReader =
        response.body().ok_or("missing body")?.get_reader().dyn_into().map_err(|_| "no reader")?;
    enum Sink {
        Start,
        Gzip(flate2::write::GzDecoder<Vec<u8>>),
        /// A server can announce and undo the compression itself.
        Plain(Vec<u8>),
    }
    let mut sink = Sink::Start;
    let (mut received, mut told) = (0f64, 0f64);
    loop {
        let chunk = JsFuture::from(reader.read()).await.map_err(|_| "the download stopped")?;
        let field = |name: &str| js_sys::Reflect::get(&chunk, &name.into()).map_err(|_| "the download stopped");
        if field("done")?.is_truthy() {
            break;
        }
        let bytes = js_sys::Uint8Array::new(&field("value")?).to_vec();
        received += bytes.len() as f64;
        if matches!(sink, Sink::Start) && !bytes.is_empty() {
            sink = if bytes[0] == 0x1f { Sink::Gzip(flate2::write::GzDecoder::new(vec![])) } else { Sink::Plain(vec![]) };
        }
        let length = match &mut sink {
            Sink::Start => 0,
            Sink::Gzip(out) => {
                out.write_all(&bytes).map_err(|_| "gzip failed")?;
                out.get_ref().len()
            }
            Sink::Plain(out) => {
                out.extend_from_slice(&bytes);
                out.len()
            }
        };
        if length > MAX_BYTES {
            let _ = reader.cancel();
            return Err("the scene is too large".into());
        }
        // Without compression on the way, the announced size is the size of these bytes.
        if let Some(size) = size.filter(|s| *s >= received)
            && received / size >= told + 0.02
        {
            told = received / size;
            GUIDES.with_borrow_mut(|g| {
                if let Some(Model::Loading(share)) = g.get_mut(&key).map(|g| &mut g.model) {
                    *share = Some(told as f32);
                }
            });
            wake();
        }
    }
    let raw = match sink {
        Sink::Start => return Err("empty file".into()),
        Sink::Gzip(out) => out.finish().map_err(|_| "gzip failed")?,
        Sink::Plain(out) => out,
    };
    Scene::read(&raw)
}
