//! Browser calls that wgpu and the enabled web-sys features do not expose.
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Worker, WorkerOptions, WorkerType};

#[wasm_bindgen(raw_module = "./loader.js")]
extern "C" {
    /// Downloads, checks and unpacks a file in this thread (`apps/web/loader.js`).
    #[wasm_bindgen(js_name = load, catch)]
    async fn load_file(path: &str, kind: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = load, catch)]
    async fn load_told(path: &str, kind: &str, priority: &str, progress: &Function) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = known, catch)]
    async fn known_file(path: &str) -> Result<JsValue, JsValue>;
}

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

fn boot(key: &str) -> Option<JsValue> {
    get(&get(&js_sys::global(), "__oculumBoot")?, key)
}

/// The name of this build. Its program files are in `b/<build>/`.
pub fn build() -> Option<String> {
    boot("build")?.as_string()
}

/// Starts a module worker from this build's program files, never from a newer one.
pub fn worker(file: &str, name: &str) -> Result<Worker, JsValue> {
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    options.set_name(name);
    let folder = build().map_or_else(|| "./".to_string(), |b| format!("b/{b}/"));
    Worker::new_with_options(&format!("{folder}{file}"), &options)
}

/// A file for the body renderer: downloaded, checked against this build and unpacked, here.
pub async fn load(path: &str, kind: &str) -> Result<Uint8Array, String> {
    contents(load_file(path, kind).await)
}
/// The same for a large file: `progress` gets the share that has arrived and the size.
pub async fn load_with(path: &str, kind: &str, progress: impl Fn(f64, f64) + 'static) -> Result<Uint8Array, String> {
    let progress = wasm_bindgen::closure::Closure::<dyn Fn(f64, f64)>::new(progress);
    contents(load_told(path, kind, "auto", progress.as_ref().unchecked_ref()).await)
}
fn contents(file: Result<JsValue, JsValue>) -> Result<Uint8Array, String> {
    let file = file.map_err(|e| {
        get(&e, "message").and_then(|m| m.as_string()).unwrap_or_else(|| "download failed".into())
    })?;
    Ok(Uint8Array::new(&get(&file, "buffer").ok_or("empty file")?))
}
/// Whether this build has the file.
pub async fn known(path: &str) -> bool {
    known_file(path).await.is_ok_and(|v| v.is_truthy())
}

/// The same with the size of an image, for a window without a loader worker.
pub async fn load_image(path: &str, kind: &str) -> Option<(JsValue, JsValue, JsValue)> {
    let file = load_file(path, kind).await.ok()?;
    let field = |key| get(&file, key).unwrap_or(JsValue::UNDEFINED);
    Some((field("buffer"), field("width"), field("height")))
}

thread_local! {
    /// The hash of every file of this build.
    static HASHES: std::cell::RefCell<std::collections::HashMap<String, String>> = std::cell::RefCell::default();
}

/// The files of this build with their sizes. Leaves out the copy of the program that this
/// browser does not use.
pub async fn file_list() -> Option<Vec<(String, u64)>> {
    let window = web_sys::window()?;
    let url = format!("b/{}/files.json", build()?);
    let response = settle(window.fetch_with_str(&url).into()).await?.dyn_into::<web_sys::Response>().ok()?;
    let data = settle(response.json().ok()?.into()).await?;
    let used = boot("program")?.as_string()?;
    let mut list = Vec::new();
    for entry in Object::entries(get(&data, "files")?.unchecked_ref()).iter() {
        let entry = Array::from(&entry);
        let (Some(path), info) = (entry.get(0).as_string(), Array::from(&entry.get(1))) else { continue };
        if path.starts_with("app_bg.wasm") && path != used {
            continue;
        }
        HASHES.with_borrow_mut(|h| h.insert(path.clone(), info.get(0).as_string().unwrap_or_default()));
        list.push((path, info.get(1).as_f64().unwrap_or(0.) as u64));
    }
    Some(list)
}

/// Fetches a file for later. The service worker checks and stores it. Without one the browser
/// may keep it for a while, which is only a hint.
pub async fn keep(path: &str) -> crate::downloads::Outcome {
    use crate::downloads::Outcome;
    let name = js_sys::encode_uri_component(path);
    if !service_worker_active() {
        let hash = HASHES.with_borrow(|h| h.get(path).cloned()).unwrap_or_default();
        prefetch(&format!("{path}?v={}", js_sys::encode_uri_component(&hash)));
        return Outcome::Kept { hit: false };
    }
    let Some(window) = web_sys::window() else { return Outcome::Failed };
    let request = window.fetch_with_str(&format!("offline-step?asset={name}"));
    let response = settle(request.into()).await.and_then(|r| r.dyn_into::<web_sys::Response>().ok());
    match response {
        Some(r) if r.status() == 204 => Outcome::Kept { hit: r.headers().has("X-Atlas-Hit").unwrap_or(false) },
        Some(r) if r.status() == 507 => Outcome::Full,
        _ => Outcome::Failed,
    }
}

fn prefetch(url: &str) -> Option<()> {
    let head = get(&get(&js_sys::global(), "document")?, "head")?;
    let link = call(&get(&js_sys::global(), "document")?, "createElement", &[&"link".into()])?;
    for (key, value) in [("rel", "prefetch"), ("as", "fetch"), ("href", url)] {
        Reflect::set(&link, &key.into(), &value.into()).ok()?;
    }
    call(&head, "appendChild", &[&link])?;
    Some(())
}

/// Asks the browser not to clear this site's files by itself. `None`: it cannot say.
pub async fn persist() -> Option<bool> {
    let storage = get(&get(&js_sys::global(), "navigator")?, "storage")?;
    settle(call(&storage, "persist", &[])?).await?.as_bool()
}

pub fn storage_get(key: &str) -> Option<String> {
    web_sys::window()?.local_storage().ok()??.get_item(key).ok()?
}

/// Forgets a stored value.
pub fn storage_remove(key: &str) {
    if let Some(store) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = store.remove_item(key);
    }
}

/// Stores a value for the next visit. The error says why it could not.
pub fn storage_set(key: &str, value: &str) -> Result<(), String> {
    let store = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .ok_or("This browser does not allow the site to store anything")?;
    store.set_item(key, value).map_err(|e| {
        match get(&e, "name").and_then(|n| n.as_string()).as_deref() {
            Some("QuotaExceededError") => "The browser's storage for this site is full".into(),
            _ => "The browser refused to store it".into(),
        }
    })
}

/// A note for this tab that survives one reload. Reading it removes it.
pub fn tab_note(key: &str) -> Option<String> {
    let store = web_sys::window()?.session_storage().ok()??;
    let value = store.get_item(key).ok()??;
    let _ = store.remove_item(key);
    Some(value)
}
pub fn set_tab_note(key: &str, value: &str) {
    if let Some(store) = web_sys::window().and_then(|w| w.session_storage().ok().flatten()) {
        let _ = store.set_item(key, value);
    }
}

/// Runs `keep` when the page is about to reload for an update (`index.html`).
pub fn before_update(keep: impl Fn() + 'static) {
    let keep = wasm_bindgen::closure::Closure::<dyn Fn()>::new(keep);
    let _ = Reflect::set(&js_sys::global(), &"__oculumKeep".into(), keep.as_ref());
    keep.forget();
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
/// Pixels per point.
pub fn scale() -> f32 {
    web_sys::window().map_or(1., |w| w.device_pixel_ratio() as f32)
}

/// False only when the address says `?NAME=off`: for comparisons.
pub fn wants(name: &str) -> bool {
    let search = get(&js_sys::global(), "location").and_then(|l| get(&l, "search")).and_then(|s| s.as_string()).unwrap_or_default();
    !search.trim_start_matches('?').split('&').any(|part| part.split_once('=') == Some((name, "off")))
}
/// The computer runs on its battery (as far as the browser tells: Chrome does), or another window has
/// the focus. `watch_thrift` tells the page when that changes.
#[cfg(target_arch = "wasm32")]
pub fn thrift() -> bool {
    let battery = get(&js_sys::global(), "__oculumBattery").and_then(|b| get(&b, "charging")).is_some_and(|c| c.as_bool() == Some(false));
    let away = web_sys::window().and_then(|w| w.document()).and_then(|d| call(&d, "hasFocus", &[])).is_some_and(|f| f.as_bool() == Some(false));
    battery || away
}
#[cfg(target_arch = "wasm32")]
pub fn watch_thrift(changed: fn()) {
    use wasm_bindgen::{JsCast, prelude::Closure};
    let Some(window) = web_sys::window() else { return };
    let tell = Closure::<dyn FnMut()>::new(changed).into_js_value();
    for event in ["focus", "blur"] {
        let _ = window.add_event_listener_with_callback(event, tell.unchecked_ref());
    }
    let Some(asked) = call(&window.navigator(), "getBattery", &[]).and_then(|p| p.dyn_into::<js_sys::Promise>().ok()) else { return };
    wasm_bindgen_futures::spawn_local(async move {
        let Ok(battery) = wasm_bindgen_futures::JsFuture::from(asked).await else { return };
        let _ = call(&battery, "addEventListener", &[&"chargingchange".into(), &tell]);
        let _ = Reflect::set(&js_sys::global(), &"__oculumBattery".into(), &battery);
        changed();
    });
}
/// The system asks for less motion (`prefers-reduced-motion: reduce`).
pub fn reduced_motion() -> bool {
    thread_local! { static QUERY: Option<JsValue> = media("(prefers-reduced-motion: reduce)"); }
    QUERY.with(matches)
}
/// A media query of the page. It stays up to date, so it is made once: `matches` only reads it.
fn media(query: &str) -> Option<JsValue> {
    let global: JsValue = js_sys::global().into();
    call(&global, "matchMedia", &[&query.into()])
}
fn matches(query: &Option<JsValue>) -> bool {
    query.as_ref().and_then(|q| get(q, "matches")).is_some_and(|v| v.is_truthy())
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
    thread_local! {
        static QUERIES: [Option<JsValue>; 2] = ["(pointer: coarse)", "(any-pointer: coarse)"].map(media);
        static TOUCH: bool = get(&js_sys::global(), "navigator")
            .and_then(|n| get(&n, "maxTouchPoints"))
            .and_then(|v| v.as_f64())
            .is_some_and(|n| n > 0.);
    }
    TOUCH.with(|t| *t) || QUERIES.with(|q| q.iter().any(matches))
}

/// The reader has asked the browser to save data.
pub fn saves_data() -> bool {
    let connection = get(&js_sys::global(), "navigator").and_then(|n| get(&n, "connection"));
    connection.and_then(|c| get(&c, "saveData")).and_then(|v| v.as_bool()) == Some(true)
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

/// What index.html found out before the app started: `some`, `none` or `software`.
fn page_gpu() -> Option<String> {
    get(&js_sys::global(), "__oculumGpu").and_then(|v| v.as_string())
}
/// The browser has no WebGPU. The stage shows pictures made at build time.
pub fn no_gpu() -> bool {
    page_gpu().as_deref() == Some("none")
}
/// There is a GPU, but it does not work, so this visit goes on without it.
pub fn fell() -> bool {
    get(&js_sys::global(), "__oculumFell").is_some_and(|v| v.is_truthy())
}
pub fn set_fell() {
    let _ = Reflect::set(&js_sys::global(), &"__oculumFell".into(), &true.into());
}
/// A worker has said something. The start page waits as long as there are such signs.
pub fn alive() {
    let _ = call(&js_sys::global(), "__oculumAlive", &[]);
}
/// Calls the progress bar of the page (apps/web/start.js).
pub fn bar(what: &str, rest: &[JsValue]) {
    let what = JsValue::from(what);
    let args: Vec<&JsValue> = std::iter::once(&what).chain(rest).collect();
    let _ = call(&js_sys::global(), "__oculumBar", &args);
}
/// Starts the page again, this time with the GPU.
pub fn try_gpu_again() {
    if let Some(window) = web_sys::window() {
        if let Ok(Some(store)) = window.session_storage() {
            let _ = store.remove_item("oculum.nogpu");
        }
        if let Some(location) = get(&window, "location") {
            let _ = call(&location, "reload", &[]);
        }
    }
}
/// The interface is drawn on the CPU: there is no GPU, or only one that the CPU simulates. Such
/// a GPU takes seconds for one frame of the interface.
pub fn cpu_interface() -> bool {
    matches!(page_gpu().as_deref(), Some("none" | "software"))
}
/// Milliseconds on a clock that the page and its workers share.
pub fn wall() -> f64 {
    thread_local! {
        /// The clock and where it began: looked up once, asked several times per frame.
        static CLOCK: Option<(JsValue, Function, f64)> = {
            let clock = get(&js_sys::global(), "performance");
            clock.and_then(|c| Some((c.clone(), get(&c, "now")?.dyn_into().ok()?, get(&c, "timeOrigin")?.as_f64()?)))
        };
    }
    CLOCK.with(|c| c.as_ref().and_then(|(clock, now, origin)| Some(now.call0(clock).ok()?.as_f64()? + origin)).unwrap_or(0.))
}
/// Calls `f` with the next display frame, also in a worker. Without such frames, soon.
pub fn next_frame(f: &Function) {
    let global = js_sys::global();
    if call(&global, "requestAnimationFrame", &[f.as_ref()]).is_none() {
        call(&global, "setTimeout", &[f.as_ref(), &16.into()]);
    }
}
/// Resolves with the next display frame. There is none while the tab is hidden.
pub async fn frame() {
    let promise = Promise::new(&mut |resolve, _| next_frame(&resolve));
    let _ = JsFuture::from(promise).await;
}
thread_local! {
    /// A channel to ourselves, and who waits for its messages.
    static BREATH: Option<(web_sys::MessageChannel, js_sys::Array)> = {
        let waiting = js_sys::Array::new();
        web_sys::MessageChannel::new().ok().map(|channel| {
            let queue = waiting.clone();
            let turn = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
                if let Ok(resolve) = queue.shift().dyn_into::<Function>() {
                    let _ = resolve.call0(&JsValue::NULL);
                }
            });
            channel.port1().set_onmessage(Some(turn.as_ref().unchecked_ref()));
            turn.forget();
            (channel, waiting)
        })
    };
}
/// Lets messages and display frames through. `sleep(0)` would take at least 4 ms each time.
pub async fn breathe() {
    let promise = BREATH.with(|b| {
        let (channel, waiting) = b.as_ref()?;
        Some(Promise::new(&mut |resolve, _| {
            waiting.push(&resolve);
            let _ = channel.port2().post_message(&JsValue::NULL);
        }))
    });
    match promise {
        Some(promise) => drop(JsFuture::from(promise).await),
        None => sleep(0).await,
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
