//! Mesh rendering is offscreen. Rune owns presentation, overlays and input; colour and
//! structure IDs are delivered together so a pointer always picks the displayed frame.
//! Frames are shaded supersampled and resolved on the GPU (policy in `body::quality`).
use crate::body::{LAYERS, catalog, quality};
use oculum_mesh::{self as mesh, HOME, Layout, RESPIRATORY_CONTEXT, SURVEYS, SYSTEMS};
use std::{
    cell::{Cell, RefCell},
    io::Read,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent, Worker, WorkerOptions, WorkerType};
use wgpu::{util::DeviceExt, *};

struct Layer {
    vertices: Buffer,
    indices: Buffer,
    /// Baked per-vertex surface terms (`Unorm8x4`: AO, fat, contact, spare), when the pack
    /// ships a `.surface` sidecar. Without one the draw reads `Studio::neutral`.
    surface: Option<Buffer>,
    ranges: Vec<(usize, std::ops::Range<u32>)>,
}
/// The neutral surface record: fully open (AO 1), no fat, no contact.
const NEUTRAL_SURFACE: [u8; 4] = [255, 0, 0, 0];
/// Opaque surfaces grow by this many delivered pixels (see `model.wgsl`).
const THIN_GROWTH: f32 = 0.3;
/// `View` uniform: camera, frame, mood, and the cardiac section normal and rate.
const VIEW_FLOATS: usize = 36;
/// `Finish` uniform: two vec4.
const FINISH_FLOATS: usize = 12;
/// Target sets kept alive: the coarse moving size and the settled size, so starting and
/// ending a drag never reallocates.
const TARGET_SETS: usize = 2;

/// Who a frame is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tag {
    /// The body stage.
    Main,
    /// A rail preview (see `body::thumbs`).
    Thumb(u32),
}

/// Render targets for one frame size: the scene is shaded at the supersampled `inner` size
/// and filtered to the delivered `outer` size. wgpu's web backend only frees GPU memory when
/// JavaScript collects the objects, so sets are destroyed explicitly when evicted.
struct Targets {
    inner: (u32, u32),
    outer: (u32, u32),
    textures: Vec<Texture>,
    normal: TextureView,
    depth: TextureView,
    contacts: TextureView,
    lit: TextureView,
    ids: TextureView,
    out: TextureView,
    out_ids: TextureView,
    /// Baked surface terms per shaded pixel (AO, fat, contact, spare).
    surface: TextureView,
    /// Bind groups for the four passes, built once per set.
    groups: Option<[BindGroup; 4]>,
}
impl Targets {
    fn output(&self) -> &Texture {
        &self.textures[5]
    }
    fn output_ids(&self) -> &Texture {
        &self.textures[6]
    }
}
impl Drop for Targets {
    fn drop(&mut self) {
        for t in &self.textures {
            t.destroy();
        }
    }
}
/// Staging buffer for frame readback, reused while the frame size holds.
struct Readback(Buffer);
impl Drop for Readback {
    fn drop(&mut self) {
        self.0.destroy();
    }
}
struct Studio {
    dev: Device,
    queue: Queue,
    /// Geometry pass for packs with a surface sidecar (second vertex buffer per vertex) and
    /// for packs without one (the 4-byte `neutral` buffer stepped per instance). Both share
    /// one explicit layout, so one bind group serves both.
    geometry: RenderPipeline,
    geometry_plain: RenderPipeline,
    neutral: Buffer,
    contacts: RenderPipeline,
    lighting: RenderPipeline,
    present: RenderPipeline,
    fibres: Buffer,
    materials: Buffer,
    camera: Buffer,
    finishing: Buffer,
    colors: Option<Buffer>,
    /// Most recently used first.
    targets: Vec<Targets>,
    readback: Option<Readback>,
    layers: [Option<Layer>; 64],
}
pub struct Frame {
    pub view_key: u64,
    /// Hash of the visible ID geometry/motion (no style or clock phase), used
    /// by label anchors to invalidate only when the picking plane really changes.
    pub geometry: u64,
    pub orbit: [f32; 2],
    pub camera: [f32; 8],
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub ids: Vec<u8>,
    pub key: u64,
    pub tag: Tag,
    /// Logical stage size (points) the frame covers.
    pub stage: [f32; 2],
}
#[derive(Clone)]
pub struct Job {
    pub view_key: u64,
    pub key: u64,
    pub geometry: u64,
    pub tag: Tag,
    /// Delivered frame size in pixels.
    pub width: u32,
    pub height: u32,
    /// Supersampling per axis: shade at `width*scale x height*scale`, then box-filter each
    /// delivered pixel's footprint in linear light. `1.0` shades at the delivered size.
    pub scale: f32,
    /// Logical stage size (points) the frame covers.
    pub stage: [f32; 2],
    /// Cinematic finish: vignette strength (0 for print and diagram styles).
    pub vignette: f32,
    pub contrast: [f32; 4],
    /// Sub-LSB dither against banding in the studio gradient (off for films and flat styles).
    pub dither: bool,
    /// Transparent background with coverage alpha (rail previews).
    pub cutout: bool,
    /// Film grain in the delivered frame (organ close-ups), 0 for none.
    pub grain: f32,
    pub view: [f32; 24],
    /// Organ close-up look: surround tint (linear RGB) and strength (0 = studio).
    pub mood: [f32; 4],
    // Per part: 0 hidden, bit 31 non-pickable regional context, bits 24..30
    // pose segment, low 24 bits RGB. Context shares the ordinary mesh draw.
    pub colors: Vec<u32>,
    pub dimmed: Vec<usize>,
    pub mask: u64,
}
thread_local! {
    static GPU: RefCell<Option<Studio>> = const { RefCell::new(None) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static FRAME: Cell<Option<Result<Frame,String>>> = const { Cell::new(None) };
    static STARTED: Cell<f64> = const { Cell::new(0.) };
    static DRAWN: Cell<f64> = const { Cell::new(0.) };
    /// Packs downloading now (bit per pack).
    static INFLIGHT: Cell<u64> = const { Cell::new(0) };
    /// Downloaded packs waiting for the device to upload them.
    static ARRIVED: RefCell<Vec<Arrival>> = const { RefCell::new(Vec::new()) };
    static FAILED: Cell<u64> = const { Cell::new(0) };
    static VIEW: Cell<u64> = const { Cell::new(0) };
    static WAKE: Cell<bool> = const { Cell::new(false) };
    /// Bumped whenever the set of drawable packs changes, so the stage redraws.
    static RESIDENT: Cell<u64> = const { Cell::new(0) };
    /// The device was lost: the next job recreates the studio and reloads meshes.
    static LOST: Cell<bool> = const { Cell::new(false) };
    static SOFTWARE: Cell<bool> = const { Cell::new(false) };
    /// Raw WebGPU device/queue, created without compiling the studio pipelines so the
    /// guide-scene fallback can use it even when the body mesh renderer lives in a worker.
    static RAW: RefCell<Option<(Device, Queue)>> = const { RefCell::new(None) };
    static RAW_PENDING: Cell<bool> = const { Cell::new(false) };
    static WORKER_ROLE: Cell<bool> = const { Cell::new(false) };
    static WORKER_STATE: Cell<u8> = const { Cell::new(0) };
    static WORKER_CLIENT: RefCell<Option<BodyClient>> = const { RefCell::new(None) };
    static WORKER_AT: Cell<f64> = const { Cell::new(0.) };
    static WORKER_JOB_AT: Cell<f64> = const { Cell::new(0.) };
    static NEXT_JOB: Cell<u32> = const { Cell::new(1) };
    static JOB_ID: Cell<u32> = const { Cell::new(0) };
    static ACTIVE_JOB: Cell<u32> = const { Cell::new(0) };
    static QUEUED_JOB: RefCell<Option<(u32, Job)>> = const { RefCell::new(None) };
    static LAST_REQUEST: Cell<Option<(u64, bool, bool)>> = const { Cell::new(None) };
    static LAST_PREVIEW: Cell<u64> = const { Cell::new(u64::MAX) };
    static QUEUED_RETRY: Cell<bool> = const { Cell::new(false) };
    static WORKER_HOME: Cell<bool> = const { Cell::new(false) };
    static WORKER_HANDHELD: Cell<bool> = const { Cell::new(false) };
    static WORKER_PREVIEW: Cell<u64> = const { Cell::new(u64::MAX) };
    static MIRROR: RefCell<Mirror> = const { RefCell::new(Mirror::new()) };
    static ADAPTER: RefCell<String> = const { RefCell::new(String::new()) };
    /// Worker-side body job waiting for the shared device while a guide job owns it.
    static DEFERRED_JOB: RefCell<Option<(u32, Job)>> = const { RefCell::new(None) };
}
#[derive(Clone, Copy)]
struct Mirror {
    resident: u64,
    generation: u64,
    failed: u64,
    view: u64,
    progress: f32,
    loading: bool,
    downloading: bool,
}
impl Mirror {
    const fn new() -> Self {
        Self { resident: 0, generation: 0, failed: 0, view: 0, progress: -1., loading: false, downloading: false }
    }
}
struct BodyClient {
    port: Worker,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _error: Closure<dyn FnMut(web_sys::Event)>,
}
pub(super) fn software() -> bool { SOFTWARE.get() }
/// Worker-side: a body job is currently rendering/reading back.
pub(in crate::body) fn worker_body_busy() -> bool { worker_thread() && BUSY.get() }
/// Worker-side: start a body job that was deferred while a guide scene job was active.
pub(in crate::body) fn worker_resume_body() {
    if !worker_thread() || BUSY.get() || super::zoom::tiles::worker_scene_busy() { return; }
    if let Some((id, job)) = DEFERRED_JOB.with_borrow_mut(|d| d.take()) {
        submit_local(job, id);
    }
}
pub(in crate::body) fn adapter_info() -> String { ADAPTER.with_borrow(|s| s.clone()) }
pub(in crate::body) fn worker_state() -> u8 { WORKER_STATE.get() }
pub(super) fn scene_device() -> Option<(Device, Queue)> {
    if LOST.replace(false) {
        // Shared raw device was lost: forget both users and rebuild off the interaction path.
        RAW.with_borrow_mut(|raw| *raw = None);
        GPU.with_borrow_mut(|gpu| *gpu = None);
        RESIDENT.set(RESIDENT.get().wrapping_add(1));
        WAKE.set(true);
        spawn_local(async {
            match ensure_raw_device().await {
                Ok(_) => invalidate(),
                Err(e) => web_sys::console::warn_1(&format!("Raw WebGPU device unavailable: {e}").into()),
            }
        });
        return None;
    }
    let raw = RAW.with_borrow(|raw| raw.clone());
    if raw.is_none() {
        spawn_local(async {
            match ensure_raw_device().await {
                Ok(_) => invalidate(),
                Err(e) => web_sys::console::warn_1(&format!("Raw WebGPU device unavailable: {e}").into()),
            }
        });
    }
    raw
}
fn worker_thread() -> bool { WORKER_ROLE.get() }
/// Main-thread access to the shared anatomy worker for guide scene jobs.
pub(in crate::body) fn shared_worker_ready() -> bool {
    !worker_thread() && WORKER_STATE.get() == 2
}
pub(in crate::body) fn shared_worker_failed() -> bool {
    !worker_thread() && WORKER_STATE.get() == 3
}
pub(in crate::body) fn shared_post(msg: &js_sys::Array) -> bool {
    !worker_thread() && WORKER_STATE.get() == 2 && send_worker(msg)
}
/// Worker-side device for the guide scene jobs: reuse the whole-body worker's
/// existing wgpu device instead of creating another WebGPU device (device creation
/// is slow and multiple devices contend on software and virtualized adapters).
pub(in crate::body) async fn worker_scene_device() -> Option<(Device, Queue)> {
    if !worker_thread() { return None; }
    ensure_raw_device().await.ok()
}
/// True while body frames are (or are about to be) rendered in the background worker.
pub(super) fn worker_rendering() -> bool {
    !worker_thread() && WORKER_STATE.get() != 3
}
fn worker_engaged() -> bool { !worker_thread() && matches!(WORKER_STATE.get(), 1 | 2) }
/// Downloads at once: enough to keep the link busy, few enough that the first packs finish
/// early instead of all of them finishing late.
const MAX_INFLIGHT: u32 = 3;
fn loading_local() -> bool {
    downloading_local() || !ARRIVED.with_borrow(Vec::is_empty)
}
fn downloading_local() -> bool { INFLIGHT.get() != 0 }
/// A mesh pack is downloading.
pub(super) fn loading() -> bool {
    if worker_engaged() {
        worker_check_timeout();
        MIRROR.with_borrow(|m| m.loading)
    } else { loading_local() }
}
pub(super) fn downloading() -> bool {
    if worker_engaged() { MIRROR.with_borrow(|m| m.downloading) } else { downloading_local() }
}
pub(super) fn changed() -> bool {
    if worker_engaged() {
        worker_check_timeout();
        WAKE.replace(false)
    } else { WAKE.replace(false) || LOST.get() }
}

pub(super) fn retry() {
    if worker_engaged() {
        LAST_REQUEST.set(None);
        if WORKER_STATE.get() == 2 { send_body_retry(); } else { QUEUED_RETRY.set(true); }
        return;
    }
    FAILED.set(FAILED.get() & !VIEW.get());
    invalidate();
}

fn invalidate() {
    RESIDENT.set(RESIDENT.get().wrapping_add(1));
    WAKE.set(true);
}

fn failed_detail_of(view: u64, failed: u64) -> Option<&'static str> {
    let slot = (view & failed & !SURVEYS).trailing_zeros() as usize;
    if slot == RESPIRATORY_CONTEXT { return LAYERS.get(7).map(|l| l.1); }
    mesh::model(slot)
        .and_then(|m| LAYERS.get(m.layer))
        .map(|l| l.1)
}
fn failed_detail_local() -> Option<&'static str> {
    failed_detail_of(VIEW.get(), FAILED.get())
}
pub(super) fn failed_detail() -> Option<&'static str> {
    if worker_engaged() {
        let (view, failed) = MIRROR.with_borrow(|m| (m.view, m.failed));
        failed_detail_of(view, failed)
    } else { failed_detail_local() }
}
/// Changes whenever packs become drawable (or are lost with the device); part of the stage's
/// frame key, so each arrival refreshes the picture.
pub(super) fn resident_generation() -> u64 {
    if worker_engaged() { MIRROR.with_borrow(|m| m.generation) } else { RESIDENT.get() }
}
/// Bitmask of drawable packs only (no counter/cache invalidation noise). Label anchors
/// key on this so a failed/unrelated pack invalidation does not rescan the picking plane.
pub(super) fn resident_bits() -> u64 {
    if worker_engaged() { MIRROR.with_borrow(|m| m.resident) } else { resident() }
}

/// Per-view progress counts bytes of complete, verified geometry. Exclude the
/// survey, other tabs and optional surface decoration from the denominator.
fn progress_local() -> Option<f32> {
    let active = VIEW.get();
    let ready = resident();
    if active & !ready == 0 || failed_detail_local().is_some() {
        return None;
    }
    let mut total = 0usize;
    let mut done = 0usize;
    for model in mesh::MODELS.iter().filter(|m| active & (1 << m.slot) != 0) {
        total += model.bytes();
        if ready & (1 << model.slot) != 0 {
            done += model.bytes();
        }
    }
    (total > 0).then(|| done as f32 / total as f32)
}
pub(super) fn progress() -> Option<f32> {
    if worker_engaged() {
        let p = MIRROR.with_borrow(|m| m.progress);
        (p >= 0.).then_some(p)
    } else { progress_local() }
}
/// Inflated pack contents, kept in the browser's memory when it can inflate them.
enum Mesh {
    Js(js_sys::Uint8Array),
    Wasm(Vec<u8>),
}
/// A downloaded pack: geometry plus its optional surface sidecar.
struct Arrival {
    pack: usize,
    layout: Layout,
    mesh: Mesh,
    surface: Option<Mesh>,
}
pub fn take() -> Option<Result<Frame, String>> {
    FRAME.take()
}
fn worker_check_timeout() {
    let now = crate::perf::now();
    if WORKER_STATE.get() == 1 && now - WORKER_AT.get() > 45_000. {
        worker_fallback("startup timeout");
    } else if WORKER_STATE.get() == 2 && BUSY.get() && ACTIVE_JOB.get() != 0
        && WORKER_JOB_AT.get() > 0. && now - WORKER_JOB_AT.get() > 120_000.
    {
        // A lost GPU device can leave readback pending forever; recover instead
        // of holding BUSY and polling for the rest of the session.
        worker_fallback("job timeout");
    }
}
fn worker_fallback(reason: &str) {
    if worker_thread() || WORKER_STATE.replace(3) == 3 { return; }
    web_sys::console::warn_1(&format!("Body worker unavailable ({reason}); rendering on the window thread.").into());
    if let Some(client) = WORKER_CLIENT.with_borrow_mut(|c| c.take()) {
        client.port.set_onmessage(None);
        client.port.set_onerror(None);
        client.port.terminate();
    }
    super::zoom::tiles::shared_worker_unavailable();
    QUEUED_JOB.with_borrow_mut(|q| *q = None);
    QUEUED_RETRY.set(false);
    LAST_REQUEST.set(None);
    LAST_PREVIEW.set(u64::MAX);
    ACTIVE_JOB.set(0);
    BUSY.set(false);
    WAKE.set(true);
    MIRROR.with_borrow_mut(|m| *m = Mirror::new());
    VIEW.set(0);
    FAILED.set(0);
    crate::perf::mark("body-worker-failed", 1.);
}
fn worker_mode() -> bool {
    if worker_thread() { return false; }
    match WORKER_STATE.get() {
        3 => false,
        2 | 1 => true,
        _ => {
            connect_body_worker();
            WORKER_STATE.get() != 3
        }
    }
}
fn connect_body_worker() {
    WORKER_STATE.set(1);
    WORKER_AT.set(crate::perf::now());
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    options.set_name("OCULUM body renderer");
    let port = match Worker::new_with_options("./render.js", &options) {
        Ok(port) => port,
        Err(_) => { worker_fallback("worker creation failed"); return; }
    };
    let message = Closure::new(|event: MessageEvent| body_worker_message(event.data()));
    let error = Closure::new(|event: web_sys::Event| {
        event.prevent_default();
        worker_fallback("module load failed");
    });
    port.set_onmessage(Some(message.as_ref().unchecked_ref()));
    port.set_onerror(Some(error.as_ref().unchecked_ref()));
    if port.post_message(&wasm_bindgen::module()).is_err() {
        worker_fallback("module message failed");
        return;
    }
    WORKER_CLIENT.with_borrow_mut(|c| {
        *c = Some(BodyClient { port, _message: message, _error: error });
    });
}
fn send_worker(msg: &js_sys::Array) -> bool {
    WORKER_CLIENT.with_borrow(|c| c.as_ref().is_some_and(|c| c.port.post_message(msg).is_ok()))
}
fn send_body_request(mask: u64, home: bool, handheld: bool) {
    let msg = js_sys::Array::new();
    msg.push(&JsValue::from_str("body"));
    msg.push(&JsValue::from(3u32));
    msg.push(&JsValue::from(mask as u32));
    msg.push(&JsValue::from((mask >> 32) as u32));
    msg.push(&JsValue::from(u32::from(home)));
    msg.push(&JsValue::from(u32::from(handheld)));
    if !send_worker(&msg) { worker_fallback("request post failed"); }
}
fn send_body_retry() {
    let msg = js_sys::Array::new();
    msg.push(&JsValue::from_str("body"));
    msg.push(&JsValue::from(4u32));
    if !send_worker(&msg) { worker_fallback("retry post failed"); }
}
fn send_body_preview(mask: u64) {
    let msg = js_sys::Array::new();
    msg.push(&JsValue::from_str("body"));
    msg.push(&JsValue::from(5u32));
    msg.push(&JsValue::from(mask as u32));
    msg.push(&JsValue::from((mask >> 32) as u32));
    if !send_worker(&msg) { worker_fallback("preview post failed"); }
}
fn send_body_job(id: u32, job: &Job) {
    WORKER_JOB_AT.set(crate::perf::now());
    crate::perf::mark("body-worker-job", 1.);
    let mut meta = [0u32; 20];
    meta[0] = job.width;
    meta[1] = job.height;
    meta[2] = job.stage[0].to_bits();
    meta[3] = job.stage[1].to_bits();
    meta[4] = job.scale.to_bits();
    meta[5] = job.vignette.to_bits();
    meta[6] = job.grain.to_bits();
    meta[7] = u32::from(job.dither) | (u32::from(job.cutout) << 1);
    match job.tag {
        Tag::Main => { meta[8] = 0; meta[9] = 0; }
        Tag::Thumb(tag) => { meta[8] = 1; meta[9] = tag; }
    }
    meta[10] = job.mask as u32;
    meta[11] = (job.mask >> 32) as u32;
    meta[12] = job.view_key as u32;
    meta[13] = (job.view_key >> 32) as u32;
    meta[14] = job.key as u32;
    meta[15] = (job.key >> 32) as u32;
    meta[16] = job.colors.len() as u32;
    meta[17] = job.dimmed.len() as u32;
    meta[18] = job.geometry as u32;
    meta[19] = (job.geometry >> 32) as u32;
    let fmeta: Vec<f32> = job.view.into_iter()
        .chain(job.mood).chain(job.contrast).collect();
    let dimmed: Vec<u32> = job.dimmed.iter().map(|&v| v as u32).collect();
    let msg = js_sys::Array::new();
    msg.push(&JsValue::from_str("body"));
    msg.push(&JsValue::from(1u32));
    msg.push(&JsValue::from(id));
    msg.push(&js_sys::Uint32Array::from(meta.as_slice()));
    msg.push(&js_sys::Float32Array::from(fmeta.as_slice()));
    let colors = js_sys::Uint32Array::from(job.colors.as_slice());
    let dim = js_sys::Uint32Array::from(dimmed.as_slice());
    let transfers = js_sys::Array::new();
    transfers.push(&colors.buffer());
    transfers.push(&dim.buffer());
    msg.push(&colors);
    msg.push(&dim);
    let ok = WORKER_CLIENT.with_borrow(|c| c.as_ref().is_some_and(|c| {
        c.port.post_message_with_transfer(&msg, &transfers).is_ok()
    }));
    if !ok { worker_fallback("job post failed"); }
}
fn body_worker_message(data: JsValue) {
    if let Some(text) = data.as_string() {
        if text == "ready" {
            WORKER_STATE.set(2);
            crate::perf::mark("body-worker-ready", 1.);
            crate::perf::mark("body-worker-startup", crate::perf::now() - WORKER_AT.get());
            if let Some((mask, home, handheld)) = LAST_REQUEST.take() {
                send_body_request(mask, home, handheld);
                LAST_REQUEST.set(Some((mask, home, handheld)));
            }
            let preview = LAST_PREVIEW.get();
            if preview != u64::MAX { send_body_preview(preview); }
            if QUEUED_RETRY.replace(false) { send_body_retry(); }
            if let Some((id, job)) = QUEUED_JOB.with_borrow_mut(|q| q.take()) {
                send_body_job(id, &job);
            }
            super::zoom::tiles::shared_worker_ready();
        } else if text == "incompatible" {
            worker_fallback("incompatible module");
        }
        return;
    }
    if !js_sys::Array::is_array(&data) { return; }
    let a = js_sys::Array::from(&data);
    // Guide scene replies on the shared worker start with a numeric kind (1 frame,
    // 2 probe; render.js answers ['scene', ...] with those raw arrays).
    if a.get(0).as_f64().is_some() {
        super::zoom::tiles::scene_worker_message(data.clone());
        return;
    }
    match a.get(1).as_f64().unwrap_or(0.) as u32 {
        2 => {
            let apply_started = crate::perf::now();
            let id = a.get(2).as_f64().unwrap_or(0.) as u32;
            let meta = js_sys::Uint32Array::new(&a.get(3)).to_vec();
            let fmeta = js_sys::Float32Array::new(&a.get(4)).to_vec();
            if meta.len() < 11 || fmeta.len() < 12 || id != ACTIVE_JOB.get() { return; }
            let (width, height) = (meta[0], meta[1]);
            let tag = if meta[2] == 0 { Tag::Main } else { Tag::Thumb(meta[3]) };
            let view_key = u64::from(meta[4]) | (u64::from(meta[5]) << 32);
            let key = u64::from(meta[6]) | (u64::from(meta[7]) << 32);
            let geometry = u64::from(meta[9]) | (u64::from(meta[10]) << 32);
            let draw_ms = f32::from_bits(meta[8]);
            let rgba = js_sys::Uint8Array::new(&a.get(5)).to_vec();
            let ids = js_sys::Uint8Array::new(&a.get(6)).to_vec();
            if width == 0 || height == 0
                || rgba.len() != width as usize * height as usize * 4
                || ids.len() != width as usize * height as usize * 4
            {
                worker_fallback("frame size mismatch");
                return;
            }
            let frame = Frame {
                view_key,
                geometry,
                orbit: [fmeta[0], fmeta[1]],
                camera: fmeta[2..10].try_into().unwrap(),
                width,
                height,
                rgba,
                ids,
                key,
                tag,
                stage: [fmeta[10], fmeta[11]],
            };
            BUSY.set(false);
            ACTIVE_JOB.set(0);
            crate::perf::mark("body-frame-worker", f64::from(draw_ms));
            crate::perf::mark("body-frame-px", f64::from(width) * 10_000. + f64::from(height));
            if tag == Tag::Main && draw_ms > 0. {
                quality::mesh_frame(f64::from(draw_ms));
            }
            FRAME.set(Some(Ok(frame)));
            WAKE.set(true);
            crate::perf::mark("body-worker-apply", crate::perf::now() - apply_started);
        }
        6 => {
            // Status has no job id: [body, 6, meta, fmeta] (unlike frames/errors,
            // which carry the job id at index 2).
            let meta = js_sys::Uint32Array::new(&a.get(2)).to_vec();
            let fmeta = js_sys::Float32Array::new(&a.get(3)).to_vec();
            if meta.len() < 10 || fmeta.is_empty() { return; }
            let resident = u64::from(meta[0]) | (u64::from(meta[1]) << 32);
            let generation = u64::from(meta[2]) | (u64::from(meta[3]) << 32);
            let failed = u64::from(meta[4]) | (u64::from(meta[5]) << 32);
            let view = u64::from(meta[6]) | (u64::from(meta[7]) << 32);
            let flags = meta[8];
            let progress = fmeta[0];
            MIRROR.with_borrow_mut(|m| {
                let changed = m.resident != resident || m.generation != generation
                    || m.failed != failed || m.loading != (flags & 1 != 0)
                    || m.downloading != (flags & 2 != 0) || m.progress != progress;
                m.resident = resident;
                m.generation = generation;
                m.failed = failed;
                m.view = view;
                m.progress = progress;
                m.loading = flags & 1 != 0;
                m.downloading = flags & 2 != 0;
                if changed {
                    WAKE.set(true);
                    crate::perf::mark("body-packs", resident.count_ones() as f64);
                    crate::perf::mark("body-loading", if flags & 1 != 0 { 1. } else { 0. });
                }
            });
            if flags & 4 != 0 && !SOFTWARE.replace(true) {
                crate::perf::mark("gpu-software", 1.);
            }
        }
        8 => {
            let id = a.get(2).as_f64().unwrap_or(0.) as u32;
            let message = a.get(3).as_string().unwrap_or_else(|| "Body renderer failed".into());
            if id == ACTIVE_JOB.get() {
                BUSY.set(false);
                ACTIVE_JOB.set(0);
                crate::perf::mark("body-worker-error", 1.);
                FRAME.set(Some(Err(message)));
                WAKE.set(true);
            }
        }
        10 => {
            if let Some(text) = a.get(2).as_string() {
                ADAPTER.replace(text);
                WAKE.set(true);
            }
        }
        9 => {
            let id = a.get(2).as_f64().unwrap_or(0.) as u32;
            if id == ACTIVE_JOB.get() || ACTIVE_JOB.get() == 0 {
                BUSY.set(false);
                ACTIVE_JOB.set(0);
                crate::perf::mark("body-worker-release", 1.);
                WAKE.set(true);
            }
        }
        _ => {}
    }
}
fn body_worker_port() -> DedicatedWorkerGlobalScope {
    js_sys::global().unchecked_into::<DedicatedWorkerGlobalScope>()
}
fn post_worker_status() {
    if !worker_thread() { return; }
    let resident = resident();
    let generation = RESIDENT.get();
    let failed = FAILED.get();
    let view = VIEW.get();
    let flags = u32::from(loading_local()) | (u32::from(downloading_local()) << 1) | (u32::from(SOFTWARE.get()) << 2);
    let meta = [
        resident as u32, (resident >> 32) as u32,
        generation as u32, (generation >> 32) as u32,
        failed as u32, (failed >> 32) as u32,
        view as u32, (view >> 32) as u32,
        flags, 0,
    ];
    let progress = progress_local().unwrap_or(-1.);
    let fmeta = [progress];
    let msg = js_sys::Array::new();
    msg.push(&JsValue::from_str("body"));
    msg.push(&JsValue::from(6u32));
    msg.push(&js_sys::Uint32Array::from(meta.as_slice()));
    msg.push(&js_sys::Float32Array::from(fmeta.as_slice()));
    let _ = body_worker_port().post_message(&msg);
}
fn post_worker_frame(id: u32, frame: Frame, draw_ms: f32) {
    let mut meta = [0u32; 11];
    meta[0] = frame.width;
    meta[1] = frame.height;
    match frame.tag {
        Tag::Main => { meta[2] = 0; meta[3] = 0; }
        Tag::Thumb(tag) => { meta[2] = 1; meta[3] = tag; }
    }
    meta[4] = frame.view_key as u32;
    meta[5] = (frame.view_key >> 32) as u32;
    meta[6] = frame.key as u32;
    meta[7] = (frame.key >> 32) as u32;
    meta[8] = draw_ms.to_bits();
    meta[9] = frame.geometry as u32;
    meta[10] = (frame.geometry >> 32) as u32;
    let fmeta: Vec<f32> = frame.orbit.into_iter()
        .chain(frame.camera).chain(frame.stage).collect();
    let rgba = js_sys::Uint8Array::from(frame.rgba.as_slice());
    let ids = js_sys::Uint8Array::from(frame.ids.as_slice());
    let rgba_buf = rgba.buffer();
    let ids_buf = ids.buffer();
    let msg = js_sys::Array::new();
    msg.push(&JsValue::from_str("body"));
    msg.push(&JsValue::from(2u32));
    msg.push(&JsValue::from(id));
    msg.push(&js_sys::Uint32Array::from(meta.as_slice()));
    msg.push(&js_sys::Float32Array::from(fmeta.as_slice()));
    msg.push(&rgba_buf);
    msg.push(&ids_buf);
    let transfers = js_sys::Array::new();
    transfers.push(&rgba_buf);
    transfers.push(&ids_buf);
    let _ = body_worker_port().post_message_with_transfer(&msg, &transfers);
}
fn post_worker_error(id: u32, message: &str) {
    if !worker_thread() { return; }
    let msg = js_sys::Array::new();
    msg.push(&JsValue::from_str("body"));
    msg.push(&JsValue::from(8u32));
    msg.push(&JsValue::from(id));
    msg.push(&JsValue::from_str(message));
    let _ = body_worker_port().post_message(&msg);
}
fn post_worker_release(id: u32) {
    if !worker_thread() { return; }
    let msg = js_sys::Array::new();
    msg.push(&JsValue::from_str("body"));
    msg.push(&JsValue::from(9u32));
    msg.push(&JsValue::from(id));
    let _ = body_worker_port().post_message(&msg);
}
/// Device and queue only. Downloads run independently even during GPU readback.
pub fn submit(job: Job) {
    if !worker_thread() && worker_mode() {
        if BUSY.replace(true) { return; }
        let id = NEXT_JOB.get().max(1);
        NEXT_JOB.set(id.wrapping_add(1).max(1));
        ACTIVE_JOB.set(id);
        WORKER_JOB_AT.set(crate::perf::now());
        if WORKER_STATE.get() == 2 {
            send_body_job(id, &job);
        } else {
            QUEUED_JOB.with_borrow_mut(|q| *q = Some((id, job)));
        }
        return;
    }
    submit_local(job, 0);
}
fn submit_local(mut job: Job, id: u32) {
    if worker_thread() && super::zoom::tiles::worker_scene_busy() {
        DEFERRED_JOB.with_borrow_mut(|d| {
            if d.is_none() { *d = Some((id, job)); }
        });
        return;
    }
    if BUSY.replace(true) { return; }
    JOB_ID.set(id);
    STARTED.set(crate::perf::now());
    spawn_local(async move {
        if let Err(message) = ensure_device().await {
            finish(Err(message));
            return;
        }
        if worker_thread() { post_worker_status(); }
        // The first job can be planned before the adapter is known; apply the
        // software cap here too so even that frame never shades at full size.
        if job.tag == Tag::Main && SOFTWARE.get() {
            let mut plan = quality::Plan { width: job.width, height: job.height, supersample: job.scale };
            quality::cap_software(&mut plan, true);
            job.width = plan.width;
            job.height = plan.height;
            job.scale = plan.supersample;
        }
        // Keep the same tier through a drag. A moving view without any geometry
        // can still accept its first upload.
        if job.view[14] != 0.0 || !drawable(&job) {
            install_arrived();
        }
        if job.mask != 0 && !drawable(&job) {
            if !loading_local()
                && let Some(layer) = failed_detail_local()
            {
                finish(Err(format!("Could not load {layer}.")));
                return;
            }
            BUSY.set(false);
            if worker_thread() {
                post_worker_release(id);
                post_worker_status();
                super::zoom::tiles::worker_body_done();
            }
            return;
        }
        DRAWN.set(crate::perf::now());
        GPU.with_borrow_mut(|gpu| gpu.as_mut().unwrap().draw(job));
    });
}
fn finish(frame: Result<Frame, String>) {
    if !BUSY.replace(false) { return; }
    let now = crate::perf::now();
    crate::perf::mark("body-frame", now - STARTED.get());
    let drawn = DRAWN.replace(0.);
    let draw_ms = if drawn > 0. { (now - drawn) as f32 } else { 0. };
    if worker_thread() {
        let id = JOB_ID.get();
        match frame {
            Ok(f) => post_worker_frame(id, f, draw_ms),
            Err(message) => post_worker_error(id, &message),
        }
        post_worker_status();
        super::zoom::tiles::worker_body_done();
        return;
    }
    // Measure rendering and readback only. Slow frames reduce animation cadence.
    if drawn > 0. && matches!(&frame, Ok(f) if f.tag == Tag::Main) {
        quality::mesh_frame(now - drawn);
    }
    if let Ok(ref f) = frame {
        if super::film::capture(f) {
            return;
        }
    }
    FRAME.set(Some(frame));
}
pub(super) fn idle() -> bool {
    !BUSY.get()
        && FRAME.with(|f| {
            let v = f.take();
            let idle = v.is_none();
            f.set(v);
            idle
        })
}
/// @wasm_bindgen worker entry point. The main thread only sends small job descriptors
/// and receives transferable RGBA/ID buffers; GPU work stays off the Rune UI thread.
#[wasm_bindgen]
pub fn body_message(data: JsValue) {
    WORKER_ROLE.set(true);
    if !js_sys::Array::is_array(&data) { return; }
    let a = js_sys::Array::from(&data);
    match a.get(1).as_f64().unwrap_or(0.) as u32 {
        1 => {
            let id = a.get(2).as_f64().unwrap_or(0.) as u32;
            let meta = js_sys::Uint32Array::new(&a.get(3)).to_vec();
            let fmeta = js_sys::Float32Array::new(&a.get(4)).to_vec();
            let colors = js_sys::Uint32Array::new(&a.get(5)).to_vec();
            let dimmed: Vec<usize> = js_sys::Uint32Array::new(&a.get(6)).to_vec()
                .into_iter().map(|v| v as usize).collect();
            if meta.len() < 20 || fmeta.len() < 32 || colors.len() != meta[16] as usize {
                post_worker_error(id, "Malformed scene job");
                return;
            }
            let tag = if meta[8] == 0 { Tag::Main } else { Tag::Thumb(meta[9]) };
            let view: [f32; 24] = fmeta[..24].try_into().unwrap();
            let mood: [f32; 4] = fmeta[24..28].try_into().unwrap();
            let contrast: [f32; 4] = fmeta[28..32].try_into().unwrap();
            let job = Job {
                view_key: u64::from(meta[12]) | (u64::from(meta[13]) << 32),
                key: u64::from(meta[14]) | (u64::from(meta[15]) << 32),
                geometry: u64::from(meta[18]) | (u64::from(meta[19]) << 32),
                tag,
                width: meta[0],
                height: meta[1],
                scale: f32::from_bits(meta[4]),
                stage: [f32::from_bits(meta[2]), f32::from_bits(meta[3])],
                vignette: f32::from_bits(meta[5]),
                contrast,
                dither: meta[7] & 1 != 0,
                cutout: meta[7] & 2 != 0,
                grain: f32::from_bits(meta[6]),
                view,
                mood,
                colors,
                dimmed,
                mask: u64::from(meta[10]) | (u64::from(meta[11]) << 32),
            };
            submit_local(job, id);
        }
        3 => {
            let mask = u64::from(a.get(2).as_f64().unwrap_or(0.) as u32)
                | (u64::from(a.get(3).as_f64().unwrap_or(0.) as u32) << 32);
            let home = a.get(4).as_f64().unwrap_or(0.) != 0.;
            let handheld = a.get(5).as_f64().unwrap_or(0.) != 0.;
            WORKER_HOME.set(home);
            WORKER_HANDHELD.set(handheld);
            request_local(mask, home, handheld);
            post_worker_status();
        }
        4 => {
            FAILED.set(FAILED.get() & !VIEW.get());
            invalidate();
            post_worker_status();
        }
        5 => {
            let mask = u64::from(a.get(2).as_f64().unwrap_or(0.) as u32)
                | (u64::from(a.get(3).as_f64().unwrap_or(0.) as u32) << 32);
            WORKER_PREVIEW.set(mask);
            preview_ready_local(mask);
            post_worker_status();
        }
        _ => {}
    }
}
/// Packs uploaded or downloaded and waiting for upload.
fn resident() -> u64 {
    let uploaded = GPU.with_borrow(|g| g.as_ref().map_or(0, Studio::uploaded));
    ARRIVED.with_borrow(|a| a.iter().fold(uploaded, |m, x| m | 1 << x.pack))
}
/// A broad camera flight can reuse the resident survey, even after the
/// full mesh has arrived. Keep fine geometry near a specimen and on sections.
fn show(id: usize, slot: usize, ready: u64, job: &Job) -> bool {
    if job.colors[id]==0 {return false;}
    let part=&catalog().parts[id-1];
    let source = part.pack();
    if slot==RESPIRATORY_CONTEXT {
        return job.colors[id]!=0 && job.mask & (1<<source)==0;
    }
    if job.mask & (1<<source)==0 {return false;}
    // A genuine software adapter keeps the coarse survey even for a settled view:
    // the full layered geometry at 200k pixels still costs many seconds on SwiftShader.
    // Rail previews use the same coarse survey: drawing the detailed organ packs at
    // 30 pt on the shared CPU/GPU can monopolise the worker for over a minute.
    let preview = matches!(job.tag, Tag::Thumb(_));
    let survey = if preview {
        SOFTWARE.get() && job.view[8]==0.
    } else {
        job.tag==Tag::Main && (job.view[14]==0. || SOFTWARE.get()) && job.view[8]==0.
            && job.view[3]>0.135
    };
    if survey && part.primary() && !cfg!(feature="review")
    {
        let tier=if super::OVERVIEW_MASK & (1<<part.layer)!=0 {HOME}else{SYSTEMS};
        if ready & (1<<tier)!=0 {return slot==tier;}
    }
    slot == source || ready & (1 << source) == 0
}

fn drawable(job: &Job) -> bool {
    let needs_solid = job.colors[..job.colors.len() / 2]
        .iter()
        .any(|&p| p != 0 && p & 0x8000_0000 == 0);
    GPU.with_borrow(|g| {
        g.as_ref().is_some_and(|g| {
            let ready = g.uploaded();
            g.layers.iter().enumerate().any(|(slot, layer)| {
                (job.mask | SURVEYS) & (1 << slot) != 0
                    && layer.as_ref().is_some_and(|layer| {
                        layer.ranges.iter().any(|&(id, _)| {
                            show(id, slot, ready, job)
                                && (!needs_solid || job.colors[id] & 0x8000_0000 == 0)
                        })
                    })
            })
        })
    })
}

fn start(i: usize) {
    INFLIGHT.set(INFLIGHT.get() | 1 << i);
    spawn_local(async move {
        let result = fetch_pack(i).await;
        INFLIGHT.set(INFLIGHT.get() & !(1 << i));
        match result {
            Ok(arrival) => ARRIVED.with_borrow_mut(|a| a.push(arrival)),
            Err(message) => {
                FAILED.set(FAILED.get() | 1 << i);
                web_sys::console::warn_1(&message.into());
            }
        }
        if worker_thread() {
            if GPU.with_borrow(Option::is_some) {
                install_arrived();
            }
            // The main thread only sends a pack plan when the desired mask changes.
            // After each arrival/failure advance the active view and preview queues
            // here, otherwise the first in-flight batch would be the last one loaded.
            let view = VIEW.get();
            if view != 0 {
                request_local(view, WORKER_HOME.get(), WORKER_HANDHELD.get());
            }
            let preview = WORKER_PREVIEW.get();
            if preview != u64::MAX {
                preview_ready_local(preview);
            }
        }
        invalidate();
        if worker_thread() { post_worker_status(); }
    });
}

/// Recompute the queue from the current view, never from an old navigation.
/// Only one mobile detail upload at a time bounds peak decompression memory.
fn request_local(mask: u64, home: bool, handheld: bool) -> bool {
    if idle() && LOST.replace(false) {
        GPU.set(None);
        RAW.with_borrow_mut(|r| *r = None);
        invalidate();
    }
    let prev = VIEW.replace(mask);
    FAILED.set(FAILED.get() & !(mask & !prev));
    let ready = resident();
    let available = ready | FAILED.get() | INFLIGHT.get();
    // At most one extra lane for an explicit new view when all current slots
    // are occupied by obsolete work. Count waiting decoded data against the cap.
    let base = if handheld { 1 } else { MAX_INFLIGHT };
    let busy=INFLIGHT.get();
    let waiting=ARRIVED.with_borrow(Vec::len) as u32;
    let reserve = u32::from(!home && busy!=0 && busy & (mask|SURVEYS)==0);
    let limit=(base+reserve).saturating_sub(waiting);
    if mask & !ready == 0 {
        return true;
    }
    if home
        && !cfg!(feature = "review")
        && FAILED.get() & (1 << HOME) == 0
        && (ready & (1 << HOME) == 0 || !crate::web::page_revealed())
    {
        if available & (1 << HOME) == 0 && busy.count_ones() < limit {
            start(HOME);
        }
        return false;
    }
    if !home
        && !cfg!(feature = "review")
        && mask & !ready & system_mask() != 0
        && available & (1 << SYSTEMS) == 0
        && INFLIGHT.get().count_ones() < limit
    {
        start(SYSTEMS);
    }
    if mask & !available & (1<<RESPIRATORY_CONTEXT)!=0 && INFLIGHT.get().count_ones()<limit {
        start(RESPIRATORY_CONTEXT);
    }
    for i in mesh::requests(mask, ready, INFLIGHT.get(), FAILED.get(), limit) {
        start(i);
    }
    false
}

/// Update the requested pack set. On the window thread this forwards the request to
/// the background body renderer and reports its last known complete state.
pub(super) fn request(mask: u64, home: bool, handheld: bool) -> bool {
    if worker_thread() { return request_local(mask, home, handheld); }
    if worker_mode() {
        MIRROR.with_borrow_mut(|m| m.view = mask);
        let wanted = (mask, home, handheld);
        if LAST_REQUEST.get() != Some(wanted) {
            LAST_REQUEST.set(Some(wanted));
            if WORKER_STATE.get() == 2 { send_body_request(mask, home, handheld); }
        }
        let ready = MIRROR.with_borrow(|m| m.resident);
        return mask & !ready == 0;
    }
    request_local(mask, home, handheld)
}

/// Survey membership follows the exact home layers. No view asks for base-only geometry
/// through this tier.
fn system_mask() -> u64 {
    mesh::MODELS
        .iter()
        .filter(|m| m.primary && super::OVERVIEW_MASK & (1 << m.layer) == 0)
        .fold(0, |mask, m| mask | (1 << m.slot))
}

fn preview_ready_local(mask: u64) -> bool {
    let ready = resident();
    if mask & !ready == 0 {
        return true;
    }
    if !loading_local() {
        if mask & !(ready | FAILED.get()) & (1<<RESPIRATORY_CONTEXT)!=0 {
            start(RESPIRATORY_CONTEXT);
            return false;
        }
        for i in mesh::requests(mask, ready, INFLIGHT.get(), FAILED.get(), 1) {
            start(i);
        }
    }
    false
}
pub(super) fn preview_ready(mask: u64) -> bool {
    if worker_thread() { return preview_ready_local(mask); }
    if worker_mode() {
        let ready = MIRROR.with_borrow(|m| m.resident);
        if mask & !ready == 0 { return true; }
        if LAST_PREVIEW.get() != mask {
            LAST_PREVIEW.set(mask);
            if WORKER_STATE.get() == 2 { send_body_preview(mask); }
        }
        return false;
    }
    preview_ready_local(mask)
}
async fn ensure_raw_device() -> Result<(Device, Queue), String> {
    // One creation at a time: startup, the guide fallback and a lost-device
    // rebuild can all ask for this device before the first request resolves.
    loop {
        if let Some(device) = RAW.with_borrow(|raw| raw.clone()) {
            return Ok(device);
        }
        if RAW_PENDING.replace(true) { crate::web::sleep(10).await; continue; }
        break;
    }
    let result = create_raw_device().await;
    RAW_PENDING.set(false);
    let device = result?;
    RAW.with_borrow_mut(|raw| *raw = Some(device.clone()));
    Ok(device)
}
async fn create_raw_device() -> Result<(Device, Queue), String> {
    let mut desc = InstanceDescriptor::new_without_display_handle();
    desc.backends = Backends::BROWSER_WEBGPU;
    let adapter = Instance::new(desc)
        .request_adapter(&Default::default())
        .await
        .map_err(|e| e.to_string())?;
    let info = adapter.get_info();
    let name = info.name.to_ascii_lowercase();
    // Only real software adapters use the compact static fallback. Never infer
    // software from masked description or an 8192 texture limit: many hardware
    // GPUs report those and must keep the sharp full-resolution path.
    let software = info.device_type == DeviceType::Cpu
        || name.contains("swiftshader") || name.contains("llvmpipe")
        || name.contains("software") || name.contains("subzero");
    let was_software = SOFTWARE.get();
    SOFTWARE.set(was_software || software);
    if !was_software {
        crate::perf::mark("gpu-software", if SOFTWARE.get() { 1. } else { 0. });
    }
    let adapter_label = format!("{} · {:?} · {:?}", info.name, info.device_type, info.backend);
    if worker_thread() {
        let msg = js_sys::Array::new();
        msg.push(&JsValue::from_str("body"));
        msg.push(&JsValue::from(10u32));
        msg.push(&JsValue::from_str(&adapter_label));
        let _ = body_worker_port().post_message(&msg);
    } else {
        ADAPTER.replace(adapter_label);
    }
    let (dev, queue) = adapter
        .request_device(&DeviceDescriptor::default())
        .await
        .map_err(|e| e.to_string())?;
    // A lost device (driver reset, memory pressure) is rebuilt on the next frame.
    // An in-flight job may never settle its readback promise after loss, so fail it
    // immediately instead of leaving BUSY wedged until the job timeout.
    dev.set_device_lost_callback(|_, _| {
        LOST.set(true);
        if BUSY.get() {
            finish(Err("WebGPU device was lost. Retry to rebuild it.".into()));
        }
    });
    Ok((dev, queue))
}
async fn ensure_device() -> Result<(), String> {
    if LOST.replace(false) {
        GPU.set(None);
        RAW.with_borrow_mut(|raw| *raw = None);
        RESIDENT.set(RESIDENT.get().wrapping_add(1));
        WAKE.set(true);
    }
    if GPU.with_borrow(Option::is_some) {
        return Ok(());
    }
    let (dev, queue) = ensure_raw_device().await?;
    // Another task may have finished first while this one awaited the device.
    if GPU.with_borrow(Option::is_none) {
        GPU.set(Some(Studio::new(dev, queue)));
    }
    Ok(())
}
impl Mesh {
    fn into_vec(self) -> Vec<u8> {
        match self {
            Self::Js(b) => b.to_vec(),
            Self::Wasm(b) => b,
        }
    }

    fn upload(&self, g: &Studio, range: std::ops::Range<usize>, usage: BufferUsages) -> Buffer {
        match self {
            Self::Js(b) => g.upload_js(b, range.start, range.len(), usage),
            Self::Wasm(b) => g.upload(&b[range], usage),
        }
    }
}

async fn load(path: &str, expected: Option<usize>, attempt: usize) -> Result<Mesh, &'static str> {
    let url = if attempt == 0 {
        path.to_owned()
    } else {
        format!("{path}?attempt={attempt}")
    };
    let preload = if path == "anatomy/survey-home.mesh" && attempt == 0 {
        crate::web::boot_survey().await
    } else {
        None
    };
    let response: web_sys::Response = match preload {
        Some(response) => response,
        None => crate::web::asset_response(&url, if path.ends_with(".surface"){5000}else{90000})
            .await.ok_or("network failure")?,
    };
    if response.status() != 200 {
        return Err("HTTP failure");
    }
    let limit = expected.unwrap_or(32 * 1024 * 1024);
    let valid = |size| size <= limit && expected.is_none_or(|n| n == size);
    // On retry use the independent Rust decoder. A failed native stream consumes
    // the response body and cannot be decoded again without a fresh response.
    if attempt == 0
        && let Some(inflated) = crate::web::gunzip(&response).await
    {
        let data = inflated.map_err(|_| "native gzip failed")?;
        return valid(data.length() as usize)
            .then_some(Mesh::Js(data))
            .ok_or("wrong size");
    }
    let bytes = JsFuture::from(response.array_buffer().map_err(|_| "missing body")?)
        .await
        .map_err(|_| "read failed")?;
    let bytes = js_sys::Uint8Array::new(&bytes).to_vec();
    let mut raw = Vec::new();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        raw.try_reserve_exact(limit + 1)
            .map_err(|_| "insufficient memory")?;
        flate2::read::GzDecoder::new(&bytes[..])
            .take((limit + 1) as u64)
            .read_to_end(&mut raw)
            .map_err(|_| "gzip failed")?;
    } else {
        // Some intermediaries apply Content-Encoding to a precompressed file.
        raw = bytes;
    }
    valid(raw.len())
        .then_some(Mesh::Wasm(raw))
        .ok_or("wrong size")
}

/// A model split by region, joined into the single buffer pair the renderer draws.
async fn load_split(m: &mesh::Model, attempt: usize) -> Result<(Mesh, Layout, Option<Mesh>), &'static str> {
    let (mut pieces, mut surface) = (vec![], vec![]);
    for f in m.files() {
        let data = load(f.mesh.path, Some(f.mesh.raw), attempt).await?.into_vec();
        if !f.mesh.verify(&data) {
            return Err("file from another build");
        }
        pieces.push(data);
        let side = match &f.surface {
            Some(s) => load(s.path, Some(s.raw), 0).await.ok().map(Mesh::into_vec),
            None => None,
        };
        surface.extend(side.unwrap_or_else(|| [255, 0, 0, 0].repeat(f.vertices)));
    }
    let (mut data, layout) = m.join(&pieces).ok_or("invalid layout")?;
    m.rebase(&mut data).ok_or("invalid layout")?;
    let surface = m.files().iter().any(|f| f.surface.is_some()).then_some(Mesh::Wasm(surface));
    Ok((Mesh::Wasm(data), layout, surface))
}

async fn fetch_pack(i: usize) -> Result<Arrival, String> {
    let model = mesh::model(i);
    let path = match i {
        RESPIRATORY_CONTEXT => "anatomy/respiratory-context.mesh",
        HOME => "anatomy/survey-home.mesh",
        SYSTEMS => "anatomy/survey-systems.mesh",
        _ => model.ok_or_else(|| format!("Unknown model {i}"))?.file,
    };
    let mut reason = "invalid layout";
    for (attempt, delay) in [0, 350, 1000].into_iter().enumerate() {
        if delay != 0 {
            crate::web::sleep(delay).await;
        }
        if let Some(m) = model.filter(|m| m.files().len() > 1) {
            match load_split(m, attempt).await {
                Ok((mesh, layout, surface)) => return Ok(Arrival { pack: i, layout, mesh, surface }),
                Err(error) => {
                    reason = error;
                    continue;
                }
            }
        }
        let mut mesh = match load(path, model.map(mesh::Model::bytes), attempt).await {
            Ok(data) => data,
            Err(error) => {
                reason = error;
                continue;
            }
        };
        let (layout, surface) = if let Some(m) = model {
            if m.id_base != 0 {
                let mut data = mesh.into_vec();
                if m.rebase(&mut data).is_none() {
                    continue;
                }
                mesh = Mesh::Wasm(data);
            }
            let layout = m.layout(
                catalog()
                    .parts
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.pack() == i)
                    .map(|(index, p)| (index + 1, p.index_count)),
            );
            let surface = match m.surface {
                Some(file) => load(file, Some(m.vertices * 4), 0).await.ok(),
                None => None,
            };
            (layout, surface)
        } else {
            let data = mesh.into_vec();
            let Some(layout) = mesh::survey(&data, catalog().parts.len()) else {
                continue;
            };
            mesh = Mesh::Wasm(data);
            (layout, None)
        };
        return Ok(Arrival {
            pack: i,
            layout,
            mesh,
            surface,
        });
    }
    Err(format!("{path}: {reason} after three attempts"))
}
/// Uploads downloaded packs; the device must exist.
fn install_arrived() {
    let arrived = ARRIVED.take();
    if arrived.is_empty() {
        return;
    }
    GPU.with_borrow_mut(|g| {
        let g = g.as_mut().unwrap();
        for Arrival {
            pack: i,
            mesh,
            surface,
            layout,
        } in arrived
        {
            let vertices = mesh.upload(g, layout.vertices, BufferUsages::VERTEX);
            let indices = mesh.upload(g, layout.indices, BufferUsages::INDEX);
            let surface = surface.map(|s| match &s {
                Mesh::Js(data) => {
                    g.upload_js(data, 0, data.length() as usize, BufferUsages::VERTEX)
                }
                Mesh::Wasm(raw) => g.upload(raw, BufferUsages::VERTEX),
            });
            g.layers[i] = Some(Layer {
                vertices,
                indices,
                surface,
                ranges: layout.draws,
            });
        }
    });
}
impl Studio {
    fn uploaded(&self) -> u64 {
        self.layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.is_some())
            .fold(0u64, |m, (i, _)| m | 1 << i)
    }
    fn new(dev: Device, queue: Queue) -> Self {
        let module = dev.create_shader_module(ShaderModuleDescriptor {
            label: Some("Anatomy studio"),
            source: ShaderSource::Wgsl(concat!(include_str!("legibility.wgsl"), "\n", include_str!("model.wgsl")).into()),
        });
        // The geometry pass binds the view (0), the part table (1) and the muscle frames (5).
        let storage = |binding| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let geometry_group = dev.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Geometry"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                storage(1),
                storage(5),
            ],
        });
        let geometry_layout = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Geometry"),
            bind_group_layouts: &[Some(&geometry_group)],
            immediate_size: 0,
        });
        // `ids`: the pass also writes the structure-ID attachment. `surface`: how the mesh
        // pass steps the surface stream (per vertex from a sidecar, or one neutral record).
        let make =
            |entry: &str, format: TextureFormat, ids: bool, surface: Option<VertexStepMode>| {
                let mesh = surface.is_some();
                let attrs = vertex_attr_array![0=>Float32x3,1=>Snorm16x4,2=>Uint32];
                let surface_attrs = vertex_attr_array![3=>Unorm8x4];
                let buffers = [
                    Some(VertexBufferLayout {
                        array_stride: 24,
                        step_mode: VertexStepMode::Vertex,
                        attributes: &attrs,
                    }),
                    Some(VertexBufferLayout {
                        array_stride: 4,
                        step_mode: surface.unwrap_or(VertexStepMode::Vertex),
                        attributes: &surface_attrs,
                    }),
                ];
                let targets = [
                    Some(format.into()),
                    Some(TextureFormat::R32Uint.into()),
                    Some(TextureFormat::Rgba8Unorm.into()),
                ];
                dev.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some(entry),
                    layout: mesh.then_some(&geometry_layout),
                    cache: None,
                    multiview_mask: None,
                    vertex: VertexState {
                        module: &module,
                        entry_point: Some(if mesh { "model" } else { "screen" }),
                        compilation_options: Default::default(),
                        buffers: if mesh { &buffers } else { &[] },
                    },
                    primitive: Default::default(),
                    multisample: Default::default(),
                    depth_stencil: mesh.then_some(DepthStencilState {
                        format: TextureFormat::Depth32Float,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(CompareFunction::Less),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    fragment: Some(FragmentState {
                        module: &module,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        targets: if mesh {
                            &targets
                        } else if ids {
                            &targets[..2]
                        } else {
                            &targets[..1]
                        },
                    }),
                })
            };
        let geometry = make(
            "geometry",
            TextureFormat::Rgba8Unorm,
            true,
            Some(VertexStepMode::Vertex),
        );
        let geometry_plain = make(
            "geometry",
            TextureFormat::Rgba8Unorm,
            true,
            Some(VertexStepMode::Instance),
        );
        let contacts = make("contacts", TextureFormat::Rg8Unorm, false, None);
        let lighting = make("studio", TextureFormat::Rgba8Unorm, false, None);
        let present = make("present", TextureFormat::Rgba8Unorm, true, None);
        let neutral = dev.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Neutral surface"),
            contents: &NEUTRAL_SURFACE,
            usage: BufferUsages::VERTEX,
        });
        let fibres = dev.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Anatomical rest frames"),
            contents: &super::material::rest_frames(),
            usage: BufferUsages::STORAGE,
        });
        let materials = dev.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Tissue materials"),
            contents: super::material::gpu_data(),
            usage: BufferUsages::STORAGE,
        });
        let uniform = |floats: usize| {
            dev.create_buffer(&BufferDescriptor {
                label: None,
                size: (floats * 4) as u64,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let camera = uniform(VIEW_FLOATS);
        let finishing = uniform(FINISH_FLOATS);
        Self {
            fibres,
            materials,
            dev,
            queue,
            geometry,
            geometry_plain,
            neutral,
            contacts,
            lighting,
            present,
            camera,
            finishing,
            colors: None,
            targets: Vec::new(),
            readback: None,
            layers: std::array::from_fn(|_| None),
        }
    }
    fn upload(&self, contents: &[u8], usage: BufferUsages) -> Buffer {
        self.dev.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents,
            usage,
        })
    }
    /// Uploads `data[offset..offset + size]` straight from the browser's buffer.
    fn upload_js(
        &self,
        data: &js_sys::Uint8Array,
        offset: usize,
        size: usize,
        usage: BufferUsages,
    ) -> Buffer {
        let buffer = self.dev.create_buffer(&BufferDescriptor {
            label: None,
            size: size.max(4) as u64,
            usage: usage | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if size > 0 && !crate::web::write(&self.queue, &buffer, data, offset as u32, size as u32) {
            let bytes = data
                .subarray(offset as u32, (offset + size) as u32)
                .to_vec();
            self.queue.write_buffer(&buffer, 0, &bytes);
        }
        buffer
    }
    /// Moves the target set for this size to the front, creating it (and evicting the
    /// least recently used set) when needed.
    fn select_targets(&mut self, inner: (u32, u32), outer: (u32, u32)) {
        if let Some(i) = self
            .targets
            .iter()
            .position(|t| t.inner == inner && t.outer == outer)
        {
            let set = self.targets.remove(i);
            self.targets.insert(0, set);
            return;
        }
        while self.targets.len() >= TARGET_SETS {
            self.targets.pop();
        }
        let texture = |format, (width, height): (u32, u32), usage| {
            self.dev.create_texture(&TextureDescriptor {
                label: None,
                size: Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                format,
                dimension: TextureDimension::D2,
                mip_level_count: 1,
                sample_count: 1,
                usage,
                view_formats: &[],
            })
        };
        let pass = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let delivered = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
        let textures = vec![
            texture(TextureFormat::Rgba8Unorm, inner, pass),
            texture(TextureFormat::Depth32Float, inner, pass),
            texture(TextureFormat::Rg8Unorm, inner, pass),
            texture(TextureFormat::Rgba8Unorm, inner, pass),
            texture(TextureFormat::R32Uint, inner, pass),
            texture(TextureFormat::Rgba8Unorm, outer, delivered),
            texture(TextureFormat::R32Uint, outer, delivered),
            texture(TextureFormat::Rgba8Unorm, inner, pass),
        ];
        let view = |i: usize| textures[i].create_view(&Default::default());
        let set = Targets {
            inner,
            outer,
            normal: view(0),
            depth: view(1),
            contacts: view(2),
            lit: view(3),
            ids: view(4),
            out: view(5),
            out_ids: view(6),
            surface: view(7),
            textures,
            groups: None,
        };
        self.targets.insert(0, set);
    }
    /// Bind groups for the front target set, built once and reused across frames.
    fn bind_groups(&mut self) {
        let colors = self.colors.as_ref().unwrap();
        let t = &self.targets[0];
        if t.groups.is_some() {
            return;
        }
        let entry = |binding, resource| BindGroupEntry { binding, resource };
        let view = |v| BindingResource::TextureView(v);
        let group = |pipe: &RenderPipeline, entries: &[BindGroupEntry]| {
            self.dev.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipe.get_bind_group_layout(0),
                entries,
            })
        };
        let cam = || entry(0, self.camera.as_entire_binding());
        let table = || entry(1, colors.as_entire_binding());
        let groups = [
            group(
                &self.geometry,
                &[cam(), table(), entry(5, self.fibres.as_entire_binding())],
            ),
            group(
                &self.contacts,
                &[cam(), entry(2, view(&t.normal)), entry(4, view(&t.depth))],
            ),
            group(
                &self.lighting,
                &[
                    cam(),
                    table(),
                    entry(2, view(&t.normal)),
                    entry(3, view(&t.ids)),
                    entry(4, view(&t.depth)),
                    entry(6, view(&t.contacts)),
                    entry(10, view(&t.surface)),
                    entry(11, self.materials.as_entire_binding()),
                ],
            ),
            group(
                &self.present,
                &[
                    entry(3, view(&t.ids)),
                    entry(7, view(&t.lit)),
                    entry(9, self.finishing.as_entire_binding()),
                ],
            ),
        ];
        self.targets[0].groups = Some(groups);
    }
    /// The staging buffer for `size` bytes; `BUSY` guarantees the previous use is unmapped.
    fn readback(&mut self, size: u64) -> Buffer {
        if self.readback.as_ref().is_none_or(|r| r.0.size() != size) {
            self.readback = None;
            self.readback = Some(Readback(self.dev.create_buffer(&BufferDescriptor {
                label: Some("Frame readback"),
                size,
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })));
        }
        self.readback.as_ref().unwrap().0.clone()
    }
    fn draw(&mut self, mut job: Job) {
        let Job {
            width,
            height,
            key,
            stage,
            tag,
            ..
        } = job;
        let max = self
            .dev
            .limits()
            .max_texture_dimension_2d
            .min(quality::MAX_SIDE);
        let width = width.clamp(1, max);
        let height = height.clamp(1, max);
        let scale = quality::clamp_supersample(job.scale);
        let inner = quality::shaded(width, height, scale, max);
        // Mark only meshes straddling a static section. A visible backface
        // alone can also mean an open mesh. Use a spare pose bit in the GPU
        // copy, leaving both the catalogue ID and the opacity table intact.
        let plane = job.view[8] as i32;
        // On the intact globe shade the iris through the corneal envelope. Keep
        // the isolated cornea and any cut section in their own tissue colours.
        if plane == 0 && job.view[11] == 0.0 {
            for &i in super::material::group("sensory:cornea") {
                if job.colors[i + 1] != 0x9caeb3 {
                    continue;
                }
                let side = catalog().parts[i].bounds[0][0].signum();
                if super::material::group("sensory:iris").iter().any(|&iris| {
                    job.colors[iris + 1] == 0x916337 && catalog().parts[iris].bounds[0][0].signum() == side
                }) {
                    job.colors[i + 1] = 0x9caeb4;
                }
            }
        }
        let stride = job.colors.len() / 2;
        let coverage = super::material::group("lung:lobes").iter().any(|&i| {
            job.colors[i + 1] == 0xd98b86 && job.colors[stride + i + 1] == 0.75f32.to_bits()
        });
        let heart = (job.mood[3] >= 0.99
            && super::material::group("heart:ventricles")
                .iter()
                .any(|&i| job.colors[i + 1] != 0 && job.colors[i + 1] & 0x8000_0000 == 0))
        .then(|| super::material::view("heart"))
        .flatten();
        let mut section = [0.0; 4];
        if let Some(view) = heart {
            section[3] = view.bpm / 60.0;
            if plane == 3 {
                let [x, y] = view.cut_slope;
                section[..3].copy_from_slice(&[x, y, 1.0]);
            }
        }
        if plane != 0 && job.view[16] == 0.0 {
            let axis = plane.unsigned_abs() as usize - 1;
            let cut = job.view[7];
            for (paint, part) in job.colors[1..].iter_mut().zip(&catalog().parts) {
                let crosses = if section[2] != 0.0 {
                    let [a, b] = part.bounds.map(|p| {
                        p[2] - cut
                            + section[0] * (p[0] - job.view[0])
                            + section[1] * (p[1] - job.view[1])
                    });
                    a < 0.0 && b > 0.0
                } else {
                    part.bounds[0][axis] < cut && cut < part.bounds[1][axis]
                };
                if *paint != 0 && crosses {
                    *paint |= 0x4000_0000;
                }
            }
        }
        let mut table: Vec<u8> = job
            .colors
            .iter()
            .chain(super::material::assignments())
            .copied()
            .flat_map(u32::to_le_bytes)
            .collect();
        for id in &job.dimmed {
            table[(job.colors.len() + id) * 4 + 3] |= 0x80;
        }
        if self
            .colors
            .as_ref()
            .is_none_or(|b| b.size() != table.len() as u64)
        {
            if let Some(old) = self.colors.take() {
                old.destroy();
            }
            self.colors = Some(self.dev.create_buffer(&BufferDescriptor {
                label: Some("Part colours and opacity"),
                size: table.len() as u64,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            // Cached bind groups reference the old table.
            for t in &mut self.targets {
                t.groups = None;
            }
        }
        let frame = [inner.0 as f32, inner.1 as f32, height as f32, THIN_GROWTH];
        let camera: Vec<u8> = job
            .view
            .into_iter()
            .chain(frame)
            .chain(job.mood)
            .chain(section)
            .flat_map(f32::to_le_bytes)
            .collect();
        debug_assert_eq!(camera.len(), VIEW_FLOATS * 4);
        let finishing: Vec<u8> = [
            width as f32,
            height as f32,
            if job.dither { 1.0 } else { 0.0 },
            job.vignette.max(0.0),
            if job.cutout { 1.0 } else { 0.0 },
            job.grain.max(0.0),
            if coverage { 1.0 } else { 0.0 },
            0.0,
        ]
        .into_iter()
        .chain(job.contrast)
        .flat_map(f32::to_le_bytes)
        .collect();
        self.queue.write_buffer(&self.camera, 0, &camera);
        self.queue
            .write_buffer(self.colors.as_ref().unwrap(), 0, &table);
        self.queue.write_buffer(&self.finishing, 0, &finishing);
        if tag == Tag::Main {
            crate::perf::mark("body-supersample", f64::from(scale));
            crate::perf::mark("body-shaded-mp", f64::from(inner.0 * inner.1) / 1e6);
        }
        self.select_targets(inner, (width, height));
        self.bind_groups();
        // Rows are padded to WebGPU's 256-byte copy alignment, so any width maps one texel
        // to one device pixel; the padding is stripped on the CPU.
        let tight = width * 4;
        let row = tight.next_multiple_of(256);
        let bytes = u64::from(row) * u64::from(height);
        let read = self.readback(bytes * 2);
        let t = &self.targets[0];
        let groups = t.groups.as_ref().unwrap();
        let mut encoder = self.dev.create_command_encoder(&Default::default());
        for (pipe, group, outputs, mesh) in [
            (
                &self.geometry,
                &groups[0],
                &[&t.normal, &t.ids, &t.surface][..],
                true,
            ),
            (&self.contacts, &groups[1], &[&t.contacts][..], false),
            (&self.lighting, &groups[2], &[&t.lit][..], false),
            (&self.present, &groups[3], &[&t.out, &t.out_ids][..], false),
        ] {
            let attach = |view| {
                Some(RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })
            };
            let targets: Vec<_> = outputs.iter().map(|v| attach(*v)).collect();
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &targets,
                depth_stencil_attachment: mesh.then_some(RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.0),
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, group, &[]);
            if mesh {
                let ready = self.uploaded();
                for (i, layer) in self.layers.iter().enumerate() {
                    if (job.mask | SURVEYS) & (1 << i) == 0 {
                        continue;
                    }
                    let Some(layer) = layer.as_ref() else {
                        continue;
                    };
                    // Both geometry pipelines share one layout, so the bind group stays valid.
                    match &layer.surface {
                        Some(surface) => {
                            pass.set_pipeline(&self.geometry);
                            pass.set_vertex_buffer(1, surface.slice(..));
                        }
                        None => {
                            pass.set_pipeline(&self.geometry_plain);
                            pass.set_vertex_buffer(1, self.neutral.slice(..));
                        }
                    }
                    pass.set_vertex_buffer(0, layer.vertices.slice(..));
                    pass.set_index_buffer(layer.indices.slice(..), IndexFormat::Uint32);
                    // Skip hidden meshes, coalescing adjacent visible ranges.
                    let mut visible = 0..0;
                    for (id, span) in &layer.ranges {
                        if !show(*id, i, ready, &job) {
                            continue;
                        }
                        if visible.end != span.start {
                            if !visible.is_empty() {
                                pass.draw_indexed(visible.clone(), 0, 0..1);
                            }
                            visible.start = span.start;
                        }
                        visible.end = span.end;
                    }
                    if !visible.is_empty() {
                        pass.draw_indexed(visible, 0, 0..1);
                    }
                }
            } else {
                pass.draw(0..3, 0..1);
            }
        }
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        for (tex, offset) in [(t.output(), 0), (t.output_ids(), bytes)] {
            encoder.copy_texture_to_buffer(
                tex.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &read,
                    layout: TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(row),
                        rows_per_image: None,
                    },
                },
                size,
            );
        }
        self.queue.submit([encoder.finish()]);
        let buffer = read.clone();
        read.map_async(MapMode::Read, .., move |res| {
            if res.is_err() {
                // Treat a failed readback as a lost device: rebuild on the next frame.
                LOST.set(true);
                finish(Err("WebGPU could not read this frame.".into()));
                return;
            }
            let data = buffer.slice(..).get_mapped_range().unwrap();
            let (rgba, ids) = data.split_at(bytes as usize);
            let frame = Frame {
                view_key:job.view_key,
                geometry:job.geometry,
                orbit: [job.view[4],job.view[5]],
                camera: [job.view[0],job.view[1],job.view[2],job.view[3],job.view[4],job.view[5],job.view[12],job.view[13]],
                width,
                height,
                key,
                tag,
                stage,
                rgba: unpad(rgba, row as usize, tight as usize),
                ids: unpad(ids, row as usize, tight as usize),
            };
            drop(data);
            buffer.unmap();
            finish(Ok(frame));
        });
    }
}

/// Copies the tight rows out of a readback plane whose rows are padded to `row` bytes.
fn unpad(plane: &[u8], row: usize, tight: usize) -> Vec<u8> {
    if row == tight {
        return plane.to_vec();
    }
    let mut out = Vec::with_capacity(plane.len() / row.max(1) * tight);
    for line in plane.chunks_exact(row) {
        out.extend_from_slice(&line[..tight]);
    }
    out
}
