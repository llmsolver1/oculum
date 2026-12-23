//! The atlas without a GPU: the renderer of `oculum-soft` in the render worker, for browsers
//! without WebGPU or with a GPU that is only simulated. Such a GPU draws on the thread that also
//! puts the page on the screen, so that every picture of it would stop the interface.
//!
//! While the reader turns the body, small pictures follow. Once the view rests, a large one is
//! drawn from the full models and smoothed over four samples. All in short steps, with the
//! worker's messages in between. Pictures go to the 2D canvas that films use (see `reel`).
use super::{
    gpu,
    jobs::Id,
    quality, reproject, stage,
    wire::*,
    worker::{Did, tell, wall},
};
use js_sys::Uint16Array;
use oculum_soft::{Job, Pack, Painter, Span, blend};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
use wasm_bindgen::{Clamped, JsCast, JsValue};
use web_sys::{ImageData, OffscreenCanvas, OffscreenCanvasRenderingContext2d};

/// Work between two looks at the messages, in ms.
const STEP: f64 = 10.;
/// A picture that follows the hand may take this long. Its size is chosen for that.
const FOLLOW: f64 = 70.;
/// The view has come to rest after this long.
const REST: f64 = 160.;
const SAMPLES: u32 = 4;
/// Pixels of a large picture, and the fewest of a small one.
const MOST: [f32; 2] = [2.6e6, 1.4e6];
const LEAST: f32 = 60_000.;

struct Run {
    painter: Painter,
    show: Rc<Show>,
    /// Large, from the full models.
    fine: bool,
    ms: f64,
}
/// The picture on the canvas, scaled to the stage.
struct Shown {
    canvas: OffscreenCanvas,
    show: Rc<Show>,
}
#[derive(Default)]
struct Cpu {
    packs: HashMap<usize, Pack>,
    show: Option<Rc<Show>>,
    /// When the view changed, and whether it has a small and a large picture and how many samples.
    changed: f64,
    quick: bool,
    samples: u32,
    sum: Vec<u8>,
    run: Option<Run>,
    shown: Option<Shown>,
    /// Pixels a small picture may have.
    pace: f32,
    /// The canvas needs the picture again.
    fresh: bool,
    told: Id,
    failed: Id,
}
thread_local! {
    static CPU: RefCell<Cpu> = RefCell::default();
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// The atlas is drawn here from now on: there is no GPU, or only a simulated one.
pub(super) fn start() {
    ON.set(true);
}
pub(super) fn on() -> bool {
    ON.get()
}
/// Views that are drawn here.
pub(super) fn draws(show: &Show) -> bool {
    on() && matches!(show.scene, Scene::Body(_))
}
pub(super) fn packs() -> u64 {
    CPU.with_borrow(|c| c.packs.keys().fold(0, |m, slot| m | 1 << slot))
}
pub(super) fn keep(slot: usize, pack: Pack) {
    CPU.with_borrow_mut(|c| {
        c.packs.insert(slot, pack);
        // The large picture may use it.
        c.samples = 0;
        if c.run.as_ref().is_some_and(|r| r.fine) {
            c.run = None;
        }
    });
}
pub(super) fn forget(slot: usize) {
    CPU.with_borrow_mut(|c| c.packs.remove(&slot));
}

pub(super) fn show(show: &Rc<Show>) {
    CPU.with_borrow_mut(|c| {
        let same = c.show.as_ref().is_some_and(|old| {
            old.size == show.size
                && old.subject == show.subject
                && matches!((&old.scene, &show.scene), (Scene::Body(a), Scene::Body(b)) if a == b)
        });
        c.show = Some(show.clone());
        if same {
            return;
        }
        (c.changed, c.quick, c.samples) = (wall(), false, 0);
        // A small picture is finished even if the view has moved on; or none ever would be.
        if c.run.as_ref().is_some_and(|r| r.fine) {
            c.run = None;
        }
    });
    super::worker::wake();
}
pub(super) fn hide() {
    CPU.with_borrow_mut(|c| (c.show, c.run) = (None, None));
}
pub(super) fn ready() -> bool {
    CPU.with_borrow(|c| {
        let subject = c.show.as_ref().map(|s| s.subject);
        c.shown.as_ref().is_some_and(|s| Some(s.show.subject) == subject)
    })
}

/// The part of the work for one picture that can go on now.
pub(super) async fn step() -> Result<Did, (Id, String)> {
    if !on() || stage::hidden() {
        return Ok(Did::Nothing);
    }
    let Some(show) = CPU.with_borrow(|c| c.show.clone()) else { return Ok(Did::Nothing) };
    let Scene::Body(job) = &show.scene else { return Ok(Did::Nothing) };
    gpu::hand_over();
    if CPU.with_borrow(|c| c.run.is_none()) {
        let now = wall();
        let next = CPU.with_borrow(|c| {
            let fine = c.quick;
            if fine && c.samples >= SAMPLES {
                return Err(Did::Nothing);
            }
            if fine && now - c.changed < REST {
                return Err(Did::Later(REST - (now - c.changed)));
            }
            let sample = if fine { c.samples + 1 } else { 1 };
            let stage = show.size[0] as f32 * show.size[1] as f32;
            let pixels = if fine { MOST[usize::from(show.handheld)] } else { if c.pace <= 0. { 250_000. } else { c.pace }.max(LEAST) };
            let side = (pixels / stage).sqrt().min(1.);
            let size = show.size.map(|v| ((v as f32 * side) as usize).max(1));
            Ok((size, fine, sample))
        });
        let (size, fine, sample) = match next {
            Ok(next) => next,
            Err(did) => return Ok(did),
        };
        let painter = match plan(job, size, fine, sample) {
            Some(painter) => painter,
            None => {
                // Not one of its models is here.
                return match gpu::missing(job) {
                    Some(message) if CPU.with_borrow_mut(|c| std::mem::replace(&mut c.failed, show.id)) != show.id => Err((show.id, message)),
                    _ => Ok(Did::Wait(Phase::Preparing)),
                };
            }
        };
        CPU.with_borrow_mut(|c| c.run = Some(Run { painter, show: show.clone(), fine, ms: 0. }));
    }
    let began = wall();
    let done = CPU.with_borrow_mut(|c| {
        let Cpu { packs, run, .. } = c;
        let run = run.as_mut()?;
        let share = run.painter.step(|slot| packs.get(&slot), || wall() - began > STEP);
        run.ms += wall() - began;
        (share >= 1.).then_some(())
    });
    if done.is_some() {
        finish();
    }
    // Messages and display frames come between two steps.
    crate::web::breathe().await;
    Ok(Did::Worked(Phase::Preparing))
}

/// What to draw for a job. `None`: none of its models has arrived.
fn plan(job: &BodyJob, size: [usize; 2], fine: bool, sample: u32) -> Option<Painter> {
    let (colors, slope) = gpu::words(job);
    let mut view = job.view;
    view[14] = if fine { 1. } else { 0. };
    let spans: Vec<Span> = gpu::spans(job, &colors, fine);
    if spans.is_empty() && job.choice.mask != 0 {
        return None;
    }
    let shift = if fine { reproject::jitter(sample) } else { [0.; 2] };
    let job = Job {
        size,
        view,
        mood: job.choice.mood,
        slope,
        colors,
        dimmed: { let mut d = job.choice.dimmed.clone(); d.sort_unstable(); d },
        vignette: job.vignette,
        contrast: job.contrast,
        irises: irises(job),
        cutout: job.cutout,
        shift,
        sample,
    };
    Some(Painter::new(job, spans))
}
/// Corneas of an intact eye, through which the iris is seen, as in `gpu::Studio::plan`.
fn irises(job: &BodyJob) -> Vec<(usize, [f32; 4])> {
    if job.view[8] != 0. || job.view[11] != 0. {
        return vec![];
    }
    let parts = &super::catalog().parts;
    let side = |i: usize| parts[i].bounds[0][0].signum();
    let seen = |i: usize| super::material::group("sensory:iris").iter().any(|&iris| job.choice.colors[iris + 1] == 0x916337 && side(iris) == side(i));
    let corneas = super::material::group("sensory:cornea").iter().filter(|&&i| job.choice.colors[i + 1] == 0x9caeb3 && seen(i));
    corneas
        .map(|&i| {
            let [lo, hi] = parts[i].bounds;
            (i + 1, [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, 1. / (hi[0] - lo[0]).max(1e-6), 1. / (hi[1] - lo[1]).max(1e-6)])
        })
        .collect()
}
/// The spans of the packs that are here, by pack: for [`gpu::spans`].
pub(super) fn draws_of(slot: usize, mut each: impl FnMut(usize, std::ops::Range<u32>)) {
    CPU.with_borrow(|c| {
        if let Some(pack) = c.packs.get(&slot) {
            pack.layout.draws.iter().for_each(|(part, range)| each(*part, range.clone()));
        }
    });
}

fn finish() {
    let news = CPU.with_borrow_mut(|c| {
        let Run { painter, show, fine, ms } = c.run.take()?;
        let [w, h] = painter.job.size;
        let sample = painter.job.sample;
        let now = c.show.clone()?;
        let current = Rc::ptr_eq(&show, &now) || matches!((&show.scene, &now.scene), (Scene::Body(a), Scene::Body(b)) if a == b) && show.size == now.size;
        if fine {
            blend(&mut c.sum, &painter.rgba, sample);
            c.samples = sample;
        } else {
            // The next one takes about as long as it may.
            let fit = (w * h) as f32 * (FOLLOW / ms.max(1.)).clamp(0.5, 2.) as f32;
            c.pace = fit.clamp(LEAST, 700_000.);
            c.quick = current;
        }
        let pixels = if fine { &c.sum } else { &painter.rgba };
        let old = c.shown.take().map(|s| s.canvas).filter(|o| [o.width() as usize, o.height() as usize] == [w, h]);
        let canvas = old.or_else(|| OffscreenCanvas::new(w as u32, h as u32).ok())?;
        let context: OffscreenCanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
        let data = ImageData::new_with_u8_clamped_array_and_sh(Clamped(pixels), w as u32, h as u32).ok()?;
        context.put_image_data(&data, 0., 0.).ok()?;
        c.shown = Some(Shown { canvas, show: show.clone() });
        c.fresh = true;
        // The page wants the first picture of a view, and the grid for taps of a sharp one.
        let first = c.told != show.id;
        let grid = match &show.scene {
            Scene::Body(job) => job.ids.filter(|_| current && (fine && sample == 1 || first)).map(|size| (painter.ids(size), size)),
            _ => None,
        };
        (first || grid.is_some()).then(|| {
            c.told = show.id;
            (show.id, grid, (w * h) as f32, sample, show.clock.time(wall()), ms as f32)
        })
    });
    // This renderer shows its last picture as it is, and nothing in it moves.
    let stage = CPU.with_borrow(|c| {
        let show = &c.shown.as_ref()?.show;
        let Scene::Body(job) = &show.scene else { return None };
        let v = &job.view;
        let eye = super::reproject::body([v[0], v[1], v[2], v[3], v[4], v[5], v[12], v[13]], v[6]).matrix.0;
        Some(Stage { id: show.id, t: 0., moves: 0, eye })
    });
    if let Some((id, grid, pixels, samples, t, ms)) = news {
        let mut parts: Vec<JsValue> = vec![];
        let ids = grid.map(|(ids, size)| {
            parts.push(Uint16Array::from(ids.as_slice()).buffer().into());
            size
        });
        tell(&FromWorker::Shown { id, news: News { t, ids, anchors: None, pixels, sharp: true, samples, gpu_ms: Some(ms) } }, &parts);
    }
    if let Some(stage) = stage {
        tell(&FromWorker::Stage(stage), &[]);
    }
    stage::repaint();
}

/// Puts the picture on the canvas of the film source. Returns whether something was drawn.
pub(super) fn paint(to: &OffscreenCanvas, context: &OffscreenCanvasRenderingContext2d, size: [u32; 2]) {
    CPU.with_borrow_mut(|c| {
        let Some(shown) = &c.shown else { return };
        if [to.width(), to.height()] != size {
            to.set_width(size[0]);
            to.set_height(size[1]);
        } else if !std::mem::take(&mut c.fresh) {
            return;
        }
        c.fresh = false;
        context.set_global_alpha(1.);
        let [w, h] = size.map(f64::from);
        let _ = context.draw_image_with_offscreen_canvas_and_dw_and_dh(&shown.canvas, 0., 0., w, h);
    });
}

/// A small picture for a list, with a transparent background.
pub(super) async fn thumb(job: &BodyJob) -> Option<Vec<u8>> {
    gpu::hand_over();
    let size = [job.width as usize, job.height as usize].map(|v| v.min(quality::MAX_SIDE as usize));
    // Twice as large and then averaged: smooth edges for one pass over the triangles.
    let mut painter = plan(job, size.map(|v| v * 2), false, 1)?;
    loop {
        // The view goes first: a list has many of these.
        match step().await {
            Ok(Did::Worked(_)) => continue,
            Ok(_) => {}
            Err((id, message)) => tell(&FromWorker::Failed { id, message, fatal: false }, &[]),
        }
        let began = wall();
        let share = CPU.with_borrow(|c| painter.step(|slot| c.packs.get(&slot), || wall() - began > STEP));
        if share >= 1. {
            return Some(halve(&painter.rgba, size));
        }
        crate::web::breathe().await;
    }
}
/// Averages four pixels each, by how opaque they are.
fn halve(from: &[u8], [w, h]: [usize; 2]) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let at = (y * 2 * w * 2 + x * 2) * 4;
            let four = [at, at + 4, at + w * 8, at + w * 8 + 4].map(|i| &from[i..i + 4]);
            let alpha: u32 = four.iter().map(|p| u32::from(p[3])).sum();
            for i in 0..3 {
                let sum: u32 = four.iter().map(|p| u32::from(p[i]) * u32::from(p[3])).sum();
                out.push(sum.checked_div(alpha).unwrap_or(0) as u8);
            }
            out.push((alpha / 4) as u8);
        }
    }
    out
}
