//! The stage in the render worker: both picture sources, the choice between them, and the
//! clock of the display.
use super::{
    jobs::Id,
    live, reel,
    source::{Adapter, Bridge, Chooser, Cover, Kind, PictureSource},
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
    chooser: Chooser,
    chosen: Option<Kind>,
    bridge: Bridge,
    cover: Cover,
    /// The page knows that this view is shown by a film, or cannot be shown.
    told: Id,
    /// When the page was last told so, and about which subject.
    news: (u64, f64),
}
thread_local! {
    static STAGE: RefCell<Stage> = RefCell::default();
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
    STAGE.with_borrow_mut(|s| s.chooser.adapter = adapter);
    choose(false);
}
pub(super) fn measured(late: bool) {
    STAGE.with_borrow_mut(|s| s.chooser.measured(late, wall()));
    choose(false);
}

/// Decides which source is on, and tells both. `new`: the view has changed.
fn choose(new: bool) {
    let now = wall();
    let failed = STAGE.with_borrow_mut(|s| {
        let show = s.show.clone()?;
        let weak = matches!(s.chooser.adapter, Adapter::None | Adapter::Software);
        // While it is not known whether there is a film, a weak device waits for the answer.
        let film = reel::with(|r| {
            r.ask(&show);
            r.has(&show)
        });
        let film = film.unwrap_or(Some(false)).unwrap_or(weak);
        let chosen = s.chooser.choose(film, now);
        if new || s.chosen != Some(chosen) {
            if s.chosen != Some(chosen) {
                crate::perf::mark("stage-source", if chosen == Kind::Live { 0. } else { 1. });
            }
            s.chosen = Some(chosen);
            live::with(|l| l.show(&show, chosen == Kind::Live, now));
            reel::with(|r| r.show(&show, chosen == Kind::Film, now));
        }
        // Without WebGPU and without a film there is nothing to show.
        let nothing = s.chooser.adapter == Adapter::None && !film && s.told != show.id;
        nothing.then(|| {
            s.told = show.id;
            show.id
        })
    });
    if let Some(id) = failed {
        let message = "This 3D view needs a browser with WebGPU.".into();
        tell(&FromWorker::Failed { id, message, fatal: false }, &[]);
    }
    repaint();
}
/// The live source is chosen, so it may draw.
pub(super) fn is_live() -> bool {
    STAGE.with_borrow(|s| s.show.is_some() && s.chosen == Some(Kind::Live))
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
    let mut bridging = false;
    let Some((chosen, opacity)) = STAGE.with_borrow_mut(|s| {
        let show = s.show.clone()?;
        let chosen = s.chosen?;
        let ready = [live::with(|l| l.ready(now)), reel::with(|r| r.ready(now)).unwrap_or(false)];
        let live_shown = s.chooser.shows_live(ready[0], ready[1]);
        let most = if chosen == Kind::Film { usize::MAX } else { s.bridge.step(live_shown, now) };
        reel::with(|r| r.load(most));
        // A film that is not needed any more stays until the live picture is there.
        let film_ready = ready[1] && (most > 0 || !live_shown && s.cover.visible());
        let opacity = s.cover.step(chosen, live_shown, film_ready, now);
        if opacity <= 0. && most == 0 {
            reel::with(reel::Reel::forget);
        }
        bridging = chosen == Kind::Live && !live_shown && reel::with(|r| r.has(&show)).flatten() == Some(true);
        // Often enough while the reader turns it, but not for every display frame.
        let due = s.news.0 != show.subject || now - s.news.1 > 200.;
        if opacity >= 1. && s.told != show.id && ready[1] && due {
            s.told = show.id;
            s.news = (show.subject, now);
            // The page stops waiting. A film has no labels.
            tell(&FromWorker::Shown { id: show.id, news: News { t: show.clock.time(now), ..Default::default() } }, &[]);
        }
        Some((chosen, opacity))
    }) else {
        return false;
    };
    let mut again = bridging || STAGE.with_borrow(|s| s.cover.changing());
    if opacity < 1. {
        again |= live::with(|l| l.paint(1., now));
    }
    if opacity > 0. || chosen == Kind::Film {
        again |= reel::with(|r| r.paint(opacity, now)).unwrap_or(false);
    } else {
        reel::with(|r| r.paint(0., now));
    }
    again
}
