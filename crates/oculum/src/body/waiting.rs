//! The one progress bar of the stage: how far the open view is, from its download to its first
//! sharp picture. It is an element of the page (index.html), not painted with the interface, so
//! that its movement goes on while this thread is busy.
use super::wire::{Part, Phase};
use oculum_stage::waiting::{Bar, Step, Times};
use std::cell::{Cell, RefCell};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

const KEY: &str = "oculum.times";
thread_local! {
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
    /// Where the view that is being built wants it: its distance from the bottom, in points.
    static PLACE: Cell<Option<f32>> = const { Cell::new(None) };
    static SHOWN: Cell<bool> = const { Cell::new(false) };
}

fn element(id: &str) -> Option<HtmlElement> {
    web_sys::window()?.document()?.get_element_by_id(id)?.dyn_into().ok()
}
/// Shows or hides it. The page shows it only after 0.3 s, so a short wait shows nothing.
fn show(on: bool) {
    if SHOWN.replace(on) != on && let Some(bar) = element("waiting") {
        let _ = if on { bar.remove_attribute("hidden") } else { bar.set_attribute("hidden", "") };
        // Hidden for this moment too, so that the next view starts at 0 and does not slide back.
        bar.offset_width();
    }
}
fn write(value: f32, text: &str) {
    let (Some(bar), Some(fill), Some(words)) = (element("waiting"), element("waiting-fill"), element("waiting-text")) else { return };
    let set = |e: &Element, name, value: &str| {
        let _ = e.set_attribute(name, value);
    };
    set(&bar, "aria-valuenow", &format!("{:.0}", (value * 100.).floor()));
    set(&bar, "aria-valuetext", text);
    let _ = fill.style().set_property("transform", &format!("scaleX({value:.4})"));
    if words.text_content().as_deref() != Some(text) {
        words.set_text_content(Some(text));
    }
}

/// Another view is opened.
pub(super) fn begin() {
    show(false);
    let times = crate::web::storage_get(KEY).and_then(|t| Times::load(&t)).unwrap_or_default();
    BAR.set(Some(Bar::new(times, Step::Download, crate::web::wall())));
    write(0., "Opening the view");
    show(PLACE.get().is_some());
}
/// The view is there, or will not come. Only a sharp picture says how long the steps take.
pub(super) fn end(sharp: bool) {
    if let Some(bar) = BAR.take() && sharp {
        let _ = crate::web::storage_set(KEY, &bar.end(crate::web::wall()).save());
    }
    show(false);
}
/// The worker says what it is doing. `soft`: a first picture is there.
pub(super) fn report(phase: Phase, part: Option<Part>, soft: bool) {
    let (step, share) = match (phase, part) {
        (_, Some(Part::Download(share, _))) | (Phase::Loading(share), _) => (Step::Download, share),
        (_, Some(Part::Upload(share))) => (Step::Upload, share),
        (_, Some(Part::Shaders(done, of))) => (Step::Shaders, done as f32 / of.max(1) as f32),
        (Phase::Drawing(share), _) => (if soft { Step::Sharpen } else { Step::Draw }, share),
        // Nothing is known, so nothing moves.
        (Phase::Preparing, None) => return,
    };
    BAR.with_borrow_mut(|bar| {
        if let Some(bar) = bar {
            write(bar.report(step, share, crate::web::wall()), &words(step, share, part));
        }
    });
}
/// The meshes of the atlas arrive without the stage's doing.
pub(super) fn arrives(share: Option<f32>) {
    if let Some(share) = share {
        report(Phase::Loading(share), None, false);
    }
}
fn words(step: Step, share: f32, part: Option<Part>) -> String {
    match (step, part) {
        (Step::Download, Some(Part::Download(_, bytes))) if bytes > 0 => {
            let all = bytes as f32 / 1e6;
            format!("Downloading the model · {:.1} of {all:.1} MB", all * share)
        }
        (Step::Download, _) => format!("Downloading the anatomy · {:.0}%", (share * 100.).floor()),
        (Step::Upload, _) => "Unpacking the model".into(),
        (Step::Shaders, Some(Part::Shaders(done, of))) if of > 0 => format!("Preparing the graphics · {done} of {of}"),
        (Step::Shaders, _) => "Preparing the graphics".into(),
        (Step::Draw, _) => "Drawing the first picture".into(),
        (Step::Sharpen, _) => "Making the picture sharp".into(),
    }
}

/// The view that is being built has room for it here.
pub(super) fn place(bottom: f32) {
    PLACE.set(Some(bottom));
}
pub(super) fn begin_view() {
    PLACE.set(None);
}
pub(super) fn end_view() {
    if let Some(bottom) = PLACE.get() && let Some(bar) = element("waiting") {
        let _ = bar.style().set_property("bottom", &format!("{bottom:.0}px"));
    }
    show(PLACE.get().is_some() && BAR.with_borrow(Option::is_some));
}
