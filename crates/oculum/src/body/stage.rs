//! The stage in the render worker: both picture sources, the choice between them, and the
//! clock of the display.
use super::{
    cpu, gpu,
    jobs::Id,
    live, reel,
    source::{Adapter, Director, Kind, PictureSource},
    wire::*,
    worker::{run, tell, wall},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::OffscreenCanvas;

/// A page that shows no frames for this long is hidden.
const HIDDEN: f64 = 1_000.;

#[derive(Default)]
struct Stage {
    show: Option<Rc<Show>>,
    director: Director,
    /// The page knows that this view is shown by a film, or cannot be shown.
    told: Id,
    /// When the page was last told so, and about which subject.
    news: (u64, f64),
}
thread_local! {
    static STAGE: RefCell<Stage> = RefCell::default();
    /// Something has been painted, and the page has been told so.
    static PAINTED: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    /// A display frame has been asked for, at this time.
    static FRAME: Cell<Option<f64>> = const { Cell::new(None) };
}

/// The page hands over the two canvases, the live one first.
pub(super) fn open(canvases: impl Iterator<Item = OffscreenCanvas>) {
    let mut canvases = canvases;
    if let Some(canvas) = canvases.next() {
        live::canvas(canvas);
    }
    if let Some(canvas) = canvases.next() {
        reel::open(canvas);
    }
}
pub(super) fn show(show: Show) {
    let show = Rc::new(show);
    STAGE.with_borrow_mut(|s| s.show = Some(show));
    choose(true);
}
pub(super) fn hide() {
    STAGE.with_borrow_mut(|s| s.show = None);
    live::hide();
    cpu::hide();
    gpu::allow(false);
}
pub(super) fn retry() {
    live::retry();
    reel::with(reel::Reel::retry);
    choose(true);
}
/// Something for the film source has been loaded.
pub(super) fn arrived() {
    choose(false);
    run();
}
/// What the browser offers has become known.
pub(super) fn adapter(adapter: Adapter) {
    STAGE.with_borrow_mut(|s| s.director.chooser.adapter = adapter);
    choose(false);
}
pub(super) fn measured(late: bool) {
    STAGE.with_borrow_mut(|s| s.director.chooser.measured(late, wall()));
    choose(false);
}

/// Decides which source is on, and tells both. `new`: the view has changed.
fn choose(new: bool) {
    let now = wall();
    let failed = STAGE.with_borrow_mut(|s| {
        let show = s.show.clone()?;
        let film = reel::with(|r| {
            r.ask(&show);
            r.has(&show)
        });
        let film = film.unwrap_or(Some(false));
        let slow = show.slow && !cpu::draws(&show);
        s.director.chooser.allowed = slow;
        gpu::allow(slow);
        let (chosen, changed) = s.director.choose(film, now);
        if changed {
            crate::perf::mark("stage-source", if chosen == Kind::Live { 0. } else { 1. });
        }
        if new || changed {
            live::with(|l| l.show(&show, chosen == Kind::Live, now));
            if cpu::draws(&show) { cpu::show(&show) } else { cpu::hide() }
            reel::with(|r| r.show(&show, chosen == Kind::Film, now));
        }
        // Without a GPU and without a film there is nothing to show.
        let adapter = s.director.chooser.adapter;
        let nothing = chosen == Kind::Film && film == Some(false) && s.told != show.id;
        nothing.then(|| {
            s.told = show.id;
            (show.id, adapter)
        })
    });
    if let Some((id, Adapter::Software)) = failed {
        tell(&FromWorker::Slow { id }, &[]);
    } else if let Some((id, _)) = failed {
        let message = "This 3D view needs a browser with WebGPU.".into();
        tell(&FromWorker::Failed { id, message, fatal: false }, &[]);
    }
    repaint();
}
/// The live source is chosen, so it may draw.
pub(super) fn is_live() -> bool {
    STAGE.with_borrow(|s| s.show.is_some() && s.director.chosen() == Some(Kind::Live))
}

/* ------------------------------- the display's clock ---------------------------- */

/// Draws the stage with the next display frame.
pub(super) fn repaint() {
    if FRAME.get().is_some() || STAGE.with_borrow(|s| s.show.is_none()) {
        return;
    }
    thread_local! {
        static TICK: Closure<dyn FnMut()> = Closure::new(|| {
            let slept = FRAME.take().is_some_and(|at| wall() - at > HIDDEN);
            // The frame before has been handed over by now.
            if PAINTED.get() == (true, false) {
                PAINTED.set((true, true));
                tell(&FromWorker::Painted, &[]);
            }
            if paint(wall()) {
                repaint();
            }
            if slept {
                run();
            }
        });
    }
    FRAME.set(Some(wall()));
    TICK.with(|tick| crate::web::next_frame(tick.as_ref().unchecked_ref()));
}
/// The browser gives no display frames: the tab is in the background.
pub(super) fn hidden() -> bool {
    FRAME.get().is_some_and(|at| wall() - at > HIDDEN)
}

/// Returns whether the next display frame will look different by itself.
fn paint(now: f64) -> bool {
    let shown = STAGE.with_borrow_mut(|s| {
        let show = s.show.clone()?;
        let ready = [live::with(|l| l.ready(now)), reel::with(|r| r.ready(now)).unwrap_or(false)];
        let film = reel::with(|r| r.has(&show)).flatten() == Some(true);
        let shown = s.director.frame(ready, film, now)?;
        // Often enough while the reader turns it, but not for every display frame.
        let due = s.news.0 != show.subject || now - s.news.1 > 200.;
        if shown.film >= 1. && s.told != show.id && ready[1] && due {
            s.told = show.id;
            s.news = (show.subject, now);
            // The page stops waiting. A film has no labels.
            tell(&FromWorker::Shown { id: show.id, news: News { t: show.clock.time(now), sharp: true, ..Default::default() } }, &[]);
        }
        Some((shown, ready[0] || ready[1]))
    });
    let Some((shown, ready)) = shown else { return false };
    let (painted, told) = PAINTED.get();
    PAINTED.set((painted || ready, told));
    let mut again = shown.changing || ready && !told;
    if shown.film < 1. {
        again |= live::with(|l| l.paint(1., now));
    }
    reel::with(|r| {
        r.load(shown.load);
        if shown.forget {
            r.forget();
        }
        let moves = r.paint(shown.film, now);
        again |= moves && (shown.film > 0. || shown.chosen == Kind::Film);
    });
    again
}
