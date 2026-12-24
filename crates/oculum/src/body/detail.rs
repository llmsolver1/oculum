//! How much detail suits this device, as the worker has measured it, and the performance report. What
//! follows from the number is in `oculum_stage::detail`.
use oculum_stage::detail::Detail;
use std::cell::{Cell, RefCell};

/// What suited this device last time.
const SUITED: &str = "oculum-detail-auto";
/// The choice of an earlier version, which had a control for it.
const OLD: &str = "oculum-detail";

/// How far the report is.
#[derive(Clone, Debug, Default, PartialEq)]
enum Report {
    #[default]
    None,
    Testing,
    Copied,
    /// The browser did not take it by itself: another press copies it.
    Ready(String),
}
thread_local! {
    static SUITS: Cell<Option<Detail>> = const { Cell::new(None) };
    static REPORT: RefCell<Report> = const { RefCell::new(Report::None) };
}

/// The detail that pictures are drawn with.
pub(super) fn current() -> Detail {
    SUITS.get().unwrap_or_else(|| {
        #[cfg(target_arch = "wasm32")]
        crate::web::storage_remove(OLD);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = OLD;
        let suits = read(SUITED).and_then(|v| v.parse().ok()).map(Detail::new).unwrap_or_default();
        SUITS.set(Some(suits));
        suits
    })
}

/// What the entry for the report says, or `None` while nothing draws.
pub(crate) fn report_state() -> Option<&'static str> {
    #[cfg(target_arch = "wasm32")]
    if super::link::state() != 2 {
        return None;
    }
    Some(REPORT.with_borrow(|r| match r {
        Report::None => "Speed of this device, for a problem report. Nothing is sent.",
        Report::Testing => "Testing for some seconds…",
        Report::Copied => "Copied to the clipboard",
        Report::Ready(_) => "Ready: press again to copy it",
    }))
}
/// The reader presses that entry. Tests take some seconds; the text is copied after them.
pub(crate) fn copy_report() {
    match REPORT.with_borrow(Clone::clone) {
        Report::Testing => {}
        Report::Ready(text) => {
            #[cfg(target_arch = "wasm32")]
            browser::copy(&text);
            let _ = text;
            REPORT.set(Report::Copied);
        }
        Report::None | Report::Copied => {
            REPORT.set(Report::Testing);
            #[cfg(target_arch = "wasm32")]
            browser::ask();
        }
    }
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

/// The worker has found what suits the device. Returns whether that is new.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn suits(detail: Detail) -> bool {
    let new = current() != detail;
    if new {
        SUITS.set(Some(detail));
        write(SUITED, &detail.0.to_string());
    }
    new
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
export function ocCopyNow(text) { navigator.clipboard?.writeText(text).catch(() => {}); }
export function ocCopyGive(text) { if (give) give(text); give = null; }
// How late the browser reports a finger, and how often. Only counted, and only the last hundred.
const late = [], gaps = [];
let before = 0, rate = 0;
addEventListener('pointermove', event => {
    if (event.pointerType !== 'touch' || !event.isPrimary) return;
    const now = performance.now();
    late.push(now - event.timeStamp);
    if (now - before < 100) gaps.push(now - before);
    before = now;
    if (late.length > 100) late.shift();
    if (gaps.length > 100) gaps.shift();
}, { capture: true, passive: true });
const middle = list => [...list].sort((a, b) => a - b)[list.length >> 1];
// Display frames a second, over half a second.
export function ocRate() {
    const times = [];
    const tick = t => { times.push(t); if (times.length < 31) requestAnimationFrame(tick); else rate = 1000 / middle(times.slice(1).map((t, i) => t - times[i])); };
    requestAnimationFrame(tick);
}
export function ocMachine() {
    const boot = window.__oculumBoot;
    const finger = late.length ? `${middle(late).toFixed(0)} ms until the page hears of it, a report every ${gaps.length ? middle(gaps).toFixed(0) : '?'} ms` : '';
    return [(boot && boot.build) || '', navigator.userAgent, (window.devicePixelRatio || 1).toFixed(2), String(navigator.hardwareConcurrency || ''), navigator.platform || '', String(navigator.maxTouchPoints || 0), String(screen.width), String(screen.height), rate ? rate.toFixed(0) : '', finger].join('\n');
}
"#)]
    extern "C" {
        #[wasm_bindgen(js_name = ocCopyLater)]
        async fn copy_later() -> JsValue;
        #[wasm_bindgen(js_name = ocCopyNow)]
        pub(super) fn copy(text: &str);
        #[wasm_bindgen(js_name = ocCopyGive)]
        fn give(text: &str);
        /// Build, browser, pixel ratio, CPU threads, platform, touch points, screen, display frames a second
        /// and how late a finger is reported, a line each.
        #[wasm_bindgen(js_name = ocMachine)]
        fn machine() -> String;
        #[wasm_bindgen(js_name = ocRate)]
        fn count_frames();
    }
    thread_local! {
        static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    }

    pub(super) fn ask() {
        TEXT.take();
        count_frames();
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
        let [browser, ratio, threads, platform, touch, wide, high, rate, finger] = std::array::from_fn(|_| line());
        let number = |v: &str| v.parse::<u32>().unwrap_or(0);
        let screen = [number(&wide), number(&high)];
        let tablet = oculum_stage::report::tablet(&platform, number(&touch), screen).unwrap_or_default();
        let touch = if number(&touch) > 0 { format!("{touch} fingers") } else { "no".into() };
        let text = facts.text(&[
            ("App", app),
            ("Device", tablet.into()),
            ("Browser", browser),
            ("Platform", platform),
            ("Touch", touch),
            ("Finger", finger),
            ("Screen", format!("{} x {} points", screen[0], screen[1])),
            ("Pixel ratio", ratio),
            ("Display frames a second", rate),
            ("CPU threads", threads),
        ]);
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
    fn the_device_decides_by_itself() {
        assert_eq!(current(), Detail::default());
        assert!(suits(Detail::new(0.5)) && !suits(Detail::new(0.5)));
        assert_eq!(current(), Detail::new(0.5));
        assert!(suits(Detail::new(0.1)));
        assert_eq!(current(), Detail::new(0.1));
    }

    #[test]
    fn the_report_says_how_far_it_is() {
        assert!(report_state().unwrap().starts_with("Speed of this device"));
        copy_report();
        assert!(report_state().unwrap().starts_with("Testing"));
        copy_report();
        assert!(report_state().unwrap().starts_with("Testing"), "one at a time");
        REPORT.set(Report::Ready("text".into()));
        assert!(report_state().unwrap().starts_with("Ready"));
        copy_report();
        assert!(report_state().unwrap().starts_with("Copied"));
    }
}
