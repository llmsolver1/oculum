//! How much detail the reader wants, kept on this device, and the performance report. The control
//! for it is in `atlas/detail_control.rs`; what follows from the number is in `oculum_stage::detail`.
use super::wire::Speed;
use oculum_stage::detail::{Detail, promise};
use std::cell::{Cell, RefCell};

const CHOICE: &str = "oculum-detail";
/// What suited this device last time.
const SUITED: &str = "oculum-detail-auto";

/// What the button for the report says.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Report {
    #[default]
    None,
    Testing,
    Copied,
    /// The browser did not take it by itself: another press copies it.
    Ready(String),
}
#[derive(Clone, Copy, Debug, Default)]
struct State {
    /// `None`: the device decides.
    chosen: Option<Detail>,
    suits: Detail,
    speed: Speed,
}
thread_local! {
    static STATE: Cell<Option<State>> = const { Cell::new(None) };
    static REPORT: RefCell<Report> = const { RefCell::new(Report::None) };
    static OPEN: Cell<bool> = const { Cell::new(false) };
}
fn state() -> State {
    STATE.get().unwrap_or_else(|| {
        let known = |key: &str| read(key).and_then(|v| v.parse().ok()).map(Detail::new);
        let state = State { chosen: known(CHOICE), suits: known(SUITED).unwrap_or_default(), speed: Speed::default() };
        STATE.set(Some(state));
        state
    })
}

/// The reader's own choice.
pub(super) fn chosen() -> Option<Detail> {
    state().chosen
}
/// The detail that pictures are drawn with.
pub(super) fn current() -> Detail {
    let s = state();
    s.chosen.unwrap_or(s.suits)
}
pub(super) fn choose(detail: Option<f32>) {
    // In twentieths: each other value would be another picture.
    let chosen = detail.map(|v| Detail::new((v * 20.).round() / 20.));
    STATE.set(Some(State { chosen, ..state() }));
    write(CHOICE, &chosen.map_or("auto".into(), |d| d.0.to_string()));
}
/// "Sharp in 0.4 s, 28 pictures a second", once pictures have been measured.
pub(super) fn line() -> Option<String> {
    let s = state().speed;
    (s.picture > 0.).then(|| promise(s.picture, s.samples, s.rate))
}
pub(super) fn open() -> bool {
    OPEN.get()
}
pub(super) fn set_open(open: bool) {
    OPEN.set(open);
    if !open {
        REPORT.with_borrow_mut(|r| {
            if *r == Report::Copied {
                *r = Report::None;
            }
        });
    }
}
/// Changes with everything that the control shows, apart from its open panel.
pub(super) fn stamp() -> (Option<u32>, u32, bool) {
    (chosen().map(|d| d.0.to_bits()), current().0.to_bits(), open())
}
pub(super) fn copy_state() -> Report {
    REPORT.with_borrow(Clone::clone)
}
pub(super) fn copied() {
    REPORT.set(Report::Copied);
}
/// The reader asks for the report. Tests take some seconds; the text is copied after them.
pub(super) fn ask() {
    REPORT.set(Report::Testing);
    #[cfg(target_arch = "wasm32")]
    browser::ask();
}

fn read(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::storage_get(key);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = key;
        None
    }
}
fn write(key: &str, value: &str) {
    #[cfg(target_arch = "wasm32")]
    let _ = crate::web::storage_set(key, value);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (key, value);
}

/// News from the worker. Returns whether something on the page has to change.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn told(speed: Speed) -> bool {
    let old = state();
    let suits = speed.auto.unwrap_or(old.suits);
    STATE.set(Some(State { speed, suits, ..old }));
    let other = suits != old.suits;
    if other {
        write(SUITED, &suits.0.to_string());
    }
    other && old.chosen.is_none() || OPEN.get()
}

#[cfg(target_arch = "wasm32")]
pub(super) use browser::{no_report, report};
#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use crate::body::{link, wire::{Facts, ToWorker}};
    use wasm_bindgen::prelude::*;

    // The clipboard may only be used right after a press. A promise handed over then can be kept
    // seconds later.
    #[wasm_bindgen(inline_js = r#"
let give = null;
export async function ocCopyLater() {
    try {
        const text = new Promise(done => { give = done; });
        const blob = text.then(t => new Blob([t], { type: 'text/plain' }));
        await navigator.clipboard.write([new ClipboardItem({ 'text/plain': blob })]);
        return true;
    } catch (_) { return false; }
}
export function ocCopyGive(text) { if (give) give(text); give = null; }
export function ocMachine() {
    const boot = window.__oculumBoot;
    return [(boot && boot.build) || '', navigator.userAgent, (window.devicePixelRatio || 1).toFixed(2), String(navigator.hardwareConcurrency || '')].join('\n');
}
"#)]
    extern "C" {
        #[wasm_bindgen(js_name = ocCopyLater)]
        async fn copy_later() -> JsValue;
        #[wasm_bindgen(js_name = ocCopyGive)]
        fn give(text: &str);
        /// Build, browser, pixel ratio and CPU threads, a line each.
        #[wasm_bindgen(js_name = ocMachine)]
        fn machine() -> String;
    }
    thread_local! {
        static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    }

    pub(super) fn ask() {
        TEXT.take();
        wasm_bindgen_futures::spawn_local(async {
            let copied = copy_later().await.is_truthy();
            let text = TEXT.with_borrow(Clone::clone);
            // A refusal can come before the text is there: then `report` sees that nobody waits.
            if copied {
                REPORT.set(Report::Copied);
            } else if !text.is_empty() {
                REPORT.set(Report::Ready(text));
            } else {
                WAITS.set(false);
            }
            link::wake();
        });
        WAITS.set(true);
        link::connect();
        link::send(&ToWorker::Report, &[]);
    }
    thread_local! {
        /// The browser waits for the text.
        static WAITS: Cell<bool> = const { Cell::new(false) };
    }
    pub(in crate::body) fn report(facts: &Facts) {
        let machine = machine();
        let mut lines = machine.lines().map(str::to_owned);
        let mut line = || lines.next().unwrap_or_default();
        let app = format!("{} {}", env!("CARGO_PKG_VERSION"), line()).trim().to_owned();
        let text = facts.text(&[("App", app), ("Browser", line()), ("Pixel ratio", line()), ("CPU threads", line())]);
        if WAITS.replace(false) {
            TEXT.set(text.clone());
            give(&text);
        } else {
            REPORT.set(Report::Ready(text));
        }
    }
    /// The worker has ended, and the tests with it.
    pub(in crate::body) fn no_report() {
        REPORT.with_borrow_mut(|r| {
            if *r == Report::Testing {
                *r = Report::None;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_decides_until_the_reader_does() {
        assert_eq!((chosen(), current()), (None, Detail::default()));
        let speed = Speed { auto: Some(Detail::new(0.5)), picture: 24., samples: 16, rate: 28.2 };
        assert!(told(speed) && !told(speed));
        assert_eq!(current(), Detail::new(0.5));
        assert_eq!(line().as_deref(), Some("Sharp in 0.4 s, 28 pictures a second"));
        choose(Some(0.82));
        assert_eq!((chosen(), current()), (Some(Detail::new(0.8)), Detail::new(0.8)));
        assert!(!told(Speed { auto: Some(Detail::new(0.1)), ..speed }), "nothing changes on the page");
        choose(None);
        assert_eq!(current(), Detail::new(0.1));
    }
}
