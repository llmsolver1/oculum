//! The page's end of the render worker. It starts the worker, puts the canvas that the worker
//! draws on behind the interface, and says what the stage shows. The page never waits for a
//! picture and never touches one: the browser joins the two canvases.
use super::{
    detail, gpu,
    jobs::{Client, Id, Recovery, Remedy, Slot},
    waiting,
    wire::*,
};
use js_sys::{Uint16Array, Uint32Array};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use web_sys::{HtmlCanvasElement, HtmlElement, MessageEvent, Worker};

/// A worker that has not loaded after this long is given up.
const START_MS: f64 = 45_000.;
/// A busy worker reports every second. This much silence means it is dead.
const SILENT_MS: f64 = 15_000.;

/// The browser puts a canvas together with the page some frames after the worker has drawn on it.
/// What was there before stays on top for so many frames of the page, and at least so many ms.
const SETTLE: (usize, i32) = (5, 100);

/// What a view was: enough to use the news about it.
#[derive(Clone)]
pub(super) enum Note {
    Body(super::Framing),
    Scene(super::zoom::scene::Shot),
}
type Job = Rc<Work>;

/// News for the app.
pub(super) enum Event {
    /// A picture of this view is on the stage.
    Shown { note: Note, news: News, ids: Option<Vec<u16>> },
    /// The open view cannot be drawn.
    Failed(String),
    /// It needs a GPU, and there is only a simulated one.
    Slow,
}

struct Port {
    worker: Worker,
    stage: Option<HtmlElement>,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _error: Closure<dyn FnMut(web_sys::Event)>,
}
impl Drop for Port {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
        if let Some(stage) = &self.stage {
            stage.remove();
        }
    }
}

thread_local! {
    static CLIENT: RefCell<Client<Note, Job>> = const { RefCell::new(Client::new()) };
    static PORT: RefCell<Option<Port>> = const { RefCell::new(None) };
    static READY: Cell<bool> = const { Cell::new(false) };
    /// A worker has had a picture on the screen.
    static PAINTED: Cell<bool> = const { Cell::new(false) };
    /// The stage of a worker that has ended.
    static OLD: RefCell<Option<HtmlElement>> = const { RefCell::new(None) };
    static STARTED: Cell<f64> = const { Cell::new(0.) };
    /// Which worker this is. `STARTED` does not tell: it moves on when the page has slept.
    static NUMBER: Cell<u32> = const { Cell::new(0) };
    static RECOVERY: Cell<Recovery> = const { Cell::new(Recovery::new()) };
    /// Both the worker and its replacement failed: the text to show beside Retry.
    static BROKEN: RefCell<Option<String>> = const { RefCell::new(None) };
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    /// What the stage shows, as the worker was told. `None` while it is hidden.
    static SHOW: RefCell<Option<Show>> = const { RefCell::new(None) };
    /// The open subject has no picture yet: what the worker does about it, and since when.
    static WAITS: Cell<Option<(Phase, f64)>> = const { Cell::new(None) };
    /// The subject on the stage.
    static SUBJECT: Cell<Option<u64>> = const { Cell::new(None) };
    /// The first view of the open subject. A slow device shows one while a newer one is wanted.
    static SINCE: Cell<Id> = const { Cell::new(0) };
    /// The view of the last news.
    static NEWS: Cell<Id> = const { Cell::new(0) };
    /// Shaders and guides by key, as the worker is told about them, and which it has.
    static KITS: RefCell<HashMap<u32, Rc<ToWorker>>> = RefCell::default();
    static GIVEN_TO: RefCell<Given> = const { RefCell::new(Given::new()) };
    /// What is made ready for the reader, and whether that has ended.
    /// The bar of what was made ready goes on for the view that opens now.
    static GOES_ON: Cell<bool> = const { Cell::new(false) };
    /// See `FromWorker::Steps`.
    static STEPS: Cell<(u32, usize, u64)> = const { Cell::new((0, 0, 0)) };
    /// The next step of a guide opens without a bar, unless that takes long. Since when.
    static SILENT: Cell<Option<f64>> = const { Cell::new(None) };
    static BESIDE: Cell<Option<bool>> = const { Cell::new(None) };
    static ASKED: Cell<Option<(u32, usize, bool)>> = const { Cell::new(None) };
    static WAKER: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    static CHANGED: Cell<bool> = const { Cell::new(false) };
    static TICKED: Cell<f64> = const { Cell::new(0.) };
    /// The view that is being built shows the stage, and whether the last one did.
    static STAGE: Cell<bool> = const { Cell::new(false) };
    static USED: Cell<bool> = const { Cell::new(true) };
    /// The failed worker is about to be replaced.
    static REPLACING: Cell<bool> = const { Cell::new(false) };
}
fn now() -> f64 {
    crate::web::wall()
}

/// How to run the app's `poll` as soon as something arrives.
pub(crate) fn set_waker(wake: impl Fn() + 'static) {
    WAKER.set(Some(Box::new(wake)));
}
pub(super) fn wake() {
    CHANGED.set(true);
    nudge();
}
/// Runs the app's `poll`, which decides whether anything on the page has changed.
pub(super) fn nudge() {
    WAKER.with_borrow(|w| {
        if let Some(wake) = w {
            wake();
        }
    });
}
/// Something arrived since the last call.
pub(super) fn changed() -> bool {
    CHANGED.replace(false)
}
pub(super) fn events() -> Vec<Event> {
    EVENTS.take()
}

/* ------------------------------------ the stage --------------------------------- */

/// The stage shows this from now on. Does nothing when the worker knows that already.
pub(super) fn show(note: Note, mut show: Show) {
    STAGE.set(true);
    if BROKEN.with_borrow(Option::is_some) {
        return;
    }
    let same = SHOW.with_borrow(|old| {
        old.as_ref().is_some_and(|old| {
            show.id = old.id;
            // Both clocks run on their own. Only a jump is news.
            let clock = old.clock;
            let steady = clock.playing == show.clock.playing
                && clock.end == show.clock.end
                && (clock.time(now()) - show.clock.time(now())).abs() < if show.clock.playing { 0.08 } else { 1e-6 };
            let mine = std::mem::replace(&mut show.clock, clock);
            let same = steady && *old == show;
            show.clock = mine;
            same
        })
    });
    if same {
        return;
    }
    if SHOW.with_borrow(|old| old.as_ref().is_none_or(|old| old.subject != show.subject)) && SUBJECT.get() != Some(show.subject) {
        WAITS.set(Some((Phase::Preparing, now())));
        super::steer::stage(None);
        // A step that is ready is there within a moment.
        let step = SHOW.with_borrow(|old| matches!((old.as_ref().map(|o| &o.scene), &show.scene), (Some(Scene::Guide { guide: a, .. }), Scene::Guide { guide: b, .. }) if a == b));
        SILENT.set((step && !GOES_ON.get()).then(now));
        if !GOES_ON.take() && !step {
            waiting::begin();
        }
    }
    if SHOW.with_borrow(Option::is_none) {
        visible(true);
    }
    connect();
    show.id = CLIENT.with_borrow_mut(|c| c.show(note, now()));
    if SHOW.with_borrow(|old| old.as_ref().is_none_or(|old| old.subject != show.subject)) {
        SINCE.set(show.id);
    }
    send_show(&show);
    SHOW.set(Some(show));
}
fn colors(choice: &Choice) -> JsValue {
    Uint32Array::from(choice.colors.as_slice()).buffer().into()
}
fn send_show(show: &Show) {
    if !READY.get() {
        return;
    }
    match &show.scene {
        Scene::March { shader: key, .. } | Scene::Guide { guide: key, .. } => send_kit(*key),
        Scene::Body(job) => {
            if GIVEN_TO.with_borrow_mut(|g| g.choice(job.choice.version)) {
                send(&ToWorker::Choice(Whole(job.choice.clone())), &[colors(&job.choice)]);
            }
        }
    }
    send(&ToWorker::Show(Box::new(show.clone())), &[]);
}
/// Views that do not show the stage hide it: they paint over the whole page.
pub(super) fn begin_view() {
    waiting::begin_view();
    STAGE.set(false);
}
/// The stage is behind the view that is being built, or was behind the last one.
pub(super) fn visible_stage() -> bool {
    USED.get()
}
/// The view that is being built leaves the stage as it is.
pub(super) fn keep() {
    STAGE.set(true);
}
pub(super) fn end_view() {
    waiting::end_view();
    USED.set(STAGE.get());
    if !USED.get() {
        hide();
    }
}
/// The stage is not on screen: the worker stops drawing for it.
pub(super) fn hide() {
    if SHOW.take().is_some() {
        CLIENT.with_borrow_mut(Client::hide);
        if let Some(before) = CLIENT.with_borrow_mut(Client::cancel) {
            send(&ToWorker::Cancel { before }, &[]);
        }
        arrived(false);
        send(&ToWorker::Hide, &[]);
        visible(false);
        clear_old();
    }
}
fn visible(on: bool) {
    PORT.with_borrow(|p| {
        if let Some(stage) = p.as_ref().and_then(|p| p.stage.as_ref()) {
            let _ = stage.style().set_property("visibility", if on { "visible" } else { "hidden" });
        }
    });
}
/// The open subject no longer waits. `sharp`: because its picture is there.
fn arrived(sharp: bool) {
    if WAITS.take().is_some() && BESIDE.get().is_none() && SILENT.take().is_none() {
        waiting::end(sharp);
    }
}
/// While the open subject has no picture: what the worker does, and for how long, in ms.
pub(super) fn waits() -> Option<(Phase, f64)> {
    WAITS.get().map(|(phase, since)| (phase, now() - since))
}

/// A picture of the worker is on the screen, not only announced.
pub(super) fn painted() -> bool {
    PAINTED.get()
}
/// The stage has shown something since it was opened.
pub(super) fn any_picture() -> bool {
    SUBJECT.get().is_some()
}

/* --------------------------------------- jobs ------------------------------------ */

pub(super) fn idle(slot: Slot) -> bool {
    CLIENT.with_borrow(|c| c.idle(slot))
}
/// Gets a shader or a guide ready before it is opened.
pub(super) fn warm(key: u32, from: Option<usize>, step: usize) {
    ASKED.set(None);
    ask(Slot::Warm, Work::Warm { key, from, step, handheld: crate::web::handheld() });
}
/// Makes the view ready that the reader has asked for, while the open one stays. `None`: not yet.
/// Whether it worked says the view itself, when it is opened.
pub(super) fn ready(key: u32, from: Option<usize>, step: usize) -> Option<()> {
    match ASKED.get() {
        Some((k, s, done)) if (k, s) == (key, step) => done.then_some(()),
        _ => {
            warm(key, from, step);
            ASKED.set(Some((key, step, false)));
            None
        }
    }
}
/// Whether this step of a guide can follow step `from` at once.
pub(super) fn step_ready(key: u32, from: usize, step: usize) -> bool {
    let (k, f, ready) = STEPS.get();
    (k, f) == (key, from) && step < 64 && ready >> step & 1 == 1
}
/// The reader does not want it any more.
pub(super) fn drop_ready() {
    if ASKED.take().is_some_and(|(.., done)| !done) && let Some(before) = CLIENT.with_borrow_mut(Client::cancel) {
        send(&ToWorker::Cancel { before }, &[]);
    }
}
/// Another view is made ready beside the open one, and has the bar. `Some(true)`: it waits for models
/// of the body.
pub(super) fn beside(what: Option<bool>) {
    BESIDE.set(what);
}
/// What was made ready opens now. Its bar stays until the sharp picture.
pub(super) fn go_on() {
    GOES_ON.set(true);
}
/// The stage shows a live picture, which need not be sharp, and another view can be made ready beside
/// it. A scene that has no picture itself is not kept: there is nothing to see of it.
pub(super) fn can_wait() -> bool {
    let there = SHOW.with_borrow(|s| s.as_ref().is_some_and(|s| matches!(s.scene, Scene::Body(_)) || SUBJECT.get() == Some(s.subject)));
    state() == 2 && PAINTED.get() && SUBJECT.get().is_some() && there && visible_stage() && !gpu::software()
}
fn ask(slot: Slot, work: Work) {
    let work = Rc::new(work);
    if let Some(id) = CLIENT.with_borrow_mut(|c| c.request(slot, work.clone(), now())) {
        send_job(id, slot, &work);
    }
}
fn send_job(id: Id, slot: Slot, work: &Work) {
    let Work::Warm { key, .. } = work;
    send_kit(*key);
    send(&ToWorker::Job { id, slot, work: work.clone() }, &[]);
}

/// Registers a shader once; views carry only its key.
pub(super) fn shader(source: &str, hash: u64) -> u32 {
    let key = (hash ^ (hash >> 32)) as u32;
    KITS.with_borrow_mut(|k| {
        k.entry(key).or_insert_with(|| Rc::new(ToWorker::Shader { key, source: source.into() }));
    });
    key
}
/// Registers a mesh guide; views carry only its key.
pub(super) fn guide(scene: &str, script: &str) -> u32 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    (scene, script).hash(&mut hash);
    let key = hash.finish() as u32;
    KITS.with_borrow_mut(|k| k.insert(key, Rc::new(ToWorker::Guide { key, scene: scene.into(), script: script.into() })));
    key
}
fn send_kit(key: u32) {
    let kit = KITS.with_borrow(|k| k.get(&key).cloned());
    if let Some(kit) = kit && GIVEN_TO.with_borrow_mut(|g| g.kit(key)) {
        send(&*kit, &[]);
    }
}

/* ------------------------------------ the worker --------------------------------- */

pub(super) fn error() -> Option<String> {
    BROKEN.with_borrow(Clone::clone)
}
/// 0 not started, 1 starting, 2 ready, 3 broken (see `shell::chrome::frame_view`).
pub(super) fn state() -> u8 {
    match (BROKEN.with_borrow(Option::is_some), PORT.with_borrow(Option::is_some), READY.get()) {
        (true, ..) => 3,
        (_, true, true) => 2,
        (_, true, false) => 1,
        _ => 0,
    }
}
/// Sends a message. Lost when no worker is ready; see [`receive`].
pub(super) fn send(message: &ToWorker, parts: &[JsValue]) {
    if !READY.get() {
        return;
    }
    let (body, moved) = packet(message, parts);
    let sent = PORT.with_borrow(|p| p.as_ref().is_some_and(|p| p.worker.post_message_with_transfer(&body, &moved).is_ok()));
    if !sent {
        failed("a message could not be sent");
    }
}

/// The canvases behind the interface, for live pictures and for film. They are in a closed
/// shadow root, so that Rune does not take one for its own.
fn stage_element() -> Option<(HtmlElement, [HtmlCanvasElement; 2])> {
    let document = web_sys::window()?.document()?;
    let host: HtmlElement = document.create_element("div").ok()?.dyn_into().ok()?;
    host.set_attribute("aria-hidden", "true").ok()?;
    host.set_id("stage");
    let shown = SHOW.with_borrow(Option::is_some);
    host.style().set_css_text(&format!(
        "position:fixed;inset:0;z-index:-1;pointer-events:none;visibility:{}",
        if shown { "visible" } else { "hidden" }
    ));
    let root = host.attach_shadow(&web_sys::ShadowRootInit::new(web_sys::ShadowRootMode::Closed)).ok()?;
    let canvas = || {
        let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
        canvas.style().set_css_text("position:absolute;inset:0;width:100%;height:100%");
        root.append_child(&canvas).ok()?;
        Some(canvas)
    };
    let canvases = [canvas()?, canvas()?];
    let body = document.body()?;
    // Its background would cover a canvas behind the interface. The root element has the same.
    let _ = body.style().set_property("background", "transparent");
    body.prepend_with_node_1(&host).ok()?;
    Some((host, canvases))
}

pub(super) fn connect() {
    if PORT.with_borrow(Option::is_some) || BROKEN.with_borrow(Option::is_some) {
        return;
    }
    STARTED.set(now());
    NUMBER.set(NUMBER.get() + 1);
    let Ok(worker) = crate::web::worker("render.js", "OCULUM renderer") else {
        return failed("the worker could not be created");
    };
    let message = Closure::new(|event: MessageEvent| receive(&event.data()));
    let error = Closure::new(|event: web_sys::Event| {
        event.prevent_default();
        failed("the worker stopped with an error");
    });
    worker.set_onmessage(Some(message.as_ref().unchecked_ref()));
    worker.set_onerror(Some(error.as_ref().unchecked_ref()));
    let sent = worker.post_message(&wasm_bindgen::module()).is_ok();
    PORT.set(Some(Port { worker, stage: None, _message: message, _error: error }));
    if !sent {
        failed("the module could not be sent");
    }
}
/// Gives a new worker a canvas. A canvas can be handed over only once, so each worker gets its own.
fn give_canvas() {
    let Some((host, canvases)) = stage_element() else { return failed("the page has no room for the stage") };
    let moved: Vec<JsValue> = canvases.iter().filter_map(|c| c.transfer_control_to_offscreen().ok()).map(Into::into).collect();
    if moved.len() < canvases.len() {
        return failed("this browser cannot draw in a worker");
    }
    PORT.with_borrow_mut(|p| {
        if let Some(p) = p {
            p.stage = Some(host);
        }
    });
    send(&ToWorker::Canvas { edges: crate::web::wants("edges"), cpu: crate::web::no_gpu() || crate::web::fell() }, &moved);
}

/// Ends the worker. Its canvas keeps the last picture until the next worker has drawn one.
fn disconnect() {
    let stage = PORT.take().and_then(|mut p| p.stage.take());
    if stage.is_some() {
        clear_old();
        OLD.set(stage);
    }
}
fn clear_old() {
    if let Some(stage) = OLD.take() {
        stage.remove();
    }
}

/// The renderer failed: start a new worker once, then keep the last picture and offer Retry.
fn failed(reason: &str) {
    // One failure can be reported twice: by an error event and by its silence.
    if REPLACING.replace(true) {
        return;
    }
    web_sys::console::warn_1(&format!("Renderer: {reason}.").into());
    crate::perf::mark("body-worker-failed", 1.);
    CLIENT.with_borrow_mut(Client::disconnected);
    READY.set(false);
    GIVEN_TO.set(Given::new());
    gpu::worker_gone();
    let mut recovery = RECOVERY.get();
    let remedy = recovery.failed();
    detail::no_report();
    RECOVERY.set(recovery);
    let give_up = remedy == Remedy::GiveUp;
    if give_up {
        BROKEN.set(Some(format!("The 3D view stopped: {reason}.")));
        arrived(false);
    }
    // This can run inside one of the port's own callbacks: replace it afterwards.
    wasm_bindgen_futures::spawn_local(async move {
        if give_up {
            // Its canvas keeps the last picture.
            PORT.with_borrow(|p| {
                if let Some(p) = p {
                    p.worker.terminate();
                }
            });
        } else {
            disconnect();
        }
        REPLACING.set(false);
        connect();
        wake();
    });
}
/// The Retry button, or a new view after the renderer gave up.
pub(super) fn retry() {
    if BROKEN.take().is_some() {
        RECOVERY.set(Recovery::new());
        disconnect();
        connect();
    }
    send(&ToWorker::RetryPacks, &[]);
    wake();
}

/// Called on every poll: notices a worker that hangs without an error.
pub(super) fn watch() {
    let now = now();
    // Timers sleep in a hidden tab. Silence counts only while this page was awake too.
    if now - TICKED.replace(now) > 5_000. {
        CLIENT.with_borrow_mut(|c| c.heard(now));
        STARTED.set(STARTED.get().max(now - START_MS * 0.5));
    }
    if PORT.with_borrow(Option::is_none) || BROKEN.with_borrow(Option::is_some) {
        return;
    }
    if !READY.get() {
        if now - STARTED.get() > START_MS {
            failed("the worker did not start");
        }
    } else if CLIENT.with_borrow(|c| c.silence(now)) > SILENT_MS {
        failed("the worker does not answer");
    }
}

/// The view `id` shows the subject that is open. It need not be the newest view of it.
fn open_subject(id: Id) -> bool {
    id >= SINCE.get() && SHOW.with_borrow(Option::is_some)
}
fn worked() {
    let mut recovery = RECOVERY.get();
    recovery.worked();
    RECOVERY.set(recovery);
}

fn receive(data: &JsValue) {
    let at = now();
    if data.as_string().as_deref() == Some("incompatible") {
        // A deployment replaced the files under this tab; no new worker will fit it.
        let mut recovery = RECOVERY.get();
        recovery.failed();
        RECOVERY.set(recovery);
        return failed("OCULUM was updated. Reload the page to continue");
    }
    let Some((message, mut parts)) = unpack::<FromWorker>(data) else { return };
    CLIENT.with_borrow_mut(|c| c.heard(at));
    crate::web::alive();
    match message {
        FromWorker::Ready => {
            READY.set(true);
            crate::perf::mark("body-worker-ready", 1.);
            crate::perf::mark("body-worker-startup", at - STARTED.get());
            give_canvas();
            gpu::worker_ready();
            let jobs = CLIENT.with_borrow_mut(|c| c.connected(at));
            SHOW.with_borrow_mut(|show| {
                let note = CLIENT.with_borrow(|c| c.wanted().map(|(_, note)| note.clone()));
                if let (Some(show), Some(note)) = (show, note) {
                    show.id = CLIENT.with_borrow_mut(|c| c.show(note, at));
                    send_show(show);
                }
            });
            for (id, slot, work) in jobs {
                send_job(id, slot, &work);
            }
        }
        FromWorker::Fell => crate::web::set_fell(),
        FromWorker::Adapter { label, software } => gpu::adapter(label, software),
        FromWorker::Packs(packs) => {
            gpu::mirror(packs);
            if WAITS.get().is_some() && BESIDE.get().is_none() || BESIDE.get() == Some(true) {
                waiting::arrives(gpu::progress());
            }
        }
        FromWorker::Suits(suits) => {
            if !detail::suits(suits) {
                return;
            }
        }
        FromWorker::Report(facts) => detail::report(&facts),
        FromWorker::Alive => return,
        FromWorker::Stage(stage) => {
            if open_subject(stage.id) {
                super::steer::stage(Some(stage));
                nudge();
            }
            return;
        }
        FromWorker::Painted => {
            wasm_bindgen_futures::spawn_local(async {
                let number = NUMBER.get();
                for _ in 0..SETTLE.0 {
                    crate::web::frame().await;
                }
                crate::web::sleep(SETTLE.1).await;
                // Unless that worker has failed meanwhile: then its stage is the old one now.
                if number == NUMBER.get() && READY.get() {
                    PAINTED.set(true);
                    clear_old();
                    wake();
                }
            });
            return;
        }
        FromWorker::Working { id, phase, part } => {
            let open = open_subject(id);
            let Some((_, since)) = WAITS.get().filter(|_| open) else { return };
            WAITS.set(Some((phase, since)));
            let soft = SHOW.with_borrow(|s| s.as_ref().map(|s| s.subject)) == SUBJECT.get();
            if SILENT.get().is_some_and(|since| now() - since > 700.) {
                SILENT.set(None);
                waiting::begin();
            }
            if BESIDE.get().is_none() && SILENT.get().is_none() {
                waiting::report(phase, part, soft);
            }
            // The bar is not part of the interface. A view of the page for each of these held it up.
            return;
        }
        FromWorker::Shown { id, news } => {
            worked();
            let Some(note) = CLIENT.with_borrow_mut(|c| c.news(id)) else { return };
            // The page only changes when labels or picking do. The picture itself is there.
            let ids = news.ids.and_then(|_| Some(Uint16Array::new(&parts.pop_front()?).to_vec()));
            let subject = SHOW.with_borrow(|s| s.as_ref().filter(|_| id >= SINCE.get()).map(|s| s.subject));
            // Another picture of what is on the stage already. The app looks at the news, and says
            // itself whether they change the interface.
            let plain = subject.is_some() && SUBJECT.get() == subject && WAITS.get().is_none();
            let waited = WAITS.get().is_some();
            if let Some(subject) = subject {
                SUBJECT.set(Some(subject));
                // The note goes when the picture is sharp, not when there is any.
                if news.sharp {
                    arrived(true);
                }
            } else if SUBJECT.get().is_none() {
                SUBJECT.set(Some(0));
            }
            // While the body only breathes, news about it is a newer grid for taps. That changes
            // nothing on the page, so it waits for the next frame, and only the newest is kept.
            // The first sharp picture ends the note, which is on the page.
            let ends = subject.is_some() && news.sharp && waited;
            let again = NEWS.replace(id) == id && matches!(note, Note::Body(_)) && !ends;
            EVENTS.with_borrow_mut(|e| {
                // One without a grid does not replace one that has it.
                if (again || plain && matches!(note, Note::Body(_))) && ids.is_some() {
                    e.retain(|old| !matches!(old, Event::Shown { note: Note::Body(_), .. }));
                }
                e.push(Event::Shown { note, news, ids });
            });
            if again {
                return;
            }
            if plain {
                // During a movement the next look is early enough.
                if !super::steer::active() {
                    nudge();
                }
                return;
            }
        }
        FromWorker::Slow { id } => {
            if open_subject(id) {
                arrived(false);
                EVENTS.with_borrow_mut(|e| e.push(Event::Slow));
            }
        }
        FromWorker::Failed { id, message, fatal } => {
            if fatal {
                // The GPU failed twice before the first picture: the next worker does without.
                if !PAINTED.get() {
                    crate::web::set_fell();
                }
                return failed(&message);
            }
            if open_subject(id) {
                arrived(false);
                EVENTS.with_borrow_mut(|e| e.push(Event::Failed(message)));
            }
        }
        FromWorker::Done { id, outcome } => {
            if CLIENT.with_borrow_mut(|c| c.finish(id)).is_some() {
                // One that was dropped is asked for again.
                ASKED.set(ASKED.get().filter(|_| outcome != Outcome::Dropped).map(|(k, s, _)| (k, s, true)));
            }
        }
        FromWorker::Steps { key, from, ready } => {
            STEPS.set((key, from, ready));
            return;
        }
        FromWorker::Warming { phase, part } => {
            if ASKED.get().is_some() {
                waiting::report(phase, part, false);
            }
            return;
        }
    }
    wake();
}
