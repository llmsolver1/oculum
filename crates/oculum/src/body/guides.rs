//! Mesh guides in the render worker: fetch a scene, upload it piece by piece, draw its moments
//! with `oculum_scene::gpu`.
use super::{
    gpu,
    reproject::Eye,
    screen::Picture,
    tiles::{Load, Pieces},
    wire::*,
    worker::{Did, Fault, Slice, settle, step_ms, wake, wake_in, wall},
};
use oculum_scene::{
    Frame, Scene, Script,
    gpu::{Anchor, Canvas, IdMap, Job, Quality, Renderer, SceneGpu, Slice as Cut, View},
};
use oculum_stage::guide::{NEAR, eye};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
use wasm_bindgen_futures::spawn_local;
use wgpu::*;

/// Geometry sent to the GPU in one step.
const FEED: usize = 1 << 20;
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
    anchors: Vec<(u32, u32, Anchor)>,
}

thread_local! {
    static GUIDES: RefCell<HashMap<u32, Guide>> = RefCell::default();
    static RENDERER: RefCell<Option<Rc<Renderer>>> = const { RefCell::new(None) };
    static SPARES: RefCell<Vec<Canvas>> = const { RefCell::new(Vec::new()) };
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
    static PIECES: RefCell<Pieces> = RefCell::default();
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
    pub(super) fn new(dev: &Device, guide: u32, pose: &Pose, t: f64, size: [u32; 2], base: Option<Canvas>, handheld: bool, labels: bool, look: bool) -> Self {
        let [triangles, pixels] = PIECES.with_borrow(|p| p.limits(step_ms()));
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
        let frame = self.frame.get_or_insert_with(|| script.frame(&scene, pose.step as usize, self.t as f32, pose.from()));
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
        let next = job.pieces().map(|p| Load { pass: p.pass, triangles: p.triangles, pixels: p.pixels * p.samples.max(1) });
        let loads: Vec<Load> = next.take(64).collect();
        let count = PIECES.with_borrow(|p| p.batch(loads.iter().copied(), step_ms()));
        for _ in 0..count {
            progress = job.step(dev, queue);
            if progress.finished() || progress.stopped {
                break;
            }
        }
        let ms = settle(queue, started).await?;
        if self.timed {
            PIECES.with_borrow_mut(|p| p.observe(&loads[..count.min(loads.len())], ms));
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
                let before = look.take().filter(|l| l.of == of).map(|l| l.anchors).unwrap_or_default();
                let gpu = gpu.borrow();
                let anchors = map
                    .spots(&[])
                    .iter()
                    .map(|s| {
                        // A label stays on its place on the structure for as long as that can be seen.
                        let old = before.iter().find(|a| a.0 == s.label).map(|a| a.2);
                        let kept = old.filter(|a| a.place(&self.view.camera, aspect, &frame.joints).is_some_and(|(at, depth)| map.shows(s.label, at, depth)));
                        (s.label, s.pixels, kept.unwrap_or_else(|| Anchor::new(s, &self.view.camera, aspect, gpu.main_joint(s.part), &frame.joints)))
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
        self.timed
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
        let share = Cell::new(0.);
        let scene = crate::web::load_with(&url, "gzip", move |loaded| {
            if loaded < share.get() + 0.02 {
                return;
            }
            share.set(loaded);
            GUIDES.with_borrow_mut(|g| {
                if let Some(Model::Loading(share)) = g.get_mut(&key).map(|g| &mut g.model) {
                    *share = Some(loaded as f32);
                }
            });
            wake();
        })
        .await
        .and_then(|raw| if raw.length() as usize > MAX_BYTES { Err("the scene is too large".into()) } else { Scene::read(&raw.to_vec()) });
        GUIDES.with_borrow_mut(|g| {
            // Another guide may have taken its place meanwhile.
            if let Some(guide) = g.get_mut(&key).filter(|g| matches!(g.model, Model::Loading(_))) {
                guide.model = match scene {
                    Ok(scene) => Model::Here(Rc::new(scene)),
                    Err(reason) => {
                        web_sys::console::warn_1(&format!("{url}: {reason}").into());
                        Model::Failed("The 3D model could not be downloaded.".into())
                    }
                };
            }
        });
        wake();
    });
}
