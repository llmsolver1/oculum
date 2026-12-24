//! A worker that draws nothing: it downloads the scene of a guide, unpacks, checks and measures it,
//! and computes the noise that surfaces are made of. The render worker starts it for one guide and
//! ends it with the answer, so its memory goes too. What it made is handed over, not copied.
use js_sys::{Array, Uint8Array, Uint32Array};
use oculum_scene::{Script, gpu::Prepared};
use std::cell::{Cell, RefCell};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::spawn_local;
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent, Worker, WorkerOptions, WorkerType};

/// Known to `render.js`, which gives its messages to [`prepare_message`].
const NAME: &str = "OCULUM preparer";
/// Largest scene accepted, inflated.
const MAX_BYTES: u32 = 96 << 20;

/// A scene that is ready. Its vertices and indices stay outside the program's memory.
pub(super) struct Ready {
    pub facts: Prepared,
    pub data: [Uint8Array; 2],
}
pub(super) enum News {
    /// The share of the download, and its size.
    Share(f32, u32),
    Noise(Uint8Array),
    Here(Box<Ready>),
    Failed(String),
}

struct Port {
    worker: Worker,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _error: Closure<dyn FnMut(web_sys::Event)>,
}
impl Drop for Port {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
    }
}
thread_local! { static PORT: RefCell<Option<Port>> = const { RefCell::new(None) }; }

pub(super) fn idle() -> bool {
    PORT.with_borrow(Option::is_none)
}
/// Ends the work under way.
pub(super) fn stop() {
    // Not inside one of its own callbacks.
    if let Some(port) = PORT.take() {
        spawn_local(async move { drop(port) });
    }
}
/// Makes the scene at `url` ready, if there is one, and the noise if `noise`, instead of what was under way.
pub(super) fn start(url: &str, script: &str, noise: bool, tell: impl Fn(News) + 'static) {
    stop();
    let tell = std::rc::Rc::new(tell);
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    options.set_name(NAME);
    // Beside the program of this worker.
    let Ok(worker) = Worker::new_with_options("render.js", &options) else {
        // Not now: the caller may be holding what the answer changes.
        return spawn_local(async move { tell(News::Failed("a worker could not be started".into())) });
    };
    let message = Closure::new({
        let tell = tell.clone();
        move |event: MessageEvent| {
            let Some(news) = read(&event.data()) else { return };
            if matches!(news, News::Here(_) | News::Failed(_)) {
                stop();
            }
            tell(news);
        }
    });
    let error = Closure::new(move |event: web_sys::Event| {
        event.prevent_default();
        stop();
        tell(News::Failed("the scene could not be unpacked".into()));
    });
    worker.set_onmessage(Some(message.as_ref().unchecked_ref()));
    worker.set_onerror(Some(error.as_ref().unchecked_ref()));
    let _ = worker.post_message(&wasm_bindgen::module());
    let _ = worker.post_message(&Array::of3(&url.into(), &script.into(), &noise.into()));
    PORT.set(Some(Port { worker, _message: message, _error: error }));
}
fn read(data: &JsValue) -> Option<News> {
    let parts = data.dyn_ref::<Array>()?;
    let number = |i| parts.get(i).as_f64().unwrap_or(0.);
    let bytes = |i| Uint8Array::new(&parts.get(i));
    Some(match parts.get(0).as_string()?.as_str() {
        "share" => News::Share(number(1) as f32, number(2) as u32),
        "noise" => News::Noise(bytes(1)),
        "scene" => match serde_json::from_str(&parts.get(1).as_string()?) {
            Ok(facts) => News::Here(Box::new(Ready { facts, data: [bytes(2), bytes(3)] })),
            Err(e) => News::Failed(e.to_string()),
        },
        _ => News::Failed(parts.get(1).as_string().unwrap_or_default()),
    })
}

/* --------------------------------- in the worker --------------------------------- */

fn post(kind: &str, values: &[JsValue]) {
    let (body, moved) = (Array::of1(&kind.into()), Array::new());
    for value in values {
        body.push(value);
        if value.is_instance_of::<js_sys::ArrayBuffer>() {
            moved.push(value);
        }
    }
    let _ = js_sys::global().unchecked_into::<DedicatedWorkerGlobalScope>().post_message_with_transfer(&body, &moved);
}
/// Entry point: `[scene, script, noise]`. Without a scene it only makes the noise.
#[wasm_bindgen]
pub fn prepare_message(data: JsValue) {
    let Some(data) = data.dyn_ref::<Array>() else { return };
    let (Some(url), Some(script), noise) = (data.get(0).as_string(), data.get(1).as_string(), data.get(2).is_truthy()) else { return };
    let alone = url.is_empty();
    let scene = async move {
        let share = Cell::new(0.);
        let raw = crate::web::load_with(&url, "gzip", move |loaded, size| {
            if loaded >= share.get() + 0.02 {
                share.set(loaded);
                post("share", &[loaded.into(), size.into()]);
            }
        });
        let raw = raw.await?;
        if raw.length() > MAX_BYTES {
            return Err("the scene is too large".to_owned());
        }
        Prepared::read(&raw.to_vec(), &Script::parse(&script)?)
    };
    if !alone {
        spawn_local(async move {
        match scene.await {
            Ok((facts, vertices, indices)) => {
                let facts = serde_json::to_string(&facts).unwrap_or_default();
                post("scene", &[facts.into(), Uint8Array::from(&vertices[..]).buffer().into(), Uint32Array::from(&indices[..]).buffer().into()]);
            }
            Err(reason) => post("failed", &[reason.into()]),
        }
    });
    }
    // While the file is on its way.
    if noise {
        post("noise", &[Uint8Array::from(&oculum_scene::gpu::noise()[..]).buffer().into()]);
    }
}
