//! Browser calls that wgpu and the enabled web-sys features do not expose.
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

fn get(target: &JsValue, key: &str) -> Option<JsValue> {
    Reflect::get(target, &key.into())
        .ok()
        .filter(|v| !v.is_undefined() && !v.is_null())
}

/// A service worker controls this page, so worker-only routes (offline saving) are served.
pub fn service_worker_active() -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    get(&window.navigator(), "serviceWorker")
        .and_then(|container| get(&container, "controller"))
        .is_some()
}

/// When the worker is disabled, let the browser schedule selected links in
/// its HTTP cache. Prefetch is optional and never holds a decoded mesh in Wasm.
pub fn prefetch(path: &str) -> Option<()> {
    let document = get(&js_sys::global(), "document")?;
    let head = get(&document, "head")?;
    let link = call(&document, "createElement", &[&"link".into()])?;
    for (key, value) in [("rel", "prefetch"), ("as", "fetch"), ("href", path)] {
        Reflect::set(&link, &key.into(), &value.into()).ok()?;
    }
    call(&head, "appendChild", &[&link])?;
    Some(())
}

/// The boot overlay has started to fade (`index.html` sets `__oculumRevealed`), so what the
/// app draws is now actually seen. Startup animations wait for this.
pub fn page_revealed() -> bool {
    match web_sys::window() {
        Some(window) => get(&window, "__oculumRevealed").is_some_and(|v| v.is_truthy()),
        // A dedicated worker has no window; its first render already targets revealed UI.
        None => true,
    }
}
/// Adopt a rotation made while the survey was on screen. Keep the requested
/// pose until the studio has actually delivered a matching frame.
pub fn first_orbit(rendered: [f32; 2]) -> Option<[f32; 2]> {
    let state = get(&js_sys::global(), "__oculumFirst")?;
    if !get(&state,"moved")?.is_truthy() { return None; }
    let yaw = get(&state,"yaw")?.as_f64()? as f32;
    let pitch = get(&state,"pitch")?.as_f64()? as f32;
    if !yaw.is_finite() || !pitch.is_finite() { return None; }
    let pose = [yaw, pitch.clamp(-1.52, 1.52)];
    if rendered == pose {
        let _ = Reflect::set(&state,&"appliedYaw".into(),&yaw.into());
    }
    Some(pose)
}
/// Take the single-use boot fetch, which may have finished before Rune started.
pub async fn boot_survey() -> Option<web_sys::Response> {
    let window = web_sys::window()?;
    let promise = get(&window, "__oculumSurvey")?;
    let _ = Reflect::delete_property(window.as_ref(), &"__oculumSurvey".into());
    settle(promise).await?.dyn_into().ok()
}

/// The system asks for less motion (`prefers-reduced-motion: reduce`).
pub fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|window| call(&window, "matchMedia", &[&"(prefers-reduced-motion: reduce)".into()]))
        .and_then(|query| get(&query, "matches"))
        .is_some_and(|v| v.is_truthy())
}

fn call(target: &JsValue, name: &str, args: &[&JsValue]) -> Option<JsValue> {
    let f = get(target, name)?.dyn_into::<Function>().ok()?;
    Reflect::apply(&f, target, &args.iter().copied().collect::<Array>()).ok()
}

fn object(entries: &[(&str, &JsValue)]) -> JsValue {
    let o = Object::new();
    for (key, value) in entries {
        let _ = Reflect::set(&o, &(*key).into(), value);
    }
    o.into()
}

async fn settle(value: JsValue) -> Option<JsValue> {
    JsFuture::from(value.dyn_into::<Promise>().ok()?).await.ok()
}

/// Keep stalled responses bounded even if the service worker is unavailable.
/// Older engines without AbortSignal.timeout use the browser's own deadline.
pub async fn asset_response(url:&str, timeout_ms:i32)->Option<web_sys::Response> {
    let global=js_sys::global();
    let signal=get(&global,"AbortSignal").and_then(|ctor|call(&ctor,"timeout",&[&timeout_ms.into()]));
    let options=signal.map_or_else(||Object::new().into(),|s|object(&[("signal",&s)]));
    settle(call(&global,"fetch",&[&url.into(),&options])?).await?.dyn_into().ok()
}

/// Compiles a compute shader with `createComputePipelineAsync`, which Chromium
/// runs off its GPU thread. The synchronous wgpu call that follows reuses the
/// cached pipeline, so a cold compile in a worker no longer stalls every other
/// WebGPU device of the page, the atlas skeleton included.
pub async fn precompile(device: &wgpu::Device, code: &str, entry: &str) {
    let Some(device) = device.as_webgpu() else { return };
    let device: &JsValue = device.as_ref();
    // Keep a failed speculative compile out of wgpu's own error scope; the
    // synchronous pipeline that follows reports real errors to the caller.
    call(device, "pushErrorScope", &[&"validation".into()]);
    if let Some(module) = call(device, "createShaderModule", &[&object(&[("code", &code.into())])]) {
        let compute = object(&[("module", &module), ("entryPoint", &entry.into())]);
        let desc = object(&[("layout", &"auto".into()), ("compute", &compute)]);
        if let Some(promise) = call(device, "createComputePipelineAsync", &[&desc]) {
            let _ = settle(promise).await;
        }
    }
    if let Some(scope) = call(device, "popErrorScope", &[]) {
        let _ = settle(scope).await;
    }
}

/// Inflates a gzip response with the browser's native `DecompressionStream`,
/// which works in small chunks instead of one long task on the wasm thread.
/// `None` when the stream API is missing, so callers can fall back.
pub async fn gunzip(response: &web_sys::Response) -> Option<Result<Uint8Array, ()>> {
    let global = js_sys::global();
    let stream = get(&global, "DecompressionStream")?.dyn_into::<Function>().ok()?;
    let body = get(response.as_ref(), "body")?;
    let Ok(inflate) = Reflect::construct(&stream, &Array::of1(&"gzip".into())) else {
        return None;
    };
    let piped = call(&body, "pipeThrough", &[&inflate])?;
    let response = get(&global, "Response")?.dyn_into::<Function>().ok()?;
    let inflated = Reflect::construct(&response, &Array::of1(&piped)).ok()?;
    let buffer = match call(&inflated, "arrayBuffer", &[]) {
        Some(promise) => settle(promise).await,
        None => None,
    };
    Some(buffer.map(|b| Uint8Array::new(&b)).ok_or(()))
}

/// Writes `data[offset..offset + size]` into a GPU buffer without copying it
/// into wasm memory first.
pub fn write(queue: &wgpu::Queue, buffer: &wgpu::Buffer, data: &Uint8Array, offset: u32, size: u32) -> bool {
    let (Some(queue), Some(buffer)) = (queue.as_webgpu(), buffer.as_webgpu()) else {
        return false;
    };
    call(
        queue.as_ref(),
        "writeBuffer",
        &[buffer.as_ref(), &0.into(), &data.buffer(), &(data.byte_offset() + offset).into(), &size.into()],
    )
    .is_some()
}

/// A phone or tablet whose primary pointer is touch.
pub fn handheld() -> bool {
    let coarse = |query: &str| {
        get(&js_sys::global(), "matchMedia")
            .and_then(|f| f.dyn_into::<Function>().ok())
            .and_then(|f| {
                Reflect::apply(&f, &js_sys::global(), &Array::of1(&query.into())).ok()
            })
            .and_then(|m| get(&m, "matches"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    };
    coarse("(pointer: coarse)")
        || coarse("(any-pointer: coarse)")
        || get(&js_sys::global(), "navigator")
            .and_then(|n| get(&n, "maxTouchPoints"))
            .and_then(|v| v.as_f64())
            .is_some_and(|n| n > 0.)
}

/// Respect the browser user's explicit choice to avoid large automatic transfers.
pub fn save_data() -> bool {
    get(&js_sys::global(), "navigator")
        .and_then(|n| get(&n, "connection"))
        .and_then(|c| get(&c, "saveData"))
        .and_then(|v| v.as_bool()) == Some(true)
}

/// The browser reports a metered or deliberately slow connection.
pub fn metered() -> bool {
    let Some(connection) = get(&js_sys::global(), "navigator").and_then(|n| get(&n, "connection"))
    else {
        return false;
    };
    get(&connection, "saveData").and_then(|v| v.as_bool()) == Some(true)
        || get(&connection, "type").and_then(|v| v.as_string()).as_deref() == Some("cellular")
        || matches!(
            get(&connection, "effectiveType").and_then(|v| v.as_string()).as_deref(),
            Some("slow-2g" | "2g" | "3g")
        )
}

/// The browser has no WebGPU (found out by index.html before the app starts). The interface is
/// then drawn on the CPU and the stage shows pictures made at build time.
pub fn no_gpu() -> bool {
    get(&js_sys::global(), "__oculumGpu").and_then(|v| v.as_string()).as_deref() == Some("none")
}
/// Milliseconds on a clock that the page and its workers share.
pub fn wall() -> f64 {
    let performance = get(&js_sys::global(), "performance");
    let part = |name: &str| performance.as_ref().and_then(|p| get(p, name)).and_then(|v| v.as_f64());
    let now = performance.as_ref().and_then(|p| call(p, "now", &[])).and_then(|v| v.as_f64());
    now.unwrap_or(0.) + part("timeOrigin").unwrap_or(0.)
}
/// Calls `f` with the next display frame, also in a worker. Without such frames, soon.
pub fn next_frame(f: &Function) {
    let global = js_sys::global();
    if call(&global, "requestAnimationFrame", &[f.as_ref()]).is_none() {
        call(&global, "setTimeout", &[f.as_ref(), &16.into()]);
    }
}
/// Resolves after `ms` milliseconds.
pub async fn sleep(ms: i32) {
    let promise = Promise::new(&mut |resolve, _| {
        let global = js_sys::global();
        if call(&global, "setTimeout", &[resolve.as_ref(), &ms.into()]).is_none() {
            let _ = resolve.call0(&JsValue::NULL);
        }
    });
    let _ = JsFuture::from(promise).await;
}

/// Toggle browser fullscreen from a Rust UI handler. Uses standard DOM calls through the
/// reflective bridge so no extra web-sys feature is required.
pub fn toggle_fullscreen() {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(doc) = get(&js_sys::global(), "document") else { return };
        // `fullscreenElement` is null (not missing) outside fullscreen: `get` would hide that.
        let active = ["fullscreenElement", "webkitFullscreenElement"].iter().any(|key| {
            Reflect::get(&doc, &(*key).into()).is_ok_and(|v| !v.is_null() && !v.is_undefined())
        });
        let (target, names) = if active {
            (doc.clone(), ["exitFullscreen", "webkitExitFullscreen"])
        } else {
            let Some(root) = get(&doc, "documentElement") else { return };
            (root, ["requestFullscreen", "webkitRequestFullscreen"])
        };
        // Called synchronously from the press handler, inside the user activation window.
        let Some(value) = names.iter().find_map(|name| call(&target, name, &[])) else { return };
        if let Ok(promise) = value.dyn_into::<Promise>() {
            wasm_bindgen_futures::spawn_local(async move {
                let _ = JsFuture::from(promise).await;
            });
        }
    }
}
