//! Runs the queue in the browser. Files the window needs are fetched and unpacked in a worker
//! (`apps/web/loader.js`); files for later go straight into the service worker's store.
use super::{Copy, CopyState, Need, Progress};
use super::queue::{Conditions, Queue};
use crate::web;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{MessageEvent, Worker};

/// How `loader.js` unpacks a file.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Raw,
    /// A zlib stream.
    Deflate,
    /// RGB bytes, returned as RGBA.
    Rgb,
    /// A JPEG or AVIF, returned as RGBA.
    Image,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Deflate => "deflate",
            Self::Rgb => "rgb",
            Self::Image => "image",
        }
    }
}

pub struct File {
    pub bytes: Vec<u8>,
    /// Width and height of an image.
    pub size: [u32; 2],
}

struct Client {
    port: Worker,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _error: Closure<dyn FnMut(web_sys::Event)>,
}

thread_local! {
    static CLIENT: RefCell<Option<Client>> = const { RefCell::new(None) };
    static BROKEN: Cell<bool> = const { Cell::new(false) };
    static WAITING: RefCell<HashMap<u32, js_sys::Function>> = RefCell::default();
    static NEXT: Cell<u32> = const { Cell::new(0) };
    /// Files a visible view waits for.
    static VISIBLE: Cell<u32> = const { Cell::new(0) };
    static QUEUE: RefCell<Queue> = RefCell::default();
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    static LASTING: Cell<Option<bool>> = const { Cell::new(None) };
    static OUTDATED: Cell<bool> = const { Cell::new(false) };
    /// `None`: the file list was not asked for yet.
    static LISTED: Cell<Option<bool>> = const { Cell::new(None) };
}

fn connect() -> Option<Client> {
    let port = web::worker("loader.js", "OCULUM files").ok()?;
    let message = Closure::new(|event: MessageEvent| {
        let data = js_sys::Array::from(&event.data());
        let id = data.get(0).as_f64().unwrap_or(0.) as u32;
        if let Some(resolve) = WAITING.with_borrow_mut(|w| w.remove(&id)) {
            let _ = resolve.call1(&JsValue::NULL, &data);
        }
    });
    let error = Closure::new(|event: web_sys::Event| {
        event.prevent_default();
        // The worker could not start. The window loads files itself from now on.
        BROKEN.set(true);
        for (_, resolve) in WAITING.take() {
            let _ = resolve.call1(&JsValue::NULL, &JsValue::NULL);
        }
    });
    port.set_onmessage(Some(message.as_ref().unchecked_ref()));
    port.set_onerror(Some(error.as_ref().unchecked_ref()));
    Some(Client { port, _message: message, _error: error })
}

async fn from_worker(path: &str, kind: Kind) -> Option<js_sys::Array> {
    if BROKEN.get() {
        return None;
    }
    if CLIENT.with_borrow(Option::is_none) {
        let client = connect();
        BROKEN.set(client.is_none());
        CLIENT.set(client);
    }
    let id = NEXT.get().wrapping_add(1);
    NEXT.set(id);
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        WAITING.with_borrow_mut(|w| w.insert(id, resolve));
    });
    let message = js_sys::Array::of4(&id.into(), &path.into(), &kind.name().into(), &"high".into());
    let sent = CLIENT.with_borrow(|c| c.as_ref().is_some_and(|c| c.port.post_message(&message).is_ok()));
    if !sent {
        WAITING.with_borrow_mut(|w| w.remove(&id));
        return None;
    }
    wasm_bindgen_futures::JsFuture::from(promise).await.ok()?.dyn_into().ok()
}

/// A file the current view needs, checked and unpacked. Background downloads wait for it.
pub async fn open(path: &str, kind: Kind) -> Result<File, ()> {
    struct Visible;
    impl Drop for Visible {
        fn drop(&mut self) {
            VISIBLE.set(VISIBLE.get() - 1);
        }
    }
    VISIBLE.set(VISIBLE.get() + 1);
    let _visible = Visible;
    let (buffer, width, height) = match from_worker(path, kind).await {
        Some(reply) => (reply.get(1), reply.get(2), reply.get(3)),
        None => web::load_image(path, kind.name()).await.ok_or(())?,
    };
    if buffer.is_null() || buffer.is_undefined() {
        return Err(());
    }
    let side = |v: JsValue| v.as_f64().unwrap_or(0.) as u32;
    Ok(File { bytes: js_sys::Uint8Array::new(&buffer).to_vec(), size: [side(width), side(height)] })
}

fn conditions() -> Conditions {
    Conditions {
        busy: VISIBLE.get() > 0 || crate::body::downloading() || crate::perf::input_age() < 900.,
        metered: web::metered(),
        lanes: if web::handheld() { 1 } else { 2 },
        keeps: web::service_worker_active(),
    }
}

/// Replace what is fetched ahead for the view that is open now.
pub fn plan(files: Vec<(Need, &str)>) {
    QUEUE.with_borrow_mut(|q| q.plan(files));
    run();
}

pub fn add(files: Vec<(Need, &str)>) {
    QUEUE.with_borrow_mut(|q| q.add(files));
    run();
}

pub fn start_copy() {
    // Ask for storage that the browser does not clear by itself. Browsers want a press for this.
    spawn_local(async { LASTING.set(web::persist().await) });
    spawn_local(async {
        if list().await {
            QUEUE.with_borrow_mut(Queue::start_copy);
            run();
        }
    });
}

pub fn cancel_copy() {
    QUEUE.with_borrow_mut(Queue::cancel_copy);
}

/// How much of the site is stored: cheap enough for every frame.
pub fn progress() -> Progress {
    if LISTED.get().is_none() {
        spawn_local(async { list().await; });
    }
    QUEUE.with_borrow(Queue::progress)
}
pub fn copy() -> Copy {
    if LISTED.get().is_none() {
        spawn_local(async { list().await; });
    }
    QUEUE.with_borrow(|q| Copy {
        state: q.state,
        progress: q.progress(),
        outdated: OUTDATED.get(),
        lasting: LASTING.get(),
        possible: web::service_worker_active(),
    })
}

/// The files of this build, once.
async fn list() -> bool {
    if LISTED.get() == Some(true) {
        return true;
    }
    LISTED.set(Some(false));
    let Some(files) = web::file_list().await else {
        LISTED.set(None);
        return false;
    };
    if QUEUE.with_borrow(|q| !q.ready()) {
        QUEUE.with_borrow_mut(|q| q.set_files(files));
        let made = web::storage_get("oculum.offline");
        if made.is_some() && made == web::build() {
            QUEUE.with_borrow_mut(|q| q.state = CopyState::Done);
        } else {
            OUTDATED.set(made.is_some());
        }
    }
    LISTED.set(Some(true));
    true
}

fn run() {
    if RUNNING.replace(true) {
        return;
    }
    spawn_local(async {
        if list().await {
            loop {
                let now = conditions();
                while let Some(path) = QUEUE.with_borrow_mut(|q| q.next(&now)) {
                    spawn_local(async move {
                        let outcome = web::keep(&path).await;
                        QUEUE.with_borrow_mut(|q| q.finish(&path, outcome));
                        if QUEUE.with_borrow(|q| q.state == CopyState::Done) {
                            OUTDATED.set(false);
                            if let Some(build) = web::build() {
                                let _ = web::storage_set("oculum.offline", &build);
                            }
                        }
                    });
                }
                if QUEUE.with_borrow(|q| q.idle(&now)) {
                    break;
                }
                web::sleep(250).await;
            }
        }
        RUNNING.set(false);
    });
}

