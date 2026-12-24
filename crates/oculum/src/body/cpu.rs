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
/// A new view waits this long (ms) for a picture half as fine as the screen. The one before it stays.
const PATIENCE: f32 = 800.;
/// The new picture fades in, in ms.
const FADE: f64 = 200.;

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
    /// A model has come since the large picture was begun.
    stale: bool,
    sum: Vec<u8>,
    run: Option<Run>,
    shown: Option<Shown>,
    /// The picture before, from the same camera, and since when it goes.
    before: Option<(OffscreenCanvas, f64)>,
    /// Pixels a small picture may have.
    pace: f32,
    /// ms of the last picture, and its pixels.
    last: (f32, f32),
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
/// What the performance report says where the processor draws.
pub(super) fn describe(facts: &mut Facts) {
    if !on() {
        return;
    }
    CPU.with_borrow(|c| {
        facts.processor = Some(c.last.0);
        facts.picture = [c.last.1 / 1e3, c.samples as f32];
        if let Some(show) = &c.show {
            (facts.stage, facts.points, facts.scene) = (show.size, show.points, "atlas".into());
        }
    });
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
        // The large picture may use it. The first one is finished all the same: models arrive one after
        // the other, and each would start it again.
        if c.samples == 0 {
            c.stale = true;
        } else {
            c.samples = 0;
            if c.run.as_ref().is_some_and(|r| r.fine) {
                c.run = None;
            }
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
            // The page still covers the very first picture (its own is sharp), so that one is large at once.
            let first = c.shown.is_none() && !show.hand;
            let fine = c.quick || first;
            if fine && c.samples >= SAMPLES {
                return Err(Did::Nothing);
            }
            if !first && fine && now - c.changed < REST {
                return Err(Did::Later(REST - (now - c.changed)));
            }
            let sample = if fine { c.samples + 1 } else { 1 };
            let stage = show.size[0] as f32 * show.size[1] as f32;
            // Nobody moves the view: the picture before can wait for one that is half as fine as the screen.
            let half = stage * 0.25;
            let soon = c.pace <= 0. || FOLLOW as f32 * half / c.pace < PATIENCE;
            let quick = if c.pace <= 0. { 250_000. } else { c.pace }.max(LEAST);
            let pixels = if fine { MOST[usize::from(show.handheld)] } else if !show.hand && !show.busy && soon { quick.max(half) } else { quick };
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
        CPU.with_borrow_mut(|c| {
            c.stale = false;
            c.run = Some(Run { painter, show: show.clone(), fine, ms: 0. });
        });
    }
    let began = wall();
    let share = CPU.with_borrow_mut(|c| {
        let Cpu { packs, run, .. } = c;
        let run = run.as_mut()?;
        let share = run.painter.step(|slot| packs.get(&slot), || wall() - began > STEP);
        run.ms += wall() - began;
        // The page listens only while it waits for a sharp picture.
        if c.samples == 0 {
            super::worker::tell_progress(show.id, Phase::Drawing(share), None);
        }
        Some(share)
    });
    if share.is_some_and(|s| s >= 1.) {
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
        irises: if job.view[8] == 0. && job.view[11] == 0. { super::material::irises(&job.choice.colors) } else { vec![] },
        cutout: false,
        veil: false,
        shift,
        sample,
    };
    Some(Painter::new(job, spans))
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
        c.last = (ms as f32, (w * h) as f32);
        if fine {
            blend(&mut c.sum, &painter.rgba, sample);
            // A model has come since it was begun: once more, with it.
            c.samples = if std::mem::take(&mut c.stale) { 0 } else { sample };
            // Finer than a small one, so none has to follow.
            c.quick |= current;
        } else {
            // The next one takes about as long as it may.
            let fit = (w * h) as f32 * (FOLLOW / ms.max(1.)).clamp(0.5, 2.) as f32;
            c.pace = fit.clamp(LEAST, 700_000.);
            c.quick = current;
        }
        let pixels = if fine { &c.sum } else { &painter.rgba };
        // A browser enlarges single pixels to blocks with soft edges. This leaves it a factor of two at most.
        let stage = show.size.map(|v| v as usize);
        let sharp = fine || w * h * 4 >= stage[0] * stage[1];
        let large = (w * 3 < stage[0] * 2).then(|| {
            let to = stage.map(|v| v.div_ceil(2).max(1));
            (oculum_stage::enlarge::smooth(pixels, [w, h], to), to)
        });
        let (pixels, [w, h]) = large.as_ref().map_or((pixels, [w, h]), |(p, to)| (p, *to));
        let old = c.shown.take();
        // Another selection of the same body, or the first large picture of this one.
        let fades = old.as_ref().is_some_and(|o| {
            let same = matches!((&o.show.scene, &show.scene), (Scene::Body(a), Scene::Body(b)) if a.view[..8] == b.view[..8]) && o.show.size == show.size;
            same && !show.calm && (o.show.subject != show.subject || fine && sample == 1)
        });
        let mut old = old.map(|s| s.canvas);
        if fades {
            c.before = old.take().map(|o| (o, wall()));
        }
        let canvas = old.filter(|o| [o.width() as usize, o.height() as usize] == [w, h]).or_else(|| OffscreenCanvas::new(w as u32, h as u32).ok())?;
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
            (show.id, grid, painter.job.size.iter().product::<usize>() as f32, sharp, sample, show.clock.time(wall()), ms as f32)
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
    if let Some((id, grid, pixels, sharp, samples, t, ms)) = news {
        let mut parts: Vec<JsValue> = vec![];
        let ids = grid.map(|(ids, size)| {
            parts.push(Uint16Array::from(ids.as_slice()).buffer().into());
            size
        });
        tell(&FromWorker::Shown { id, news: News { t, ids, anchors: None, pixels, sharp, samples, gpu_ms: Some(ms) } }, &parts);
    }
    if let Some(stage) = stage {
        tell(&FromWorker::Stage(stage), &[]);
    }
    stage::repaint();
}

/// Puts the picture on the canvas of the film source. Returns whether the next frame looks different.
pub(super) fn paint(to: &OffscreenCanvas, context: &OffscreenCanvasRenderingContext2d, size: [u32; 2]) -> bool {
    CPU.with_borrow_mut(|c| {
        let Some(shown) = &c.shown else { return false };
        let fade = c.before.as_ref().map(|(_, since)| (wall() - since) / FADE).filter(|t| *t < 1.);
        if [to.width(), to.height()] != size {
            to.set_width(size[0]);
            to.set_height(size[1]);
        } else if !std::mem::take(&mut c.fresh) && c.before.is_none() {
            return false;
        }
        c.fresh = false;
        let [w, h] = size.map(f64::from);
        context.set_global_alpha(1.);
        if let (Some(t), Some((before, _))) = (fade, &c.before) {
            let _ = context.draw_image_with_offscreen_canvas_and_dw_and_dh(before, 0., 0., w, h);
            context.set_global_alpha(t.max(0.));
        } else {
            c.before = None;
        }
        let _ = context.draw_image_with_offscreen_canvas_and_dw_and_dh(&shown.canvas, 0., 0., w, h);
        context.set_global_alpha(1.);
        fade.is_some()
    })
}
