//! One worker owns the GPU devices. Only one request per lane can be in flight.
//! The window holds the scene metadata, the worker transfers its pixel plane.
use super::*;
use js_sys::{Array, Float32Array, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent, Worker, WorkerOptions, WorkerType};

struct Client {
    port: Worker,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _error: Closure<dyn FnMut(web_sys::Event)>,
}
impl Drop for Client {
    fn drop(&mut self) {
        // A failed module import may enqueue both error and message events.
        // Detach JavaScript's handlers before releasing the wasm closures.
        self.port.set_onmessage(None);
        self.port.set_onerror(None);
        self.port.terminate();
    }
}
thread_local! {
    static CLIENT: RefCell<Option<Client>> = const { RefCell::new(None) };
    static DISABLED: Cell<bool> = const { Cell::new(false) };
    static INITIALIZED: Cell<bool> = const { Cell::new(false) };
    static OPENED: Cell<f64> = const { Cell::new(0.) };
    static PENDING: [Cell<Option<Frame>>;LANES] = const { [const { Cell::new(None) };LANES] };
    static IN_WORKER: Cell<bool> = const { Cell::new(false) };
    static CANCELLED: [Cell<bool>; LANES] = const { [const { Cell::new(false) }; LANES] };
}
pub(super) fn starting() -> bool {
    !INITIALIZED.get() && !DISABLED.get()
}
pub(super) fn prepare() {
    if !DISABLED.get() && CLIENT.with_borrow(Option::is_none) {
        match connect() {
            Ok(client) => {
                OPENED.set(crate::perf::now());
                CLIENT.set(Some(client));
            }
            Err(_) => DISABLED.set(true),
        }
    }
}
pub(super) fn check_startup() {
    // Some browsers never dispatch an error for a stalled module import.
    // Do not strand an interactive view behind a dead worker.
    if starting() && OPENED.get() > 0. && crate::perf::now() - OPENED.get() > 6000. {
        fallback();
    }
}
pub(super) fn cancelled(frame: &Frame) -> bool {
    if CANCELLED.with(|lanes|lanes[frame.quality.lane()].get()) {return true;}
    if IN_WORKER.get() {return false;}
    !playback::busy(frame.quality.lane()) && !VIEW.with_borrow(|v| frame.wanted(v))
}
pub(super) fn cancel() {
    cancel_lane(MODEL);
}
pub(super) fn cancel_lane(lane:usize) {
    CANCELLED.with(|lanes|lanes[lane].set(true));
    CLIENT.with_borrow(|client| {
        if let Some(c) = client {
            let _ = c.port.post_message(&JsValue::from(lane as u32));
        }
    });
}
fn fallback() {
    if DISABLED.replace(true) {
        return;
    }
    // A quiet Body workspace warm frame is dropped, never recompiled on the
    // window's main thread where it would stall the skeleton.
    let idle = VIEW.with_borrow(|v| v.requested.is_none());
    PENDING.with(|slots| {
        for (lane, slot) in slots.iter().enumerate() {
            if let Some(f) = slot.take() {
                let warm = idle && lane == MODEL && !playback::busy(lane)
                    && f.scene.camera == CameraPreset::Home;
                if warm {
                    finish(lane, Ok(None));
                } else {
                    local(f);
                }
            }
        }
    });
    spawn_local(async {
        drop(CLIENT.take());
    });
}
fn connect() -> Result<Client, JsValue> {
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    options.set_name("OCULUM eye renderer");
    let port = Worker::new_with_options("./render.js", &options)?;
    let message = Closure::new(|event: MessageEvent| {
        if DISABLED.get() {
            return;
        }
        let data = event.data();
        if data.as_string().as_deref() == Some("incompatible") {
            fallback();
            return;
        }
        if data.as_string().as_deref() == Some("ready") {
            INITIALIZED.set(true);
            return;
        }
        let a = Array::from(&data);
        let lane = a.get(0).as_f64().unwrap_or_default() as usize;
        let Some(mut f) = PENDING.with(|p| p.get(lane).and_then(Cell::take)) else {
            return;
        };
        let payload = a.get(1);
        if let Some(err) = payload.as_string() {
            web_sys::console::warn_1(
                &format!("Eye worker: {err}. Retrying on the window device.").into(),
            );
            local(f);
            fallback();
            return;
        }
        let result = if payload.is_null() {
            None
        } else {
            let bytes = Uint8Array::new(&payload);
            if bytes.length() != 4 * f.w * f.h {
                local(f);
                fallback();
                return;
            }
            f.rgba = bytes.to_vec();
            let class = f.quality.class(f.scene.camera);
            if let Some(budget) = a.get(2).as_f64().filter(|x| *x > 0.) {
                VIEW.with_borrow_mut(|v| v.budgets[class] = Some(budget as f32));
            }
            if let Some(ms) = a.get(3).as_f64() {
                crate::perf::mark("eye-worker-gpu", ms);
            }
            Some(f)
        };
        READY.with(|r| r[lane].set(Some(Ok(result))));
    });
    // Missing worker scripts can emit a generic Event, not an ErrorEvent.
    // Calling ErrorEvent.message on it would trap before the fallback runs.
    let error = Closure::new(|e: web_sys::Event| {
        e.prevent_default();
        let reason = e
            .dyn_ref::<web_sys::ErrorEvent>()
            .map(|e| e.message())
            .unwrap_or_else(|| "module load failed".into());
        web_sys::console::warn_1(&format!("Eye worker unavailable: {reason}").into());
        fallback();
    });
    port.set_onmessage(Some(message.as_ref().unchecked_ref()));
    port.set_onerror(Some(error.as_ref().unchecked_ref()));
    port.post_message(&wasm_bindgen::module())?;
    Ok(Client {
        port,
        _message: message,
        _error: error,
    })
}
fn local(frame: Frame) {
    let lane = frame.quality.lane();
    spawn_local(async move {
        if let Err(e) = begin(frame).await {
            finish(lane, Err(e));
        }
    });
}
pub(super) fn submit(mut f: Frame) {
    CANCELLED.with(|lanes|lanes[f.quality.lane()].set(false));
    prepare();
    if DISABLED.get() {
        local(f);
        return;
    }
    let lane = f.quality.lane();
    let camera = CameraPreset::ALL
        .iter()
        .position(|&x| x == f.scene.camera)
        .unwrap_or(CameraPreset::ALL.len());
    let mut params = [0.; JOB];
    params[..PARAMS].copy_from_slice(&f.scene.params);
    params[PARAMS..].copy_from_slice(&[
        f.w as f32,
        f.h as f32,
        f.quality as u8 as f32,
        camera as f32,
        f.strip,
    ]);
    f.started = crate::perf::now();
    PENDING.with(|p| p[lane].set(Some(f)));
    if CLIENT
        .with_borrow(|c| {
            c.as_ref()
                .unwrap()
                .port
                .post_message(&Float32Array::from(params.as_slice()))
        })
        .is_err()
    {
        fallback();
    }
}

/// Floats per job: the shader's parameters, width, height, quality, camera and strip size.
const JOB: usize = PARAMS + 5;

#[wasm_bindgen]
pub fn eye_cancel(lane:usize) {
    CANCELLED.with(|lanes|if let Some(active)=lanes.get(lane){active.set(true);});
}

#[wasm_bindgen]
pub fn eye_job(values: Vec<f32>) {
    if values.len() != JOB {
        return;
    }
    IN_WORKER.set(true);
    let [w, h, quality, camera, strip] = values[PARAMS..].try_into().unwrap();
    let quality = match quality as u8 {
        0 => Quality::Preview,
        1 => Quality::Moving,
        3 => Quality::Cells,
        _ => Quality::Still,
    };
    CANCELLED.with(|lanes|lanes[quality.lane()].set(false));
    let (w, h) = (w as u32, h as u32);
    let camera = CameraPreset::ALL
        .get(camera as usize)
        .copied()
        .unwrap_or(CameraPreset::Section);
    let scene = Scene {
        camera,
        params: values[..PARAMS].try_into().unwrap(),
        w,
        h,
    };
    local(Frame {
        scene,
        quality,
        w,
        h,
        rgba: Vec::with_capacity((4 * w * h) as usize),
        started: 0.,
        strip,
    });
}

pub(super) fn finish(lane: usize, result: Result<Option<Frame>, String>) {
    if !IN_WORKER.get() {
        READY.with(|r| r[lane].set(Some(result)));
        return;
    }
    let port = js_sys::global().unchecked_into::<DedicatedWorkerGlobalScope>();
    let message = Array::new();
    message.push(&JsValue::from(lane as u32));
    let transfers = Array::new();
    match result {
        Ok(Some(f)) => {
            let pixels = Uint8Array::from(f.rgba.as_slice()).buffer();
            transfers.push(&pixels);
            message.push(&pixels);
            let class = f.quality.class(f.scene.camera);
            let budget = VIEW.with_borrow(|v| v.budgets[class].unwrap_or_default());
            message.push(&JsValue::from(budget));
            message.push(&JsValue::from(crate::perf::now() - f.started));
        }
        Ok(None) => {
            message.push(&JsValue::NULL);
        }
        Err(e) => {
            message.push(&JsValue::from(e));
        }
    }
    let _ = port.post_message_with_transfer(&message, &transfers);
}
