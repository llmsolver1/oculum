//! Tells the progress bar of the page (apps/web/bar.js) how far the open view is, from its download
//! to its first sharp picture. The bar is an element of the page, not painted with the interface,
//! so its movement goes on while this thread is busy. The start page listens too.
use super::wire::{Part, Phase};
use std::cell::Cell;
use wasm_bindgen::JsValue;

thread_local! {
    /// Where the view that is being built wants it: its distance from the bottom, in points.
    static PLACE: Cell<Option<f32>> = const { Cell::new(None) };
    static PLACED: Cell<Option<f32>> = const { Cell::new(None) };
}
fn tell(what: &str, rest: &[JsValue]) {
    crate::web::bar(what, rest);
}
/// Another view is opened.
pub(super) fn begin() {
    tell("begin", &[]);
}
/// The view is there, or will not come. Only a sharp picture says how long the steps take.
pub(super) fn end(sharp: bool) {
    tell("end", &[sharp.into()]);
}
/// The worker says what it is doing. `soft`: a first picture is there.
pub(super) fn report(phase: Phase, part: Option<Part>, soft: bool) {
    let (step, share, done, of) = match (phase, part) {
        (_, Some(Part::Download(share, bytes))) => ("download", share, 0, bytes),
        (Phase::Loading(share), _) => ("download", share, 0, 0),
        (_, Some(Part::Upload(share))) => ("upload", share, 0, 0),
        (_, Some(Part::Shaders(done, of))) => ("shaders", done as f32 / of.max(1) as f32, done, of),
        (Phase::Drawing(share), _) => (if soft { "sharp" } else { "draw" }, share, 0, 0),
        // Nothing is known, so the bar goes on by itself.
        (Phase::Preparing, None) => return,
    };
    tell("step", &[step.into(), share.into(), done.into(), of.into()]);
}
/// The meshes of the atlas arrive without the stage's doing.
pub(super) fn arrives(share: Option<f32>) {
    if let Some(share) = share {
        report(Phase::Loading(share), None, false);
    }
}

/// The view that is being built has room for it here.
pub(super) fn place(bottom: f32) {
    PLACE.set(Some(bottom.round()));
}
pub(super) fn begin_view() {
    PLACE.set(None);
}
pub(super) fn end_view() {
    let place = PLACE.get();
    if PLACED.replace(place) != place {
        tell("place", &[place.map_or(JsValue::NULL, Into::into)]);
    }
}
