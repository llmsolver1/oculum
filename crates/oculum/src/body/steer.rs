//! Turning, panning and zooming without a frame of the interface. The picture is on a canvas of its
//! own that the worker draws on. While nothing of the interface hangs on the camera, a movement is
//! only a small message to the worker: the handler sends it and tells Rune that the view reads
//! nothing of what it changed (`Tx::live_only`). One view follows when the movement has ended.
//! Labels go with the picture without a view as well: they hang on live values.
use super::*;
use std::cell::Cell;

thread_local! {
    /// Size of the stage in points and pixels per point, from the last view.
    static STAGE: Cell<Option<([f32; 2], f32)>> = const { Cell::new(None) };
    /// The view has not seen the camera of now.
    static UNSEEN: Cell<bool> = const { Cell::new(false) };
    /// The picture on the stage, as the worker says. Names go by it, not by the clock and the camera
    /// of the page: those can be ahead of it.
    static SHOWN: Cell<Option<wire::Stage>> = const { Cell::new(None) };
    /// The worker has told something about the picture that names hang on.
    static NEWS: Cell<bool> = const { Cell::new(false) };
}

/// A view of the stage is built: it shows everything as it is now.
pub(super) fn viewed(size: [f32; 2], density: f32) {
    STAGE.set(Some((size, density)));
    UNSEEN.set(false);
}
/// How far a press may travel and still be a tap, in points. A fingertip rolls more than a mouse.
pub(super) fn reach(d: &rune::Drag) -> f32 {
    if d.touch() { 8. } else { 3. }
}
pub(super) fn tap(d: &rune::Drag) -> bool {
    d.dx.abs() + d.dy.abs() <= reach(d)
}

/// Movements go past the interface at the moment.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn active() -> bool {
    UNSEEN.get()
}

/// Whether nothing of the interface depends on the camera. Ask before the movement is applied: what
/// it takes off the screen, such as a name beside the pointer, needs a view.
pub(super) fn free(s: &AppState) -> bool {
    let (b, z) = (&s.body, &s.body.zoom);
    // A name beside the pointer or on a lit structure. With labels on there is none of the two.
    let names = !s.ui.atlas_labels && (b.hover.is_some() || b.spotlight.is_some()) || b.landmarks;
    let other = !b.overview || b.subworkspace() || b.compare_mode || b.muscle.motion.is_some() || b.micro.active;
    // A photograph is drawn by the page. The map shows where the view looks.
    let drawn = z.active && (z.current().photograph.is_some() || z.current().choose_field || z.map_open);
    let moves = b.flight.is_some() || z.dive.is_some();
    !names && !other && !drawn && !moves && s.ui.sheet.is_none() && !s.ui.atlas_tray && b.problem().is_none() && ready(b)
}
/// The worker shows the open view. Until then the interface says what it does.
#[cfg(target_arch = "wasm32")]
fn ready(b: &Body) -> bool {
    // The body turns by itself also while its picture is not sharp. How far that is says the bar, which is not
    // part of the interface.
    let scene = || link::waits().is_none() && (zoom::uses_mesh(&b.zoom) || zoom::scene::slow(&b.zoom).is_none());
    link::painted() && (!b.zoom.active || scene())
}
#[cfg(not(target_arch = "wasm32"))]
fn ready(_: &Body) -> bool {
    true
}

/// A handler has moved the camera. `was_free`: what [`free`] said before.
pub(super) fn moved(s: &mut AppState, was_free: bool, tx: &mut Tx) {
    let stage = STAGE.get().filter(|_| was_free && free(s));
    let Some(([w, h], density)) = stage else { return tx.instant() };
    // Labels wait for the worker to say where the picture is: they move together with it.
    if !send(s, [w, h], density, tx.unix_ms()) || s.ui.atlas_labels && shown().is_none() && !atlas::annotations::flow(s, w, h) {
        return tx.instant();
    }
    atlas::annotations::ask(tx);
    UNSEEN.set(true);
    crate::work::add(crate::work::Kind::Moves, 1);
    let b = &s.body;
    if !b.dragging && !b.zoom.dragging {
        // A wheel does not say when it stops.
        let left = (b.moving_until - tx.unix_ms()).max(0) as u64;
        tx.wake_after(std::time::Duration::from_millis(left + 8));
    }
    tx.live_only();
}
#[cfg(target_arch = "wasm32")]
fn send(s: &AppState, [w, h]: [f32; 2], density: f32, now: i64) -> bool {
    if s.body.zoom.active && !zoom::uses_mesh(&s.body.zoom) {
        return atlas::show_scene(s, w, h, density, now);
    }
    send_body(s, w, h, density, now);
    true
}
#[cfg(not(target_arch = "wasm32"))]
fn send(_: &AppState, _: [f32; 2], _: f32, _: i64) -> bool {
    true
}

#[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
pub(super) fn stage(stage: Option<wire::Stage>) {
    SHOWN.set(stage);
    news();
}
pub(super) fn shown() -> Option<wire::Stage> {
    SHOWN.get()
}
/// There is something new about the picture on the stage.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn news() {
    NEWS.set(true);
}
/// Lets the labels follow news, fade and glide. Returns whether that takes a view: when other names
/// belong there. Called with every poll.
pub(super) fn labels(s: &AppState, tx: &mut Tx) -> bool {
    let news = NEWS.replace(false);
    if !s.ui.atlas_labels || !(atlas::annotations::due(tx) | news) {
        return false;
    }
    let (b, z) = (&s.body, &s.body.zoom);
    let still = b.flight.is_none() && z.dive.is_none() && !(z.active && z.current().photograph.is_some());
    let Some(([w, h], _)) = STAGE.get().filter(|_| still) else { return true };
    if !atlas::annotations::flow(s, w, h) {
        return true;
    }
    atlas::annotations::ask(tx);
    false
}

/// Whether a movement has ended that the interface has not seen: the ruler and the sharp picture
/// at rest need a view.
pub(super) fn ended(b: &Body, now: i64) -> bool {
    UNSEEN.get() && !b.dragging && !b.zoom.dragging && now >= b.moving_until
}

#[cfg(test)]
#[path = "steer_tests.rs"]
mod tests;
