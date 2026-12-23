//! The CPU preview inside the atlas. Until the stage shows its first picture, the home survey is
//! drawn by a worker of its own (`oculum-first`), with the camera of the atlas. The interface works
//! from its first frame, and turning or zooming the body works at once. Without WebGPU it goes on
//! for the whole body and its systems, unless there is a film of them.
use super::{Body, Tx, link};
use rune::{El, Pixels};
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, PartialEq)]
struct Request {
    size: [u32; 2],
    view: [f32; 8],
    layers: u32,
}

thread_local! {
    static ASKED: Cell<Option<Request>> = const { Cell::new(None) };
    static OVER: Cell<bool> = const { Cell::new(false) };
    /// When a frame was last asked for.
    static SINCE: Cell<f64> = const { Cell::new(0.) };
    /// The last preview frame.
    static FRAME: RefCell<Option<Pixels>> = const { RefCell::new(None) };
}

/// Most pixels of a preview frame: at rest and while the view moves.
const PIXELS: [f32; 2] = [1_600_000., 420_000.];

const LOOK_MS: f64 = 2_000.;

/// There is a preview, and the stage has nothing better.
pub(super) fn ready() -> bool {
    !OVER.get() && FRAME.with_borrow(Option::is_some)
}
/// Puts the preview behind the interface.
pub(super) fn layer(stage: El) -> El {
    if !ready() {
        return stage;
    }
    FRAME.with_borrow(|f| match f {
        Some(frame) => stage.pixels(frame),
        None => stage,
    })
}

/// `oculum_first::FEMALE`: which of the two bodies to draw.
const FEMALE: u32 = 1 << 31;

/// Ask for the current view. Called with the stage size.
pub(super) fn draw(b: &Body, w: f32, h: f32, scale: f32, moving: bool, visible: &[usize]) {
    if OVER.get() || link::painted() || w < 1. || h < 1. {
        return;
    }
    let mut layers = if b.variant == 1 { FEMALE } else { 0 };
    for &i in visible {
        layers |= 1 << super::catalog().parts[i].layer;
    }
    let density = scale.clamp(1., 2.).min((PIXELS[usize::from(moving)] / (w * h)).sqrt()).min(2048. / w.max(h));
    let request = Request { size: [(w * density) as u32, (h * density) as u32], view: b.camera(w, h), layers };
    if ASKED.get() != Some(request) {
        ASKED.set(Some(request));
        SINCE.set(crate::perf::now());
        if !crate::web::first_draw(request.size[0].max(1), request.size[1].max(1), request.view, layers) {
            OVER.set(true);
        }
    }
}

/// Show a finished preview frame. Ends the preview when the stage has taken over.
pub(super) fn poll(b: &mut Body, tx: &mut Tx) -> bool {
    if OVER.get() {
        return false;
    }
    if link::painted() {
        OVER.set(true);
        FRAME.set(None);
        crate::perf::mark("preview-over", 1.);
        crate::web::first_stop();
        return true;
    }
    if b.overview && b.atlas_system.is_none() && b.only.is_none()
        && let Some(pose) = crate::web::first_orbit()
    {
        b.angles = pose;
    }
    // Frames arrive without waking the app. One can be drawn while the next is asked for, so look
    // for a while after each request, and while the reader still turns the body on the boot page.
    if crate::perf::now() - SINCE.get() < LOOK_MS || !crate::web::page_revealed() {
        tx.wake_after(std::time::Duration::from_millis(16));
    }
    let Some(frame) = crate::web::first_take() else { return false };
    if frame.width == 0 || frame.rgba.len() != (frame.width * frame.height * 4) as usize {
        return false;
    }
    FRAME.with_borrow_mut(|f| f.get_or_insert_with(Pixels::new).set(frame.width, frame.height, frame.rgba));
    crate::perf::mark("first-stage", crate::perf::now());
    true
}
